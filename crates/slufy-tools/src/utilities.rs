use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use slufy_core::{DirEntry, EntryKind, format_bytes};

#[derive(Debug, Clone)]
pub struct SplitResult {
    pub part_paths: Vec<PathBuf>,
    pub crc_manifest: PathBuf,
    pub total_bytes: u64,
    pub crc32_hex: String,
}

/// Splits a file into fixed-size parts (`.001`, `.002`, ...) plus a `.crc` checksum manifest.
pub fn split_file(src: &Path, out_dir: &Path, chunk_bytes: usize) -> Result<SplitResult> {
    if chunk_bytes == 0 {
        bail!("分卷大小必须大于 0 字节");
    }
    fs::create_dir_all(out_dir)?;
    let file_name = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file.bin".to_string());
    let mut reader =
        File::open(src).with_context(|| format!("打开待拆分文件失败: {}", src.display()))?;
    let mut hasher = crc32fast::Hasher::new();
    let mut part_paths = Vec::new();
    let mut total_bytes = 0u64;
    let mut part_idx = 1usize;
    let mut buf = vec![0u8; chunk_bytes.min(4 * 1024 * 1024)];

    loop {
        let mut written_this_part = 0usize;
        let part_path = out_dir.join(format!("{file_name}.{part_idx:03}"));
        let mut part_file: Option<File> = None;

        while written_this_part < chunk_bytes {
            let to_read = (chunk_bytes - written_this_part).min(buf.len());
            let n = reader.read(&mut buf[..to_read])?;
            if n == 0 {
                break;
            }
            let out = match &mut part_file {
                Some(f) => f,
                None => {
                    let f = File::create(&part_path)?;
                    part_paths.push(part_path.clone());
                    part_file.insert(f)
                }
            };
            out.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            written_this_part += n;
            total_bytes += n as u64;
        }
        if written_this_part == 0 {
            break;
        }
        part_idx += 1;
    }

    let crc32_hex = format!("{:08X}", hasher.finalize());
    let crc_manifest = out_dir.join(format!("{file_name}.crc"));
    let manifest_text = format!(
        "filename={file_name}\nsize={total_bytes}\ncrc32={crc32_hex}\nparts={}\n",
        part_paths.len()
    );
    fs::write(&crc_manifest, manifest_text)?;

    Ok(SplitResult {
        part_paths,
        crc_manifest,
        total_bytes,
        crc32_hex,
    })
}

/// Combines `.001`, `.002`, ... back into `out_path` and verifies `.crc` if present.
pub fn combine_files(first_part_or_crc: &Path, out_path: &Path) -> Result<(u64, bool)> {
    let dir = first_part_or_crc.parent().unwrap_or_else(|| Path::new("."));
    let stem_name = first_part_or_crc
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base_name = stem_name
        .strip_suffix(".crc")
        .or_else(|| stem_name.strip_suffix(".001"))
        .unwrap_or(&stem_name)
        .to_string();

    let crc_path = dir.join(format!("{base_name}.crc"));
    let expected_crc = fs::read_to_string(&crc_path).ok().and_then(|txt| {
        txt.lines()
            .find_map(|l| l.strip_prefix("crc32=").map(|v| v.trim().to_string()))
    });

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut writer = File::create(out_path)?;
    let mut hasher = crc32fast::Hasher::new();
    let mut total = 0u64;
    let mut idx = 1usize;
    let mut buf = [0u8; 64 * 1024];

    loop {
        let part = dir.join(format!("{base_name}.{idx:03}"));
        if !part.exists() {
            break;
        }
        let mut f = File::open(&part)?;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            total += n as u64;
        }
        idx += 1;
    }

    if idx == 1 {
        bail!("未找到任何分卷文件 ({base_name}.001)");
    }

    let actual_crc = format!("{:08X}", hasher.finalize());
    let crc_ok = expected_crc
        .as_deref()
        .map(|exp| exp.eq_ignore_ascii_case(&actual_crc))
        .unwrap_or(true);
    Ok((total, crc_ok))
}

