//! Optional read-only inbox IDLE listener. No database write lock is held
//! during a network wait. Changes are delivered as hints, not cached state.
use super::{Store,connect_imap,TIMEOUT};
use anyhow::{Context,Result};
use imap::extensions::idle::{SetReadTimeout,WaitOutcome};
use native_tls::TlsStream;
use std::io::{self,Read,Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool,Ordering};
use std::time::{Duration,Instant};

/// imap 2.4 resets the socket read timeout to None before its IDLE handle's
/// Drop sends DONE. Clamp that reset to the normal command timeout, and use
/// an absolute read deadline while idling, including server keepalives.
pub(super) struct BoundedTls{
    inner:TlsStream<TcpStream>,
    deadline:Option<Instant>,
}
impl BoundedTls{
    pub(super) fn new(inner:TlsStream<TcpStream>)->Self{Self{inner,deadline:None}}
}
impl Read for BoundedTls{
    fn read(&mut self,buf:&mut [u8])->io::Result<usize>{
        if let Some(deadline)=self.deadline{
            let remaining=deadline.checked_duration_since(Instant::now()).filter(|d|!d.is_zero())
                .ok_or_else(||io::Error::new(io::ErrorKind::TimedOut,"IMAP IDLE wait expired"))?;
            self.inner.get_ref().set_read_timeout(Some(remaining.min(TIMEOUT)))?;
        }
        self.inner.read(buf)
    }
}
impl Write for BoundedTls{
    fn write(&mut self,buf:&[u8])->io::Result<usize>{self.inner.write(buf)}
    fn flush(&mut self)->io::Result<()>{self.inner.flush()}
}
impl SetReadTimeout for BoundedTls{
    fn set_read_timeout(&mut self,timeout:Option<Duration>)->imap::error::Result<()>{
        self.deadline=timeout.and_then(|d|Instant::now().checked_add(d));
        self.inner.get_ref().set_read_timeout(Some(timeout.unwrap_or(TIMEOUT).min(TIMEOUT))).map_err(imap::error::Error::Io)
    }
}
#[derive(Debug,PartialEq,Eq)]
pub enum IdleOutcome{Stopped,Unsupported}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum IdleEvent{Watching,Changed}
impl Store{
    /// Wait on INBOX on a dedicated authenticated read-only session.
    /// Each wait is renewed within 30 s; caller handles retries/fallback.
    pub fn watch_inbox(&self,id:&str,cancel:&AtomicBool,mut event:impl FnMut(IdleEvent))->Result<IdleOutcome>{
        let account=self.account(id)?;
        if matches!(account.auth_kind.as_str(),"local"|"pop3"){return Ok(IdleOutcome::Unsupported)}
        if cancel.load(Ordering::Acquire){return Ok(IdleOutcome::Stopped)}
        let pw=self.credential(&account)?;
        let mut session=connect_imap(&account,&pw)?;
        if !session.capabilities().context("Cannot query IDLE capability")?.has_str("IDLE"){
            let _=session.logout();return Ok(IdleOutcome::Unsupported)
        }
        session.examine("INBOX").context("Cannot watch the inbox")?;
        event(IdleEvent::Watching);
        // Reconcile the initial state, closing the gap before the first IDLE.
        event(IdleEvent::Changed);
        while !cancel.load(Ordering::Acquire){
            if self.account(id).is_err(){break}
            let result=session.idle().context("Cannot enter IMAP IDLE")?.wait_with_timeout(Duration::from_secs(30))
                .context("IMAP IDLE connection ended")?;
            if cancel.load(Ordering::Acquire){break}
            match result{
                WaitOutcome::MailboxChanged=>event(IdleEvent::Changed),
                WaitOutcome::TimedOut=>{},
            }
            // Treat a closed/removed account as a stop, rather than retrying
            // authentication with old credentials. The native gate cancels edits.
        }
        let _=session.logout();
        Ok(IdleOutcome::Stopped)
    }
}
