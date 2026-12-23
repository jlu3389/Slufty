use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    path::{Component, Path, PathBuf},
    sync::mpsc,
    thread,
};

use anyhow::{Context, Result, anyhow, bail};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use slufy_vfs::{VfsEntry, VfsLocation, VirtualFileSystem};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Maximum number of entries permitted when listing, testing, or extracting an archive.
pub const MAX_ARCHIVE_ENTRIES: usize = 100_000;
/// Maximum uncompressed byte size permitted for a single extracted file (`4 GiB`).
pub const MAX_SINGLE_EXTRACT_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Maximum cumulative uncompressed bytes permitted across an entire archive operation (`16 GiB`).
pub const MAX_EXTRACT_TOTAL_BYTES: u64 = 16 * 1024 * 1024 * 1024;
/// Hard upper bound for a single in-memory preview buffer (`128 MiB`).
const MAX_RAM_DECOMPRESS_BYTES: usize = 128 * 1024 * 1024;
/// Maximum directory recursion depth permitted when collecting source trees for packing.
const MAX_PACK_RECURSION_DEPTH: usize = 64;
/// Chunk size used by the bounded streaming XZ pipe reader.
const XZ_PIPE_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy)]
struct ArchiveQuotas {
    max_entries: usize,
    max_single_file_bytes: u64,
    max_total_bytes: u64,
}

impl Default for ArchiveQuotas {
    fn default() -> Self {
        Self {
            max_entries: MAX_ARCHIVE_ENTRIES,
            max_single_file_bytes: MAX_SINGLE_EXTRACT_FILE_BYTES,
            max_total_bytes: MAX_EXTRACT_TOTAL_BYTES,
        }
    }
}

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

fn is_symlink_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

fn is_windows_reserved_device_name(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ');
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn is_safe_extract_component(seg: &str) -> bool {
    if seg.is_empty() || seg == "." || seg == ".." {
        return false;
    }
    if seg.ends_with(' ') || seg.ends_with('.') {
        return false;
    }
    if seg.chars().any(|c| {
        matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\') || c.is_control()
    }) {
        return false;
    }
    if is_windows_reserved_device_name(seg) {
        return false;
    }
    let mut comps = Path::new(seg).components();
    matches!(comps.next(), Some(Component::Normal(_))) && comps.next().is_none()
}

fn sanitize_extract_relpath(raw: &str) -> Option<PathBuf> {
    if raw.contains('\0') || raw.chars().any(|c| c.is_control()) {
        return None;
    }
    let norm = raw.replace('\\', "/");
    if norm.starts_with('/') {
        return None;
    }
    let mut clean = PathBuf::new();
    for seg in norm.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if !is_safe_extract_component(seg) {
            return None;
        }
        clean.push(seg);
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

/// Verifies that `dest_root` and every existing path prefix from `dest_root` down to `target_path`
/// contain no symlinks or Windows reparse/junction points.
pub fn ensure_no_symlink_ancestors(dest_root: &Path, target_path: &Path) -> Result<()> {
    match fs::symlink_metadata(dest_root) {
        Ok(meta) => {
            if is_symlink_or_reparse(&meta) {
                bail!(
                    "解压目标根目录为符号链接或重解析点，已拒绝写入: {}",
                    dest_root.display()
                );
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(err)
                .with_context(|| format!("读取解压目标根目录元数据失败: {}", dest_root.display()));
        }
    }

    let rel = target_path.strip_prefix(dest_root).map_err(|_| {
        anyhow!(
            "解压路径越出目标根目录: {} (root: {})",
            target_path.display(),
            dest_root.display()
        )
    })?;

    let mut cur = dest_root.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => cur.push(part),
            Component::CurDir => continue,
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("解压目标路径包含越界组件: {}", target_path.display());
            }
        }
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if is_symlink_or_reparse(&meta) {
                    bail!(
                        "检测到既有符号链接或目录联接点，已拒绝穿透覆盖: {}",
                        cur.display()
                    );
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("读取解压路径元数据失败: {}", cur.display()));
            }
        }
    }
    Ok(())
}

struct XzPipeWriter {
    tx: mpsc::SyncSender<io::Result<Vec<u8>>>,
    buf: Vec<u8>,
    receiver_dropped: bool,
}

impl Write for XzPipeWriter {
    fn write(&mut self, mut data: &[u8]) -> io::Result<usize> {
        let total = data.len();
        while !data.is_empty() {
            let space = XZ_PIPE_CHUNK_BYTES.saturating_sub(self.buf.len());
            let take = space.min(data.len());
            self.buf.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buf.len() >= XZ_PIPE_CHUNK_BYTES {
                let chunk =
                    std::mem::replace(&mut self.buf, Vec::with_capacity(XZ_PIPE_CHUNK_BYTES));
                if self.tx.send(Ok(chunk)).is_err() {
                    self.receiver_dropped = true;
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "xz stream closed",
                    ));
                }
            }
        }
        Ok(total)
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.buf.is_empty() {
            let chunk = std::mem::take(&mut self.buf);
            if self.tx.send(Ok(chunk)).is_err() {
                self.receiver_dropped = true;
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "xz stream closed",
                ));
            }
        }
        Ok(())
    }
}

