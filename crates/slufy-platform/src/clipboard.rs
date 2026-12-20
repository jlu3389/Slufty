use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileClipboardOp {
    Copy,
    Cut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClipboardPayload {
    pub op: FileClipboardOp,
    pub paths: Vec<PathBuf>,
}

/// Encodes a list of filesystem paths into a Win32 `DROPFILES` (UTF-16LE, double-NUL) buffer.
pub fn encode_dropfiles_wide(paths: &[PathBuf]) -> Vec<u8> {
    // Win32 DROPFILES header is 20 bytes:
    // u32 pFiles (20), i32 pt.x (0), i32 pt.y (0), i32 fNC (0), i32 fWide (1)
    let mut wide_units: Vec<u16> = Vec::new();
    for path in paths {
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            wide_units.extend(path.as_os_str().encode_wide());
        }
        #[cfg(not(windows))]
        {
            wide_units.extend(path.to_string_lossy().encode_utf16());
        }
        wide_units.push(0);
    }
    wide_units.push(0);

    let mut bytes = Vec::with_capacity(20 + wide_units.len() * 2);
    bytes.extend_from_slice(&20u32.to_le_bytes());
    bytes.extend_from_slice(&0i32.to_le_bytes());
    bytes.extend_from_slice(&0i32.to_le_bytes());
    bytes.extend_from_slice(&0i32.to_le_bytes());
    bytes.extend_from_slice(&1i32.to_le_bytes());
    for unit in wide_units {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

/// Decodes a Win32 `DROPFILES` (UTF-16LE) buffer back into paths.
pub fn decode_dropfiles_wide(bytes: &[u8]) -> Result<Vec<PathBuf>> {
    if bytes.len() < 20 {
        bail!("剪贴板文件数据结构长度无效");
    }
    let offset = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
    let is_wide = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) != 0;
    if offset > bytes.len() {
        bail!("剪贴板文件数据偏移越界");
    }
    let payload = &bytes[offset..];
    if !is_wide {
        let mut out = Vec::new();
        for chunk in payload.split(|&b| b == 0) {
            if chunk.is_empty() {
                break;
            }
            out.push(PathBuf::from(String::from_utf8_lossy(chunk).into_owned()));
        }
        return Ok(out);
    }

    let units: Vec<u16> = payload
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    let mut out = Vec::new();
    for slice in units.split(|&u| u == 0) {
        if slice.is_empty() {
            break;
        }
        #[cfg(windows)]
        {
            use std::{ffi::OsString, os::windows::ffi::OsStringExt};
            out.push(PathBuf::from(OsString::from_wide(slice)));
        }
        #[cfg(not(windows))]
        {
            out.push(PathBuf::from(String::from_utf16_lossy(slice)));
        }
    }
    Ok(out)
}

/// Encodes paths as RFC 2483 `text/uri-list` (`file://...`) for Unix/macOS desktop clipboard interoperability.
pub fn encode_uri_list(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for path in paths {
        out.push_str(&path_to_file_uri(path));
        out.push_str("\r\n");
    }
    out
}

/// Decodes an RFC 2483 `text/uri-list` (`file://...`) payload back into filesystem paths.
pub fn decode_uri_list(raw: &str) -> Vec<PathBuf> {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(file_uri_to_path)
        .collect()
}

fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::from("file://");
    if !raw.starts_with('/') {
        encoded.push('/');
    }
    for byte in raw.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                encoded.push(*byte as char);
            }
            _ => {
                encoded.push_str(&format!("%{:02X}", byte));
            }
        }
    }
    encoded
}

fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let stripped = uri
        .strip_prefix("file://localhost")
        .or_else(|| uri.strip_prefix("file://"))?;
    let bytes = percent_decode(stripped);
    let mut s = String::from_utf8_lossy(&bytes).into_owned();
    // Strip leading slash on Windows drive URIs like `/C:/Users/...`
    if s.starts_with('/') && s.as_bytes().get(2) == Some(&b':') {
        s.remove(0);
    }
    Some(PathBuf::from(s))
}

