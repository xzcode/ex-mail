//! Local derived metadata. Never trust a subject as a thread identifier.
//! All linkage and merge operations are confined to the owning account.
use super::{mime,Uuid};
use anyhow::Result;
use mailparse::MailHeaderMap;
use rusqlite::{params,Connection,OptionalExtension};
use std::collections::BTreeSet;

pub(crate) fn migrate(db:&Connection)->Result<()>{
    db.execute_batch("ALTER TABLE messages ADD COLUMN thread_key TEXT NOT NULL DEFAULT '';
      ALTER TABLE messages ADD COLUMN attachment_count INTEGER NOT NULL DEFAULT 0;
      CREATE INDEX messages_thread ON messages(account_id,thread_key,timestamp DESC,id DESC);
      CREATE TABLE message_thread_tokens(message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,token TEXT NOT NULL,PRIMARY KEY(message_id,token));
      CREATE INDEX message_thread_token_lookup ON message_thread_tokens(token,message_id);
      CREATE TABLE message_attachment_names(message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,position INTEGER NOT NULL,name_folded TEXT NOT NULL,PRIMARY KEY(message_id,position));")?;
    // Backfill one raw MIME object at a time; the caller owns the migration transaction.
    let mut previous=i64::MIN;
    loop{
        let row:Option<(i64,String,Vec<u8>)>=db.query_row(
            "SELECT id,account_id,raw FROM messages WHERE id>? ORDER BY id LIMIT 1",[previous],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let Some((id,account,raw))=row else{break};
        index_message(db,id,&account,&raw)?;
        previous=id;
    }
    db.execute_batch("PRAGMA user_version=9;")?;
    Ok(())
}
fn identifiers(value:&str)->impl Iterator<Item=&str>{
    // Conservative bracketed, printable ASCII addr-spec IDs. Case is preserved.
    // Unusual or malformed identifiers are ignored rather than guessed from subjects.
    value.split('<').skip(1).filter_map(|p|{
        let (id,_)=p.split_once('>')?;
        let (left,right)=id.split_once('@')?;
        if left.is_empty()||right.is_empty()||right.contains('@')||!id.bytes().all(|b|b>32&&b<127&&b!=b'<'&&b!=b'>'){return None}
        Some(id)
    })
}
/// Called only for a newly inserted message (or a legacy row during backfill),
/// inside the same transaction as the raw message. UUID keys avoid rowid reuse.
pub(crate) fn index_message(db:&Connection,id:i64,account:&str,raw:&[u8])->Result<()>{
    let mut tokens=BTreeSet::<String>::new();
    let mut names=Vec::new();
    if let Ok(mail)=mailparse::parse_mail(raw){
        let headers=mail.get_headers();
        for field in ["Message-ID","References","In-Reply-To"]{
            for value in headers.get_all_values(field){
                tokens.extend(identifiers(&value).map(str::to_owned));
            }
        }
        // No decoding or copying attachment payload is needed for search metadata.
        for (i,part) in mime::attachment_parts(&mail).iter().enumerate(){
            names.push(mime::attachment_name(part,i).to_lowercase());
        }
    }
    let mut groups=BTreeSet::<String>::new();
    {
        let mut q=db.prepare_cached("SELECT DISTINCT m.thread_key FROM message_thread_tokens t JOIN messages m ON m.id=t.message_id WHERE t.token=?1 AND m.account_id=?2 AND m.thread_key<>''")?;
        for token in &tokens{
            let rows=q.query_map(params![token,account],|r|r.get::<_,String>(0))?;
            for row in rows{groups.insert(row?);}
        }
    }
    let key=groups.first().cloned().unwrap_or_else(||Uuid::new_v4().to_string());
    // A later-arriving parent or bridge can connect two previously separate groups.
    for old in groups.iter().filter(|old|*old!=&key){
        db.execute("UPDATE messages SET thread_key=?1 WHERE account_id=?2 AND thread_key=?3",params![key,account,old])?;
    }
    db.execute("UPDATE messages SET thread_key=?1,attachment_count=?2 WHERE id=?3 AND account_id=?4",params![key,names.len() as i64,id,account])?;
    for token in tokens{
        db.execute("INSERT INTO message_thread_tokens(message_id,token) VALUES(?1,?2)",params![id,token])?;
    }
    for (position,name) in names.iter().enumerate(){
        db.execute("INSERT INTO message_attachment_names(message_id,position,name_folded) VALUES(?1,?2,?3)",params![id,position as i64,name])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{Store,NewAccount,SearchFilters};
    fn account(s:&Store,name:&str)->String{
        s.add_account(NewAccount{name:name.into(),email:format!("{name}@example.invalid"),username:name.into(),password:"fixture".into(),imap_host:"imap.example.invalid".into(),imap_port:993,smtp_host:"smtp.example.invalid".into(),smtp_port:465,smtp_starttls:false,color:"#123456".into(),signature:String::new()}).unwrap().id
    }
    fn insert(db:&Connection,account:&str,folder:&str,uid:i64,raw:&str,index:bool)->i64{
        db.execute("INSERT INTO messages(account_id,folder,uid_validity,uid,sender,recipients,subject,timestamp,seen,body,html_only,raw) VALUES(?,?,1,?,'sender','recipient','Same subject',?,0,'body',0,?)",params![account,folder,uid,uid,raw.as_bytes()]).unwrap();
        let id=db.last_insert_rowid();
        if index{index_message(db,id,account,raw.as_bytes()).unwrap();}
        id
    }
    #[test]fn thread_bridges_account_isolation_and_attachment_filter(){
        let d=tempfile::tempdir().unwrap();let s=Store::open(d.path()).unwrap();let a=account(&s,"one");let b=account(&s,"two");
        let child=insert(&s.db,&a,"INBOX",1,"Message-ID: <child@x>\r\nIn-Reply-To: <parent@x>\r\n\r\nchild",true);
        let branch=insert(&s.db,&a,"Sent",2,"Message-ID: <branch@x>\r\nReferences: <other@x>\r\n\r\nbranch",true);
        assert_eq!(s.conversation_messages(child,0).unwrap().len(),1);
        let bridge=insert(&s.db,&a,"INBOX",3,"Message-ID: <parent@x>\r\nReferences: <other@x>\r\nContent-Type: multipart/mixed; boundary=fixture\r\n\r\n--fixture\r\nContent-Type: text/plain\r\n\r\nbody\r\n--fixture\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"Quarterly.PDF\"\r\n\r\nfixture\r\n--fixture--\r\n",true);
        let unrelated=insert(&s.db,&a,"INBOX",4,"Message-ID: <unrelated@x>\r\n\r\nsame subject",true);
        let foreign=insert(&s.db,&b,"INBOX",1,"Message-ID: <parent@x>\r\n\r\nother account",true);
        let thread=s.conversation_messages(child,0).unwrap();
        assert_eq!(thread.iter().map(|m|m.id).collect::<Vec<_>>(),vec![bridge,branch,child]);
        assert!(thread.iter().all(|m|m.thread_count==3));
        assert_eq!(s.conversation_messages(unrelated,0).unwrap().len(),1);
        assert_eq!(s.conversation_messages(foreign,0).unwrap().len(),1);
        assert!(s.conversation_messages(child,100).unwrap().is_empty());
        let filters=SearchFilters{has_attachments:Some(true),attachment_name:"QUARTERLY.pdf".into(),..Default::default()};
        let rows=s.search_messages(None,None,false,false,"",0,filters).unwrap();
        assert_eq!(rows.len(),1);assert_eq!(rows[0].id,bridge);assert_eq!(rows[0].attachment_count,1);
        assert_eq!(s.message(bridge).unwrap().attachments[0].name,"Quarterly.PDF");
        assert_eq!(s.search_messages(None,None,false,false,"",0,SearchFilters{has_attachments:Some(false),..Default::default()}).unwrap().len(),4);
        s.db.execute("DELETE FROM messages WHERE id=?",[bridge]).unwrap();
        assert_eq!(s.conversation_messages(child,0).unwrap().len(),2);
        assert_eq!(s.db.query_row("SELECT count(*) FROM message_attachment_names",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
    #[test]fn backfill_legacy_database_and_default_saved_filter(){
        let d=tempfile::tempdir().unwrap();
        let mut db=Connection::open(d.path().join("mail.sqlite3")).unwrap();db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        crate::migrate_schema(&mut db,8).unwrap();
        let key=crate::load_key(d.path()).unwrap();let old=Store{db,key,dir:d.path().to_owned()};
        let a=account(&old,"legacy");
        let root=insert(&old.db,&a,"INBOX",1,"Message-ID: <root@x>\r\n\r\nroot",false);
        let reply=insert(&old.db,&a,"Sent",2,"Message-ID: <reply@x>\r\nReferences: <root@x>\r\n\r\nreply",false);
        drop(old);
        let s=Store::open(d.path()).unwrap();
        assert_eq!(s.conversation_messages(root,0).unwrap().iter().map(|m|m.id).collect::<Vec<_>>(),vec![reply,root]);
        let f:SearchFilters=serde_json::from_str(r#"{"subject":"legacy"}"#).unwrap();
        assert_eq!(f.has_attachments,None);assert!(f.attachment_name.is_empty());
        assert_eq!(s.db.query_row("PRAGMA user_version",[],|r|r.get::<_,i64>(0)).unwrap(),10);
    }
}