/// Bounded streaming XZ `Read` adapter around `lzma_rs::xz_decompress`, avoiding full-stream RAM
/// buffering and aborting decompression immediately when dropped after a bounded `.take(...)` read.
struct XzStreamReader {
    rx: Option<mpsc::Receiver<io::Result<Vec<u8>>>>,
    current: Vec<u8>,
    pos: usize,
    eof: bool,
    worker: Option<thread::JoinHandle<()>>,
}

impl XzStreamReader {
    fn open(path: &Path) -> Result<Self> {
        let file =
            File::open(path).with_context(|| format!("打开 XZ 归档失败: {}", path.display()))?;
        let (tx, rx) = mpsc::sync_channel::<io::Result<Vec<u8>>>(4);
        let worker = thread::spawn(move || {
            let mut reader = BufReader::new(file);
            let mut writer = XzPipeWriter {
                tx: tx.clone(),
                buf: Vec::with_capacity(XZ_PIPE_CHUNK_BYTES),
                receiver_dropped: false,
            };
            match lzma_rs::xz_decompress(&mut reader, &mut writer) {
                Ok(()) => {
                    let _ = writer.flush();
                }
                Err(err) => {
                    if !writer.receiver_dropped {
                        let _ = tx.send(Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("解压 XZ 数据流失败: {err}"),
                        )));
                    }
                }
            }
        });
        Ok(Self {
            rx: Some(rx),
            current: Vec::new(),
            pos: 0,
            eof: false,
            worker: Some(worker),
        })
    }
}

impl Read for XzStreamReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.eof || out.is_empty() {
            return Ok(0);
        }
        while self.pos >= self.current.len() {
            let Some(rx) = self.rx.as_ref() else {
                self.eof = true;
                return Ok(0);
            };
            match rx.recv() {
                Ok(Ok(chunk)) => {
                    self.current = chunk;
                    self.pos = 0;
                }
                Ok(Err(err)) => {
                    self.eof = true;
                    return Err(err);
                }
                Err(_) => {
                    self.eof = true;
                    return Ok(0);
                }
            }
        }
        let avail = &self.current[self.pos..];
        let n = avail.len().min(out.len());
        out[..n].copy_from_slice(&avail[..n]);
        self.pos += n;
        Ok(n)
    }
}

impl Drop for XzStreamReader {
    fn drop(&mut self) {
        self.rx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct QuotaReader<R> {
    inner: io::Take<R>,
    limit: u64,
    seen: u64,
}

impl<R: Read> QuotaReader<R> {
    fn new(reader: R, limit: u64) -> Self {
        Self {
            inner: reader.take(limit.saturating_add(1)),
            limit,
            seen: 0,
        }
    }
}

impl<R: Read> Read for QuotaReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.seen = self.seen.saturating_add(n as u64);
        if self.seen > self.limit {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!("归档解压数据流超过安全上限 ({} bytes)", self.limit),
            ));
        }
        Ok(n)
    }
}

struct CountingQuotaSink {
    total_written: u64,
    total_limit: u64,
    entry_written: u64,
    entry_limit: u64,
}

impl CountingQuotaSink {
    fn new(quotas: ArchiveQuotas) -> Self {
        Self {
            total_written: 0,
            total_limit: quotas.max_total_bytes,
            entry_written: 0,
            entry_limit: quotas.max_single_file_bytes,
        }
    }

    fn reset_entry(&mut self) {
        self.entry_written = 0;
    }
}

impl Write for CountingQuotaSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = buf.len() as u64;
        let next_entry = self.entry_written.saturating_add(n);
        if next_entry > self.entry_limit {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!(
                    "单文件解压体积超过安全配额上限 ({} bytes)",
                    self.entry_limit
                ),
            ));
        }
        let next_total = self.total_written.saturating_add(n);
        if next_total > self.total_limit {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!(
                    "归档累计解压体积超过安全配额上限 ({} bytes)",
                    self.total_limit
                ),
            ));
        }
        self.entry_written = next_entry;
        self.total_written = next_total;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn copy_with_extract_quotas<R: Read + ?Sized, W: Write>(
    reader: &mut R,
    writer: &mut W,
    quotas: ArchiveQuotas,
    cumulative_bytes: &mut u64,
) -> io::Result<u64> {
    let mut buf = [0u8; 64 * 1024];
    let mut file_bytes = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file_bytes = file_bytes.saturating_add(n as u64);
        if file_bytes > quotas.max_single_file_bytes {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!(
                    "单个解压文件超过安全配额上限 ({} bytes)",
                    quotas.max_single_file_bytes
                ),
            ));
        }
        *cumulative_bytes = cumulative_bytes.saturating_add(n as u64);
        if *cumulative_bytes > quotas.max_total_bytes {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!(
                    "归档累计解压体积超过安全配额上限 ({} bytes)",
                    quotas.max_total_bytes
                ),
            ));
        }
        writer.write_all(&buf[..n])?;
    }
    Ok(file_bytes)
}

