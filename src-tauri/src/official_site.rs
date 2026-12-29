//! Explicitly hands one fixed official link to the Windows default browser.
//! The preview never opens a webview for the remote page or handles its session.

const OFFICIAL_PLAYER: &str = "https://soundcloud.com/";

#[tauri::command]
pub fn open_official_site() -> Result<(), &'static str> {
    #[cfg(windows)]
    {
        use std::{ffi::c_void, ptr};
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                window: *mut c_void,
                operation: *const u16,
                target: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show: i32,
            ) -> isize;
        }

        let operation: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
        let target: Vec<u16> = OFFICIAL_PLAYER.encode_utf16().chain(Some(0)).collect();
        // SAFETY: Both strings are null-terminated UTF-16 and live for the call.
        // No input from the renderer is accepted by this command.
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                ptr::null(),
                ptr::null(),
                1,
            )
        };
        if result > 32 {
            return Ok(());
        }
    }
    Err("Could not open the official site in the default browser")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_official_https_home_is_used() {
        let target = tauri::Url::parse(OFFICIAL_PLAYER).unwrap();
        assert_eq!(
            target.origin().ascii_serialization(),
            "https://soundcloud.com"
        );
        assert_eq!(target.path(), "/");
        assert!(target.query().is_none());
    }
}
