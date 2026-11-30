//! Durable IMAP UID checkpoints. Quick refresh is allowed only after a recent
//! full reconciliation under the exact same UIDVALIDITY.
use anyhow::Result;
use rusqlite::{params,Connection,OptionalExtension};
const FULL_INTERVAL:i64=15*60;
#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) struct Checkpoint{pub validity:u32,pub next:u32,pub full_at:i64}
pub(super) fn migrate(db:&Connection)->Result<()>{
    db.execute_batch("CREATE TABLE imap_sync_state(
      account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
      folder TEXT NOT NULL,uid_validity INTEGER NOT NULL,next_uid INTEGER NOT NULL,
      last_full_at INTEGER NOT NULL,PRIMARY KEY(account_id,folder));
      PRAGMA user_version=10;")?;
    Ok(())
}
pub(super) fn read(db:&Connection,id:&str,folder:&str)->Result<Option<Checkpoint>>{
    Ok(db.query_row("SELECT uid_validity,next_uid,last_full_at FROM imap_sync_state WHERE account_id=? AND folder=?",params![id,folder],|r|Ok(Checkpoint{validity:r.get(0)?,next:r.get(1)?,full_at:r.get(2)?})).optional()?)
}
pub(super) fn usable(cp:Checkpoint,validity:u32,next:Option<u32>,now:i64)->bool{
    cp.validity==validity&&cp.next>0&&next.is_some_and(|n|n>=cp.next)
        &&now.checked_sub(cp.full_at).is_some_and(|age|(0..FULL_INTERVAL).contains(&age))
}
pub(super) fn write(db:&Connection,id:&str,folder:&str,validity:u32,next:Option<u32>,full_at:i64)->Result<()>{
    if let Some(next)=next.filter(|n|*n>0){
        db.execute("INSERT INTO imap_sync_state(account_id,folder,uid_validity,next_uid,last_full_at) VALUES(?,?,?,?,?) ON CONFLICT(account_id,folder) DO UPDATE SET uid_validity=excluded.uid_validity,next_uid=excluded.next_uid,last_full_at=excluded.last_full_at",params![id,folder,validity,next,full_at])?;
    }else{db.execute("DELETE FROM imap_sync_state WHERE account_id=? AND folder=?",params![id,folder])?;}
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn eligibility(){
        let cp=Checkpoint{validity:4,next:15,full_at:1000};
        assert!(usable(cp,4,Some(15),1000));
        assert!(usable(cp,4,Some(30),1899));
        assert!(!usable(cp,4,Some(30),1900));
        assert!(!usable(cp,5,Some(30),1000));
        assert!(!usable(cp,4,Some(14),1000));
        assert!(!usable(cp,4,None,1000));
        assert!(!usable(cp,4,Some(15),999));
    }
}
