//! The frontend supplies only message identifiers or a known format.
//! Native dialogs select the source/destination; no general filesystem IPC.
#![allow(dead_code)]
use anyhow::{bail,Context,Result};
use mail_ex_core::{PrivateTransfer,prune_transfers,copy_to_writer};
use std::{io::Write,path::{Path,PathBuf},time::Duration};
use tauri::{AppHandle,Manager};
use tauri_plugin_dialog::{DialogExt,FileAccessMode,PickerMode};
use tauri_plugin_fs::{FilePath,FsExt,OpenOptions};

fn stage(app:&AppHandle,kind:&str)->Result<PrivateTransfer>{
    let root=app.path().app_cache_dir()?.join(kind);
    // Clean abandoned private operations after process termination.
    let _=prune_transfers(&root,Duration::from_secs(24*60*60));
    PrivateTransfer::new(&root)
}
pub fn choose_imports(app:&AppHandle,format:&str,multiple:bool)->Result<Option<(PrivateTransfer,Vec<PathBuf>)>>{
    if !["eml","mbox","csv","json","ics"].contains(&format){bail!("Unsupported document format")}
    // Use multi-file picker even for a single document: its API safely
    // returns an empty vector when the system has no selection.
    let dialog=app.dialog().file().set_picker_mode(PickerMode::Document)
        .set_file_access_mode(FileAccessMode::Scoped).add_filter("Documents",&[format]);
    let chosen=dialog.blocking_pick_files();
    let Some(paths)=chosen.filter(|p|!p.is_empty())else{return Ok(None)};
    if !multiple&&paths.len()!=1{bail!("Choose exactly one document")}
    let stage=stage(app,"mail-ex-import")?;
    let mut copied=Vec::new();
    for (i,path) in paths.into_iter().enumerate(){
        if matches!(&path,FilePath::Url(u) if !["content","file"].contains(&u.scheme())){bail!("Unsupported document source")}
        let result=(||->Result<PathBuf>{
            let mut options=OpenOptions::new();options.read(true);
            let input=app.fs().open(path.clone(),options).map_err(|_|anyhow::anyhow!("Cannot open the selected document"))?;
            stage.copy(&format!("{i}.{format}"),input).context("Cannot stage the selected document")
        })();
        #[cfg(target_os="ios")]
        if matches!(&path,FilePath::Url(u) if u.scheme()=="file"){
            let _=app.fs().stop_accessing_security_scoped_resource(path);
        }
        copied.push(result?);
    }
    Ok(Some((stage,copied)))
}
fn android_destination(app:&AppHandle,name:&str,extension:Option<&str>)->Result<Option<std::fs::File>>{
    // iOS's generic save dialog exports a placeholder before Rust can write
    // to it. Do not invoke that path until a native export adapter exists.
    if !cfg!(target_os="android"){bail!("Native document export is currently available on Android only")}
    let mut dialog=app.dialog().file().set_file_name(name);
    if let Some(ext)=extension{dialog=dialog.add_filter("Documents",&[ext]);}
    let Some(destination)=dialog.blocking_save_file()else{return Ok(None)};
    if !matches!(&destination,FilePath::Url(u) if u.scheme()=="content"){bail!("Expected a user-selected Android document URI")}
    let mut options=OpenOptions::new();options.read(false).write(true).truncate(true);
    let file=app.fs().open(destination,options).map_err(|_|anyhow::anyhow!("Cannot open the selected document for writing"))?;
    Ok(Some(file))
}
pub fn save_bytes(app:&AppHandle,name:&str,bytes:&[u8])->Result<bool>{
    let Some(mut file)=android_destination(app,name,Path::new(name).extension().and_then(|s|s.to_str()))?else{return Ok(false)};
    file.write_all(bytes).context("Cannot write the selected document")?;
    file.flush().context("Cannot finish writing the selected document")?;
    Ok(true)
}
pub fn export<T>(app:&AppHandle,name:&str,make:impl FnOnce(&Path)->Result<T>)->Result<Option<T>>{
    if !cfg!(target_os="android"){bail!("Native document export is currently available on Android only")}
    let stage=stage(app,"mail-ex-export")?;
    let path=stage.file(name);
    let result=make(&path)?;
    let Some(file)=android_destination(app,name,Path::new(name).extension().and_then(|s|s.to_str()))?else{return Ok(None)};
    copy_to_writer(&path,file).context("Cannot write the selected document")?;
    Ok(Some(result))
}
#[cfg(target_os="android")]
struct ShareHandle(tauri::plugin::PluginHandle<tauri::Wry>);
#[cfg(target_os="android")]
pub fn share_plugin()->tauri::plugin::TauriPlugin<tauri::Wry>{
    tauri::plugin::Builder::new("mail-ex-share").setup(|app,api|{
        let handle=api.register_android_plugin("com.xzcode.mailex","AttachmentSharePlugin")?;
        app.manage(ShareHandle(handle));Ok(())
    }).build()
}
#[cfg(target_os="android")]
pub fn share(app:&AppHandle,name:&str,bytes:&[u8])->Result<()>{
    let stage=stage(app,"mail-ex-share")?;
    let path=stage.copy(name,bytes)?;
    let handle=app.state::<ShareHandle>();
    let _:serde_json::Value=handle.0.run_mobile_plugin("shareAttachment",serde_json::json!({"path":path}))
        .map_err(|_|anyhow::anyhow!("Cannot open Android share sheet"))?;
    stage.retain();Ok(())
}
