use std::path::PathBuf;

use anyhow::{Result, bail};

/// Platform-native external drag-out descriptor (Windows `CF_HDROP`, macOS `NSDraggingSession`,
/// Linux XDG `text/uri-list`).
#[derive(Debug, Clone)]
pub struct ExternalDragPayload {
    pub paths: Vec<PathBuf>,
    pub backend_label: &'static str,
}

impl ExternalDragPayload {
    pub fn new(paths: Vec<PathBuf>) -> Result<Self> {
        let valid: Vec<PathBuf> = paths.into_iter().filter(|p| p.exists()).collect();
        if valid.is_empty() {
            bail!("没有可拖出的有效本地文件");
        }
        Ok(Self {
            paths: valid,
            backend_label: external_drag_backend_label(),
        })
    }

    /// Formats standard RFC 8089 `file://` URI list (`text/uri-list`) used by Linux XDG / macOS pasteboards.
    pub fn to_uri_list(&self) -> String {
        let mut out = String::new();
        for p in &self.paths {
            let s = p.to_string_lossy().replace('\\', "/");
            let encoded = s.replace(' ', "%20");
            if encoded.starts_with('/') {
                out.push_str(&format!("file://{encoded}\r\n"));
            } else {
                out.push_str(&format!("file:///{encoded}\r\n"));
            }
        }
        out
    }

    /// Encodes a Windows OLE `DROPFILES` (`CF_HDROP`, wide UTF-16 double-NUL terminated) byte buffer.
    pub fn to_win32_hdrop_bytes(&self) -> Vec<u8> {
        // DROPFILES header is 20 bytes: pFiles(u32)=20, pt.x(i32)=0, pt.y(i32)=0, fNC(u32)=0, fWide(u32)=1
        let mut buf = Vec::with_capacity(64);
        buf.extend_from_slice(&20u32.to_le_bytes());
        buf.extend_from_slice(&0i32.to_le_bytes());
        buf.extend_from_slice(&0i32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        for p in &self.paths {
            let s = p.to_string_lossy();
            for unit in s.encode_utf16() {
                buf.extend_from_slice(&unit.to_le_bytes());
            }
            buf.extend_from_slice(&0u16.to_le_bytes());
        }
        // Final double-NUL terminator
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf
    }
}

pub fn external_drag_backend_label() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Windows OLE CF_HDROP (DoDragDrop)"
    }
    #[cfg(target_os = "macos")]
    {
        "macOS NSDraggingSession (fileURL)"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "Linux Wayland/X11 text/uri-list"
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        "Generic File Drag"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_uri_list_and_win32_hdrop_header() {
        let dir = std::env::temp_dir();
        let payload = ExternalDragPayload::new(vec![dir]).unwrap();
        let uris = payload.to_uri_list();
        assert!(uris.starts_with("file://"));
        let hdrop = payload.to_win32_hdrop_bytes();
        // First 4 bytes = DROPFILES offset (20), bytes 16..20 = fWide (1)
        assert_eq!(u32::from_le_bytes(hdrop[0..4].try_into().unwrap()), 20);
        assert_eq!(u32::from_le_bytes(hdrop[16..20].try_into().unwrap()), 1);
        assert!(hdrop.ends_with(&[0, 0, 0, 0]));
    }
}
