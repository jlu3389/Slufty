use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use encoding_rs::{Encoding, GB18030, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

/// Default maximum bytes loaded into the safe heap buffer for `MappedViewer::open`.
pub const MAX_SAFE_VIEWER_BYTES: u64 = 64 * 1024 * 1024;
/// Hard ceiling for `MappedViewer::open_with_limit` to prevent excessive memory allocation.
pub const HARD_MAX_VIEWER_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerMode {
    Text,
    Hex,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncodingChoice {
    Auto,
    Utf8,
    Gbk,
    Utf16Le,
    ShiftJis,
    Latin1,
}

impl TextEncodingChoice {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match self {
            Self::Auto => {
                if is_en {
                    "Auto"
                } else {
                    "自动"
                }
            }
            Self::Utf8 => "UTF-8",
            Self::Gbk => "GBK",
            Self::Utf16Le => "UTF-16",
            Self::ShiftJis => "Shift-JIS",
            Self::Latin1 => "Latin-1",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Auto,
            Self::Utf8,
            Self::Gbk,
            Self::Utf16Le,
            Self::ShiftJis,
            Self::Latin1,
        ]
    }
}

enum Backing {
    Empty,
    Heap(Vec<u8>),
}

impl Backing {
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Empty => &[],
            Self::Heap(buf) => buf.as_slice(),
        }
    }
}

pub fn is_supported_image_ext(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg"
    )
}

fn detect_encoding(bytes: &[u8]) -> (&'static Encoding, &'static str, bool) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (UTF_8, "UTF-8 BOM", false);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return (UTF_16LE, "UTF-16 LE", false);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return (UTF_16BE, "UTF-16 BE", false);
    }
    let probe_len = bytes.len().min(8192);
    let probe = &bytes[..probe_len];
    if probe.contains(&0) {
        return (UTF_8, "二进制", true);
    }
    if std::str::from_utf8(probe).is_ok() {
        return (UTF_8, "UTF-8", false);
    }
    let (_, _, gbk_errors) = GB18030.decode(probe);
    if !gbk_errors {
        return (GB18030, "GBK / GB18030", false);
    }
    let (_, _, sjis_errors) = SHIFT_JIS.decode(probe);
    if !sjis_errors {
        return (SHIFT_JIS, "Shift-JIS", false);
    }
    (WINDOWS_1252, "Windows-1252", false)
}

/// Safe bounded heap-backed file viewer (`F3` Lister / `Ctrl+Q` Quick View) supporting
/// multi-encoding text, `O(1)` Hex view, native image preview with dimensions, soft wrap,
/// and in-viewer search without `mmap` `SIGBUS` or external-mutation aliasing UB.
pub struct MappedViewer {
    pub path: PathBuf,
    pub file_size: u64,
    pub mode: ViewerMode,
    pub is_binary: bool,
    pub is_image: bool,
    pub image_dimensions: Option<(u32, u32)>,
    pub encoding_choice: TextEncodingChoice,
    pub detected_encoding_label: String,
    pub wrap_enabled: bool,
    pub line_index_capped: bool,
    backing: Backing,
    detected_encoding: &'static Encoding,
    /// Start byte offset of each indexed text line (`line_starts[i]..line_starts[i+1]`).
    line_starts: Vec<usize>,
}

const TEXT_SCAN_LIMIT_BYTES: usize = 16 * 1024 * 1024;
const MAX_LINE_DISPLAY_CHARS: usize = 512;

