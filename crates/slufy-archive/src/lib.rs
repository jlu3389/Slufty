use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, anyhow};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use slufy_vfs::{VfsEntry, VfsLocation, VirtualFileSystem};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    SevenZ,
    Tar,
    TarGz,
    TarZstd,
    TarXz,
    GzipSingle,
    ZstdSingle,
    XzSingle,
}

impl ArchiveFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Zip => "ZIP",
            Self::SevenZ => "7z",
            Self::Tar => "TAR",
            Self::TarGz => "TAR.GZ",
            Self::TarZstd => "TAR.ZST",
            Self::TarXz => "TAR.XZ",
            Self::GzipSingle => "GZIP",
            Self::ZstdSingle => "ZSTD",
            Self::XzSingle => "XZ",
        }
    }

    pub fn default_extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZ => "7z",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarZstd => "tar.zst",
            Self::TarXz => "tar.xz",
            Self::GzipSingle => "gz",
            Self::ZstdSingle => "zst",
            Self::XzSingle => "xz",
        }
    }

    pub fn packable_formats() -> &'static [Self] {
        &[
            Self::Zip,
            Self::SevenZ,
            Self::TarGz,
            Self::TarZstd,
            Self::Tar,
        ]
    }
}

/// Detects archive format using both filename extensions and magic header bytes.
pub fn detect_archive_format(path: &Path) -> Option<ArchiveFormat> {
    let lower = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    // Compound tar extensions take precedence over single-stream wrappers.
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        return Some(ArchiveFormat::TarGz);
    }
    if lower.ends_with(".tar.zst") || lower.ends_with(".tzst") {
        return Some(ArchiveFormat::TarZstd);
    }
    if lower.ends_with(".tar.xz") || lower.ends_with(".txz") {
        return Some(ArchiveFormat::TarXz);
    }
    if lower.ends_with(".tar") {
        return Some(ArchiveFormat::Tar);
    }

    // Inspect magic bytes when file is readable on disk.
    if let Ok(mut f) = File::open(path) {
        let mut head = [0u8; 8];
        if let Ok(n) = f.read(&mut head) {
            if n >= 4 && (&head[..4] == b"PK\x03\x04" || &head[..4] == b"PK\x05\x06") {
                return Some(ArchiveFormat::Zip);
            }
            if n >= 6 && head[..6] == [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C] {
                return Some(ArchiveFormat::SevenZ);
            }
            if n >= 4 && head[..4] == [0x28, 0xB5, 0x2F, 0xFD] {
                return Some(ArchiveFormat::ZstdSingle);
            }
            if n >= 6 && head[..6] == [0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00] {
                return Some(ArchiveFormat::XzSingle);
            }
            if n >= 2 && head[..2] == [0x1F, 0x8B] {
                return Some(ArchiveFormat::GzipSingle);
            }
        }
    }

    if lower.ends_with(".zip") || lower.ends_with(".jar") || lower.ends_with(".whl") {
        Some(ArchiveFormat::Zip)
    } else if lower.ends_with(".7z") {
        Some(ArchiveFormat::SevenZ)
    } else if lower.ends_with(".gz") {
        Some(ArchiveFormat::GzipSingle)
    } else if lower.ends_with(".zst") {
        Some(ArchiveFormat::ZstdSingle)
    } else if lower.ends_with(".xz") {
        Some(ArchiveFormat::XzSingle)
    } else {
        None
    }
}

pub fn is_browsable_archive(path: &Path) -> bool {
    path.is_file() && detect_archive_format(path).is_some()
}