fn read_bounded_preview_bytes<R: Read + ?Sized>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let effective_max = max_bytes.min(MAX_RAM_DECOMPRESS_BYTES);
    let mut buf = Vec::with_capacity(effective_max.min(65536));
    reader
        .take((effective_max as u64).saturating_add(1))
        .read_to_end(&mut buf)?;
    if max_bytes > MAX_RAM_DECOMPRESS_BYTES && buf.len() > MAX_RAM_DECOMPRESS_BYTES {
        bail!(
            "单次归档内存读取超过安全上限 ({} MiB)",
            MAX_RAM_DECOMPRESS_BYTES / (1024 * 1024)
        );
    }
    if buf.len() > effective_max {
        buf.truncate(effective_max);
    }
    Ok(buf)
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
    list_all_archive_items_with_quotas(archive_path, ArchiveQuotas::default())
}

fn list_all_archive_items_with_quotas(
    archive_path: &Path,
    quotas: ArchiveQuotas,
) -> Result<Vec<FlatArchiveItem>> {
    let format = detect_archive_format(archive_path)
        .ok_or_else(|| anyhow!("不支持的压缩包格式: {}", archive_path.display()))?;

    match format {
        ArchiveFormat::Zip => {
            let file = File::open(archive_path)?;
            let mut zip = ZipArchive::new(BufReader::new(file))?;
            if zip.len() > quotas.max_entries {
                bail!(
                    "压缩包条目数量 ({}) 超过安全配额上限 ({})",
                    zip.len(),
                    quotas.max_entries
                );
            }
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
            let files = &reader.archive().files;
            if files.len() > quotas.max_entries {
                bail!(
                    "7z 归档条目数量 ({}) 超过安全配额上限 ({})",
                    files.len(),
                    quotas.max_entries
                );
            }
            let mut items = Vec::with_capacity(files.len());
            for entry in files {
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
        ArchiveFormat::Tar => list_tar_stream(
            QuotaReader::new(
                BufReader::new(File::open(archive_path)?),
                quotas.max_total_bytes,
            ),
            quotas.max_entries,
        ),
        ArchiveFormat::TarGz => {
            let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            list_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                quotas.max_entries,
            )
        }
        ArchiveFormat::TarZstd => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            list_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                quotas.max_entries,
            )
        }
        ArchiveFormat::TarXz => {
            let dec = XzStreamReader::open(archive_path)?;
            list_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                quotas.max_entries,
            )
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

fn list_tar_stream<R: Read>(reader: R, max_entries: usize) -> Result<Vec<FlatArchiveItem>> {
    let mut ar = tar::Archive::new(reader);
    let mut items = Vec::new();
    let mut seen_entries = 0usize;
    for entry in ar.entries()? {
        seen_entries += 1;
        if seen_entries > max_entries {
            bail!("TAR 归档条目数量超过安全配额上限 ({max_entries})");
        }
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
            if zip.len() > MAX_ARCHIVE_ENTRIES {
                bail!("压缩包条目数量超过安全配额上限 ({MAX_ARCHIVE_ENTRIES})");
            }
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                if normalize_inner_path(entry.name()) == target {
                    return read_bounded_preview_bytes(&mut entry, max_bytes);
                }
            }
            bail!("压缩包内未找到文件: {target}");
        }
        ArchiveFormat::SevenZ => {
            let file = File::open(archive_path)?;
            let mut reader =
                sevenz_rust2::ArchiveReader::new(file, sevenz_rust2::Password::empty())
                    .map_err(|e| anyhow!("打开 7z 失败: {e}"))?;
            if reader.archive().files.len() > MAX_ARCHIVE_ENTRIES {
                bail!("7z 归档条目数量超过安全配额上限 ({MAX_ARCHIVE_ENTRIES})");
            }
            let mut found: Option<Vec<u8>> = None;
            let mut sink = CountingQuotaSink::new(ArchiveQuotas::default());
            reader
                .for_each_entries(|entry, r| {
                    if found.is_none() && normalize_inner_path(entry.name()) == target {
                        let buf = read_bounded_preview_bytes(r, max_bytes).map_err(|e| {
                            io::Error::new(io::ErrorKind::FileTooLarge, e.to_string())
                        })?;
                        found = Some(buf);
                        return Ok(false);
                    }
                    // Consume non-matching solid stream bytes under strict quota.
                    sink.reset_entry();
                    io::copy(r, &mut sink)?;
                    Ok(true)
                })
                .map_err(|e| anyhow!("读取 7z 条目失败: {e}"))?;
            found.ok_or_else(|| anyhow!("7z 归档内未找到文件: {target}"))
        }
        ArchiveFormat::Tar => read_tar_entry_bytes(
            QuotaReader::new(
                BufReader::new(File::open(archive_path)?),
                MAX_EXTRACT_TOTAL_BYTES,
            ),
            &target,
            max_bytes,
        ),
        ArchiveFormat::TarGz => {
            let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            read_tar_entry_bytes(
                QuotaReader::new(dec, MAX_EXTRACT_TOTAL_BYTES),
                &target,
                max_bytes,
            )
        }
        ArchiveFormat::TarZstd => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            read_tar_entry_bytes(
                QuotaReader::new(dec, MAX_EXTRACT_TOTAL_BYTES),
                &target,
                max_bytes,
            )
        }
        ArchiveFormat::TarXz => {
            let dec = XzStreamReader::open(archive_path)?;
            read_tar_entry_bytes(
                QuotaReader::new(dec, MAX_EXTRACT_TOTAL_BYTES),
                &target,
                max_bytes,
            )
        }
        ArchiveFormat::GzipSingle => {
            let mut dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            read_bounded_preview_bytes(&mut dec, max_bytes)
        }
        ArchiveFormat::ZstdSingle => {
            let mut dec =
                zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            read_bounded_preview_bytes(&mut dec, max_bytes)
        }
        ArchiveFormat::XzSingle => {
            let mut dec = XzStreamReader::open(archive_path)?;
            read_bounded_preview_bytes(&mut dec, max_bytes)
        }
    }
}