fn percent_decode(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Writes filesystem file/directory objects to the operating system clipboard so
/// `Ctrl+C` / `Ctrl+X` interoperates natively with Explorer / Finder / desktop file managers.
pub fn write_files_to_clipboard(paths: &[PathBuf], op: FileClipboardOp) -> Result<()> {
    if paths.is_empty() {
        bail!("没有可写入剪贴板的文件或目录");
    }

    #[cfg(windows)]
    {
        win32_clipboard::write(paths, op)
    }

    #[cfg(not(windows))]
    {
        fallback_clipboard::write(paths, op)
    }
}

/// Reads filesystem file/directory objects from the operating system clipboard (`Ctrl+V`).
pub fn read_files_from_clipboard() -> Result<Option<FileClipboardPayload>> {
    #[cfg(windows)]
    {
        win32_clipboard::read()
    }

    #[cfg(not(windows))]
    {
        fallback_clipboard::read()
    }
}

#[cfg(windows)]
mod win32_clipboard {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::PathBuf, ptr};

    use anyhow::{Result, bail};

    use super::{
        FileClipboardOp, FileClipboardPayload, decode_dropfiles_wide, encode_dropfiles_wide,
    };

    const CF_HDROP: u32 = 15;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;

    type Handle = *mut core::ffi::c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd_new_owner: Handle) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, hmem: Handle) -> Handle;
        fn GetClipboardData(format: u32) -> Handle;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn RegisterClipboardFormatW(lpsz_format: *const u16) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> Handle;
        fn GlobalLock(hmem: Handle) -> *mut u8;
        fn GlobalUnlock(hmem: Handle) -> i32;
        fn GlobalSize(hmem: Handle) -> usize;
        fn GlobalFree(hmem: Handle) -> Handle;
    }

    struct ClipboardGuard;

    impl ClipboardGuard {
        fn open() -> Result<Self> {
            // Retry briefly in case Explorer or another app briefly holds the clipboard lock.
            for _ in 0..8 {
                // SAFETY: Passing NULL opens the clipboard associated with the current task.
                if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                    return Ok(Self);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            bail!("系统剪贴板正被其他程序占用，请稍后重试")
        }
    }

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            // SAFETY: Only dropped after a successful `OpenClipboard`.
            unsafe {
                CloseClipboard();
            }
        }
    }

    fn preferred_drop_effect_format() -> u32 {
        let name: Vec<u16> = OsStr::new("Preferred DropEffect")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `name` is a NUL-terminated UTF-16 string.
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }

    fn alloc_global_copy(data: &[u8]) -> Result<Handle> {
        // SAFETY: Allocates moveable global memory sized to `data.len()` and copies bytes while locked.
        unsafe {
            let hmem = GlobalAlloc(GMEM_MOVEABLE, data.len());
            if hmem.is_null() {
                bail!("分配剪贴板全局内存失败");
            }
            let dst = GlobalLock(hmem);
            if dst.is_null() {
                GlobalFree(hmem);
                bail!("锁定剪贴板全局内存失败");
            }
            ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
            GlobalUnlock(hmem);
            Ok(hmem)
        }
    }

    pub fn write(paths: &[PathBuf], op: FileClipboardOp) -> Result<()> {
        let _guard = ClipboardGuard::open()?;
        // SAFETY: Clipboard is exclusively opened by `_guard`.
        if unsafe { EmptyClipboard() } == 0 {
            bail!("清空系统剪贴板失败");
        }

        let drop_bytes = encode_dropfiles_wide(paths);
        let hdrop = alloc_global_copy(&drop_bytes)?;
        // SAFETY: On success, Windows owns `hdrop`; on failure we must free it.
        if unsafe { SetClipboardData(CF_HDROP, hdrop) }.is_null() {
            unsafe { GlobalFree(hdrop) };
            bail!("写入系统文件剪贴板 (CF_HDROP) 失败");
        }

        let effect_fmt = preferred_drop_effect_format();
        if effect_fmt != 0 {
            let effect = match op {
                FileClipboardOp::Copy => DROPEFFECT_COPY,
                FileClipboardOp::Cut => DROPEFFECT_MOVE,
            };
            let heffect = alloc_global_copy(&effect.to_le_bytes())?;
            if unsafe { SetClipboardData(effect_fmt, heffect) }.is_null() {
                unsafe { GlobalFree(heffect) };
            }
        }
        Ok(())
    }

    pub fn read() -> Result<Option<FileClipboardPayload>> {
        // SAFETY: Fast pre-check without opening clipboard if no files are present.
        if unsafe { IsClipboardFormatAvailable(CF_HDROP) } == 0 {
            return Ok(None);
        }
        let _guard = ClipboardGuard::open()?;
        // SAFETY: Clipboard is open and `CF_HDROP` is verified available.
        let hdrop = unsafe { GetClipboardData(CF_HDROP) };
        if hdrop.is_null() {
            return Ok(None);
        }
        let paths = unsafe {
            let size = GlobalSize(hdrop);
            let ptr = GlobalLock(hdrop);
            if ptr.is_null() {
                return Ok(None);
            }
            let decoded = if size < 20 {
                Ok(Vec::new())
            } else {
                let slice = std::slice::from_raw_parts(ptr, size);
                decode_dropfiles_wide(slice)
            };
            GlobalUnlock(hdrop);
            let list = decoded?;
            if list.is_empty() {
                return Ok(None);
            }
            list
        };

        let mut op = FileClipboardOp::Copy;
        let effect_fmt = preferred_drop_effect_format();
        if effect_fmt != 0 && unsafe { IsClipboardFormatAvailable(effect_fmt) } != 0 {
            let heffect = unsafe { GetClipboardData(effect_fmt) };
            if !heffect.is_null() {
                unsafe {
                    let size = GlobalSize(heffect);
                    let ptr = GlobalLock(heffect);
                    if !ptr.is_null() && size >= 4 {
                        let raw = std::slice::from_raw_parts(ptr, 4);
                        let val = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                        if val & DROPEFFECT_MOVE != 0 {
                            op = FileClipboardOp::Cut;
                        }
                    }
                    if !ptr.is_null() {
                        GlobalUnlock(heffect);
                    }
                }
            }
        }

        Ok(Some(FileClipboardPayload { op, paths }))
    }
}

