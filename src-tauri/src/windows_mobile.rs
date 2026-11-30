//! Single-webview native mobile shell. The frontend opens compose and reader
//! inside the main webview; desktop-only commands fail explicitly.
#[tauri::command]
pub async fn open_compose_window(id:String)->Result<(),String>{let _=id;Err("Use the mobile compose screen".into())}
#[tauri::command]
pub async fn close_compose_window()->Result<(),String>{Err("Use the mobile compose screen".into())}
#[tauri::command]
pub async fn open_reader_window(id:i64)->Result<(),String>{let _=id;Err("Use the mobile reading screen".into())}
#[tauri::command]
pub fn reader_snapshot()->Result<serde_json::Value,String>{Err("Desktop reader snapshots are not available on mobile".into())}
#[tauri::command]
pub fn frontend_ready(){}