fn read_tar_entry_bytes<R: Read>(reader: R, target: &str, max_bytes: usize) -> Result<Vec<u8>> {
    let mut ar = tar::Archive::new(reader);
    let mut seen_entries = 0usize;
    for entry in ar.entries()? {
        seen_entries += 1;
        if seen_entries > MAX_ARCHIVE_ENTRIES {
            bail!("TAR 归档条目数量超过安全配额上限 ({MAX_ARCHIVE_ENTRIES})");
        }
        let mut entry = entry?;
        let norm = normalize_inner_path(&entry.path()?.to_string_lossy());
        if norm == target {
            return read_bounded_preview_bytes(&mut entry, max_bytes);
        }
    }
    bail!("TAR 归档内未找到文件: {target}")
}

/// Extracts either selected `inner_prefixes` (empty = extract entire archive) into `dest_dir`.
/// Returns `(extracted_files, extracted_bytes)`.
pub fn extract_archive(
    archive_path: &Path,
    inner_prefixes: &[String],
    dest_dir: &Path,
) -> Result<(usize, u64)> {
    extract_archive_with_quotas(
        archive_path,
        inner_prefixes,
        dest_dir,
        ArchiveQuotas::default(),
    )
}

fn extract_archive_with_quotas(
    archive_path: &Path,
    inner_prefixes: &[String],
    dest_dir: &Path,
    quotas: ArchiveQuotas,
) -> Result<(usize, u64)> {
    let format = detect_archive_format(archive_path)
        .ok_or_else(|| anyhow!("不支持的压缩包格式: {}", archive_path.display()))?;
    ensure_no_symlink_ancestors(dest_dir, dest_dir)?;
    fs::create_dir_all(dest_dir)
        .with_context(|| format!("创建解压目标目录失败: {}", dest_dir.display()))?;
    ensure_no_symlink_ancestors(dest_dir, dest_dir)?;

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
            if zip.len() > quotas.max_entries {
                bail!(
                    "压缩包条目数量 ({}) 超过安全配额上限 ({})",
                    zip.len(),
                    quotas.max_entries
                );
            }
            let mut count = 0usize;
            let mut bytes = 0u64;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                if entry.is_symlink() {
                    continue;
                }
                if let Some(mode) = entry.unix_mode()
                    && (mode & 0o170000) == 0o120000
                {
                    continue;
                }
                let norm = normalize_inner_path(entry.name());
                if norm.is_empty() || !matches_filter(&norm) {
                    continue;
                }
                let Some(rel) = sanitize_extract_relpath(&norm) else {
                    continue;
                };
                let out_path = dest_dir.join(rel);
                ensure_no_symlink_ancestors(dest_dir, &out_path)?;
                if entry.is_dir() || entry.name().ends_with('/') {
                    fs::create_dir_all(&out_path)?;
                } else {
                    if let Some(p) = out_path.parent() {
                        fs::create_dir_all(p)?;
                    }
                    ensure_no_symlink_ancestors(dest_dir, &out_path)?;
                    let mut out = File::create(&out_path)?;
                    if let Err(err) =
                        copy_with_extract_quotas(&mut entry, &mut out, quotas, &mut bytes)
                    {
                        drop(out);
                        let _ = fs::remove_file(&out_path);
                        return Err(err.into());
                    }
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
            if reader.archive().files.len() > quotas.max_entries {
                bail!(
                    "7z 归档条目数量 ({}) 超过安全配额上限 ({})",
                    reader.archive().files.len(),
                    quotas.max_entries
                );
            }
            let mut count = 0usize;
            let mut bytes = 0u64;
            let mut seen_entries = 0usize;
            let mut skip_sink = CountingQuotaSink::new(quotas);
            reader
                .for_each_entries(|entry, r| {
                    seen_entries += 1;
                    if seen_entries > quotas.max_entries {
                        return Err(io::Error::new(
                            io::ErrorKind::FileTooLarge,
                            format!("7z 归档条目数量超过安全上限 ({})", quotas.max_entries),
                        )
                        .into());
                    }
                    let norm = normalize_inner_path(entry.name());
                    if norm.is_empty() || !matches_filter(&norm) {
                        skip_sink.reset_entry();
                        skip_sink.total_written = bytes;
                        io::copy(r, &mut skip_sink)?;
                        bytes = skip_sink.total_written;
                        return Ok(true);
                    }
                    let Some(rel) = sanitize_extract_relpath(&norm) else {
                        skip_sink.reset_entry();
                        skip_sink.total_written = bytes;
                        io::copy(r, &mut skip_sink)?;
                        bytes = skip_sink.total_written;
                        return Ok(true);
                    };
                    let out_path = dest_dir.join(rel);
                    ensure_no_symlink_ancestors(dest_dir, &out_path).map_err(|e| {
                        io::Error::new(io::ErrorKind::PermissionDenied, e.to_string())
                    })?;
                    if entry.is_directory() {
                        fs::create_dir_all(&out_path)?;
                    } else {
                        if let Some(p) = out_path.parent() {
                            fs::create_dir_all(p)?;
                        }
                        ensure_no_symlink_ancestors(dest_dir, &out_path).map_err(|e| {
                            io::Error::new(io::ErrorKind::PermissionDenied, e.to_string())
                        })?;
                        let mut out = File::create(&out_path)?;
                        if let Err(err) = copy_with_extract_quotas(r, &mut out, quotas, &mut bytes)
                        {
                            drop(out);
                            let _ = fs::remove_file(&out_path);
                            return Err(err.into());
                        }
                        count += 1;
                    }
                    Ok(true)
                })
                .map_err(|e| anyhow!("解压 7z 失败: {e}"))?;
            Ok((count, bytes))
        }
        ArchiveFormat::Tar => extract_tar_stream(
            QuotaReader::new(
                BufReader::new(File::open(archive_path)?),
                quotas.max_total_bytes,
            ),
            dest_dir,
            &matches_filter,
            quotas,
        ),
        ArchiveFormat::TarGz => {
            let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            extract_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                dest_dir,
                &matches_filter,
                quotas,
            )
        }
        ArchiveFormat::TarZstd => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            extract_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                dest_dir,
                &matches_filter,
                quotas,
            )
        }
        ArchiveFormat::TarXz => {
            let dec = XzStreamReader::open(archive_path)?;
            extract_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                dest_dir,
                &matches_filter,
                quotas,
            )
        }
        ArchiveFormat::GzipSingle | ArchiveFormat::ZstdSingle | ArchiveFormat::XzSingle => {
            let inner_name = single_stream_inner_name(archive_path);
            let rel = sanitize_extract_relpath(&inner_name)
                .ok_or_else(|| anyhow!("单流归档输出文件名不安全: {inner_name}"))?;
            let out_path = dest_dir.join(rel);
            ensure_no_symlink_ancestors(dest_dir, &out_path)?;
            if let Some(p) = out_path.parent() {
                fs::create_dir_all(p)?;
            }
            ensure_no_symlink_ancestors(dest_dir, &out_path)?;
            let mut out = File::create(&out_path)?;
            let mut cumulative = 0u64;
            let copy_res = match format {
                ArchiveFormat::GzipSingle => {
                    let mut dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
                    copy_with_extract_quotas(&mut dec, &mut out, quotas, &mut cumulative)
                }
                ArchiveFormat::ZstdSingle => {
                    let mut dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(
                        archive_path,
                    )?))?;
                    copy_with_extract_quotas(&mut dec, &mut out, quotas, &mut cumulative)
                }
                ArchiveFormat::XzSingle => {
                    let mut dec = XzStreamReader::open(archive_path)?;
                    copy_with_extract_quotas(&mut dec, &mut out, quotas, &mut cumulative)
                }
                _ => Ok(0),
            };
            match copy_res {
                Ok(copied) => Ok((1, copied)),
                Err(err) => {
                    drop(out);
                    let _ = fs::remove_file(&out_path);
                    Err(err.into())
                }
            }
        }
    }
}