#[derive(Debug, Clone)]
pub struct FlatArchiveItem {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub compressed_size: Option<u64>,
    pub modified_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct IntegrityReport {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub total_entries: usize,
    pub ok_entries: usize,
    pub total_uncompressed_bytes: u64,
    pub failed_entries: Vec<(String, String)>,
}

impl IntegrityReport {
    pub fn is_ok(&self) -> bool {
        self.failed_entries.is_empty()
    }
}

fn normalize_inner_path(raw: &str) -> String {
    raw.replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_string()
}

fn sanitize_extract_relpath(raw: &str) -> Option<PathBuf> {
    let norm = raw.replace('\\', "/");
    let mut clean = PathBuf::new();
    for comp in Path::new(&norm).components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn single_stream_inner_name(archive_path: &Path) -> String {
    let name = archive_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "content".to_string());
    for suffix in [".gz", ".zst", ".xz"] {
        if let Some(stem) = name.strip_suffix(suffix)
            && !stem.is_empty()
        {
            return stem.to_string();
        }
    }
    format!("{name}.bin")
}

/// Collects every entry across the archive as a flat list.
pub fn list_all_archive_items(archive_path: &Path) -> Result<Vec<FlatArchiveItem>> {
    let format = detect_archive_format(archive_path)
        .ok_or_else(|| anyhow!("不支持的压缩包格式: {}", archive_path.display()))?;

    match format {
        ArchiveFormat::Zip => {
            let file = File::open(archive_path)?;
            let mut zip = ZipArchive::new(BufReader::new(file))?;
            let mut items = Vec::with_capacity(zip.len());
            for i in 0..zip.len() {
                let entry = zip.by_index_raw(i)?;
                let norm = normalize_inner_path(entry.name());
                if norm.is_empty() {
                    continue;
                }
                items.push(FlatArchiveItem {
                    path: norm,
                    is_dir: entry.is_dir() || entry.name().ends_with('/'),
                    size: entry.size(),
                    compressed_size: Some(entry.compressed_size()),
                    modified_epoch: 0,
                });
            }
            Ok(items)
        }
        ArchiveFormat::SevenZ => {
            let file = File::open(archive_path)?;
            let reader = sevenz_rust2::ArchiveReader::new(file, sevenz_rust2::Password::empty())
                .map_err(|e| anyhow!("读取 7z 归档索引失败: {e}"))?;
            let mut items = Vec::new();
            for entry in &reader.archive().files {
                let norm = normalize_inner_path(entry.name());
                if norm.is_empty() {
                    continue;
                }
                items.push(FlatArchiveItem {
                    path: norm,
                    is_dir: entry.is_directory(),
                    size: entry.size(),
                    compressed_size: None,
                    modified_epoch: 0,
                });
            }
            Ok(items)
        }
        ArchiveFormat::Tar => list_tar_stream(BufReader::new(File::open(archive_path)?)),
        ArchiveFormat::TarGz => {
            let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            list_tar_stream(dec)
        }
        ArchiveFormat::TarZstd => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            list_tar_stream(dec)
        }
        ArchiveFormat::TarXz => {
            let mut raw = BufReader::new(File::open(archive_path)?);
            let mut decompressed = Vec::new();
            lzma_rs::xz_decompress(&mut raw, &mut decompressed)
                .map_err(|e| anyhow!("解压 TAR.XZ 失败: {e}"))?;
            list_tar_stream(io::Cursor::new(decompressed))
        }
        ArchiveFormat::GzipSingle | ArchiveFormat::ZstdSingle | ArchiveFormat::XzSingle => {
            let meta_size = fs::metadata(archive_path).map_or(0, |m| m.len());
            Ok(vec![FlatArchiveItem {
                path: single_stream_inner_name(archive_path),
                is_dir: false,
                size: meta_size,
                compressed_size: Some(meta_size),
                modified_epoch: 0,
            }])
        }
    }
}

fn list_tar_stream<R: Read>(reader: R) -> Result<Vec<FlatArchiveItem>> {
    let mut ar = tar::Archive::new(reader);
    let mut items = Vec::new();
    for entry in ar.entries()? {
        let entry = entry?;
        let path_str = entry.path()?.to_string_lossy().into_owned();
        let norm = normalize_inner_path(&path_str);
        if norm.is_empty() {
            continue;
        }
        let header = entry.header();
        let is_dir = header.entry_type().is_dir();
        let size = header.size().unwrap_or(0);
        let modified_epoch = header.mtime().unwrap_or(0) as i64;
        items.push(FlatArchiveItem {
            path: norm,
            is_dir,
            size,
            compressed_size: None,
            modified_epoch,
        });
    }
    Ok(items)
}

