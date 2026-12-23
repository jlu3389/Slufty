use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Instant, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};

const CHUNK_SIZE: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    Copy,
    Move,
    DeleteTrash,
    DeletePermanent,
}

impl TransferKind {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::Copy, false) => "复制",
            (Self::Copy, true) => "Copy",
            (Self::Move, false) => "移动",
            (Self::Move, true) => "Move",
            (Self::DeleteTrash, false) => {
                #[cfg(target_os = "macos")]
                {
                    "移入废纸篓"
                }
                #[cfg(not(target_os = "macos"))]
                {
                    "移入回收站"
                }
            }
            (Self::DeleteTrash, true) => "Move to Trash",
            (Self::DeletePermanent, false) => "永久删除",
            (Self::DeletePermanent, true) => "Delete Permanently",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    Overwrite,
    Skip,
    OverwriteIfNewer,
    AutoRename,
    Abort,
}

#[derive(Debug, Clone)]
pub struct ConflictRequest {
    pub src: PathBuf,
    pub dst: PathBuf,
    pub src_size: u64,
    pub dst_size: u64,
    pub src_modified_secs: i64,
    pub dst_modified_secs: i64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct ConflictReply {
    pub choice: ConflictChoice,
    pub apply_to_all: bool,
}

#[derive(Debug, Clone)]
pub struct TransferProgress {
    pub kind: TransferKind,
    pub total_items: usize,
    pub done_items: usize,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub bytes_per_sec: u64,
    pub current_file: String,
}

impl TransferProgress {
    pub fn fraction(&self) -> f32 {
        if self.total_bytes > 0 {
            (self.done_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        } else if self.total_items > 0 {
            (self.done_items as f64 / self.total_items as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone)]
pub struct TransferSummary {
    pub kind: TransferKind,
    pub completed_items: usize,
    pub skipped_items: usize,
    pub transferred_bytes: u64,
    pub cancelled: bool,
    pub errors: Vec<String>,
}

pub enum TransferEvent {
    Progress(TransferProgress),
    Conflict {
        req: ConflictRequest,
        reply_tx: mpsc::Sender<ConflictReply>,
    },
    Finished(TransferSummary),
}

pub struct TransferHandle {
    pub rx: mpsc::Receiver<TransferEvent>,
    cancel: Arc<AtomicBool>,
}

impl TransferHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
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

fn remove_non_recursive_entry(path: &Path, meta: &fs::Metadata) -> std::io::Result<()> {
    if is_symlink_or_reparse(meta) {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(_) => fs::remove_dir(path),
        }
    } else {
        fs::remove_file(path)
    }
}

/// Generates a non-colliding sibling path such as `notes (2).md` or `folder (2)`.
pub fn unique_copy_path(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "copy".to_string());

    let is_real_dir =
        fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_symlink_or_reparse(&m));
    let (stem, ext_dot) = if is_real_dir {
        (file_name, String::new())
    } else {
        match file_name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() && !e.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (file_name, String::new()),
        }
    };

    for idx in 2..=10_000usize {
        let candidate = parent.join(format!("{stem} ({idx}){ext_dot}"));
        if !candidate.exists() && candidate.symlink_metadata().is_err() {
            return candidate;
        }
    }
    parent.join(format!("{stem}_copy{ext_dot}"))
}

pub fn spawn_copy(sources: Vec<PathBuf>, dest_dir: PathBuf) -> TransferHandle {
    spawn_transfer(TransferKind::Copy, sources, Some(dest_dir))
}

pub fn spawn_move(sources: Vec<PathBuf>, dest_dir: PathBuf) -> TransferHandle {
    spawn_transfer(TransferKind::Move, sources, Some(dest_dir))
}

pub fn spawn_delete(sources: Vec<PathBuf>, permanent: bool) -> TransferHandle {
    let kind = if permanent {
        TransferKind::DeletePermanent
    } else {
        TransferKind::DeleteTrash
    };
    spawn_transfer(kind, sources, None)
}

