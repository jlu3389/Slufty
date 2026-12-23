use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver},
    },
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};

/// Legacy default local loopback port identifier (retained for backward compatibility).
pub const DEFAULT_INSTANCE_IPC_PORT: u16 = 47_831;

/// Maximum accepted byte length for a single local IPC handoff payload.
pub const MAX_HANDOFF_BYTES: u64 = 4096;

const IPC_CONNECT_TIMEOUT: Duration = Duration::from_millis(400);
const IPC_IO_TIMEOUT: Duration = Duration::from_millis(400);
const IPC_TOKEN_HEX_LEN: usize = 64;

#[derive(Debug)]
pub enum InstanceAcquireResult {
    Primary(SingleInstanceGuard),
    HandedOffToPrimary,
}

/// Alias for `SingleInstanceGuard`.
pub type InstanceGuard = SingleInstanceGuard;

#[derive(Debug)]
pub struct SingleInstanceGuard {
    pub port: u16,
    lock_file: PathBuf,
    lock_contents: String,
    rx: Receiver<String>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl SingleInstanceGuard {
    /// Non-blocking poll for any authenticated `/O` directory handoff message from a secondary launch.
    pub fn poll_handoff_message(&self) -> Option<String> {
        self.rx.try_recv().ok()
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        // Only remove `lock_file` if it still belongs to this instance.
        if let Ok(existing) = fs::read_to_string(&self.lock_file)
            && existing.trim() == self.lock_contents.trim()
        {
            let _ = fs::remove_file(&self.lock_file);
        }
        // Wake blocking `listener.accept()` on loopback so the IPC worker exits promptly.
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(50));
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn fill_os_random_32(out: &mut [u8; 32]) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
        #[link(name = "bcrypt")]
        unsafe extern "system" {
            fn BCryptGenRandom(
                h_algorithm: *mut core::ffi::c_void,
                pb_buffer: *mut u8,
                cb_buffer: u32,
                dw_flags: u32,
            ) -> i32;
        }
        // SAFETY: `out` is a valid mutable 32-byte stack buffer and `h_algorithm` is null with
        // `BCRYPT_USE_SYSTEM_PREFERRED_RNG`.
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                out.as_mut_ptr(),
                out.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status != 0 {
            bail!("BCryptGenRandom 生成随机 IPC 密钥失败 (NTSTATUS {status:#x})");
        }
        Ok(())
    }

    #[cfg(unix)]
    {
        let mut f = fs::File::open("/dev/urandom").context("打开 /dev/urandom 失败")?;
        f.read_exact(out).context("读取 /dev/urandom 失败")?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(unix)))]
    {
        for (idx, b) in out.iter_mut().enumerate() {
            *b = (idx as u8).wrapping_mul(37).wrapping_add(11);
        }
        Ok(())
    }
}

fn generate_256bit_hex_token() -> Result<String> {
    static TOKEN_SEQ: AtomicU64 = AtomicU64::new(0);

    let mut entropy = [0u8; 32];
    fill_os_random_32(&mut entropy)?;

    let mut hasher = blake3::Hasher::new();
    hasher.update(&entropy);
    hasher.update(&std::process::id().to_le_bytes());
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    hasher.update(&nanos.to_le_bytes());
    let seq = TOKEN_SEQ.fetch_add(1, Ordering::Relaxed);
    hasher.update(&seq.to_le_bytes());
    let stack_addr = (&raw const entropy) as usize;
    hasher.update(&stack_addr.to_le_bytes());

    let digest = hasher.finalize();
    entropy.fill(0);
    Ok(digest.to_hex().to_string())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_valid_hex_token(s: &str) -> bool {
    s.len() == IPC_TOKEN_HEX_LEN && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_lockfile_contents(raw: &str) -> Option<(u16, String)> {
    let trimmed = raw.trim();
    let (port_str, token_str) = trimmed.split_once(':')?;
    let port: u16 = port_str.trim().parse().ok()?;
    let token = token_str.trim();
    if port == 0 || !is_valid_hex_token(token) {
        return None;
    }
    Some((port, token.to_string()))
}

fn write_lockfile_atomic(lock_file: &Path, contents: &str) -> Result<()> {
    static LOCK_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    if let Some(parent) = lock_file.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("创建单实例锁目录失败: {}", parent.display()))?;
    }
    let file_name = lock_file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("instance.lock");
    let seq = LOCK_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path =
        lock_file.with_file_name(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));

    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(&tmp_path)
        .with_context(|| format!("创建临时单实例锁文件失败: {}", tmp_path.display()))?;
    let res = (|| -> Result<()> {
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, lock_file)
            .with_context(|| format!("写入单实例锁文件失败: {}", lock_file.display()))?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    res
}