/// Lists direct children of `inner_dir` inside an archive, synthesizing intermediate folders.
pub fn list_archive_dir(archive_path: &Path, inner_dir: &str) -> Result<Vec<VfsEntry>> {
    let flat = list_all_archive_items(archive_path)?;
    let prefix = normalize_inner_path(inner_dir);
    let prefix_slash = if prefix.is_empty() {
        String::new()
    } else {
        format!("{prefix}/")
    };

    let mut children: BTreeMap<String, VfsEntry> = BTreeMap::new();
    for item in flat {
        let rel = if prefix_slash.is_empty() {
            item.path.as_str()
        } else if let Some(rest) = item.path.strip_prefix(&prefix_slash) {
            rest
        } else {
            continue;
        };
        if rel.is_empty() {
            continue;
        }
        if let Some((dir_name, _rest)) = rel.split_once('/') {
            let child_inner = if prefix_slash.is_empty() {
                dir_name.to_string()
            } else {
                format!("{prefix_slash}{dir_name}")
            };
            children
                .entry(dir_name.to_string())
                .or_insert_with(|| VfsEntry {
                    name: dir_name.to_string(),
                    inner_path: child_inner.clone(),
                    full_path: archive_path.join(&child_inner),
                    is_dir: true,
                    size: 0,
                    compressed_size: None,
                    modified_epoch: item.modified_epoch,
                    readonly: true,
                });
        } else {
            let child_inner = item.path.clone();
            children.insert(
                rel.to_string(),
                VfsEntry {
                    name: rel.to_string(),
                    inner_path: child_inner.clone(),
                    full_path: archive_path.join(&child_inner),
                    is_dir: item.is_dir,
                    size: if item.is_dir { 0 } else { item.size },
                    compressed_size: item.compressed_size,
                    modified_epoch: item.modified_epoch,
                    readonly: true,
                },
            );
        }
    }

    Ok(children.into_values().collect())
}

/// Reads up to `max_bytes` from a single file inside an archive (for Lister / Quick View preview).
pub fn read_archive_entry_bytes(
    archive_path: &Path,
    inner_path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let format = detect_archive_format(archive_path)
        .ok_or_else(|| anyhow!("不支持的压缩包格式: {}", archive_path.display()))?;
    let target = normalize_inner_path(inner_path);

    match format {
        ArchiveFormat::Zip => {
            let file = File::open(archive_path)?;
            let mut zip = ZipArchive::new(BufReader::new(file))?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                if normalize_inner_path(entry.name()) == target {
                    let mut buf = Vec::with_capacity(max_bytes.min(65536));
                    entry
                        .by_ref()
                        .take(max_bytes as u64)
                        .read_to_end(&mut buf)?;
                    return Ok(buf);
                }
            }
            anyhow::bail!("压缩包内未找到文件: {target}");
        }
        ArchiveFormat::SevenZ => {
            let file = File::open(archive_path)?;
            let mut reader =
                sevenz_rust2::ArchiveReader::new(file, sevenz_rust2::Password::empty())
                    .map_err(|e| anyhow!("打开 7z 失败: {e}"))?;
            let mut found: Option<Vec<u8>> = None;
            reader
                .for_each_entries(|entry, r| {
                    if found.is_none() && normalize_inner_path(entry.name()) == target {
                        let mut buf = Vec::with_capacity(max_bytes.min(65536));
                        r.take(max_bytes as u64).read_to_end(&mut buf)?;
                        found = Some(buf);
                        return Ok(false);
                    }
                    // Consume non-matching stream bytes cleanly if solid block requires it.
                    let mut sink = io::sink();
                    let _ = io::copy(r, &mut sink);
                    Ok(true)
                })
                .map_err(|e| anyhow!("读取 7z 条目失败: {e}"))?;
            found.ok_or_else(|| anyhow!("7z 归档内未找到文件: {target}"))
        }
        ArchiveFormat::Tar => read_tar_entry_bytes(
            BufReader::new(File::open(archive_path)?),
            &target,
            max_bytes,
        ),
        ArchiveFormat::TarGz => {
            let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            read_tar_entry_bytes(dec, &target, max_bytes)
        }
        ArchiveFormat::TarZstd => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            read_tar_entry_bytes(dec, &target, max_bytes)
        }
        ArchiveFormat::TarXz => {
            let mut raw = BufReader::new(File::open(archive_path)?);
            let mut decompressed = Vec::new();
            lzma_rs::xz_decompress(&mut raw, &mut decompressed)
                .map_err(|e| anyhow!("解压 TAR.XZ 失败: {e}"))?;
            read_tar_entry_bytes(io::Cursor::new(decompressed), &target, max_bytes)
        }
        ArchiveFormat::GzipSingle => {
            let mut dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            let mut buf = Vec::new();
            dec.by_ref().take(max_bytes as u64).read_to_end(&mut buf)?;
            Ok(buf)
        }
        ArchiveFormat::ZstdSingle => {
            let mut dec =
                zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            let mut buf = Vec::new();
            dec.by_ref().take(max_bytes as u64).read_to_end(&mut buf)?;
            Ok(buf)
        }
        ArchiveFormat::XzSingle => {
            let mut raw = BufReader::new(File::open(archive_path)?);
            let mut buf = Vec::new();
            lzma_rs::xz_decompress(&mut raw, &mut buf).map_err(|e| anyhow!("解压 XZ 失败: {e}"))?;
            buf.truncate(max_bytes);
            Ok(buf)
        }
    }
}