#[cfg(not(windows))]
mod fallback_clipboard {
    use std::{path::PathBuf, sync::Mutex};

    use anyhow::Result;

    use super::{FileClipboardOp, FileClipboardPayload};

    // In-process file clipboard storage on non-Windows platforms.
    static IN_PROCESS: Mutex<Option<FileClipboardPayload>> = Mutex::new(None);

    pub fn write(paths: &[PathBuf], op: FileClipboardOp) -> Result<()> {
        if let Ok(mut guard) = IN_PROCESS.lock() {
            *guard = Some(FileClipboardPayload {
                op,
                paths: paths.to_vec(),
            });
        }
        Ok(())
    }

    pub fn read() -> Result<Option<FileClipboardPayload>> {
        Ok(IN_PROCESS.lock().ok().and_then(|g| g.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_win32_dropfiles_wide_with_cjk_and_spaces() {
        let input = vec![
            PathBuf::from(r"C:\Workspace\Slufy\README.md"),
            PathBuf::from(r"D:\文档 资料\测试 2026.txt"),
        ];
        let encoded = encode_dropfiles_wide(&input);
        let decoded = decode_dropfiles_wide(&encoded).expect("decode dropfiles");
        assert_eq!(decoded, input);
    }

    #[test]
    fn round_trips_rfc2483_uri_list_with_spaces_and_unicode() {
        let input = vec![
            PathBuf::from("/tmp/hello world.txt"),
            PathBuf::from("/tmp/中文目录/快照 1.md"),
        ];
        let encoded = encode_uri_list(&input);
        assert!(encoded.contains("file:///tmp/hello%20world.txt"));
        let decoded = decode_uri_list(&encoded);
        assert_eq!(decoded, input);
    }
}
