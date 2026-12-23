use std::ffi::CStr;
use std::os::raw::c_char;

use anyhow::{Result as AnyResult, bail};

/// FourCC magic bytes identifying a Slufy native plugin (`"SLFY"`).
pub const PLUGIN_MAGIC: [u8; 4] = *b"SLFY";

/// Current stable C ABI version. Host rejects plugins with mismatched major ABI version.
pub const SLUFY_ABI_VERSION: u32 = 1;

/// Maximum byte length (including trailing NUL) scanned for any C ABI plugin metadata string.
pub const MAX_PLUGIN_CSTR_BYTES: usize = 256;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginKind {
    /// Content metadata fields for custom columns & search (`WDX`).
    WdxContent = 1,
    /// Archive packer / unpacker provider (`WCX`).
    WcxPacker = 2,
    /// Virtual filesystem provider (`WFX`).
    WfxVirtualFs = 3,
    /// Out-of-process RGBA shared-memory texture frame viewer (`WLX`).
    WlxOutOfProcViewer = 4,
}

impl TryFrom<u32> for PluginKind {
    type Error = u32;

    fn try_from(raw: u32) -> Result<Self, Self::Error> {
        match raw {
            1 => Ok(Self::WdxContent),
            2 => Ok(Self::WcxPacker),
            3 => Ok(Self::WfxVirtualFs),
            4 => Ok(Self::WlxOutOfProcViewer),
            other => Err(other),
        }
    }
}

impl PluginKind {
    pub fn short_code(self) -> &'static str {
        match self {
            Self::WdxContent => "WDX",
            Self::WcxPacker => "WCX",
            Self::WfxVirtualFs => "WFX",
            Self::WlxOutOfProcViewer => "WLX",
        }
    }

    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::WdxContent, false) => "内容字段 (WDX)",
            (Self::WdxContent, true) => "Content Fields (WDX)",
            (Self::WcxPacker, false) => "归档打包 (WCX)",
            (Self::WcxPacker, true) => "Archive Packer (WCX)",
            (Self::WfxVirtualFs, false) => "虚拟文件系统 (WFX)",
            (Self::WfxVirtualFs, true) => "Virtual Filesystem (WFX)",
            (Self::WlxOutOfProcViewer, false) => "进程外查看器 (WLX)",
            (Self::WlxOutOfProcViewer, true) => "Out-of-Proc Viewer (WLX)",
        }
    }
}

/// Stable C ABI plugin manifest returned by `slufy_plugin_header()` exported from `.dll`/`.so`/`.dylib`.
/// Uses strictly primitive POD types (`u32`, raw pointers) across `extern "C"` to prevent enum UB.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SlufyPluginHeader {
    pub magic: [u8; 4],
    pub abi_version: u32,
    pub kind_raw: u32,
    pub id: *const c_char,
    pub name: *const c_char,
    pub version: *const c_char,
    pub author: *const c_char,
}

unsafe fn read_bounded_cstr(field_name: &'static str, ptr: *const c_char) -> AnyResult<String> {
    if ptr.is_null() {
        bail!("插件头部字段 `{field_name}` 为空指针");
    }
    let bytes_ptr = ptr.cast::<u8>();
    let mut nul_offset = None;
    for idx in 0..MAX_PLUGIN_CSTR_BYTES {
        // Scan byte-by-byte up to `MAX_PLUGIN_CSTR_BYTES` so we never read past the first NUL
        // terminator (safe near page boundaries) while bounding non-terminated buffers.
        if unsafe { *bytes_ptr.add(idx) } == 0 {
            nul_offset = Some(idx);
            break;
        }
    }
    let Some(nul_idx) = nul_offset else {
        bail!(
            "插件头部字段 `{field_name}` 缺少 NUL 终止符或超出 {MAX_PLUGIN_CSTR_BYTES} 字节安全上限"
        );
    };
    let raw_slice = unsafe { std::slice::from_raw_parts(bytes_ptr, nul_idx + 1) };
    let cstr = CStr::from_bytes_until_nul(raw_slice)
        .map_err(|_| anyhow::anyhow!("插件头部字段 `{field_name}` C 字符串终止校验失败"))?;
    Ok(cstr.to_string_lossy().into_owned())
}

impl SlufyPluginHeader {
    pub fn validated_kind(&self) -> Option<PluginKind> {
        if self.magic == PLUGIN_MAGIC && self.abi_version == SLUFY_ABI_VERSION {
            PluginKind::try_from(self.kind_raw).ok()
        } else {
            None
        }
    }

    pub fn is_valid(&self) -> bool {
        self.validated_kind().is_some()
    }