fn spawn_transfer(
    kind: TransferKind,
    sources: Vec<PathBuf>,
    dest_dir: Option<PathBuf>,
) -> TransferHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = cancel.clone();

    thread::spawn(move || {
        let mut runner = TransferRunner {
            kind,
            tx,
            cancel: worker_cancel,
            started_at: Instant::now(),
            last_progress_emit: Instant::now(),
            total_items: 0,
            done_items: 0,
            skipped_items: 0,
            total_bytes: 0,
            done_bytes: 0,
            sticky_policy: None,
            errors: Vec::new(),
        };
        runner.run(sources, dest_dir);
    });

    TransferHandle { rx, cancel }
}

struct TransferRunner {
    kind: TransferKind,
    tx: mpsc::Sender<TransferEvent>,
    cancel: Arc<AtomicBool>,
    started_at: Instant,
    last_progress_emit: Instant,
    total_items: usize,
    done_items: usize,
    skipped_items: usize,
    total_bytes: u64,
    done_bytes: u64,
    sticky_policy: Option<ConflictChoice>,
    errors: Vec<String>,
}

impl TransferRunner {
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn emit_progress(&mut self, current_file: &str, force: bool) {
        if !force && self.last_progress_emit.elapsed().as_millis() < 35 {
            return;
        }
        self.last_progress_emit = Instant::now();
        let elapsed_secs = self.started_at.elapsed().as_secs_f64().max(0.001);
        let bytes_per_sec = (self.done_bytes as f64 / elapsed_secs) as u64;
        let _ = self.tx.send(TransferEvent::Progress(TransferProgress {
            kind: self.kind,
            total_items: self.total_items,
            done_items: self.done_items,
            total_bytes: self.total_bytes,
            done_bytes: self.done_bytes,
            bytes_per_sec,
            current_file: current_file.to_string(),
        }));
    }

    fn run(&mut self, sources: Vec<PathBuf>, dest_dir: Option<PathBuf>) {
        // Pre-scan sources for accurate byte & item counts.
        self.prescan(&sources);
        self.emit_progress("准备执行任务…", true);

        match self.kind {
            TransferKind::Copy | TransferKind::Move => {
                let Some(dest_dir) = dest_dir else {
                    self.errors.push("未指定目标目录".to_string());
                    self.finish();
                    return;
                };
                if !dest_dir.is_dir()
                    && let Err(err) = fs::create_dir_all(&dest_dir)
                {
                    self.errors
                        .push(format!("目标目录无法创建 ({}): {err}", dest_dir.display()));
                    self.finish();
                    return;
                }
                let is_move = self.kind == TransferKind::Move;
                for src in sources {
                    if self.is_cancelled() {
                        break;
                    }
                    if let Err(err) = self.transfer_top_item(&src, &dest_dir, is_move) {
                        self.errors.push(err.to_string());
                    }
                }
            }
            TransferKind::DeleteTrash => {
                for src in sources {
                    if self.is_cancelled() {
                        break;
                    }
                    let label = display_name(&src);
                    self.emit_progress(&label, true);
                    match slufy_platform::move_to_trash(std::slice::from_ref(&src)) {
                        Ok(()) => {
                            self.done_items += 1;
                            self.emit_progress(&label, true);
                        }
                        Err(err) => {
                            self.errors.push(err.to_string());
                        }
                    }
                }
            }
            TransferKind::DeletePermanent => {
                for src in sources {
                    if self.is_cancelled() {
                        break;
                    }
                    if let Err(err) = self.delete_permanent_recursive(&src) {
                        self.errors.push(err.to_string());
                    }
                }
            }
        }

        self.finish();
    }

    fn finish(&mut self) {
        let summary = TransferSummary {
            kind: self.kind,
            completed_items: self.done_items,
            skipped_items: self.skipped_items,
            transferred_bytes: self.done_bytes,
            cancelled: self.is_cancelled(),
            errors: std::mem::take(&mut self.errors),
        };
        let _ = self.tx.send(TransferEvent::Finished(summary));
    }

