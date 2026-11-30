//! IMAP folder mutations use current server metadata, never inferred roles.
//! Delete is intentionally limited to empty selectable leaf mailboxes.
use super::{Store,ImapSession,connect_imap,discover,folder_kind};
use anyhow::{anyhow,bail,Context,Result};
use imap::types::NameAttribute;
use rusqlite::{params,Transaction};
use serde::Serialize;

#[derive(Serialize,Debug)]
pub struct FolderChange {
    pub folder:Option<String>,
    pub warning:Option<String>,
}
struct Entry {
    name:String, delimiter:Option<String>, kind:String,
    selectable:bool, no_children:bool, has_children:bool,
}
fn entries(session:&mut ImapSession)->Result<Vec<Entry>>{
    let names=session.list(Some(""),Some("*")).context("Cannot discover mailbox folders")?;
    Ok(names.iter().map(|entry|{
        let name=if entry.name().eq_ignore_ascii_case("INBOX"){"INBOX".into()}else{entry.name().to_string()};
        let attrs=entry.attributes();
        let custom=|s:&str|attrs.iter().any(|a|matches!(a,NameAttribute::Custom(v) if v.eq_ignore_ascii_case(s)));
        Entry{kind:folder_kind(&name,attrs),name,delimiter:entry.delimiter().map(str::to_string),
            selectable:!attrs.contains(&NameAttribute::NoSelect)&&!custom("\\Noselect")&&!custom("\\NonExistent"),
            no_children:attrs.contains(&NameAttribute::NoInferiors),has_children:custom("\\HasChildren")}
    }).collect())
}
fn encode_mailbox(input:&str)->String{
    use base64::{engine::general_purpose::STANDARD_NO_PAD,Engine};
    fn flush(out:&mut String,bytes:&mut Vec<u8>){
        if !bytes.is_empty(){out.push('&');out.push_str(&STANDARD_NO_PAD.encode(&*bytes).replace('/',","));out.push('-');bytes.clear()}
    }
    let mut out=String::new();let mut bytes=Vec::new();
    for c in input.chars(){
        if (' '..='~').contains(&c){
            flush(&mut out,&mut bytes);
            if c=='&'{out.push_str("&-")}else{out.push(c)}
        }else{
            let mut tmp=[0u16;2];for v in c.encode_utf16(&mut tmp){bytes.extend_from_slice(&v.to_be_bytes())}
        }
    }
    flush(&mut out,&mut bytes);out
}
fn component(input:&str,delimiter:Option<&str>)->Result<String>{
    let s=input.trim();
    if s.is_empty()||s.chars().any(char::is_control)||s.contains(['*','%','"','\\'])||delimiter.is_some_and(|d|!d.is_empty()&&s.contains(d)){
        bail!("Enter one folder name without hierarchy separators, control characters or wildcards")
    }
    let wire=encode_mailbox(s);
    if wire.eq_ignore_ascii_case("INBOX"){bail!("INBOX is reserved")}
    Ok(wire)
}
fn safe_leaf<'a>(listed:&'a[Entry],name:&str)->Result<&'a Entry>{
    let e=listed.iter().find(|e|e.name==name).ok_or_else(||anyhow!("Folder is unavailable on the server; refresh first"))?;
    if !e.selectable||e.kind!="custom"{bail!("System or non-selectable folders cannot be renamed or deleted")}
    if e.has_children||e.delimiter.as_deref().is_some_and(|d|!d.is_empty()&&listed.iter().any(|other|other.name.starts_with(&format!("{name}{d}")))){
        bail!("Move or remove subfolders first; recursive folder changes are not enabled")
    }
    Ok(e)
}
fn check_destination(listed:&[Entry],name:&str)->Result<()>{
    if listed.iter().any(|e|e.name.eq_ignore_ascii_case(name)){bail!("A server folder with this name already exists")}
    Ok(())
}
fn save_listing(tx:&Transaction<'_>,id:&str,listed:&[(String,String,String)])->Result<()>{
    tx.execute("UPDATE folders SET available=0 WHERE account_id=?",[id])?;
    for (name,label,kind) in listed{
        tx.execute("INSERT INTO folders(account_id,name,label,kind,available) VALUES(?,?,?,?,1) ON CONFLICT(account_id,name) DO UPDATE SET label=excluded.label,kind=excluded.kind,available=1",params![id,name,label,kind])?;
    }
    tx.execute("DELETE FROM imap_sync_state WHERE account_id=? AND NOT EXISTS(SELECT 1 FROM folders f WHERE f.account_id=imap_sync_state.account_id AND f.name=imap_sync_state.folder AND f.available=1)",[id])?;
    Ok(())
}
pub(super) fn save_discovered(store:&mut Store,id:&str,listed:&[(String,String,String)])->Result<()>{
    let tx=store.db.transaction()?;
    save_listing(&tx,id,listed)?;tx.commit()?;Ok(())
}
impl Store{
    fn folder_session(&self,id:&str)->Result<ImapSession>{
        let a=self.account(id)?;
        if matches!(a.auth_kind.as_str(),"local"|"pop3"){bail!("Only IMAP accounts support server folder management")}
        let pw=self.credential(&a)?;
        connect_imap(&a,&pw)
    }
    fn destination_cache_free(&self,id:&str,name:&str)->Result<()>{
        let exists:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM messages WHERE account_id=? AND folder=?)",params![id,name],|r|r.get(0))?;
        if exists{bail!("This name has retained local mail. Choose another name to avoid mixing mailbox identities")}
        Ok(())
    }
    pub fn refresh_folders(&mut self,id:&str)->Result<()>{
        let mut session=self.folder_session(id)?;
        let listed=discover(&mut session)?;save_discovered(self,id,&listed)?;
        let _=session.logout();Ok(())
    }
    pub fn create_folder(&mut self,id:&str,parent:Option<&str>,name:&str)->Result<FolderChange>{
        let mut session=self.folder_session(id)?;
        let listed=entries(&mut session)?;
        let full=if let Some(parent)=parent{
            let entry=listed.iter().find(|e|e.name==parent&&e.selectable).ok_or_else(||anyhow!("Parent folder is not selectable"))?;
            let d=entry.delimiter.as_deref().filter(|s|!s.is_empty()).ok_or_else(||anyhow!("This server has no folder hierarchy"))?;
            if entry.no_children{bail!("This folder cannot contain subfolders")}
            format!("{parent}{d}{}",component(name,Some(d))?)
        }else{
            let delimiter=listed.iter().find(|e|e.name=="INBOX").and_then(|e|e.delimiter.as_deref());
            component(name,delimiter)?
        };
        check_destination(&listed,&full)?;self.destination_cache_free(id,&full)?;
        session.create(&full).context("CREATE failed or outcome is uncertain; refresh the folder list before retrying")?;
        let warning=self.finish_folder_change(&mut session,id,None,Some(&full),None).err().map(|_|"Folder created on server; local folder refresh failed. Refresh before further changes.".into());
        let _=session.logout();Ok(FolderChange{folder:Some(full),warning})
    }
    pub fn rename_folder(&mut self,id:&str,source:&str,name:&str)->Result<FolderChange>{
        let mut session=self.folder_session(id)?;
        let listed=entries(&mut session)?;
        let entry=safe_leaf(&listed,source)?;
        let d=entry.delimiter.as_deref();
        let leaf=component(name,d)?;
        let full=match d.and_then(|d|source.rsplit_once(d).map(|(p,_)|(p,d))){
            Some((p,d))=>format!("{p}{d}{leaf}"),None=>leaf,
        };
        check_destination(&listed,&full)?;self.destination_cache_free(id,&full)?;
        let old=session.examine(source).context("Cannot verify source mailbox identity")?.uid_validity.ok_or_else(||anyhow!("Server omitted source UIDVALIDITY"))?;
        session.examine("INBOX").context("Cannot leave source mailbox")?;
        session.rename(source,&full).context("RENAME failed or outcome is uncertain; refresh the folder list before retrying")?;
        // Only preserve row IDs and rule labels if server identity survived rename.
        let valid=session.examine(&full).ok().and_then(|m|m.uid_validity)==Some(old);
        let result=self.finish_folder_change(&mut session,id,Some(source),Some(&full),if valid{Some((&full,old))}else{None});
        let warning=if result.is_err(){Some("Folder renamed on server; local refresh failed. Cached mail was retained; refresh before further changes.".into())}
            else if !valid{Some("Folder renamed, but UIDVALIDITY continuity could not be confirmed. Old cache was retained; sync the new folder.".into())}
            else{None};
        let _=session.logout();Ok(FolderChange{folder:Some(full),warning})
    }
    pub fn delete_folder(&mut self,id:&str,source:&str)->Result<FolderChange>{
        let mut session=self.folder_session(id)?;
        let listed=entries(&mut session)?;safe_leaf(&listed,source)?;
        let mailbox=session.examine(source).context("Cannot verify that the folder is empty")?;
        // Check all mail, including messages marked Deleted. DELETE is permanent.
        if mailbox.exists!=0||!session.uid_search("ALL").context("Cannot confirm empty folder")?.is_empty(){bail!("Only empty folders can be deleted; move the mail first")}
        session.examine("INBOX").context("Cannot leave source mailbox")?;
        session.delete(source).context("DELETE failed or outcome is uncertain; refresh the folder list before retrying")?;
        let warning=self.finish_folder_change(&mut session,id,Some(source),None,None).err().map(|_|"Folder deleted on server; local refresh failed. Cached mail was retained.".into());
        let _=session.logout();Ok(FolderChange{folder:None,warning})
    }
    fn finish_folder_change(&mut self,session:&mut ImapSession,id:&str,source:Option<&str>,destination:Option<&str>,renamed:Option<(&str,u32)>)->Result<()>{
        let listed=discover(session)?;
        if source.is_some_and(|old|listed.iter().any(|e|e.0==old))||destination.is_some_and(|new|!listed.iter().any(|e|e.0==new)){
            bail!("Server listing does not confirm the folder change")
        }
        // Do not retarget cache unless the server listing also confirms rename.
        let tx=self.db.transaction()?;
        if let (Some(old),Some((new,validity)))=(source,renamed){
            if listed.iter().any(|e|e.0==old)||!listed.iter().any(|e|e.0==new){bail!("Server listing does not confirm the rename")}
            tx.execute("UPDATE messages SET folder=? WHERE account_id=? AND folder=? AND uid_validity=?",params![new,id,old,validity])?;
            tx.execute("UPDATE saved_searches SET folder=? WHERE account_id=? AND mode='folder' AND folder=?",params![new,id,old])?;
        }
        save_listing(&tx,id,&listed)?;
        tx.execute("DELETE FROM imap_sync_state WHERE account_id=?1 AND (folder=?2 OR folder=?3)",params![id,source,destination])?;
        if let Some(old)=source{
            tx.execute("DELETE FROM folders WHERE account_id=? AND name=? AND available=0 AND NOT EXISTS(SELECT 1 FROM messages WHERE account_id=? AND folder=?)",params![id,old,id,old])?;
        }
        tx.commit()?;Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn mailbox_names_and_protection(){
        for name in ["hello","项目 & 归档","Résumé","😀","&"]{assert_eq!(super::super::decode_mailbox(&encode_mailbox(name)),name)}
        assert_eq!(encode_mailbox("&"),"&-");
        assert!(component("INBOX",Some("/")).is_err());
        assert!(component("a/b",Some("/")).is_err());
        assert!(component("a\nb",None).is_err());
        assert!(component("a%b",None).is_err());
        let entry=|name:&str,kind:&str|Entry{name:name.into(),delimiter:Some("/".into()),kind:kind.into(),selectable:true,no_children:false,has_children:false};
        let listed=vec![entry("INBOX","inbox"),entry("Parent","custom"),entry("Parent/Child","custom"),entry("Leaf","custom")];
        assert!(safe_leaf(&listed,"INBOX").is_err());assert!(safe_leaf(&listed,"Parent").is_err());
        assert!(safe_leaf(&listed,"Leaf").is_ok());assert!(check_destination(&listed,"leaf").is_err());
    }
}