fn read_tar_entry_bytes<R: Read>(reader: R, target: &str, max_bytes: usize) -> Result<Vec<u8>> {
    let mut ar = tar::Archive::new(reader);
    for entry in ar.entries()? {
        let mut entry = entry?;
        let norm = normalize_inner_path(&entry.path()?.to_string_lossy());
        if norm == target {
            let mut buf = Vec::with_capacity(max_bytes.min(65536));
            entry
                .by_ref()
                .take(max_bytes as u64)
                .read_to_end(&mut buf)?;
            return Ok(buf);
        }
    }
    anyhow::bail!("TAR 归档内未找到文件: {target}")
}

/// Hard upper bound for in-memory decompression buffers (guards against `.xz` / `.tar.xz` bombs).
const MAX_RAM_DECOMPRESS_BYTES: usize = 128 * 1024 * 1024;

struct BoundedWriter {
    buf: Vec<u8>,
    limit: usize,
}

impl BoundedWriter {
    fn new(limit: usize) -> Self {
        Self {
            buf: Vec::new(),
            limit,
        }
    }
}

impl Write for BoundedWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.buf.len().saturating_add(data.len()) > self.limit {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!(
                    "解压体积超过安全上限 ({} MB)，已中止以防压缩炸弹耗尽内存",
                    self.limit / (1024 * 1024)
                ),
            ));
        }
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Extracts either selected `inner_prefixes` (empty = extract entire archive) into `dest_dir`.
/// Returns `(extracted_files, extracted_bytes)`.
pub fn extract_archive(
    archive_path: &Path,
    inner_prefixes: &[String],
    dest_dir: &Path,
) -> Result<(usize, u64)> {
    let format = detect_archive_format(archive_path)
        .ok_or_else(|| anyhow!("不支持的压缩包格式: {}", archive_path.display()))?;
    fs::create_dir_all(dest_dir)
        .with_context(|| format!("创建解压目标目录失败: {}", dest_dir.display()))?;

    let filters: Vec<String> = inner_prefixes
        .iter()
        .map(|s| normalize_inner_path(s))
        .filter(|s| !s.is_empty())
        .collect();
    let matches_filter = |norm: &str| -> bool {
        if filters.is_empty() {
            return true;
        }
        filters
            .iter()
            .any(|f| norm == f || norm.starts_with(&format!("{f}/")))
    };

    match format {
        ArchiveFormat::Zip => {
            let file = File::open(archive_path)?;
            let mut zip = ZipArchive::new(BufReader::new(file))?;
            let mut count = 0usize;
            let mut bytes = 0u64;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                let norm = normalize_inner_path(entry.name());
                if norm.is_empty() || !matches_filter(&norm) {
                    continue;
                }
                let Some(rel) = sanitize_extract_relpath(&norm) else {
                    continue;
                };
                if entry.is_symlink() {
                    continue;
                }
                let out_path = dest_dir.join(rel);
                if entry.is_dir() || entry.name().ends_with('/') {
                    fs::create_dir_all(&out_path)?;
                } else {
                    if let Some(p) = out_path.parent() {
                        fs::create_dir_all(p)?;
                    }
                    let mut out = File::create(&out_path)?;
                    bytes += io::copy(&mut entry, &mut out)?;
                    count += 1;
                }
            }
            Ok((count, bytes))
        }
        ArchiveFormat::SevenZ => {
            let file = File::open(archive_path)?;
            let mut reader =
                sevenz_rust2::ArchiveReader::new(file, sevenz_rust2::Password::empty())
                    .map_err(|e| anyhow!("打开 7z 失败: {e}"))?;
            let mut count = 0usize;
            let mut bytes = 0u64;
            reader
                .for_each_entries(|entry, r| {
                    let norm = normalize_inner_path(entry.name());
                    if norm.is_empty() || !matches_filter(&norm) {
                        let _ = io::copy(r, &mut io::sink());
                        return Ok(true);
                    }
                    let Some(rel) = sanitize_extract_relpath(&norm) else {
                        let _ = io::copy(r, &mut io::sink());
                        return Ok(true);
                    };
                    let out_path = dest_dir.join(rel);
                    if entry.is_directory() {
                        fs::create_dir_all(&out_path)?;
                    } else {
                        if let Some(p) = out_path.parent() {
                            fs::create_dir_all(p)?;
                        }
                        let mut out = File::create(&out_path)?;
                        bytes += io::copy(r, &mut out)?;
                        count += 1;
                    }
                    Ok(true)
                })
                .map_err(|e| anyhow!("解压 7z 失败: {e}"))?;
            Ok((count, bytes))
        }
        ArchiveFormat::Tar => extract_tar_stream(
            BufReader::new(File::open(archive_path)?),
            dest_dir,
            &matches_filter,
        ),
        ArchiveFormat::TarGz => {
            let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            extract_tar_stream(dec, dest_dir, &matches_filter)
        }
        ArchiveFormat::TarZstd => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            extract_tar_stream(dec, dest_dir, &matches_filter)
        }
        ArchiveFormat::TarXz => {
            let mut raw = BufReader::new(File::open(archive_path)?);
            let mut bounded = BoundedWriter::new(MAX_RAM_DECOMPRESS_BYTES);
            lzma_rs::xz_decompress(&mut raw, &mut bounded)
                .map_err(|e| anyhow!("解压 TAR.XZ 失败: {e}"))?;
            extract_tar_stream(io::Cursor::new(bounded.buf), dest_dir, &matches_filter)
        }
        ArchiveFormat::GzipSingle | ArchiveFormat::ZstdSingle | ArchiveFormat::XzSingle => {
            let inner_name = single_stream_inner_name(archive_path);
            let rel = sanitize_extract_relpath(&inner_name)
                .ok_or_else(|| anyhow!("单流归档输出文件名不安全: {inner_name}"))?;
            let out_path = dest_dir.join(rel);
            let mut out = File::create(&out_path)?;
            let copied = match format {
                ArchiveFormat::GzipSingle => {
                    let mut dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
                    io::copy(&mut dec, &mut out)?
                }
                ArchiveFormat::ZstdSingle => {
                    let mut dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(
                        archive_path,
                    )?))?;
                    io::copy(&mut dec, &mut out)?
                }
                ArchiveFormat::XzSingle => {
                    let mut raw = BufReader::new(File::open(archive_path)?);
                    let mut bounded = BoundedWriter::new(MAX_RAM_DECOMPRESS_BYTES);
                    lzma_rs::xz_decompress(&mut raw, &mut bounded)
                        .map_err(|e| anyhow!("解压 XZ 失败: {e}"))?;
                    out.write_all(&bounded.buf)?;
                    bounded.buf.len() as u64
                }
                _ => 0,
            };
            Ok((1, copied))
        }
    }
}