/// Encodes bytes as MIME Base64 with 76-character line wrapping.
pub fn encode_mime_base64(file_name: &str, data: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(data);
    let mut out = format!(
        "MIME-Version: 1.0\nContent-Type: application/octet-stream; name=\"{file_name}\"\nContent-Transfer-Encoding: base64\n\n"
    );
    for chunk in b64.as_bytes().chunks(76) {
        out.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        out.push('\n');
    }
    out
}

/// Decodes MIME Base64 (or raw Base64) text back to bytes.
pub fn decode_mime_base64(text: &str) -> Result<Vec<u8>> {
    let body = text
        .split_once("\n\n")
        .or_else(|| text.split_once("\r\n\r\n"))
        .map(|(_, b)| b)
        .unwrap_or(text);
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD
        .decode(compact.as_bytes())
        .context("Base64 解码失败")
}

/// Encodes bytes using classic UUEncode format.
pub fn encode_uue(file_name: &str, data: &[u8]) -> String {
    let mut out = format!("begin 644 {file_name}\n");
    let enc_byte = |v: u8| -> char {
        let masked = v & 0x3F;
        if masked == 0 {
            '`'
        } else {
            (masked + 32) as char
        }
    };
    for chunk in data.chunks(45) {
        out.push(enc_byte(chunk.len() as u8));
        for grp in chunk.chunks(3) {
            let b0 = grp[0];
            let b1 = *grp.get(1).unwrap_or(&0);
            let b2 = *grp.get(2).unwrap_or(&0);
            out.push(enc_byte(b0 >> 2));
            out.push(enc_byte(((b0 & 0x03) << 4) | (b1 >> 4)));
            out.push(enc_byte(((b1 & 0x0F) << 2) | (b2 >> 6)));
            out.push(enc_byte(b2 & 0x3F));
        }
        out.push('\n');
    }
    out.push_str("`\nend\n");
    out
}

/// Decodes classic UUEncode text back to raw bytes.
pub fn decode_uue(text: &str) -> Result<Vec<u8>> {
    let dec_byte = |c: u8| -> u8 {
        if c == b'`' {
            0
        } else {
            c.saturating_sub(32) & 0x3F
        }
    };
    let mut out = Vec::new();
    let mut in_body = false;
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.starts_with("begin ") {
            in_body = true;
            continue;
        }
        if !in_body {
            continue;
        }
        if line == "end" || line == "`" || line.is_empty() {
            break;
        }
        let bytes = line.as_bytes();
        let expected = dec_byte(bytes[0]) as usize;
        let mut produced = 0usize;
        for grp in bytes[1..].chunks(4) {
            if grp.len() < 4 {
                break;
            }
            let c0 = dec_byte(grp[0]);
            let c1 = dec_byte(grp[1]);
            let c2 = dec_byte(grp[2]);
            let c3 = dec_byte(grp[3]);
            let o0 = (c0 << 2) | (c1 >> 4);
            let o1 = (c1 << 4) | (c2 >> 2);
            let o2 = (c2 << 6) | c3;
            for b in [o0, o1, o2] {
                if produced < expected {
                    out.push(b);
                    produced += 1;
                }
            }
        }
    }
    Ok(out)
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Generates a clean, self-contained printable HTML / PDF-ready directory report.
pub fn render_printable_html_report(dir_title: &str, entries: &[DirEntry]) -> String {
    render_printable_html_report_for(dir_title, entries, false)
}