fn is_http_request_line(line: &str) -> bool {
    const HTTP_METHODS: &[&str] = &[
        "GET ", "POST ", "OPTIONS ", "PUT ", "HEAD ", "DELETE ", "PATCH ", "CONNECT ",
    ];
    let upper_prefix: String = line
        .chars()
        .take(12)
        .collect::<String>()
        .to_ascii_uppercase();
    HTTP_METHODS.iter().any(|m| upper_prefix.starts_with(m))
}

fn is_remote_unc_path(payload: &str) -> bool {
    let stripped = payload
        .strip_prefix("/L=")
        .or_else(|| payload.strip_prefix("/l="))
        .or_else(|| {
            payload
                .strip_prefix("/R=")
                .or_else(|| payload.strip_prefix("/r="))
        })
        .unwrap_or(payload)
        .trim()
        .trim_matches('"');

    if let Some(after_verbatim) = stripped.strip_prefix(r"\\?\") {
        let bytes = after_verbatim.as_bytes();
        // Allow verbatim local drive paths `\\?\C:\...` (or `\\?\C:`), reject `\\?\UNC\...` and others.
        let is_local_drive = bytes.len() >= 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes.len() == 2 || bytes[2] == b'\\' || bytes[2] == b'/');
        return !is_local_drive;
    }

    stripped.starts_with(r"\\") || stripped.starts_with("//")
}

fn validate_and_extract_ipc_frame(raw_line: &str, expected_token: &str) -> Option<String> {
    let trimmed = raw_line.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() || is_http_request_line(trimmed) {
        return None;
    }
    let rest = trimmed.strip_prefix("SLUFY_IPC_V2 ")?;
    let (recv_token, raw_payload) = rest.split_once(' ')?;
    if !constant_time_eq(recv_token.as_bytes(), expected_token.as_bytes()) {
        return None;
    }
    let clean_payload: String = raw_payload
        .chars()
        .filter(|c| !matches!(c, '\0' | '\r' | '\n'))
        .take(MAX_HANDOFF_BYTES as usize)
        .collect();
    let final_payload = clean_payload.trim().to_string();
    if final_payload.is_empty() || is_remote_unc_path(&final_payload) {
        return None;
    }
    Some(final_payload)
}

fn sanitize_outgoing_payload(payload: &str) -> String {
    let cleaned: String = payload
        .chars()
        .filter(|c| !matches!(c, '\0' | '\r' | '\n'))
        .take(MAX_HANDOFF_BYTES as usize)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "focus".to_string()
    } else {
        trimmed.to_string()
    }
}

fn try_handoff_to_existing_primary(port: u16, token: &str, payload: &str) -> bool {
    let outgoing = sanitize_outgoing_payload(payload);
    if is_remote_unc_path(&outgoing) {
        return false;
    }
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, IPC_CONNECT_TIMEOUT) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(IPC_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IPC_IO_TIMEOUT));

    let frame = format!("SLUFY_IPC_V2 {token} {outgoing}\n");
    if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }

    let mut ack_buf = Vec::with_capacity(128);
    let mut bounded = BufReader::new(stream.take((IPC_TOKEN_HEX_LEN as u64) + 64));
    if bounded.read_until(b'\n', &mut ack_buf).unwrap_or(0) == 0 {
        return false;
    }
    let ack_line = String::from_utf8_lossy(&ack_buf);
    let ack_trimmed = ack_line.trim_end_matches(['\r', '\n']);
    let Some(ack_token) = ack_trimmed.strip_prefix("SLUFY_ACK ") else {
        return false;
    };
    constant_time_eq(ack_token.as_bytes(), token.as_bytes())
}