fn extract_tar_stream<R: Read, F: Fn(&str) -> bool>(
    reader: R,
    dest_dir: &Path,
    matches_filter: &F,
) -> Result<(usize, u64)> {
    let mut ar = tar::Archive::new(reader);
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in ar.entries()? {
        let mut entry = entry?;
        let etype = entry.header().entry_type();
        // Explicitly allow only regular files and directories; skip symlinks, hard links, FIFOs, and devices.
        if !etype.is_file() && !etype.is_dir() {
            continue;
        }
        let norm = normalize_inner_path(&entry.path()?.to_string_lossy());
        if norm.is_empty() || !matches_filter(&norm) {
            continue;
        }
        let Some(rel) = sanitize_extract_relpath(&norm) else {
            continue;
        };
        let out_path = dest_dir.join(rel);
        if etype.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(p) = out_path.parent() {
                fs::create_dir_all(p)?;
            }
            let mut out = File::create(&out_path)?;
            bytes += io::copy(&mut entry, &mut out)?;
            count += 1;
        }
    }
    Ok((count, bytes))
}

fn collect_pack_entries(sources: &[PathBuf]) -> Result<Vec<(String, PathBuf, bool)>> {
    let mut collected = Vec::new();
    for src in sources {
        let base_name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| anyhow!("无效的打包源路径: {}", src.display()))?;
        if src.is_dir() {
            collect_dir_recursive(src, &base_name, &mut collected)?;
        } else if src.is_file() {
            collected.push((base_name, src.clone(), false));
        }
    }
    Ok(collected)
}

fn collect_dir_recursive(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf, bool)>,
) -> Result<()> {
    out.push((prefix.to_string(), dir.to_path_buf(), true));
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = format!("{prefix}/{name}");
        if p.is_dir() {
            collect_dir_recursive(&p, &rel, out)?;
        } else if p.is_file() {
            out.push((rel, p, false));
        }
    }
    Ok(())
}

