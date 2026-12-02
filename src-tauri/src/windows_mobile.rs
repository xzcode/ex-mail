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
pub fn frontend_ready(){
    // Debug-only, non-sensitive startup evidence for hosted Android emulator CI.
    // App.vue invokes this after its initial native IPC reads finish.
    #[cfg(all(target_os="android",debug_assertions))]
    {
        #[link(name="log")]
        extern "C" {
            fn __android_log_write(priority:std::ffi::c_int,tag:*const std::ffi::c_char,text:*const std::ffi::c_char)->std::ffi::c_int;
        }
        // Fixed NUL-terminated strings live for the entire process.
        unsafe { __android_log_write(4,b"EXMailSmoke\0".as_ptr().cast(),b"EX_MAIL_FRONTEND_READY\0".as_ptr().cast()); }
    }
}
