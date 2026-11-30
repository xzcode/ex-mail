//! Server message mutations: reuse authenticated sessions within a batch and
//! preserve local identity only with a server-authoritative COPYUID mapping.
use super::{Store,Account,ImapSession,connect_imap,BatchReport,BatchFailure};
use anyhow::{anyhow,bail,Context,Result};
use rusqlite::{params,OptionalExtension};
use serde::Serialize;
use std::collections::{HashMap,HashSet};

#[derive(Default,Serialize)]
pub struct MoveOutcome{
    pub identity_preserved:bool,
    pub warning:Option<String>,
}
#[derive(Clone)]
struct Location{ id:i64, account:String, folder:String, validity:u32, uid:u32 }
impl Location{
    fn read(store:&Store,id:i64)->Result<Self>{
        let (account,folder,validity,uid)=store.message_location(id)?;
        Ok(Self{id,account,folder,validity,uid})
    }
}
struct MutationSession{
    session:ImapSession,
    selected:Option<(String,u32)>,
    supports_move:bool,
}
impl MutationSession{
    fn open(store:&Store,account:&Account,need_move:bool)->Result<Self>{
        let pw=store.credential(account)?;
        let mut session=connect_imap(account,&pw)?;
        let supports_move=if need_move{session.capabilities().context("Cannot check IMAP capabilities")?.has_str("MOVE")}else{false};
        Ok(Self{session,selected:None,supports_move})
    }
    fn select(&mut self,m:&Location)->Result<()>{
        if self.selected.as_ref().is_some_and(|(f,v)|f==&m.folder&&*v==m.validity){return Ok(())}
        self.selected=None;
        let mailbox=self.session.select(&m.folder).context("Cannot select source mailbox")?;
        if mailbox.uid_validity!=Some(m.validity){bail!("Mailbox identity changed; sync before updating")}
        self.selected=Some((m.folder.clone(),m.validity));Ok(())
    }
}
fn wire_name(name:&str)->Result<String>{
    if name.is_empty()||name.chars().any(char::is_control){bail!("Invalid destination mailbox name")}
    Ok(format!("\"{}\"",name.replace('\\',"\\\\").replace('"',"\\\"")))
}
// imap 2.4 returns untagged responses but removes the final tagged response.
// Accept only an exact single-UID mapping from a structured untagged OK line.
// Never infer a destination from a Message-ID, subject, or UIDNEXT guess.
fn copyuid(response:&[u8],source:u32)->Option<(u32,u32)>{
    let text=std::str::from_utf8(response).ok()?;
    let mut mapping=None;
    for line in text.split("\r\n"){
        let mut parts=line.splitn(3,' ');
        if line.is_empty(){continue}
        if parts.next()!=Some("*"){return None}
        let kind=parts.next()?;
        if !kind.eq_ignore_ascii_case("OK"){
            // Only known non-literal unsolicited counters may accompany MOVE.
            let tail=parts.next()?;
            if kind.parse::<u32>().is_ok()&&["EXPUNGE","EXISTS","RECENT"].iter().any(|v|tail.eq_ignore_ascii_case(v)){continue}
            return None
        }
        let rest=parts.next()?;
        if !rest.starts_with('['){continue}
        let code=rest[1..].split_once(']')?.0;
        let words:Vec<_>=code.split_ascii_whitespace().collect();
        if !words.first().is_some_and(|s|s.eq_ignore_ascii_case("COPYUID")){continue}
        if words.len()!=4{return None}
        let validity=words[1].parse::<u32>().ok()?;
        let from=words[2].parse::<u32>().ok()?;
        let dest=words[3].parse::<u32>().ok()?;
        if validity==0||dest==0||from!=source{return None}
        let candidate=(validity,dest);
        if mapping.is_some_and(|m|m!=candidate){return None}
        mapping=Some(candidate);
    }
    mapping
}
fn flag_query(flag:&str,value:bool)->Result<(String,imap::types::Flag<'static>)>{
    let (name,variant)=match flag{"seen"=>("\\Seen",imap::types::Flag::Seen),"starred"=>("\\Flagged",imap::types::Flag::Flagged),_=>bail!("Unsupported flag")};
    Ok((format!("{}FLAGS ({name})",if value{"+"}else{"-"}),variant))
}
impl Store{
    fn local_flag(&self,m:&Location,flag:&str,value:bool)->Result<()>{
        let sql=if flag=="seen"{"UPDATE messages SET seen=? WHERE id=? AND account_id=? AND folder=? AND uid_validity=? AND uid=?"}else{"UPDATE messages SET starred=? WHERE id=? AND account_id=? AND folder=? AND uid_validity=? AND uid=?"};
        if self.db.execute(sql,params![value,m.id,m.account,m.folder,m.validity,m.uid])?!=1{bail!("Cached message changed; refresh before retrying")}
        Ok(())
    }
    fn remote_flag(&self,session:&mut MutationSession,m:&Location,flag:&str,value:bool)->Result<()>{
        session.select(m)?;
        let (query,variant)=flag_query(flag,value)?;
        let changed=session.session.uid_store(m.uid.to_string(),query).context("Cannot update message flag")?;
        if !changed.iter().any(|f|f.uid==Some(m.uid)&&f.flags().iter().any(|f|f==&variant)==value){
            bail!("Server did not confirm message flag; sync again")
        }
        self.local_flag(m,flag,value)
    }
    pub(super) fn mutate_flag(&self,id:i64,flag:&str,value:bool)->Result<()>{
        let m=Location::read(self,id)?;let account=self.account(&m.account)?;
        if matches!(account.auth_kind.as_str(),"local"|"pop3"){return self.local_flag(&m,flag,value)}
        let mut session=MutationSession::open(self,&account,false)?;
        let result=self.remote_flag(&mut session,&m,flag,value);
        if result.is_ok(){let _=session.session.logout();}result
    }
    fn destination(&self,m:&Location,operation:&str,requested:Option<&str>)->Result<String>{
        let destination=if operation=="move"{requested.ok_or_else(||anyhow!("Choose a destination folder"))?.to_string()}
        else{
            let mut q=self.db.prepare("SELECT name FROM folders WHERE account_id=? AND kind=? AND available=1 AND name<>?")?;
            let rows=q.query_map(params![m.account,operation,m.folder],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            if rows.len()!=1{bail!("No unambiguous server-declared destination folder")}
            rows[0].clone()
        };
        if m.folder==destination{bail!("Source and destination folders are identical")}
        let available:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM folders WHERE account_id=? AND name=? AND available=1)",params![m.account,destination],|r|r.get(0))?;
        if !available{bail!("Destination is not an available folder of this account")}
        wire_name(&destination)?;Ok(destination)
    }
    fn remote_move(&self,session:&mut MutationSession,m:&Location,destination:&str)->Result<MoveOutcome>{
        if !session.supports_move{bail!("Server does not support UID MOVE; no message was changed")}
        session.select(m)?;
        let search=format!("UID {}",m.uid);
        if !session.session.uid_search(&search)?.contains(&m.uid){bail!("Source message no longer exists; sync again")}
        // A raw command is required because uid_mv() discards COPYUID.
        let response=session.session.run_command_and_read_response(format!("UID MOVE {} {}",m.uid,wire_name(destination)?))
            .map_err(|_|anyhow!("Move failed or its result is uncertain; sync source and destination before retrying"))?;
        if session.session.uid_search(&search).map_err(|_|anyhow!("Move may have succeeded; sync both folders before retrying"))?.contains(&m.uid){
            bail!("Server did not confirm source removal; sync before retrying")
        }
        let mapping=copyuid(&response,m.uid);
        self.finish_move(m,destination,mapping).map_err(|_|anyhow!("Server moved the message, but local cache update failed; synchronize both folders before further changes"))
    }
    fn finish_move(&self,m:&Location,destination:&str,mapping:Option<(u32,u32)>)->Result<MoveOutcome>{
        let tx=self.db.unchecked_transaction()?;
        let same_source:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM messages WHERE id=? AND account_id=? AND folder=? AND uid_validity=? AND uid=?)",params![m.id,m.account,m.folder,m.validity,m.uid],|r|r.get(0))?;
        if !same_source{bail!("Source cache identity changed")}
        let mut preserved=false;
        let labeled:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM rule_labels WHERE message_id=?)",[m.id],|r|r.get(0))?;
        if let Some((validity,uid))=mapping{
            let existing:Option<(i64,bool)>=tx.query_row("SELECT id,raw=(SELECT raw FROM messages WHERE id=?1) FROM messages WHERE account_id=?2 AND folder=?3 AND uid_validity=?4 AND uid=?5",params![m.id,m.account,destination,validity,uid],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
            match existing{
                None=>{
                    tx.execute("UPDATE messages SET folder=?,uid_validity=?,uid=? WHERE id=?",params![destination,validity,uid,m.id])?;
                    preserved=true;
                }
                Some((target,true))=>{
                    // A concurrent cache fill can already contain the exact mapped message.
                    // Keep its row, and copy only explicitly linked local labels.
                    tx.execute("INSERT OR IGNORE INTO rule_labels(message_id,rule_id) SELECT ?,rule_id FROM rule_labels WHERE message_id=?",params![target,m.id])?;
                    tx.execute("DELETE FROM messages WHERE id=?",[m.id])?;
                    preserved=true;
                }
                Some((_target,false))=>{} // inconsistent cached content: never attach labels by guess
            }
        }
        if !preserved{tx.execute("DELETE FROM messages WHERE id=?",[m.id])?;}
        // A move changes both folders; force their next reconciliation to be full.
        tx.execute("DELETE FROM imap_sync_state WHERE account_id=?1 AND folder IN (?2,?3)",params![m.account,m.folder,destination])?;
        tx.commit()?;
        Ok(MoveOutcome{identity_preserved:preserved,warning:if !preserved&&labeled{Some("Message moved, but the server did not provide a verifiable destination UID; local labels could not be carried over. Sync the destination.".into())}else{None}})
    }
    pub(super) fn mutate_move(&self,id:i64,destination:&str)->Result<MoveOutcome>{
        let m=Location::read(self,id)?;let account=self.account(&m.account)?;
        if matches!(account.auth_kind.as_str(),"local"|"pop3"){bail!("Server-side moves require an IMAP account")}
        let destination=self.destination(&m,"move",Some(destination))?;
        let mut session=MutationSession::open(self,&account,true)?;
        let result=self.remote_move(&mut session,&m,&destination);
        if result.is_ok(){let _=session.session.logout();}result
    }
    pub fn batch_controlled(&self,ids:Vec<i64>,operation:&str,destination:Option<String>,mut control:impl FnMut(usize,usize)->bool)->Result<BatchReport>{
        if !["read","unread","star","unstar","move","archive","trash"].contains(&operation){bail!("Unsupported batch operation")}
        let flag=match operation{"read"=>Some(("seen",true)),"unread"=>Some(("seen",false)),"star"=>Some(("starred",true)),"unstar"=>Some(("starred",false)),_=>None};
        let mut seen=HashSet::new();let ids:Vec<i64>=ids.into_iter().filter(|id|seen.insert(*id)).collect();
        let total=ids.len();let mut report=BatchReport::default();
        // Resolve all input locations before any deletion or row-ID reuse.
        let mut groups:Vec<(String,Vec<Location>)>=Vec::new();let mut index=HashMap::new();
        for id in &ids{
            match Location::read(self,*id){
                Ok(m)=>{
                    let i=*index.entry(m.account.clone()).or_insert_with(||{groups.push((m.account.clone(),Vec::new()));groups.len()-1});
                    groups[i].1.push(m);
                }
                Err(e)=>report.failed.push(BatchFailure{id:*id,reason:e.to_string()}),
            }
        }
        let mut processed=report.failed.len();
        let mut interrupted=false;
        for (aid,items) in groups{
            let account=self.account(&aid);
            let mut connection:Option<MutationSession>=None;
            // Never retry an ambiguous command automatically or reconnect mid-batch after a transport/protocol failure.
            let mut connection_failed=false;
            for m in items{
                if interrupted||!control(processed,total){interrupted=true;report.skipped.push(m.id);continue}
                let result=(||->Result<Option<String>>{
                    let a=account.as_ref().map_err(|_|anyhow!("Mailbox no longer exists"))?;
                    if matches!(a.auth_kind.as_str(),"local"|"pop3"){
                        if let Some((name,value))=flag{self.local_flag(&m,name,value)?;return Ok(None)}
                        bail!("Server-side moves require an IMAP account")
                    }
                    let dest=if flag.is_none(){Some(self.destination(&m,operation,destination.as_deref())?)}else{None};
                    if connection_failed{bail!("Previous mailbox operation failed; sync before retrying remaining messages")}
                    if connection.is_none(){
                        match MutationSession::open(self,a,flag.is_none()){
                            Ok(session)=>{report.connections+=1;connection=Some(session)}
                            Err(e)=>{connection_failed=true;return Err(e)}
                        }
                    }
                    let session=connection.as_mut().unwrap();
                    let applied=if let Some((name,value))=flag{self.remote_flag(session,&m,name,value).map(|_|None)}
                    else{self.remote_move(session,&m,dest.as_deref().unwrap()).map(|r|r.warning)};
                    if applied.is_err(){connection_failed=true;connection=None;}
                    applied
                })();
                match result{
                    Ok(warning)=>{report.succeeded.push(m.id);if let Some(reason)=warning{report.warnings.push(BatchFailure{id:m.id,reason})}}
                    Err(e)=>report.failed.push(BatchFailure{id:m.id,reason:e.to_string()}),
                }
                processed+=1;
            }
            if let Some(mut connection)=connection{let _=connection.session.logout();}
        }
        let _=control(processed,total);
        report.cancelled=interrupted;
        // Keep results in the original input order even when accounts are grouped.
        let order:HashMap<_,_>=ids.iter().enumerate().map(|(i,id)|(*id,i)).collect();
        report.succeeded.sort_by_key(|id|order[id]);
        report.failed.sort_by_key(|f|order[&f.id]);
        report.warnings.sort_by_key(|f|order[&f.id]);
        report.skipped.sort_by_key(|id|order[id]);
        Ok(report)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn authoritative_copyuid(){
        assert_eq!(copyuid(b"* OK [COPYUID 9 3 17] moved\r\n* 1 EXPUNGE\r\n",3),Some((9,17)));
        assert_eq!(copyuid(b"* OK [copyuid 9 3 17] moved\r\n",3),Some((9,17)));
        assert_eq!(copyuid(b"* OK [COPYUID 9 4 17] wrong\r\n",3),None);
        assert_eq!(copyuid(b"* OK [COPYUID 9 3 17] one\r\n* OK [COPYUID 9 3 18] two\r\n",3),None);
        assert_eq!(copyuid(b"* OK [COPYUID 9 3:4 17:18] ambiguous\r\n",3),None);
        assert_eq!(copyuid(b"* 2 EXISTS\r\n",3),None);
        assert_eq!(copyuid(b"* OK no mapping [COPYUID 9 3 17]\r\n",3),None);
        assert_eq!(copyuid(b"* 2 FETCH (BODY[] {30}\r\n* OK [COPYUID 9 3 17]\r\n)\r\n",3),None);
        assert_eq!(wire_name("a\"b\\c").unwrap(),"\"a\\\"b\\\\c\"");
        assert!(wire_name("x\r\n").is_err());
    }
}