fn spawn_ipc_acceptor(
    listener: TcpListener,
    expected_token: String,
    shutdown: Arc<AtomicBool>,
) -> (Receiver<String>, JoinHandle<()>) {
    let (tx, rx) = mpsc::sync_channel::<String>(64);
    let worker = thread::Builder::new()
        .name("slufy-single-instance-ipc".to_string())
        .spawn(move || {
            let _ = listener.set_nonblocking(false);
            while !shutdown.load(Ordering::SeqCst) {
                let Ok((mut stream, _peer)) = listener.accept() else {
                    if shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(10));
                    continue;
                };
                if shutdown.load(Ordering::SeqCst) {
                    break;
                }
                let _ = stream.set_read_timeout(Some(IPC_IO_TIMEOUT));
                let _ = stream.set_write_timeout(Some(IPC_IO_TIMEOUT));

                let mut raw_buf = Vec::with_capacity(256);
                let max_frame_bytes = MAX_HANDOFF_BYTES + (IPC_TOKEN_HEX_LEN as u64) + 64;
                let read_ok = {
                    let mut reader = BufReader::new((&mut stream).take(max_frame_bytes));
                    reader.read_until(b'\n', &mut raw_buf).unwrap_or(0) > 0
                };
                if !read_ok {
                    continue;
                }
                let line = String::from_utf8_lossy(&raw_buf);
                if let Some(valid_payload) = validate_and_extract_ipc_frame(&line, &expected_token)
                {
                    // Enqueue BEFORE sending `SLUFY_ACK` so `poll_handoff_message()` observes
                    // the handoff deterministically immediately after the client receives ACK.
                    let _ = tx.try_send(valid_payload);
                    let ack = format!("SLUFY_ACK {expected_token}\n");
                    let _ = stream.write_all(ack.as_bytes());
                    let _ = stream.flush();
                }
            }
        })
        .expect("spawn slufy single-instance ipc thread");
    (rx, worker)
}

/// Acquires an authenticated single-instance lock via `lock_file` (`0o600` on Unix)
/// bound to an ephemeral `127.0.0.1:0` port, or hands `payload` off to a verified
/// live primary instance that proves knowledge of the 256-bit lockfile secret.
///
/// Resilient against port-squatting DoS: if `lock_file` is stale or the listening
/// process fails to return a matching `SLUFY_ACK <token>`, this process overwrites
/// the stale lockfile and becomes `Primary`.
pub fn try_acquire_or_handoff_authenticated(
    lock_file: &Path,
    payload: &str,
) -> Result<InstanceAcquireResult> {
    if let Ok(existing) = fs::read_to_string(lock_file)
        && let Some((port, token)) = parse_lockfile_contents(&existing)
        && try_handoff_to_existing_primary(port, &token, payload)
    {
        return Ok(InstanceAcquireResult::HandedOffToPrimary);
    }

    let listener = TcpListener::bind(("127.0.0.1", 0)).context("绑定本地随机单实例监听端口失败")?;
    let actual_port = listener.local_addr()?.port();
    let token = generate_256bit_hex_token()?;
    let lock_contents = format!("{actual_port}:{token}\n");
    write_lockfile_atomic(lock_file, &lock_contents)?;

    let shutdown = Arc::new(AtomicBool::new(false));
    let (rx, worker) = spawn_ipc_acceptor(listener, token, Arc::clone(&shutdown));

    Ok(InstanceAcquireResult::Primary(SingleInstanceGuard {
        port: actual_port,
        lock_file: lock_file.to_path_buf(),
        lock_contents,
        rx,
        shutdown,
        worker: Some(worker),
    }))
}