/// Packs selected files/directories into a pure-Rust ZIP, 7z, TAR, TAR.GZ, or TAR.ZST archive.
/// Returns `(packed_items, source_bytes)`.
pub fn pack_files(
    sources: &[PathBuf],
    dest_archive: &Path,
    format: ArchiveFormat,
) -> Result<(usize, u64)> {
    if sources.is_empty() {
        anyhow::bail!("没有可打包的文件或目录");
    }
    if let Some(parent) = dest_archive.parent() {
        fs::create_dir_all(parent)?;
    }
    let items = collect_pack_entries(sources)?;
    let mut total_bytes = 0u64;

    match format {
        ArchiveFormat::Zip => {
            let file = File::create(dest_archive)?;
            let mut writer = ZipWriter::new(file);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            for (rel, path, is_dir) in &items {
                if *is_dir {
                    writer.add_directory(format!("{rel}/"), opts)?;
                } else {
                    writer.start_file(rel, opts)?;
                    let mut src = File::open(path)?;
                    total_bytes += io::copy(&mut src, &mut writer)?;
                }
            }
            writer.finish()?;
            Ok((items.len(), total_bytes))
        }
        ArchiveFormat::SevenZ => {
            let file = File::create(dest_archive)?;
            let mut sz = sevenz_rust2::ArchiveWriter::new(file)
                .map_err(|e| anyhow!("创建 7z 写入器失败: {e}"))?;
            for (rel, path, is_dir) in &items {
                if *is_dir {
                    let mut entry = sevenz_rust2::ArchiveEntry::new_directory(rel);
                    entry.has_stream = false;
                    sz.push_archive_entry::<&[u8]>(entry, None)
                        .map_err(|e| anyhow!("写入 7z 目录项失败: {e}"))?;
                } else {
                    let meta = fs::metadata(path)?;
                    total_bytes += meta.len();
                    let entry = sevenz_rust2::ArchiveEntry::from_path(path, rel.clone());
                    let src = File::open(path)?;
                    sz.push_archive_entry(entry, Some(src))
                        .map_err(|e| anyhow!("写入 7z 文件项失败: {e}"))?;
                }
            }
            sz.finish().map_err(|e| anyhow!("完成 7z 打包失败: {e}"))?;
            Ok((items.len(), total_bytes))
        }
        ArchiveFormat::Tar => {
            let file = File::create(dest_archive)?;
            let bytes = write_tar_stream(file, &items)?;
            Ok((items.len(), bytes))
        }
        ArchiveFormat::TarGz => {
            let file = File::create(dest_archive)?;
            let enc = GzEncoder::new(file, Compression::default());
            let bytes = write_tar_stream(enc, &items)?;
            Ok((items.len(), bytes))
        }
        ArchiveFormat::TarZstd => {
            let file = File::create(dest_archive)?;
            let enc = zstd::stream::write::Encoder::new(file, 3)?;
            let mut builder = tar::Builder::new(enc);
            for (rel, path, is_dir) in &items {
                if *is_dir {
                    builder.append_dir(rel, path)?;
                } else {
                    total_bytes += fs::metadata(path)?.len();
                    builder.append_path_with_name(path, rel)?;
                }
            }
            let enc = builder.into_inner()?;
            enc.finish()?;
            Ok((items.len(), total_bytes))
        }
        _ => anyhow::bail!(
            "格式 {} 仅支持浏览与解包，打包请选择 ZIP/7z/TAR.GZ/TAR.ZST/TAR",
            format.label()
        ),
    }
}

fn write_tar_stream<W: Write>(writer: W, items: &[(String, PathBuf, bool)]) -> Result<u64> {
    let mut builder = tar::Builder::new(writer);
    let mut total_bytes = 0u64;
    for (rel, path, is_dir) in items {
        if *is_dir {
            builder.append_dir(rel, path)?;
        } else {
            total_bytes += fs::metadata(path)?.len();
            builder.append_path_with_name(path, rel)?;
        }
    }
    builder.finish()?;
    Ok(total_bytes)
}