    /// Reads the C-string fields with a strict `MAX_PLUGIN_CSTR_BYTES` bound when the header
    /// originates from a verified loaded library.
    ///
    /// # Safety
    /// All non-null string pointers in `self` must point to readable memory up to their first NUL
    /// byte (or at least `MAX_PLUGIN_CSTR_BYTES` readable bytes if NUL-termination is missing).
    pub unsafe fn read_strings(&self) -> AnyResult<(String, String, String, String)> {
        if !self.is_valid() {
            bail!("插件头部魔数、ABI 版本或插件类型无效");
        }
        unsafe {
            let id = read_bounded_cstr("id", self.id)?;
            let name = read_bounded_cstr("name", self.name)?;
            let version = read_bounded_cstr("version", self.version)?;
            let author = read_bounded_cstr("author", self.author)?;
            Ok((id, name, version, author))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WdxFieldValue {
    Text(String),
    Integer(i64),
    Bytes(u64),
    Empty,
}

impl WdxFieldValue {
    pub fn display_text(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Integer(n) => n.to_string(),
            Self::Bytes(b) => format!("{b} B"),
            Self::Empty => "—".to_string(),
        }
    }
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WlxPixelFormat {
    Rgba8Unorm = 1,
    Bgra8Unorm = 2,
}

impl TryFrom<u32> for WlxPixelFormat {
    type Error = u32;

    fn try_from(raw: u32) -> Result<Self, Self::Error> {
        match raw {
            1 => Ok(Self::Rgba8Unorm),
            2 => Ok(Self::Bgra8Unorm),
            other => Err(other),
        }
    }
}

/// Out-of-process WLX viewer frame header exchanged over shared memory.
/// Uses raw `u32` discriminant across FFI/shared-memory boundaries to prevent invalid-enum UB.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WlxSharedFrameHeader {
    pub magic: [u8; 4],
    pub abi_version: u32,
    pub width: u32,
    pub height: u32,
    pub stride_bytes: u32,
    pub pixel_format_raw: u32,
    pub frame_seq: u64,
}

impl WlxSharedFrameHeader {
    pub fn new_rgba(width: u32, height: u32, frame_seq: u64) -> Self {
        Self {
            magic: PLUGIN_MAGIC,
            abi_version: SLUFY_ABI_VERSION,
            width,
            height,
            stride_bytes: width.saturating_mul(4),
            pixel_format_raw: WlxPixelFormat::Rgba8Unorm as u32,
            frame_seq,
        }
    }

    pub fn pixel_format(&self) -> Option<WlxPixelFormat> {
        WlxPixelFormat::try_from(self.pixel_format_raw).ok()
    }

    pub fn expected_payload_len(&self) -> usize {
        (self.stride_bytes as usize).saturating_mul(self.height as usize)
    }
}

#[cfg(test)]
mod tests {
    use std::ptr;

    use super::*;

    #[test]
    fn rejects_invalid_ffi_discriminants_without_ub() {
        let bad_header = SlufyPluginHeader {
            magic: PLUGIN_MAGIC,
            abi_version: SLUFY_ABI_VERSION,
            kind_raw: 999,
            id: ptr::null(),
            name: ptr::null(),
            version: ptr::null(),
            author: ptr::null(),
        };
        assert!(!bad_header.is_valid());
        assert_eq!(bad_header.validated_kind(), None);

        let mut frame = WlxSharedFrameHeader::new_rgba(16, 16, 1);
        assert_eq!(frame.pixel_format(), Some(WlxPixelFormat::Rgba8Unorm));
        frame.pixel_format_raw = 0xDEAD;
        assert_eq!(frame.pixel_format(), None);
    }

    #[test]
    fn bounded_read_strings_rejects_null_and_unterminated_buffers() {
        let valid_header = SlufyPluginHeader {
            magic: PLUGIN_MAGIC,
            abi_version: SLUFY_ABI_VERSION,
            kind_raw: PluginKind::WdxContent as u32,
            id: c"slufy.demo.wdx".as_ptr(),
            name: c"Demo WDX".as_ptr(),
            version: c"1.0.0".as_ptr(),
            author: c"Slufy".as_ptr(),
        };
        let (id, name, version, author) = unsafe { valid_header.read_strings() }.unwrap();
        assert_eq!(id, "slufy.demo.wdx");
        assert_eq!(name, "Demo WDX");
        assert_eq!(version, "1.0.0");
        assert_eq!(author, "Slufy");

        let null_field = SlufyPluginHeader {
            name: ptr::null(),
            ..valid_header
        };
        assert!(unsafe { null_field.read_strings() }.is_err());

        let unterminated = [b'X'; MAX_PLUGIN_CSTR_BYTES + 16];
        let runaway_header = SlufyPluginHeader {
            author: unterminated.as_ptr().cast::<c_char>(),
            ..valid_header
        };
        assert!(unsafe { runaway_header.read_strings() }.is_err());
    }
}
