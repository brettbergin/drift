use super::*;
use windows::Win32::System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT};

pub(super) fn file_dialog(hwnd: HWND, command: Command) -> Answer<Option<PathBuf>> {
    fn show(hwnd: HWND, command: Command) -> WinResult<Option<PathBuf>> {
        // SAFETY: COM is initialized in this thread's STA. GetDisplayName
        // returns an owned task-allocator string, released after copying.
        unsafe {
            let class = if command == Command::SaveAs {
                &FileSaveDialog
            } else {
                &FileOpenDialog
            };
            let dialog: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER)?;
            let mut flags = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
            flags |= match command {
                Command::Folder => FOS_PICKFOLDERS,
                Command::SaveAs => FOS_OVERWRITEPROMPT,
                _ => FOS_FILEMUSTEXIST,
            };
            dialog.SetOptions(flags)?;
            if let Err(err) = dialog.Show(Some(hwnd)) {
                if err.code() == ERROR_CANCELLED.to_hresult() {
                    return Ok(None);
                }
                return Err(err);
            }
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(String::from_utf16_lossy(name.as_wide()));
            CoTaskMemFree(Some(name.0.cast()));
            Ok(Some(path))
        }
    }
    show(hwnd, command).map_err(|e| e.to_string())
}
pub(super) fn clipboard(hwnd: HWND, text: Option<&str>) -> Answer<String> {
    struct Close;
    impl Drop for Close {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }
    let format = u32::from(CF_UNICODETEXT.0);
    // SAFETY: clipboard access is exclusive while Close is alive. The
    // lock covers only the copy. Windows owns a successfully posted block.
    unsafe {
        OpenClipboard(Some(hwnd)).map_err(|e| e.to_string())?;
        let _close = Close;
        if let Some(text) = text {
            let wide: Vec<_> = text
                .replace('\n', "\r\n")
                .encode_utf16()
                .chain([0])
                .collect();
            let block = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.to_string())?;
            let ptr = GlobalLock(block).cast::<u16>();
            if ptr.is_null() {
                let _ = GlobalFree(Some(block));
                return Err("Cannot lock clipboard".into());
            }
            ptr.copy_from_nonoverlapping(wide.as_ptr(), wide.len());
            let _ = GlobalUnlock(block);
            if let Err(err) =
                EmptyClipboard().and_then(|_| SetClipboardData(format, Some(HANDLE(block.0))))
            {
                let _ = GlobalFree(Some(block));
                return Err(err.to_string());
            }
            Ok(String::new())
        } else {
            let handle = HGLOBAL(
                GetClipboardData(format)
                    .map_err(|_| "No text in the clipboard")?
                    .0,
            );
            let len = GlobalSize(handle) / 2;
            let ptr = GlobalLock(handle).cast::<u16>();
            if ptr.is_null() {
                return Err("Cannot read clipboard".into());
            }
            let words = std::slice::from_raw_parts(ptr, len);
            let text =
                String::from_utf16_lossy(words.split(|v| *v == 0).next().unwrap_or_default());
            let _ = GlobalUnlock(handle);
            Ok(text)
        }
    }
}

/// Ask the desktop shell to recycle a local file. Preserve the shell's
/// own prompts, including its warning if the item cannot be recycled.
/// There is no fallback to directly removing the file.
pub(super) fn recycle(hwnd: HWND, path: &std::path::Path) -> WinResult<bool> {
    use std::path::{Component, Prefix};
    if !matches!(path.components().next(),Some(Component::Prefix(prefix)) if matches!(prefix.kind(),Prefix::VerbatimDisk(_)|Prefix::Disk(_)))
    {
        return Err(windows::core::Error::new(
            E_INVALIDARG,
            "Choose a local file on a drive.",
        ));
    }
    let name = path.to_string_lossy();
    let name = HSTRING::from(name.strip_prefix(r"\\?\").unwrap_or(&name));
    // SAFETY: this is the main STA. All COM objects and the backing
    // string stay alive until the shell completes or cancels the action.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&name, None)?;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        op.SetOwnerWindow(hwnd)?;
        op.SetOperationFlags(FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING)?;
        op.DeleteItem(&item, None)?;
        op.PerformOperations()?;
        Ok(!op.GetAnyOperationsAborted()?.as_bool() && matches!(path.try_exists(), Ok(false)))
    }
}

pub(super) fn light_mode() -> bool {
    use windows::Win32::System::Registry::*;
    let mut light = 0u32;
    let mut size = 4u32;
    // SAFETY: RegGetValue writes at most one DWORD into light.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::addr_of_mut!(light).cast()),
            Some(&mut size),
        ) == ERROR_SUCCESS
            && light != 0
    }
}

pub(super) fn opacity(hwnd: HWND, alpha: f32) {
    // Keep the title bar and controls reachable even with a transparent
    // background setting. Win32 applies alpha to the entire top-level window.
    let alpha = (alpha.clamp(0.25, 1.) * 255.).round() as u8;
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if alpha < 255 {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (style | WS_EX_LAYERED.0) as i32);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        } else if style & WS_EX_LAYERED.0 != 0 {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (style & !WS_EX_LAYERED.0) as i32);
        }
    }
}