fn extract_tar_stream<R: Read, F: Fn(&str) -> bool>(
    reader: R,
    dest_dir: &Path,
    matches_filter: &F,
    quotas: ArchiveQuotas,
) -> Result<(usize, u64)> {
    let mut ar = tar::Archive::new(reader);
    let mut count = 0usize;
    let mut bytes = 0u64;
    let mut seen_entries = 0usize;
    for entry in ar.entries()? {
        seen_entries += 1;
        if seen_entries > quotas.max_entries {
            bail!("TAR 归档条目数量超过安全配额上限 ({})", quotas.max_entries);
        }
        let mut entry = entry?;
        let etype = entry.header().entry_type();
        // Explicitly allow only regular files and directories; skip symlinks, hardlinks, FIFOs, and devices.
        if etype.is_symlink() || etype.is_hard_link() || (!etype.is_file() && !etype.is_dir()) {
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
        ensure_no_symlink_ancestors(dest_dir, &out_path)?;
        if etype.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(p) = out_path.parent() {
                fs::create_dir_all(p)?;
            }
            ensure_no_symlink_ancestors(dest_dir, &out_path)?;
            let mut out = File::create(&out_path)?;
            if let Err(err) = copy_with_extract_quotas(&mut entry, &mut out, quotas, &mut bytes) {
                drop(out);
                let _ = fs::remove_file(&out_path);
                return Err(err.into());
            }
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
        let meta = fs::symlink_metadata(src)
            .with_context(|| format!("读取打包源路径失败: {}", src.display()))?;
        if is_symlink_or_reparse(&meta) {
            continue;
        }
        if meta.is_dir() {
            collect_dir_recursive(src, &base_name, 0, &mut collected)?;
        } else if meta.is_file() {
            collected.push((base_name, src.clone(), false));
        }
    }
    Ok(collected)
}

fn collect_dir_recursive(
    dir: &Path,
    prefix: &str,
    depth: usize,
    out: &mut Vec<(String, PathBuf, bool)>,
) -> Result<()> {
    if depth > MAX_PACK_RECURSION_DEPTH {
        bail!(
            "打包目录嵌套层级超过安全上限 ({MAX_PACK_RECURSION_DEPTH}): {}",
            dir.display()
        );
    }
    out.push((prefix.to_string(), dir.to_path_buf(), true));
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        let meta = fs::symlink_metadata(&p)?;
        if is_symlink_or_reparse(&meta) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = format!("{prefix}/{name}");
        if meta.is_dir() {
            collect_dir_recursive(&p, &rel, depth + 1, out)?;
        } else if meta.is_file() {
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

/// Verifies archive integrity by decompressing every stream into a bounded counting sink
/// (`MAX_EXTRACT_TOTAL_BYTES` & `MAX_ARCHIVE_ENTRIES`) without buffering unbounded streams in RAM.
pub fn test_archive_integrity(archive_path: &Path) -> Result<IntegrityReport> {
    test_archive_integrity_with_quotas(archive_path, ArchiveQuotas::default())
}

fn test_archive_integrity_with_quotas(
    archive_path: &Path,
    quotas: ArchiveQuotas,
) -> Result<IntegrityReport> {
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
    let mut sink = CountingQuotaSink::new(quotas);

    match format {
        ArchiveFormat::Zip => {
            let file = File::open(archive_path)?;
            let mut zip = ZipArchive::new(BufReader::new(file))?;
            if zip.len() > quotas.max_entries {
                bail!(
                    "压缩包条目数量 ({}) 超过安全配额上限 ({})",
                    zip.len(),
                    quotas.max_entries
                );
            }
            report.total_entries = zip.len();
            for i in 0..zip.len() {
                match zip.by_index(i) {
                    Ok(mut entry) => {
                        let name = entry.name().to_string();
                        sink.reset_entry();
                        match io::copy(&mut entry, &mut sink) {
                            Ok(n) => {
                                report.ok_entries += 1;
                                report.total_uncompressed_bytes += n;
                            }
                            Err(err) if err.kind() == io::ErrorKind::FileTooLarge => {
                                bail!("{err}");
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
            if reader.archive().files.len() > quotas.max_entries {
                bail!(
                    "7z 归档条目数量 ({}) 超过安全配额上限 ({})",
                    reader.archive().files.len(),
                    quotas.max_entries
                );
            }
            report.total_entries = reader.archive().files.len();
            let mut quota_exceeded: Option<String> = None;
            let res = reader.for_each_entries(|entry, r| {
                let name = entry.name().to_string();
                sink.reset_entry();
                match io::copy(r, &mut sink) {
                    Ok(n) => {
                        report.ok_entries += 1;
                        report.total_uncompressed_bytes += n;
                    }
                    Err(err) if err.kind() == io::ErrorKind::FileTooLarge => {
                        quota_exceeded = Some(err.to_string());
                        return Err(err.into());
                    }
                    Err(err) => report.failed_entries.push((name, err.to_string())),
                }
                Ok(true)
            });
            if let Some(msg) = quota_exceeded {
                bail!("{msg}");
            }
            if let Err(err) = res {
                report
                    .failed_entries
                    .push(("<stream>".to_string(), err.to_string()));
            }
        }
        ArchiveFormat::Tar => test_tar_stream(
            QuotaReader::new(
                BufReader::new(File::open(archive_path)?),
                quotas.max_total_bytes,
            ),
            &mut sink,
            quotas.max_entries,
            &mut report,
        )?,
        ArchiveFormat::TarGz => {
            let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            test_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                &mut sink,
                quotas.max_entries,
                &mut report,
            )?;
        }
        ArchiveFormat::TarZstd => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            test_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                &mut sink,
                quotas.max_entries,
                &mut report,
            )?;
        }
        ArchiveFormat::TarXz => {
            let dec = XzStreamReader::open(archive_path)?;
            test_tar_stream(
                QuotaReader::new(dec, quotas.max_total_bytes),
                &mut sink,
                quotas.max_entries,
                &mut report,
            )?;
        }
        ArchiveFormat::GzipSingle => {
            report.total_entries = 1;
            let inner = single_stream_inner_name(archive_path);
            let mut dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
            sink.reset_entry();
            match io::copy(&mut dec, &mut sink) {
                Ok(n) => {
                    report.ok_entries = 1;
                    report.total_uncompressed_bytes = n;
                }
                Err(err) if err.kind() == io::ErrorKind::FileTooLarge => bail!("{err}"),
                Err(err) => report.failed_entries.push((inner, err.to_string())),
            }
        }
        ArchiveFormat::ZstdSingle => {
            report.total_entries = 1;
            let inner = single_stream_inner_name(archive_path);
            let mut dec =
                zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            sink.reset_entry();
            match io::copy(&mut dec, &mut sink) {
                Ok(n) => {
                    report.ok_entries = 1;
                    report.total_uncompressed_bytes = n;
                }
                Err(err) if err.kind() == io::ErrorKind::FileTooLarge => bail!("{err}"),
                Err(err) => report.failed_entries.push((inner, err.to_string())),
            }
        }
        ArchiveFormat::XzSingle => {
            report.total_entries = 1;
            let inner = single_stream_inner_name(archive_path);
            let mut dec = XzStreamReader::open(archive_path)?;
            sink.reset_entry();
            match io::copy(&mut dec, &mut sink) {
                Ok(n) => {
                    report.ok_entries = 1;
                    report.total_uncompressed_bytes = n;
                }
                Err(err) if err.kind() == io::ErrorKind::FileTooLarge => bail!("{err}"),
                Err(err) => report.failed_entries.push((inner, err.to_string())),
            }
        }
    }

    Ok(report)
}

fn test_tar_stream<R: Read>(
    reader: R,
    sink: &mut CountingQuotaSink,
    max_entries: usize,
    report: &mut IntegrityReport,
) -> Result<()> {
    let mut ar = tar::Archive::new(reader);
    let Ok(entries) = ar.entries() else {
        report
            .failed_entries
            .push(("<tar-header>".to_string(), "无法解析 TAR 头".to_string()));
        return Ok(());
    };
    for entry in entries {
        report.total_entries += 1;
        if report.total_entries > max_entries {
            bail!("TAR 归档条目数量超过安全配额上限 ({max_entries})");
        }
        match entry {
            Ok(mut e) => {
                let name = e
                    .path()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| "<unknown>".to_string());
                sink.reset_entry();
                match io::copy(&mut e, &mut *sink) {
                    Ok(n) => {
                        report.ok_entries += 1;
                        report.total_uncompressed_bytes += n;
                    }
                    Err(err) if err.kind() == io::ErrorKind::FileTooLarge => {
                        bail!("{err}");
                    }
                    Err(err) => report.failed_entries.push((name, err.to_string())),
                }
            }
            Err(err) if err.kind() == io::ErrorKind::FileTooLarge => {
                bail!("{err}");
            }
            Err(err) => report
                .failed_entries
                .push(("<tar-entry>".to_string(), err.to_string())),
        }
    }
    Ok(())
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

    fn create_test_dir_junction_or_symlink(link: &Path, target: &Path) -> bool {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            if std::os::windows::fs::symlink_dir(target, link).is_ok() {
                return true;
            }
            let sys_root = std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            let cmd_exe = sys_root.join("System32").join("cmd.exe");
            std::process::Command::new(cmd_exe)
                .creation_flags(CREATE_NO_WINDOW)
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .is_ok_and(|o| o.status.success())
        }
    }

    #[test]
    fn sanitize_relpath_blocks_ntfs_ads_reserved_devices_and_trailing_dots_spaces() {
        assert_eq!(
            sanitize_extract_relpath("docs/.gitignore"),
            Some(PathBuf::from("docs").join(".gitignore"))
        );
        for bad in [
            "file.exe:Zone.Identifier",
            "sub/payload.dll:$DATA",
            "C:escape.txt",
            "CON",
            "con.txt",
            "docs/PRN.log",
            "sub/aux",
            "NUL.tar.gz",
            "com1",
            "COM9.bin",
            "lpt1.txt",
            "LPT9",
            "trailing_dot.",
            "sub/trailing_space /file.txt",
            "null\0byte.txt",
            "ctrl\x07bell.txt",
        ] {
            assert!(
                sanitize_extract_relpath(bad).is_none(),
                "expected `{bad}` to be rejected by sanitize_extract_relpath"
            );
        }
    }

    #[test]
    fn streaming_xz_quotas_symlink_ancestor_guard_and_pack_loop_defense_work() {
        let root =
            std::env::temp_dir().join(format!("slufy_arch_hardening_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        // 1. Build a real `.tar.xz` and `.xz` archive via `lzma_rs::xz_compress` and test bounded
        // streaming list, preview read, integrity check, and quota enforcement.
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for idx in 0..4 {
                let payload = vec![b'A' + idx; 2048];
                let mut header = tar::Header::new_gnu();
                header.set_size(payload.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder
                    .append_data(&mut header, format!("sub/item_{idx}.txt"), &payload[..])
                    .unwrap();
            }
            // Also append a hardlink entry and confirm extraction skips it.
            let mut hl = tar::Header::new_gnu();
            hl.set_entry_type(tar::EntryType::Link);
            hl.set_size(0);
            hl.set_mode(0o644);
            hl.set_cksum();
            builder
                .append_link(&mut hl, "sub/hardlink_escape.txt", "sub/item_0.txt")
                .unwrap();
            builder.finish().unwrap();
        }
        let tar_xz_path = root.join("sample.tar.xz");
        {
            let mut cursor = io::Cursor::new(&tar_bytes);
            let mut out = File::create(&tar_xz_path).unwrap();
            lzma_rs::xz_compress(&mut cursor, &mut out).unwrap();
        }
        let single_xz_path = root.join("big.txt.xz");
        {
            let big_payload = vec![b'Z'; 16 * 1024];
            let mut cursor = io::Cursor::new(&big_payload);
            let mut out = File::create(&single_xz_path).unwrap();
            lzma_rs::xz_compress(&mut cursor, &mut out).unwrap();
        }

        // Bounded preview read on `.tar.xz` and `.xz` stops at `max_bytes`.
        let preview_tar_xz = read_archive_entry_bytes(&tar_xz_path, "sub/item_1.txt", 32).unwrap();
        assert_eq!(preview_tar_xz, vec![b'B'; 32]);
        let preview_xz = read_archive_entry_bytes(&single_xz_path, "big.txt", 48).unwrap();
        assert_eq!(preview_xz, vec![b'Z'; 48]);

        // Integrity check passes under default quotas, and rejects when quotas are exceeded.
        let ok_rep = test_archive_integrity(&tar_xz_path).unwrap();
        assert!(ok_rep.is_ok());
        assert_eq!(ok_rep.total_uncompressed_bytes, 4 * 2048);
        let ok_single = test_archive_integrity(&single_xz_path).unwrap();
        assert!(ok_single.is_ok());
        assert_eq!(ok_single.total_uncompressed_bytes, 16 * 1024);

        let tight_bytes = ArchiveQuotas {
            max_entries: 100,
            max_single_file_bytes: 4096,
            max_total_bytes: 4096,
        };
        assert!(list_all_archive_items_with_quotas(&tar_xz_path, tight_bytes).is_err());
        assert!(test_archive_integrity_with_quotas(&tar_xz_path, tight_bytes).is_err());
        assert!(test_archive_integrity_with_quotas(&single_xz_path, tight_bytes).is_err());
        assert!(
            extract_archive_with_quotas(&tar_xz_path, &[], &root.join("q_bytes"), tight_bytes)
                .is_err()
        );

        let tight_entries = ArchiveQuotas {
            max_entries: 2,
            max_single_file_bytes: 1024 * 1024,
            max_total_bytes: 1024 * 1024,
        };
        assert!(
            extract_archive_with_quotas(&tar_xz_path, &[], &root.join("q_entries"), tight_entries)
                .is_err()
        );

        // Normal extraction of `.tar.xz` extracts the 4 regular files and skips the hardlink.
        let clean_out = root.join("clean_out");
        let (ext_count, ext_bytes) = extract_archive(&tar_xz_path, &[], &clean_out).unwrap();
        assert_eq!(ext_count, 4);
        assert_eq!(ext_bytes, 4 * 2048);
        assert!(!clean_out.join("sub/hardlink_escape.txt").exists());

        // 2. Anti-symlink ancestor overwrite guard (`ensure_no_symlink_ancestors`).
        let outside_victim = root.join("outside_victim");
        fs::create_dir_all(&outside_victim).unwrap();
        let poisoned_dst = root.join("poisoned_dst");
        fs::create_dir_all(&poisoned_dst).unwrap();
        assert!(create_test_dir_junction_or_symlink(
            &poisoned_dst.join("sub"),
            &outside_victim
        ));
        assert!(extract_archive(&tar_xz_path, &[], &poisoned_dst).is_err());
        assert!(!outside_victim.join("item_0.txt").exists());

        // 3. Pack symlink loop & external exfiltration defense.
        let pack_src = root.join("pack_src");
        fs::create_dir_all(&pack_src).unwrap();
        fs::write(pack_src.join("legit.txt"), b"only_legit").unwrap();
        fs::write(outside_victim.join("secret.key"), b"PRIVATE_KEY").unwrap();
        // Create both a cyclic link to `pack_src` itself and an out-of-tree link to `outside_victim`.
        assert!(create_test_dir_junction_or_symlink(
            &pack_src.join("cycle_self"),
            &pack_src
        ));
        assert!(create_test_dir_junction_or_symlink(
            &pack_src.join("exfil_outside"),
            &outside_victim
        ));
        let loop_zip = root.join("safe_pack.zip");
        let (packed_items, _) = pack_files(
            std::slice::from_ref(&pack_src),
            &loop_zip,
            ArchiveFormat::Zip,
        )
        .unwrap();
        assert_eq!(packed_items, 2); // `pack_src/` directory + `pack_src/legit.txt`
        let listed = list_all_archive_items(&loop_zip).unwrap();
        assert!(listed.iter().all(|i| !i.path.contains("secret.key")));
        assert!(listed.iter().all(|i| !i.path.contains("cycle_self")));

        let _ = fs::remove_dir_all(&root);
    }
}