/// Generates a localized printable HTML / PDF-ready directory report (`zh-CN` or `en-US`).
pub fn render_printable_html_report_for(
    dir_title: &str,
    entries: &[DirEntry],
    is_en: bool,
) -> String {
    let mut file_count = 0usize;
    let mut dir_count = 0usize;
    let mut total_bytes = 0u64;
    let mut rows_html = String::new();

    for e in entries {
        if e.kind == EntryKind::ParentDir {
            continue;
        }
        let is_dir = e.kind.is_dir_like();
        if is_dir {
            dir_count += 1;
        } else {
            file_count += 1;
            total_bytes += e.size;
        }
        let kind_str = if is_en {
            if is_dir { "Folder" } else { "File" }
        } else if is_dir {
            "目录"
        } else {
            "文件"
        };
        let size_str = if is_dir {
            "&lt;DIR&gt;".to_string()
        } else {
            escape_html(&format_bytes(e.size))
        };
        rows_html.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>\n",
            escape_html(&e.name),
            escape_html(&e.ext),
            kind_str,
            size_str,
            escape_html(&e.modified_display)
        ));
    }

    let escaped_title = escape_html(dir_title);
    let total_size = escape_html(&format_bytes(total_bytes));
    let (lang_attr, page_title, heading, meta_line, th_name, th_ext, th_type, th_size, th_mod) =
        if is_en {
            (
                "en-US",
                format!("Slufy Directory Listing — {escaped_title}"),
                "Slufy Printable Directory Report",
                format!(
                    "Directory: {escaped_title} · {dir_count} folders, {file_count} files · Total size {total_size}"
                ),
                "Name",
                "Ext",
                "Type",
                "Size",
                "Modified",
            )
        } else {
            (
                "zh-CN",
                format!("Slufy 目录清单 — {escaped_title}"),
                "Slufy 目录清单打印报告",
                format!(
                    "目录: {escaped_title} · 共 {dir_count} 个子目录、{file_count} 个文件 · 总大小 {total_size}"
                ),
                "名称",
                "扩展名",
                "类型",
                "大小",
                "修改时间",
            )
        };

    format!(
        r#"<!DOCTYPE html>
<html lang="{lang_attr}">
<head>
<meta charset="utf-8" />
<title>{page_title}</title>
<style>
  body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; margin: 28px; color: #18181b; }}
  h1 {{ font-size: 18px; margin: 0 0 6px; }}
  .meta {{ font-size: 12px; color: #52525b; margin-bottom: 16px; }}
  table {{ width: 100%; border-collapse: collapse; font-size: 12px; }}
  th, td {{ border-bottom: 1px solid #e4e4e7; padding: 6px 8px; text-align: left; }}
  th {{ background: #f4f4f5; font-weight: 600; }}
  td.num, th.num {{ text-align: right; font-family: ui-monospace, Consolas, monospace; }}
  @media print {{ body {{ margin: 12mm; }} }}
</style>
</head>
<body>
  <h1>{heading}</h1>
  <div class="meta">{meta_line}</div>
  <table>
    <thead><tr><th>{th_name}</th><th>{th_ext}</th><th>{th_type}</th><th class="num">{th_size}</th><th class="num">{th_mod}</th></tr></thead>
    <tbody>
{rows_html}    </tbody>
  </table>
</body>
</html>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_combine_base64_uue_and_html_report_roundtrip() {
        let dir = std::env::temp_dir().join(format!("slufy_util_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let payload = b"Slufy Split/Combine & Base64/UUE Verification Payload 0123456789ABCDEF";
        let src = dir.join("blob.bin");
        fs::write(&src, payload).unwrap();

        let split = split_file(&src, &dir.join("parts"), 20).unwrap();
        assert_eq!(split.part_paths.len(), 4);
        assert_eq!(split.total_bytes, payload.len() as u64);

        let merged = dir.join("merged.bin");
        let (bytes, crc_ok) = combine_files(&split.crc_manifest, &merged).unwrap();
        assert_eq!(bytes, payload.len() as u64);
        assert!(crc_ok);
        assert_eq!(fs::read(&merged).unwrap(), payload);

        let mime = encode_mime_base64("blob.bin", payload);
        assert_eq!(decode_mime_base64(&mime).unwrap(), payload);

        let uue = encode_uue("blob.bin", payload);
        assert_eq!(decode_uue(&uue).unwrap(), payload);

        let html = render_printable_html_report(
            "C:\\Workspace\\Test<Dir>",
            &[DirEntry::from_virtual(
                "report&1.txt".to_string(),
                PathBuf::from("report&1.txt"),
                false,
                1024,
                0,
            )],
        );
        assert!(html.contains("report&amp;1.txt"));
        assert!(html.contains("C:\\Workspace\\Test&lt;Dir&gt;"));

        let _ = fs::remove_dir_all(&dir);
    }
}