    fn prescan(&mut self, sources: &[PathBuf]) {
        if matches!(self.kind, TransferKind::DeleteTrash) {
            self.total_items = sources.len();
            self.total_bytes = 0;
            return;
        }
        let mut stack: Vec<PathBuf> = sources.to_vec();
        while let Some(path) = stack.pop() {
            if self.is_cancelled() {
                return;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            self.total_items += 1;
            if meta.is_dir() && !is_symlink_or_reparse(&meta) {
                if let Ok(rd) = fs::read_dir(&path) {
                    for entry in rd.flatten() {
                        stack.push(entry.path());
                    }
                }
            } else if !is_symlink_or_reparse(&meta) {
                self.total_bytes = self.total_bytes.saturating_add(meta.len());
            }
        }
    }

    fn transfer_top_item(&mut self, src: &Path, dest_dir: &Path, is_move: bool) -> Result<()> {
        let Some(name) = src.file_name() else {
            bail!("无法解析源文件名: {}", src.display());
        };
        let mut dst = dest_dir.join(name);

        let src_meta = fs::symlink_metadata(src)
            .with_context(|| format!("读取源路径失败: {}", src.display()))?;

        // Prevent copying/moving a directory into itself or any descendant directory.
        if src_meta.is_dir()
            && !is_symlink_or_reparse(&src_meta)
            && is_same_or_descendant(src, dest_dir)
        {
            bail!(
                "不能将目录 `{}` {}到其自身或子目录中",
                display_name(src),
                self.kind.label()
            );
        }

        // Same source & destination path (`Ctrl+C` + `Ctrl+V` in same directory):
        if paths_refer_to_same_entry(src, &dst) {
            if is_move {
                self.skipped_items += 1;
                return Ok(());
            }
            dst = unique_copy_path(&dst);
        }

        if is_move {
            self.move_entry(src, &dst)?;
        } else {
            self.copy_entry(src, &dst)?;
        }
        Ok(())
    }

    fn move_entry(&mut self, src: &Path, dst: &Path) -> Result<bool> {
        if self.is_cancelled() {
            return Ok(false);
        }
        let src_meta = fs::symlink_metadata(src)
            .with_context(|| format!("读取源路径失败: {}", src.display()))?;
        if is_symlink_or_reparse(&src_meta) {
            self.skipped_items += 1;
            return Ok(false);
        }
        let label = display_name(src);
        let dst_meta = fs::symlink_metadata(dst).ok();

        // Fast path: destination does not exist -> atomic same-volume `fs::rename`.
        if dst_meta.is_none() {
            self.emit_progress(&label, false);
            if fs::rename(src, dst).is_ok() {
                let (items, bytes) = count_subtree_items_and_bytes(dst);
                self.done_items += items.max(1);
                self.done_bytes = self.done_bytes.saturating_add(bytes);
                self.emit_progress(&label, true);
                return Ok(true);
            }
        }

        // Directory merge move ONLY when both source and destination are real directories (never follow dst symlinks).
        if src_meta.is_dir()
            && dst_meta
                .as_ref()
                .is_some_and(|m| m.is_dir() && !is_symlink_or_reparse(m))
        {
            let mut all_children_moved = true;
            let entries: Vec<PathBuf> = fs::read_dir(src)
                .with_context(|| format!("读取源目录失败: {}", src.display()))?
                .flatten()
                .map(|e| e.path())
                .collect();
            for child in entries {
                if self.is_cancelled() {
                    return Ok(false);
                }
                let Some(child_name) = child.file_name() else {
                    continue;
                };
                let child_dst = dst.join(child_name);
                if !self.move_entry(&child, &child_dst)? {
                    all_children_moved = false;
                }
            }
            if all_children_moved && !self.is_cancelled() {
                let _ = fs::remove_dir(src);
                self.done_items += 1;
                return Ok(true);
            }
            return Ok(false);
        }

        // Fallback (cross-volume or conflicting file): streaming copy then delete source ONLY if copied cleanly.
        let copied = self.copy_entry(src, dst)?;
        if copied && !self.is_cancelled() {
            if src_meta.is_dir() {
                fs::remove_dir_all(src)
                    .with_context(|| format!("移动后清理源目录失败: {}", src.display()))?;
            } else {
                fs::remove_file(src)
                    .with_context(|| format!("移动后清理源文件失败: {}", src.display()))?;
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn copy_entry(&mut self, src: &Path, dst: &Path) -> Result<bool> {
        if self.is_cancelled() {
            return Ok(false);
        }
        let src_meta = fs::symlink_metadata(src)
            .with_context(|| format!("读取源路径失败: {}", src.display()))?;
        if is_symlink_or_reparse(&src_meta) {
            self.skipped_items += 1;
            return Ok(false);
        }

        let dst_meta = fs::symlink_metadata(dst).ok();

        if src_meta.is_dir() {
            match dst_meta {
                None => {
                    fs::create_dir_all(dst)
                        .with_context(|| format!("创建目标目录失败: {}", dst.display()))?;
                }
                Some(ref dm) if dm.is_dir() && !is_symlink_or_reparse(dm) => {}
                Some(ref dm) => match self.resolve_conflict(src, dst, &src_meta, true)? {
                    ResolvedTarget::Proceed(target_path) => {
                        if target_path == dst {
                            remove_non_recursive_entry(dst, dm).with_context(|| {
                                format!("覆盖同名文件或符号链接为目录失败: {}", dst.display())
                            })?;
                        }
                        fs::create_dir_all(&target_path).with_context(|| {
                            format!("创建目标目录失败: {}", target_path.display())
                        })?;
                        self.done_items += 1;
                        return self.copy_dir_children(src, &target_path);
                    }
                    ResolvedTarget::Skip => {
                        self.skipped_items += 1;
                        return Ok(false);
                    }
                    ResolvedTarget::Abort => {
                        self.cancel.store(true, Ordering::Relaxed);
                        return Ok(false);
                    }
                },
            }
            self.done_items += 1;
            return self.copy_dir_children(src, dst);
        }

        let target_path = if dst_meta.is_some() {
            match self.resolve_conflict(src, dst, &src_meta, false)? {
                ResolvedTarget::Proceed(p) => p,
                ResolvedTarget::Skip => {
                    self.skipped_items += 1;
                    self.done_bytes = self.done_bytes.saturating_add(src_meta.len());
                    return Ok(false);
                }
                ResolvedTarget::Abort => {
                    self.cancel.store(true, Ordering::Relaxed);
                    return Ok(false);
                }
            }
        } else {
            dst.to_path_buf()
        };

        self.stream_copy_file(src, &target_path, &src_meta)
    }

    fn copy_dir_children(&mut self, src_dir: &Path, dst_dir: &Path) -> Result<bool> {
        let mut all_ok = true;
        let entries: Vec<PathBuf> = fs::read_dir(src_dir)
            .with_context(|| format!("读取源目录失败: {}", src_dir.display()))?
            .flatten()
            .map(|e| e.path())
            .collect();
        for child in entries {
            if self.is_cancelled() {
                return Ok(false);
            }
            let Some(child_name) = child.file_name() else {
                continue;
            };
            let child_dst = dst_dir.join(child_name);
            if !self.copy_entry(&child, &child_dst)? {
                all_ok = false;
            }
        }
        Ok(all_ok)
    }

    fn stream_copy_file(
        &mut self,
        src: &Path,
        dst: &Path,
        src_meta: &fs::Metadata,
    ) -> Result<bool> {
        let label = display_name(src);
        self.emit_progress(&label, false);

        if let Ok(dst_meta) = fs::symlink_metadata(dst) {
            if is_symlink_or_reparse(&dst_meta) {
                remove_non_recursive_entry(dst, &dst_meta)
                    .with_context(|| format!("覆盖前解除目标符号链接失败: {}", dst.display()))?;
            } else if dst_meta.is_dir() {
                bail!("目标路径是目录，无法用文件覆盖: {}", dst.display());
            }
        }

        let mut reader =
            File::open(src).with_context(|| format!("打开源文件失败: {}", src.display()))?;
        let mut writer =
            File::create(dst).with_context(|| format!("创建目标文件失败: {}", dst.display()))?;

        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            if self.is_cancelled() {
                drop(writer);
                let _ = fs::remove_file(dst);
                return Ok(false);
            }
            let n = reader
                .read(&mut buf)
                .with_context(|| format!("读取源文件失败: {}", src.display()))?;
            if n == 0 {
                break;
            }
            writer
                .write_all(&buf[..n])
                .with_context(|| format!("写入目标文件失败: {}", dst.display()))?;
            self.done_bytes = self.done_bytes.saturating_add(n as u64);
            self.emit_progress(&label, false);
        }

        if let Ok(mtime) = src_meta.modified() {
            let _ = writer.set_modified(mtime);
        }
        writer.flush()?;
        self.done_items += 1;
        self.emit_progress(&label, false);
        Ok(true)
    }

    fn delete_permanent_recursive(&mut self, path: &Path) -> Result<()> {
        if self.is_cancelled() {
            return Ok(());
        }
        let label = display_name(path);
        let meta = fs::symlink_metadata(path)
            .with_context(|| format!("读取待删除目标失败: {}", path.display()))?;
        if meta.is_dir() && !is_symlink_or_reparse(&meta) {
            let children: Vec<PathBuf> = fs::read_dir(path)
                .with_context(|| format!("遍历待删除目录失败: {}", path.display()))?
                .flatten()
                .map(|e| e.path())
                .collect();
            for child in children {
                if self.is_cancelled() {
                    return Ok(());
                }
                self.delete_permanent_recursive(&child)?;
            }
            if !self.is_cancelled() {
                fs::remove_dir(path)
                    .with_context(|| format!("删除目录失败: {}", path.display()))?;
                self.done_items += 1;
                self.emit_progress(&label, false);
            }
        } else {
            remove_non_recursive_entry(path, &meta)
                .with_context(|| format!("删除文件或链接失败: {}", path.display()))?;
            self.done_items += 1;
            if !is_symlink_or_reparse(&meta) {
                self.done_bytes = self.done_bytes.saturating_add(meta.len());
            }
            self.emit_progress(&label, false);
        }
        Ok(())
    }

    fn resolve_conflict(
        &mut self,
        src: &Path,
        dst: &Path,
        src_meta: &fs::Metadata,
        is_dir: bool,
    ) -> Result<ResolvedTarget> {
        let dst_meta = fs::symlink_metadata(dst).ok();
        let src_mtime = modified_epoch_secs(src_meta);
        let dst_mtime = dst_meta.as_ref().map_or(0, modified_epoch_secs);
        let dst_size = dst_meta.as_ref().map_or(0, |m| m.len());

        let choice = if let Some(sticky) = self.sticky_policy {
            sticky
        } else {
            let (reply_tx, reply_rx) = mpsc::channel();
            let req = ConflictRequest {
                src: src.to_path_buf(),
                dst: dst.to_path_buf(),
                src_size: src_meta.len(),
                dst_size,
                src_modified_secs: src_mtime,
                dst_modified_secs: dst_mtime,
                is_dir,
            };
            if self
                .tx
                .send(TransferEvent::Conflict { req, reply_tx })
                .is_err()
            {
                return Ok(ResolvedTarget::Abort);
            }
            match reply_rx.recv() {
                Ok(reply) => {
                    if reply.apply_to_all && reply.choice != ConflictChoice::Abort {
                        self.sticky_policy = Some(reply.choice);
                    }
                    reply.choice
                }
                Err(_) => ConflictChoice::Abort,
            }
        };

        Ok(match choice {
            ConflictChoice::Overwrite => ResolvedTarget::Proceed(dst.to_path_buf()),
            ConflictChoice::Skip => ResolvedTarget::Skip,
            ConflictChoice::OverwriteIfNewer => {
                if src_mtime > dst_mtime {
                    ResolvedTarget::Proceed(dst.to_path_buf())
                } else {
                    ResolvedTarget::Skip
                }
            }
            ConflictChoice::AutoRename => ResolvedTarget::Proceed(unique_copy_path(dst)),
            ConflictChoice::Abort => ResolvedTarget::Abort,
        })
    }
}

enum ResolvedTarget {
    Proceed(PathBuf),
    Skip,
    Abort,
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn modified_epoch_secs(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn is_same_or_descendant(src_dir: &Path, target_dir: &Path) -> bool {
    let src_canon = fs::canonicalize(src_dir).unwrap_or_else(|_| src_dir.to_path_buf());
    let dst_canon = fs::canonicalize(target_dir).unwrap_or_else(|_| target_dir.to_path_buf());
    dst_canon == src_canon || dst_canon.starts_with(&src_canon)
}

fn paths_refer_to_same_entry(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if fs::symlink_metadata(a).is_ok_and(|m| is_symlink_or_reparse(&m))
        || fs::symlink_metadata(b).is_ok_and(|m| is_symlink_or_reparse(&m))
    {
        return false;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn count_subtree_items_and_bytes(root: &Path) -> (usize, u64) {
    let mut items = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        items += 1;
        if meta.is_dir() && !is_symlink_or_reparse(&meta) {
            if let Ok(rd) = fs::read_dir(&p) {
                for entry in rd.flatten() {
                    stack.push(entry.path());
                }
            }
        } else if !is_symlink_or_reparse(&meta) {
            bytes = bytes.saturating_add(meta.len());
        }
    }
    (items, bytes)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    fn temp_workspace(tag: &str) -> PathBuf {
        let unique = format!(
            "slufy_ops_{}_{}_{}",
            tag,
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let p = std::env::temp_dir().join(unique);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn drain_with_policy(
        handle: TransferHandle,
        mut on_conflict: impl FnMut(&ConflictRequest) -> ConflictReply,
    ) -> TransferSummary {
        while let Ok(ev) = handle.rx.recv() {
            match ev {
                TransferEvent::Progress(_) => {}
                TransferEvent::Conflict { req, reply_tx } => {
                    let reply = on_conflict(&req);
                    let _ = reply_tx.send(reply);
                }
                TransferEvent::Finished(summary) => return summary,
            }
        }
        panic!("transfer channel closed before Finished")
    }

    #[test]
    fn copy_nested_directory_and_same_dir_autorename() {
        let root = temp_workspace("copy");
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        fs::create_dir_all(src_dir.join("folder/inner")).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();
        fs::write(src_dir.join("folder/inner/hello.txt"), b"hello slufy").unwrap();

        let summary = drain_with_policy(
            spawn_copy(vec![src_dir.join("folder")], dst_dir.clone()),
            |_| unreachable!("no conflict expected"),
        );
        assert!(summary.errors.is_empty());
        assert!(!summary.cancelled);
        assert_eq!(
            fs::read(dst_dir.join("folder/inner/hello.txt")).unwrap(),
            b"hello slufy"
        );

        // Copying a file into its own directory auto-generates `hello (2).txt`.
        let file = dst_dir.join("folder/inner/hello.txt");
        let dup_summary = drain_with_policy(
            spawn_copy(vec![file.clone()], file.parent().unwrap().to_path_buf()),
            |_| unreachable!("same-dir copy should auto-rename cleanly"),
        );
        assert!(dup_summary.errors.is_empty());
        assert!(dst_dir.join("folder/inner/hello (2).txt").is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn copy_conflict_policies_cover_skip_overwrite_newer_autorename_and_apply_all() {
        let root = temp_workspace("conflict");
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        fs::write(src_dir.join("a.txt"), b"new_a").unwrap();
        fs::write(src_dir.join("b.txt"), b"new_b").unwrap();
        fs::write(dst_dir.join("a.txt"), b"old_a").unwrap();
        fs::write(dst_dir.join("b.txt"), b"old_b").unwrap();

        // 1. Skip with apply_to_all -> asks only ONCE, preserves both dst files.
        let mut prompts = 0;
        let s1 = drain_with_policy(
            spawn_copy(
                vec![src_dir.join("a.txt"), src_dir.join("b.txt")],
                dst_dir.clone(),
            ),
            |_| {
                prompts += 1;
                ConflictReply {
                    choice: ConflictChoice::Skip,
                    apply_to_all: true,
                }
            },
        );
        assert_eq!(prompts, 1);
        assert_eq!(s1.skipped_items, 2);
        assert_eq!(fs::read(dst_dir.join("a.txt")).unwrap(), b"old_a");

        // 2. AutoRename creates `a (2).txt`.
        let s2 = drain_with_policy(
            spawn_copy(vec![src_dir.join("a.txt")], dst_dir.clone()),
            |_| ConflictReply {
                choice: ConflictChoice::AutoRename,
                apply_to_all: false,
            },
        );
        assert!(s2.errors.is_empty());
        assert_eq!(fs::read(dst_dir.join("a (2).txt")).unwrap(), b"new_a");

        // 3. OverwriteIfNewer overwrites only when src is strictly newer.
        let older_time = SystemTime::now() - Duration::from_secs(3600);
        File::options()
            .write(true)
            .open(dst_dir.join("a.txt"))
            .unwrap()
            .set_modified(older_time)
            .unwrap();
        let s3 = drain_with_policy(
            spawn_copy(vec![src_dir.join("a.txt")], dst_dir.clone()),
            |_| ConflictReply {
                choice: ConflictChoice::OverwriteIfNewer,
                apply_to_all: false,
            },
        );
        assert!(s3.errors.is_empty());
        assert_eq!(fs::read(dst_dir.join("a.txt")).unwrap(), b"new_a");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn move_and_permanent_delete_and_self_recursion_guard() {
        let root = temp_workspace("move_del");
        let src = root.join("alpha");
        let child = src.join("nested");
        let dst = root.join("beta");
        fs::create_dir_all(&child).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::write(child.join("doc.md"), b"content").unwrap();

        // Moving directory into its own child must be rejected safely!
        let bad = drain_with_policy(
            spawn_move(vec![src.clone()], child.clone()),
            |_| unreachable!(),
        );
        assert_eq!(bad.errors.len(), 1);
        assert!(src.is_dir());

        // Valid move removes source and places tree under dst.
        let ok = drain_with_policy(
            spawn_move(vec![src.clone()], dst.clone()),
            |_| unreachable!(),
        );
        assert!(ok.errors.is_empty());
        assert!(!src.exists());
        assert_eq!(
            fs::read(dst.join("alpha/nested/doc.md")).unwrap(),
            b"content"
        );

        // Permanent delete removes nested tree completely.
        let del = drain_with_policy(
            spawn_delete(vec![dst.join("alpha")], true),
            |_| unreachable!(),
        );
        assert!(del.errors.is_empty());
        assert!(!dst.join("alpha").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn pre_cancelled_copy_stops_cleanly_without_partial_output() {
        let root = temp_workspace("cancel");
        let src_file = root.join("payload.bin");
        let dst_dir = root.join("dst");
        fs::create_dir_all(&dst_dir).unwrap();
        fs::write(&src_file, vec![0xABu8; 512 * 1024]).unwrap();

        let handle = spawn_copy(vec![src_file], dst_dir.clone());
        handle.cancel();
        let summary = drain_with_policy(handle, |_| unreachable!());
        assert!(summary.cancelled);
        assert!(summary.errors.is_empty());
        // Either the file finished before the cancel flag was checked or was cleanly removed; never partial.
        let dst_file = dst_dir.join("payload.bin");
        if dst_file.exists() {
            assert_eq!(fs::metadata(&dst_file).unwrap().len(), 512 * 1024);
        }

        let _ = fs::remove_dir_all(&root);
    }

    fn create_test_dir_link(link: &Path, target: &Path) -> bool {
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
    fn symlink_and_junction_guards_skip_source_unlink_dest_and_delete_safely() {
        let root = temp_workspace("symlinks");
        let outside = root.join("outside_secret");
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let victim_file = outside.join("victim.txt");
        fs::write(&victim_file, b"DO_NOT_TOUCH").unwrap();
        fs::write(src_dir.join("safe.txt"), b"SAFE_PAYLOAD").unwrap();

        let src_link = src_dir.join("escape_link");
        assert!(create_test_dir_link(&src_link, &outside));

        // 1. Copying a tree with a symlink/junction must skip the link without exfiltrating `outside`.
        let copy_sum = drain_with_policy(
            spawn_copy(vec![src_dir.clone()], dst_dir.clone()),
            |_| unreachable!(),
        );
        assert!(copy_sum.errors.is_empty());
        assert!(copy_sum.skipped_items >= 1);
        assert!(dst_dir.join("src/safe.txt").is_file());
        assert!(fs::symlink_metadata(dst_dir.join("src/escape_link")).is_err());

        // 2. Overwriting a destination directory symlink/junction with a real directory must unlink
        // the symlink rather than merging into `outside`.
        let dst_trap = dst_dir.join("trap_folder");
        assert!(create_test_dir_link(&dst_trap, &outside));
        let clean_src = root.join("trap_folder");
        fs::create_dir_all(&clean_src).unwrap();
        fs::write(clean_src.join("fresh.txt"), b"NEW").unwrap();

        let overwrite_sum = drain_with_policy(spawn_copy(vec![clean_src], dst_dir.clone()), |_| {
            ConflictReply {
                choice: ConflictChoice::Overwrite,
                apply_to_all: false,
            }
        });
        assert!(overwrite_sum.errors.is_empty());
        assert!(!outside.join("fresh.txt").exists());
        assert_eq!(fs::read(&victim_file).unwrap(), b"DO_NOT_TOUCH");
        let trap_meta = fs::symlink_metadata(&dst_trap).unwrap();
        assert!(trap_meta.is_dir() && !is_symlink_or_reparse(&trap_meta));
        assert_eq!(fs::read(dst_trap.join("fresh.txt")).unwrap(), b"NEW");

        // 3. If a file symlink can be created, overwriting it with a file must unlink the symlink
        // rather than overwriting `victim.txt`.
        #[cfg(unix)]
        let file_link_ok =
            std::os::unix::fs::symlink(&victim_file, dst_dir.join("safe.txt")).is_ok();
        #[cfg(windows)]
        let file_link_ok = {
            let _ = fs::remove_file(dst_dir.join("safe.txt"));
            std::os::windows::fs::symlink_file(&victim_file, dst_dir.join("safe.txt")).is_ok()
        };
        if file_link_ok {
            let f_sum = drain_with_policy(
                spawn_copy(vec![src_dir.join("safe.txt")], dst_dir.clone()),
                |_| ConflictReply {
                    choice: ConflictChoice::Overwrite,
                    apply_to_all: false,
                },
            );
            assert!(f_sum.errors.is_empty());
            assert_eq!(fs::read(&victim_file).unwrap(), b"DO_NOT_TOUCH");
            let replaced_meta = fs::symlink_metadata(dst_dir.join("safe.txt")).unwrap();
            assert!(!is_symlink_or_reparse(&replaced_meta));
        }

        // 4. Permanent delete on a tree containing a directory junction/symlink must remove the link
        // cleanly (even on Windows) without deleting `outside/victim.txt`!
        let del_sum = drain_with_policy(
            spawn_delete(vec![src_dir.clone()], true),
            |_| unreachable!(),
        );
        assert!(
            del_sum.errors.is_empty(),
            "delete errors: {:?}",
            del_sum.errors
        );
        assert!(!src_dir.exists());
        assert_eq!(fs::read(&victim_file).unwrap(), b"DO_NOT_TOUCH");

        let _ = fs::remove_dir_all(&root);
    }
}
