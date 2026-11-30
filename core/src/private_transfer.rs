//! Private, operation-scoped staging for document-provider I/O.
//! No input path or filename supplied by the mail content selects the root.
use anyhow::{bail,Result};
use std::{fs::{self,File,OpenOptions},io::{self,Read,Write},path::{Path,PathBuf},time::{Duration,SystemTime}};
use uuid::Uuid;

pub struct PrivateTransfer{path:PathBuf,retain:bool}
fn ensure_private_root(root:&Path)->Result<()>{
    fs::create_dir_all(root)?;
    let m=fs::symlink_metadata(root)?;
    if !m.is_dir()||m.file_type().is_symlink(){bail!("Invalid transfer directory")}
    #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;fs::set_permissions(root,fs::Permissions::from_mode(0o700))?;}
    Ok(())
}
impl PrivateTransfer{
    pub fn new(root:&Path)->Result<Self>{
        ensure_private_root(root)?;
        let path=root.join(Uuid::new_v4().to_string());
        let mut builder=fs::DirBuilder::new();
        #[cfg(unix)]{use std::os::unix::fs::DirBuilderExt;builder.mode(0o700);}
        builder.create(&path)?;
        Ok(Self{path,retain:false})
    }
    pub fn file(&self,name:&str)->PathBuf{
        // Limit the filename's bytes, not attachment size. Preserve short
        // extensions so the receiving app can identify the content type.
        let clean=super::mime::safe_filename(name);
        let clean=if clean.len()>180{
            let (stem,ext)=clean.rsplit_once('.').filter(|(_,e)|e.len()<=20).unwrap_or((&clean,""));
            let mut limit=if ext.is_empty(){180}else{179-ext.len()};
            limit=limit.min(stem.len());while !stem.is_char_boundary(limit){limit-=1}
            if ext.is_empty(){stem[..limit].to_string()}else{format!("{}.{}",&stem[..limit],ext)}
        }else{clean};
        self.path.join(clean)
    }
    pub fn copy(&self,name:&str,mut source:impl Read)->Result<PathBuf>{
        let path=self.file(name);
        let mut opts=OpenOptions::new();opts.write(true).create_new(true);
        #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
        let mut f=opts.open(&path)?;io::copy(&mut source,&mut f)?;f.flush()?;f.sync_all()?;
        Ok(path)
    }
    /// Retain a share payload after launching the chooser: the recipient may
    /// open its temporary read grant after the chooser has been dismissed.
    pub fn retain(mut self){self.retain=true;}
}
impl Drop for PrivateTransfer{
    fn drop(&mut self){if !self.retain{let _=fs::remove_dir_all(&self.path);}}
}
pub fn prune_transfers(root:&Path,max_age:Duration)->Result<usize>{
    ensure_private_root(root)?;
    let now=SystemTime::now();let mut removed=0;
    for entry in fs::read_dir(root)?{
        let entry=entry?;
        let name=entry.file_name();let name=name.to_string_lossy();
        if !Uuid::parse_str(&name).is_ok_and(|u|u.to_string()==name){continue}
        let ty=entry.file_type()?;
        if !ty.is_dir()||ty.is_symlink(){continue}
        let old=entry.metadata()?.modified().ok().and_then(|t|now.duration_since(t).ok()).is_some_and(|a|a>=max_age);
        if old{fs::remove_dir_all(entry.path())?;removed+=1}
    }
    Ok(removed)
}
pub fn copy_to_writer(path:&Path,mut dest:impl Write)->Result<u64>{
    let mut src=File::open(path)?;let bytes=io::copy(&mut src,&mut dest)?;dest.flush()?;Ok(bytes)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn private_paths_exact_bytes_and_cleanup(){
        let tmp=tempfile::tempdir().unwrap();let root=tmp.path().join("transfer");
        let path;
        {let t=PrivateTransfer::new(&root).unwrap();
         path=t.copy("../../bad\\safe.bin",b"\x00\xffabc".as_slice()).unwrap();
         assert_eq!(path.file_name().unwrap(),"safe.bin");
         assert!(path.starts_with(&root));assert_eq!(fs::read(&path).unwrap(),b"\x00\xffabc");
         assert!(t.copy("safe.bin",b"overwrite".as_slice()).is_err());
         let long=t.file(&format!("{}.pdf","测试".repeat(100)));
         assert!(long.file_name().unwrap().to_string_lossy().len()<=180);
         assert_eq!(long.extension().unwrap(),"pdf");
         let mut output=Vec::new();assert_eq!(copy_to_writer(&path,&mut output).unwrap(),5);
         assert_eq!(output,b"\x00\xffabc");
        }
        assert!(!path.exists());
        let t=PrivateTransfer::new(&root).unwrap();let kept=t.copy("mail.eml",b"mail".as_slice()).unwrap();t.retain();
        assert!(kept.exists());fs::create_dir(root.join("unrelated")).unwrap();
        assert_eq!(prune_transfers(&root,Duration::ZERO).unwrap(),1);
        assert!(!kept.exists());assert!(root.join("unrelated").exists());
    }
    #[cfg(unix)]
    #[test]fn refuses_symlink_root(){
        let tmp=tempfile::tempdir().unwrap();let real=tmp.path().join("real");fs::create_dir(&real).unwrap();
        let link=tmp.path().join("link");std::os::unix::fs::symlink(&real,&link).unwrap();
        assert!(PrivateTransfer::new(&link).is_err());
    }
}