/// Backward-compatible wrapper delegating to `try_acquire_or_handoff_authenticated`
/// using a user-private temporary lockfile keyed by `port`.
pub fn try_acquire_or_handoff(port: u16, payload: &str) -> Result<InstanceAcquireResult> {
    let lock_file = std::env::temp_dir()
        .join("slufy")
        .join(format!("instance-{port}.lock"));
    try_acquire_or_handoff_authenticated(&lock_file, payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authenticated_ipc_roundtrip_oversize_cap_and_cleanup() {
        let dir = std::env::temp_dir().join(format!("slufy_ipc_auth_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lock_file = dir.join("instance.lock");

        let guard = match try_acquire_or_handoff_authenticated(&lock_file, "init").unwrap() {
            InstanceAcquireResult::Primary(g) => g,
            InstanceAcquireResult::HandedOffToPrimary => panic!("expected primary"),
        };
        assert!(lock_file.is_file());

        let second =
            try_acquire_or_handoff_authenticated(&lock_file, r"/L=C:\Workspace\SampleProject")
                .unwrap();
        assert!(matches!(second, InstanceAcquireResult::HandedOffToPrimary));

        let received = guard.poll_handoff_message();
        assert_eq!(received.as_deref(), Some(r"/L=C:\Workspace\SampleProject"));

        // Verbatim local drive path `\\?\C:\...` is permitted.
        let verbatim =
            try_acquire_or_handoff_authenticated(&lock_file, r"\\?\C:\Workspace\LocalDrive")
                .unwrap();
        assert!(matches!(
            verbatim,
            InstanceAcquireResult::HandedOffToPrimary
        ));
        assert_eq!(
            guard.poll_handoff_message().as_deref(),
            Some(r"\\?\C:\Workspace\LocalDrive")
        );

        // Oversized payload is safely truncated to `MAX_HANDOFF_BYTES`.
        let oversized = "A".repeat((MAX_HANDOFF_BYTES as usize) + 512);
        let third = try_acquire_or_handoff_authenticated(&lock_file, &oversized).unwrap();
        assert!(matches!(third, InstanceAcquireResult::HandedOffToPrimary));
        let capped = guard.poll_handoff_message().unwrap();
        assert_eq!(capped.len(), MAX_HANDOFF_BYTES as usize);

        drop(guard);
        assert!(!lock_file.exists(), "lock_file must be cleaned up on drop");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn authenticated_ipc_resists_port_squatter_and_rejects_http_wrong_token_and_unc() {
        let dir =
            std::env::temp_dir().join(format!("slufy_ipc_squatter_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lock_file = dir.join("instance.lock");

        // 1. Simulate a rogue port squatter that replies with a forged ACK token.
        let squatter = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let squatter_port = squatter.local_addr().unwrap().port();
        let fake_token = "a".repeat(64);
        fs::write(&lock_file, format!("{squatter_port}:{fake_token}\n")).unwrap();

        let squatter_thread = thread::spawn(move || {
            if let Ok((mut s, _)) = squatter.accept() {
                let mut buf = [0u8; 256];
                let _ = s.read(&mut buf);
                let _ = s.write_all(
                    b"SLUFY_ACK 0000000000000000000000000000000000000000000000000000000000000000\n",
                );
                let _ = s.flush();
            }
        });

        // Secondary MUST NOT exit/handoff to the rogue squatter; it must take over as Primary!
        let guard = match try_acquire_or_handoff_authenticated(&lock_file, "focus").unwrap() {
            InstanceAcquireResult::Primary(g) => g,
            InstanceAcquireResult::HandedOffToPrimary => {
                panic!("must not hand off to unauthenticated port squatter")
            }
        };
        squatter_thread.join().unwrap();
        assert_ne!(guard.port, squatter_port);

        // 2. Attack primary's live port with cross-origin HTTP POST, wrong token, and remote UNC paths.
        let addr = SocketAddr::from(([127, 0, 0, 1], guard.port));
        let (_, real_token) =
            parse_lockfile_contents(&fs::read_to_string(&lock_file).unwrap()).unwrap();

        for attack in [
            "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\nC:\\Evil\n".to_string(),
            "GET /?p=C:\\Evil HTTP/1.1\n".to_string(),
            format!("SLUFY_IPC_V2 {} C:\\Evil\n", "f".repeat(64)),
            format!("SLUFY_IPC_V2 {real_token} \\\\attacker.example\\smb\\leak\n"),
            format!("SLUFY_IPC_V2 {real_token} /L=\\\\attacker.example\\share\n"),
            format!("SLUFY_IPC_V2 {real_token} \\\\?\\UNC\\attacker.example\\share\n"),
            format!("SLUFY_IPC_V2 {real_token} //attacker.example/share\n"),
        ] {
            let mut s = TcpStream::connect_timeout(&addr, IPC_CONNECT_TIMEOUT).unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(150)));
            s.write_all(attack.as_bytes()).unwrap();
            s.flush().unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            assert!(
                !resp.starts_with("SLUFY_ACK"),
                "attack frame must not receive SLUFY_ACK: {attack}"
            );
        }

        // None of the malicious frames may reach the application handoff queue!
        assert_eq!(guard.poll_handoff_message(), None);

        drop(guard);
        let _ = fs::remove_dir_all(&dir);
    }
}