/// Verifies archive integrity by decompressing every stream and checking checksums.
pub fn test_archive_integrity(archive_path: &Path) -> Result<IntegrityReport> {
    let format = detect_archive_format(archive_path)
        .ok_or_else(|| anyhow!("不支持的压缩包格式: {}", archive_path.display()))?;
    let mut report = IntegrityReport {
        archive_path: archive_path.to_path_buf(),
        format,
        total_entries: 0,
        ok_entries: 0,
        total_uncompressed_bytes: 0,
        failed_entries: Vec::new(),
    };

    match format {
        ArchiveFormat::Zip => {
            let file = File::open(archive_path)?;
            let mut zip = ZipArchive::new(BufReader::new(file))?;
            report.total_entries = zip.len();
            for i in 0..zip.len() {
                match zip.by_index(i) {
                    Ok(mut entry) => {
                        let name = entry.name().to_string();
                        match io::copy(&mut entry, &mut io::sink()) {
                            Ok(n) => {
                                report.ok_entries += 1;
                                report.total_uncompressed_bytes += n;
                            }
                            Err(err) => report.failed_entries.push((name, err.to_string())),
                        }
                    }
                    Err(err) => report
                        .failed_entries
                        .push((format!("entry#{i}"), err.to_string())),
                }
            }
        }
        ArchiveFormat::SevenZ => {
            let file = File::open(archive_path)?;
            let mut reader =
                sevenz_rust2::ArchiveReader::new(file, sevenz_rust2::Password::empty())
                    .map_err(|e| anyhow!("打开 7z 失败: {e}"))?;
            report.total_entries = reader.archive().files.len();
            let res = reader.for_each_entries(|entry, r| {
                let name = entry.name().to_string();
                match io::copy(r, &mut io::sink()) {
                    Ok(n) => {
                        report.ok_entries += 1;
                        report.total_uncompressed_bytes += n;
                    }
                    Err(err) => report.failed_entries.push((name, err.to_string())),
                }
                Ok(true)
            });
            if let Err(err) = res {
                report
                    .failed_entries
                    .push(("<stream>".to_string(), err.to_string()));
            }
        }
        ArchiveFormat::Tar => {
            test_tar_stream(BufReader::new(File::open(archive_path)?), &mut report)
        }
        ArchiveFormat::TarGz => {
            let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            test_tar_stream(dec, &mut report);
        }
        ArchiveFormat::TarZstd => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            test_tar_stream(dec, &mut report);
        }
        ArchiveFormat::TarXz => {
            let mut raw = BufReader::new(File::open(archive_path)?);
            let mut decompressed = Vec::new();
            match lzma_rs::xz_decompress(&mut raw, &mut decompressed) {
                Ok(()) => test_tar_stream(io::Cursor::new(decompressed), &mut report),
                Err(err) => {
                    report.total_entries = 1;
                    report
                        .failed_entries
                        .push(("<xz-stream>".to_string(), err.to_string()));
                }
            }
        }
        ArchiveFormat::GzipSingle | ArchiveFormat::ZstdSingle | ArchiveFormat::XzSingle => {
            report.total_entries = 1;
            let inner = single_stream_inner_name(archive_path);
            match read_archive_entry_bytes(archive_path, &inner, usize::MAX) {
                Ok(buf) => {
                    report.ok_entries = 1;
                    report.total_uncompressed_bytes = buf.len() as u64;
                }
                Err(err) => report.failed_entries.push((inner, err.to_string())),
            }
        }
    }

    Ok(report)
}

fn test_tar_stream<R: Read>(reader: R, report: &mut IntegrityReport) {
    let mut ar = tar::Archive::new(reader);
    let Ok(entries) = ar.entries() else {
        report
            .failed_entries
            .push(("<tar-header>".to_string(), "无法解析 TAR 头".to_string()));
        return;
    };
    for entry in entries {
        report.total_entries += 1;
        match entry {
            Ok(mut e) => {
                let name = e
                    .path()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| "<unknown>".to_string());
                match io::copy(&mut e, &mut io::sink()) {
                    Ok(n) => {
                        report.ok_entries += 1;
                        report.total_uncompressed_bytes += n;
                    }
                    Err(err) => report.failed_entries.push((name, err.to_string())),
                }
            }
            Err(err) => report
                .failed_entries
                .push(("<tar-entry>".to_string(), err.to_string())),
        }
    }
}

/// `VirtualFileSystem` adapter exposing any supported archive as a unified VFS backend.
#[derive(Debug, Default, Clone, Copy)]
pub struct ArchiveVfs;

