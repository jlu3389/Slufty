#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueJobKind {
    LocalCopy,
    LocalMove,
    FtpDownload,
    FtpUpload,
    ArchivePack,
    ArchiveUnpack,
}

impl QueueJobKind {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::LocalCopy, false) => "本地复制",
            (Self::LocalCopy, true) => "Local Copy",
            (Self::LocalMove, false) => "本地移动",
            (Self::LocalMove, true) => "Local Move",
            (Self::FtpDownload, false) => "FTP 下载",
            (Self::FtpDownload, true) => "FTP Download",
            (Self::FtpUpload, false) => "FTP 上传",
            (Self::FtpUpload, true) => "FTP Upload",
            (Self::ArchivePack, false) => "打包归档",
            (Self::ArchivePack, true) => "Pack Archive",
            (Self::ArchiveUnpack, false) => "解压归档",
            (Self::ArchiveUnpack, true) => "Unpack Archive",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueJobStatus {
    Pending,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl QueueJobStatus {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::Pending, false) => "排队等待",
            (Self::Pending, true) => "Pending",
            (Self::Running, false) => "传输中",
            (Self::Running, true) => "Running",
            (Self::Paused, false) => "已暂停",
            (Self::Paused, true) => "Paused",
            (Self::Completed, false) => "已完成",
            (Self::Completed, true) => "Completed",
            (Self::Failed, false) => "失败",
            (Self::Failed, true) => "Failed",
            (Self::Cancelled, false) => "已取消",
            (Self::Cancelled, true) => "Cancelled",
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueJob {
    pub id: u64,
    pub kind: QueueJobKind,
    pub title: String,
    pub source: String,
    pub destination: String,
    pub status: QueueJobStatus,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub resume_offset: u64,
    pub speed_bps: u64,
}

impl QueueJob {
    pub fn progress_fraction(&self) -> f32 {
        if self.total_bytes == 0 {
            if self.status == QueueJobStatus::Completed {
                1.0
            } else {
                0.0
            }
        } else {
            (self.done_bytes as f32 / self.total_bytes as f32).clamp(0.0, 1.0)
        }
    }

    pub fn display_title(&self, is_en: bool) -> &str {
        if is_en && self.title == "design_raw_renders (128 个文件)" {
            "design_raw_renders (128 files)"
        } else {
            &self.title
        }
    }
}

#[derive(Debug, Clone)]
pub struct TransferQueueManager {
    next_id: u64,
    pub speed_limit_kbps: Option<u64>,
    pub jobs: Vec<QueueJob>,
}

impl Default for TransferQueueManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TransferQueueManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            speed_limit_kbps: None,
            jobs: Vec::new(),
        }
    }

    pub fn enqueue(
        &mut self,
        kind: QueueJobKind,
        title: String,
        source: String,
        destination: String,
        total_bytes: u64,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.push(QueueJob {
            id,
            kind,
            title,
            source,
            destination,
            status: QueueJobStatus::Pending,
            done_bytes: 0,
            total_bytes,
            resume_offset: 0,
            speed_bps: 0,
        });
        id
    }

    pub fn toggle_pause(&mut self, job_id: u64) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == job_id) {
            job.status = match job.status {
                QueueJobStatus::Running | QueueJobStatus::Pending => {
                    job.resume_offset = job.done_bytes;
                    QueueJobStatus::Paused
                }
                QueueJobStatus::Paused => QueueJobStatus::Running,
                other => other,
            };
        }
    }

    pub fn cancel(&mut self, job_id: u64) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == job_id)
            && !matches!(
                job.status,
                QueueJobStatus::Completed | QueueJobStatus::Cancelled
            )
        {
            job.status = QueueJobStatus::Cancelled;
            job.speed_bps = 0;
        }
    }

    pub fn clear_finished(&mut self) {
        self.jobs.retain(|j| {
            !matches!(
                j.status,
                QueueJobStatus::Completed | QueueJobStatus::Cancelled | QueueJobStatus::Failed
            )
        });
    }

    pub fn move_up(&mut self, job_id: u64) {
        if let Some(idx) = self.jobs.iter().position(|j| j.id == job_id)
            && idx > 0
        {
            self.jobs.swap(idx, idx - 1);
        }
    }

    pub fn sample_demo_queue() -> Self {
        let mut mgr = Self::new();
        mgr.speed_limit_kbps = Some(20_480);
        let j1 = mgr.enqueue(
            QueueJobKind::FtpDownload,
            "slufy-v0.1.0-windows-x64.tar.zst".to_string(),
            "ftps://files.example.org/releases/slufy-v0.1.0-windows-x64.tar.zst".to_string(),
            "~/Downloads/slufy-v0.1.0-windows-x64.tar.zst".to_string(),
            268_435_456,
        );
        if let Some(job) = mgr.jobs.iter_mut().find(|j| j.id == j1) {
            job.status = QueueJobStatus::Running;
            job.done_bytes = 182_536_110;
            job.resume_offset = 64_000_000;
            job.speed_bps = 18_874_368;
        }
        let j2 = mgr.enqueue(
            QueueJobKind::LocalCopy,
            "design_raw_renders (128 个文件)".to_string(),
            "~/Assets/Renders".to_string(),
            "~/Backups/Renders".to_string(),
            1_073_741_824,
        );
        if let Some(job) = mgr.jobs.iter_mut().find(|j| j.id == j2) {
            job.status = QueueJobStatus::Paused;
            job.done_bytes = 429_496_730;
            job.resume_offset = 429_496_730;
        }
        mgr.enqueue(
            QueueJobKind::ArchivePack,
            "workspace_snapshot.7z".to_string(),
            "~/Projects/Slufy".to_string(),
            "~/Archives/workspace_snapshot.7z".to_string(),
            125_829_120,
        );
        let j4 = mgr.enqueue(
            QueueJobKind::FtpUpload,
            "checksums.b3".to_string(),
            "~/Projects/Slufy/checksums.b3".to_string(),
            "ftps://files.example.org/releases/checksums.b3".to_string(),
            16_384,
        );
        if let Some(job) = mgr.jobs.iter_mut().find(|j| j.id == j4) {
            job.status = QueueJobStatus::Completed;
            job.done_bytes = 16_384;
        }
        mgr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_pause_resume_reorder_and_clear() {
        let mut q = TransferQueueManager::new();
        let a = q.enqueue(
            QueueJobKind::FtpDownload,
            "a.zip".to_string(),
            "ftp://a".to_string(),
            "a.zip".to_string(),
            1000,
        );
        let b = q.enqueue(
            QueueJobKind::LocalCopy,
            "b.zip".to_string(),
            "src".to_string(),
            "dst".to_string(),
            2000,
        );
        q.jobs[0].status = QueueJobStatus::Running;
        q.jobs[0].done_bytes = 400;
        q.toggle_pause(a);
        assert_eq!(q.jobs[0].status, QueueJobStatus::Paused);
        assert_eq!(q.jobs[0].resume_offset, 400);

        q.move_up(b);
        assert_eq!(q.jobs[0].id, b);

        q.cancel(b);
        q.clear_finished();
        assert_eq!(q.jobs.len(), 1);
        assert_eq!(q.jobs[0].id, a);
    }
}