impl MappedViewer {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_limit(path, MAX_SAFE_VIEWER_BYTES)
    }

    pub fn open_with_limit(path: &Path, max_bytes: u64) -> Result<Self> {
        let file =
            File::open(path).with_context(|| format!("无法打开预览文件: {}", path.display()))?;
        let meta = file
            .metadata()
            .with_context(|| format!("无法读取文件元数据: {}", path.display()))?;
        let file_size = meta.len();
        let effective_limit = max_bytes.min(HARD_MAX_VIEWER_BYTES);

        let backing = if file_size == 0 || effective_limit == 0 {
            Backing::Empty
        } else {
            let initial_cap = file_size.min(effective_limit).min(65536) as usize;
            let mut buf = Vec::with_capacity(initial_cap);
            file.take(effective_limit)
                .read_to_end(&mut buf)
                .with_context(|| format!("读取预览文件失败: {}", path.display()))?;
            if buf.is_empty() {
                Backing::Empty
            } else {
                Backing::Heap(buf)
            }
        };

        let bytes = backing.as_bytes();
        let is_image = is_supported_image_ext(path);
        let image_dimensions = if is_image {
            image::image_dimensions(path).ok()
        } else {
            None
        };

        let (detected_encoding, enc_label, is_binary) = detect_encoding(bytes);
        let mode = if is_image {
            ViewerMode::Image
        } else if is_binary {
            ViewerMode::Hex
        } else {
            ViewerMode::Text
        };

        let scan_len = bytes.len().min(TEXT_SCAN_LIMIT_BYTES);
        let line_index_capped =
            bytes.len() > TEXT_SCAN_LIMIT_BYTES || file_size > (bytes.len() as u64);
        let line_starts = Self::build_line_starts(&bytes[..scan_len], detected_encoding);

        Ok(Self {
            path: path.to_path_buf(),
            file_size,
            mode,
            is_binary,
            is_image,
            image_dimensions,
            encoding_choice: TextEncodingChoice::Auto,
            detected_encoding_label: enc_label.to_string(),
            wrap_enabled: false,
            line_index_capped,
            backing,
            detected_encoding,
            line_starts,
        })
    }

    pub fn detected_encoding_label_for(&self, is_en: bool) -> &str {
        if is_en && self.detected_encoding_label == "二进制" {
            "Binary"
        } else {
            &self.detected_encoding_label
        }
    }

    fn build_line_starts(slice: &[u8], enc: &'static Encoding) -> Vec<usize> {
        let mut line_starts = Vec::with_capacity((slice.len() / 48).max(16));
        if enc == UTF_16LE || enc == UTF_16BE {
            let start_off = if slice.starts_with(&[0xFF, 0xFE]) || slice.starts_with(&[0xFE, 0xFF])
            {
                2
            } else {
                0
            };
            line_starts.push(start_off);
            let mut i = start_off;
            while i + 1 < slice.len() {
                let code = if enc == UTF_16LE {
                    u16::from_le_bytes([slice[i], slice[i + 1]])
                } else {
                    u16::from_be_bytes([slice[i], slice[i + 1]])
                };
                i += 2;
                if code == 0x000A && i < slice.len() {
                    line_starts.push(i);
                }
            }
            return line_starts;
        }
        let start_off = if slice.starts_with(&[0xEF, 0xBB, 0xBF]) {
            3
        } else {
            0
        };
        line_starts.push(start_off);
        for (ix, &b) in slice.iter().enumerate().skip(start_off) {
            if b == b'\n' && ix + 1 < slice.len() {
                line_starts.push(ix + 1);
            }
        }
        line_starts
    }

    pub fn active_encoding(&self) -> &'static Encoding {
        match self.encoding_choice {
            TextEncodingChoice::Auto => self.detected_encoding,
            TextEncodingChoice::Utf8 => UTF_8,
            TextEncodingChoice::Gbk => GB18030,
            TextEncodingChoice::Utf16Le => UTF_16LE,
            TextEncodingChoice::ShiftJis => SHIFT_JIS,
            TextEncodingChoice::Latin1 => WINDOWS_1252,
        }
    }

    pub fn set_encoding(&mut self, choice: TextEncodingChoice) {
        self.encoding_choice = choice;
        let enc = self.active_encoding();
        let bytes = self.backing.as_bytes();
        let scan_len = bytes.len().min(TEXT_SCAN_LIMIT_BYTES);
        self.line_starts = Self::build_line_starts(&bytes[..scan_len], enc);
    }

    pub fn row_count(&self) -> usize {
        match self.mode {
            ViewerMode::Text => self.line_starts.len().max(1),
            ViewerMode::Hex => {
                let len = self.backing.as_bytes().len();
                if len == 0 { 1 } else { len.div_ceil(16) }
            }
            ViewerMode::Image => 1,
        }
    }

    pub fn render_row(&self, row_ix: usize) -> String {
        let bytes = self.backing.as_bytes();
        if bytes.is_empty() {
            return String::new();
        }

        match self.mode {
            ViewerMode::Text => {
                let Some(&start) = self.line_starts.get(row_ix) else {
                    return String::new();
                };
                let limit = bytes.len().min(TEXT_SCAN_LIMIT_BYTES);
                let mut end = self.line_starts.get(row_ix + 1).copied().unwrap_or(limit);
                let enc = self.active_encoding();
                if enc == UTF_16LE || enc == UTF_16BE {
                    let (decoded, _, _) = enc.decode(&bytes[start..end]);
                    return Self::sanitize_display_line(decoded.trim_end_matches(['\r', '\n']));
                }
                while end > start && matches!(bytes[end - 1], b'\n' | b'\r') {
                    end -= 1;
                }
                let (decoded, _, _) = enc.decode(&bytes[start..end]);
                Self::sanitize_display_line(&decoded)
            }
            ViewerMode::Hex => {
                let offset = row_ix.saturating_mul(16);
                if offset >= bytes.len() {
                    return String::new();
                }
                let chunk = &bytes[offset..(offset + 16).min(bytes.len())];
                let mut line = format!("{offset:08x}  ");
                for i in 0..16 {
                    if i == 8 {
                        line.push(' ');
                    }
                    if let Some(&b) = chunk.get(i) {
                        line.push_str(&format!("{b:02x} "));
                    } else {
                        line.push_str("   ");
                    }
                }
                line.push_str(" |");
                for &b in chunk {
                    let ch = if b.is_ascii_graphic() || b == b' ' {
                        b as char
                    } else {
                        '.'
                    };
                    line.push(ch);
                }
                line.push('|');
                line
            }
            ViewerMode::Image => String::new(),
        }
    }

    fn sanitize_display_line(raw: &str) -> String {
        let mut out = String::new();
        for (count, ch) in raw.chars().enumerate() {
            if count >= MAX_LINE_DISPLAY_CHARS {
                out.push_str(" …");
                break;
            }
            if ch == '\t' {
                out.push_str("    ");
            } else if ch.is_control() {
                out.push('·');
            } else {
                out.push(ch);
            }
        }
        out
    }

    /// Searches all indexed rows (Text or Hex) for `query` and returns matching row indices.
    pub fn find_matching_rows(&self, query: &str, max_hits: usize) -> Vec<usize> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() || self.mode == ViewerMode::Image {
            return Vec::new();
        }
        let mut hits = Vec::new();
        let total = self.row_count().min(100_000);
        for row_ix in 0..total {
            let line = self.render_row(row_ix);
            if line.to_ascii_lowercase().contains(&needle) {
                hits.push(row_ix);
                if hits.len() >= max_hits {
                    break;
                }
            }
        }
        hits
    }

    /// Extracts decoded text preview up to `max_bytes` for one-click clipboard copy.
    pub fn extract_text_snippet(&self, max_bytes: usize) -> String {
        let bytes = self.backing.as_bytes();
        let take = bytes.len().min(max_bytes);
        let (decoded, _, _) = self.active_encoding().decode(&bytes[..take]);
        decoded.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn maps_markdown_doc_in_text_hex_and_search_modes() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let doc_path = manifest_dir.join("../../README.md");
        let raw_bytes = fs::read(&doc_path).expect("read README.md");
        let mut viewer = MappedViewer::open(&doc_path).expect("open README.md");
        assert_eq!(viewer.mode, ViewerMode::Text);
        assert!(!viewer.is_binary);
        assert!(viewer.row_count() > 10);

        let hits = viewer.find_matching_rows("Slufy", 50);
        assert!(!hits.is_empty());
        assert!(viewer.render_row(hits[0]).contains("Slufy"));

        viewer.mode = ViewerMode::Hex;
        let hex0 = viewer.render_row(0);
        let expected_prefix = format!(
            "00000000  {:02x} {:02x} {:02x} {:02x}",
            raw_bytes[0], raw_bytes[1], raw_bytes[2], raw_bytes[3]
        );
        assert!(hex0.starts_with(&expected_prefix));
    }

    #[test]
    fn detects_gbk_encoding_and_image_dimensions() {
        let tmp = std::env::temp_dir().join(format!("slufy_viewer_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let gbk_file = tmp.join("gbk_sample.txt");
        let (encoded, _, _) = GB18030.encode("中文 GBK 编码预览测试\n第二行");
        fs::write(&gbk_file, encoded).unwrap();

        let viewer = MappedViewer::open(&gbk_file).expect("open gbk file");
        assert_eq!(viewer.mode, ViewerMode::Text);
        assert!(viewer.detected_encoding_label.contains("GBK"));
        assert_eq!(viewer.render_row(0), "中文 GBK 编码预览测试");

        // Write a tiny valid 16x12 PNG via `image` crate and verify auto Image mode
        let png_path = tmp.join("sample.png");
        let img = image::RgbaImage::from_pixel(16, 12, image::Rgba([59, 130, 246, 255]));
        img.save(&png_path).unwrap();
        let img_viewer = MappedViewer::open(&png_path).expect("open png");
        assert_eq!(img_viewer.mode, ViewerMode::Image);
        assert_eq!(img_viewer.image_dimensions, Some((16, 12)));

        // Verify `open_with_limit` caps read bytes and external truncation causes zero UB/crashes.
        let trunc_path = tmp.join("live_log.txt");
        fs::write(&trunc_path, "first_line_12345\nsecond_line_67890\n").unwrap();
        let bounded = MappedViewer::open_with_limit(&trunc_path, 16).expect("open with limit");
        assert!(bounded.line_index_capped);
        assert_eq!(bounded.extract_text_snippet(1024), "first_line_12345");

        let snapshot = MappedViewer::open(&trunc_path).expect("open full snapshot");
        // Truncate the underlying file on disk to 0 bytes while `snapshot` is alive:
        fs::write(&trunc_path, b"").unwrap();
        assert_eq!(snapshot.render_row(0), "first_line_12345");
        assert_eq!(snapshot.render_row(1), "second_line_67890");

        let _ = fs::remove_dir_all(&tmp);
    }
}