impl VirtualFileSystem for ArchiveVfs {
    fn scheme(&self) -> &'static str {
        "archive"
    }

    fn is_writable(&self) -> bool {
        false
    }

    fn list_dir(&self, location: &VfsLocation) -> Result<Vec<VfsEntry>> {
        let VfsLocation::Archive {
            archive_path,
            inner_dir,
        } = location
        else {
            anyhow::bail!("ArchiveVfs 仅支持 VfsLocation::Archive");
        };
        list_archive_dir(archive_path, inner_dir)
    }

    fn read_bytes(
        &self,
        location: &VfsLocation,
        entry_name: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>> {
        let VfsLocation::Archive {
            archive_path,
            inner_dir,
        } = location
        else {
            anyhow::bail!("ArchiveVfs 仅支持 VfsLocation::Archive");
        };
        let target = if inner_dir.is_empty() {
            entry_name.to_string()
        } else {
            format!("{}/{}", inner_dir.trim_matches('/'), entry_name)
        };
        read_archive_entry_bytes(archive_path, &target, max_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_sample_tree(root: &Path) -> Vec<PathBuf> {
        let sub = root.join("docs");
        fs::create_dir_all(&sub).unwrap();
        let f1 = root.join("readme.txt");
        let f2 = sub.join("notes.md");
        fs::write(&f1, b"Slufy pure-Rust archive round-trip!").unwrap();
        fs::write(&f2, b"# Nested doc\nLine 2\n").unwrap();
        vec![f1, sub]
    }

    fn verify_round_trip(format: ArchiveFormat, tag: &str) {
        let root = std::env::temp_dir().join(format!("slufy_arch_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        let sources = make_sample_tree(&src_dir);

        let archive_path = root.join(format!("bundle.{}", format.default_extension()));
        let (packed_count, packed_bytes) =
            pack_files(&sources, &archive_path, format).expect("pack archive");
        assert!(packed_count >= 2);
        assert!(packed_bytes > 0);
        assert_eq!(detect_archive_format(&archive_path), Some(format));

        // Browse root & nested subdir via unified VFS adapter
        let vfs = ArchiveVfs;
        let root_entries = vfs
            .list_dir(&VfsLocation::Archive {
                archive_path: archive_path.clone(),
                inner_dir: String::new(),
            })
            .expect("list archive root");
        assert!(
            root_entries
                .iter()
                .any(|e| e.name == "readme.txt" && !e.is_dir)
        );
        assert!(root_entries.iter().any(|e| e.name == "docs" && e.is_dir));

        let nested = vfs
            .list_dir(&VfsLocation::Archive {
                archive_path: archive_path.clone(),
                inner_dir: "docs".to_string(),
            })
            .expect("list nested dir");
        assert!(nested.iter().any(|e| e.name == "notes.md"));

        // Stream read for F3 / Quick View
        let preview = vfs
            .read_bytes(
                &VfsLocation::Archive {
                    archive_path: archive_path.clone(),
                    inner_dir: "docs".to_string(),
                },
                "notes.md",
                4096,
            )
            .expect("read preview bytes");
        assert_eq!(preview, b"# Nested doc\nLine 2\n");

        // Integrity test
        let report = test_archive_integrity(&archive_path).expect("integrity test");
        assert!(
            report.is_ok(),
            "failed entries: {:?}",
            report.failed_entries
        );
        assert!(report.ok_entries >= 2);

        // Extract and verify disk output
        let (ext_count, _) = extract_archive(&archive_path, &[], &dst_dir).expect("extract");
        assert_eq!(ext_count, 2);
        assert_eq!(
            fs::read(dst_dir.join("docs").join("notes.md")).unwrap(),
            b"# Nested doc\nLine 2\n"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn round_trips_zip_7z_targz_and_tarzst() {
        verify_round_trip(ArchiveFormat::Zip, "zip");
        verify_round_trip(ArchiveFormat::SevenZ, "7z");
        verify_round_trip(ArchiveFormat::TarGz, "targz");
        verify_round_trip(ArchiveFormat::TarZstd, "tarzst");
    }

    #[test]
    fn tar_extract_skips_symlinks_and_rejects_traversal() {
        assert!(sanitize_extract_relpath("../escape.txt").is_none());
        assert!(sanitize_extract_relpath("/etc/passwd").is_none());

        let dir = std::env::temp_dir().join(format!("slufy_tar_sym_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let tar_path = dir.join("mixed.tar");
        {
            let f = File::create(&tar_path).unwrap();
            let mut builder = tar::Builder::new(f);

            let data = b"safe file";
            let mut h1 = tar::Header::new_gnu();
            h1.set_size(data.len() as u64);
            h1.set_mode(0o644);
            h1.set_cksum();
            builder.append_data(&mut h1, "safe.txt", &data[..]).unwrap();

            let mut h2 = tar::Header::new_gnu();
            h2.set_entry_type(tar::EntryType::Symlink);
            h2.set_size(0);
            h2.set_mode(0o777);
            h2.set_cksum();
            builder
                .append_link(&mut h2, "evil_link", "/etc/passwd")
                .unwrap();
            builder.finish().unwrap();
        }

        let dst = dir.join("out");
        let (count, _) = extract_archive(&tar_path, &[], &dst).unwrap();
        assert_eq!(count, 1);
        assert!(dst.join("safe.txt").exists());
        assert!(!dst.join("evil_link").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
