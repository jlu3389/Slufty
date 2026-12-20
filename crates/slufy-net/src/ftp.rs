use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{IpAddr, SocketAddr, TcpStream},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use rustls_pki_types::ServerName;
use serde::{Deserialize, Serialize};
use slufy_vfs::{VfsEntry, VfsLocation, VirtualFileSystem};
use zeroize::Zeroizing;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtpProfile {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub use_tls: bool,
    pub passive_mode: bool,
    pub initial_dir: String,
}

impl FtpProfile {
    pub fn sample_profiles() -> Vec<Self> {
        vec![
            Self {
                id: "prod-cdn".to_string(),
                name: "发布镜像服务器 (FTPS)".to_string(),
                host: "files.example.org".to_string(),
                port: 21,
                username: "deploy".to_string(),
                use_tls: true,
                passive_mode: true,
                initial_dir: "/releases/slufy".to_string(),
            },
            Self {
                id: "nas-backup".to_string(),
                name: "本地 NAS 归档仓 (FTP)".to_string(),
                host: "192.0.2.20".to_string(),
                port: 2121,
                username: "archive".to_string(),
                use_tls: false,
                passive_mode: true,
                initial_dir: "/backups".to_string(),
            },
            Self {
                id: "public-mirror".to_string(),
                name: "匿名开源镜像站".to_string(),
                host: "ftp.example.net".to_string(),
                port: 21,
                username: "anonymous".to_string(),
                use_tls: true,
                passive_mode: true,
                initial_dir: "/pub".to_string(),
            },
        ]
    }

    pub fn display_name(&self, is_en: bool) -> &str {
        if !is_en {
            return &self.name;
        }
        match self.name.as_str() {
            "发布镜像服务器 (FTPS)" => "Release Mirror (FTPS)",
            "本地 NAS 归档仓 (FTP)" => "Local NAS Archive (FTP)",
            "匿名开源镜像站" => "Anonymous Open-Source Mirror",
            other => other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtpEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_label: String,
}

enum FtpStream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Read for FtpStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Tls(s) => s.read(buf),
        }
    }
}

impl Write for FtpStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            Self::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Tls(s) => s.flush(),
        }
    }
}

/// Validates that an FTP command argument contains no control-channel injection characters.
pub fn validate_ftp_token(label: &str, value: &str) -> Result<()> {
    if value.contains(['\r', '\n', '\0']) {
        bail!("FTP 参数 `{label}` 包含非法的换行或空字符，已拦截以防协议注入");
    }
    Ok(())
}

fn build_tls_client_config() -> Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    let native = rustls_native_certs::load_native_certs();
    for cert in native.certs {
        let _ = roots.add(cert);
    }
    if roots.is_empty() {
        bail!("未能从系统证书库加载可用根证书，无法建立安全 FTPS 连接");
    }
    // Use the pure-Rust/ring crypto provider already bundled in the workspace to avoid CMake/NASM
    // build requirements on Windows/macOS/Linux while supporting TLS 1.2 and TLS 1.3.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .context("初始化 TLS 协议版本失败")?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

/// Pure-Rust synchronous RFC 959 / RFC 4217 FTP & Explicit FTPS client.
/// Never silently downgrades to plaintext when `use_tls` is requested.
pub struct FtpClient {
    stream: BufReader<FtpStream>,
    peer_ip: IpAddr,
    timeout: Duration,
    tls_ctx: Option<(Arc<ClientConfig>, ServerName<'static>)>,
    pub current_dir: String,
}

impl FtpClient {
    pub fn connect(host: &str, port: u16, timeout: Duration) -> Result<Self> {
        Self::connect_with_tls(host, port, false, timeout)
    }

    pub fn connect_with_tls(
        host: &str,
        port: u16,
        use_tls: bool,
        timeout: Duration,
    ) -> Result<Self> {
        validate_ftp_token("host", host)?;
        let addr_str = format!("{host}:{port}");
        let tcp = TcpStream::connect(&addr_str)
            .with_context(|| format!("连接 FTP 服务器失败: {addr_str}"))?;
        let peer_ip = tcp.peer_addr().context("读取 FTP 对端地址失败")?.ip();
        tcp.set_read_timeout(Some(timeout))?;
        tcp.set_write_timeout(Some(timeout))?;

        let mut client = Self {
            stream: BufReader::new(FtpStream::Plain(tcp)),
            peer_ip,
            timeout,
            tls_ctx: None,
            current_dir: "/".to_string(),
        };
        let (code, msg) = client.read_response()?;
        if code != 220 {
            bail!("FTP 欢迎响应异常 ({code}): {msg}");
        }

        if use_tls {
            let (auth_code, auth_msg) = client.command("AUTH TLS")?;
            if auth_code != 234 {
                bail!(
                    "服务器拒绝显式 FTPS (AUTH TLS 返回 {auth_code}: {auth_msg})，已中止连接以避免明文降级"
                );
            }
            let tls_cfg = build_tls_client_config()?;
            let server_name = ServerName::try_from(host.to_string())
                .map_err(|_| anyhow!("无效的 TLS 服务器主机名: {host}"))?;

            let plain_tcp = match client.stream.into_inner() {
                FtpStream::Plain(s) => s,
                FtpStream::Tls(_) => bail!("连接已处于 TLS 状态"),
            };
            let mut conn = ClientConnection::new(tls_cfg.clone(), server_name.clone())
                .context("创建 TLS 客户端会话失败")?;
            let mut tcp_for_hs = plain_tcp;
            while conn.is_handshaking() {
                conn.complete_io(&mut tcp_for_hs)
                    .context("FTPS 控制通道 TLS 握手失败（已中止，拒绝明文回退）")?;
            }
            client.stream =
                BufReader::new(FtpStream::Tls(Box::new(StreamOwned::new(conn, tcp_for_hs))));
            client.tls_ctx = Some((tls_cfg, server_name));

            let (pbsz_code, pbsz_msg) = client.command("PBSZ 0")?;
            if pbsz_code != 200 {
                bail!("FTPS PBSZ 0 失败 ({pbsz_code}): {pbsz_msg}");
            }
            let (prot_code, prot_msg) = client.command("PROT P")?;
            if prot_code != 200 {
                bail!("FTPS PROT P 数据通道加密协商失败 ({prot_code}): {prot_msg}");
            }
        }

        Ok(client)
    }

    pub fn login(&mut self, user: &str, pass: &str) -> Result<()> {
        validate_ftp_token("username", user)?;
        validate_ftp_token("password", pass)?;
        let (code, msg) = self.command(&format!("USER {user}"))?;
        if code == 331 {
            let (pcode, pmsg) = self.command(&format!("PASS {pass}"))?;
            if pcode != 230 {
                bail!("FTP 认证失败 ({pcode}): {pmsg}");
            }
        } else if code != 230 {
            bail!("FTP 用户名被拒绝 ({code}): {msg}");
        }
        let _ = self.command("TYPE I");
        Ok(())
    }

    pub fn pwd(&mut self) -> Result<String> {
        let (code, msg) = self.command("PWD")?;
        if code != 257 {
            bail!("PWD 失败 ({code}): {msg}");
        }
        if let Some(start) = msg.find('"')
            && let Some(end) = msg[start + 1..].find('"')
        {
            self.current_dir = msg[start + 1..start + 1 + end].to_string();
        }
        Ok(self.current_dir.clone())
    }

    pub fn cwd(&mut self, dir: &str) -> Result<()> {
        validate_ftp_token("remote_dir", dir)?;
        let (code, msg) = self.command(&format!("CWD {dir}"))?;
        if code != 250 {
            bail!("切换远程目录失败 ({code}): {msg}");
        }
        self.current_dir = dir.to_string();
        Ok(())
    }

    fn open_data_stream(&self, addr: SocketAddr) -> Result<FtpStream> {
        let tcp = TcpStream::connect_timeout(&addr, self.timeout)
            .with_context(|| format!("连接 FTP 被动数据通道失败: {addr}"))?;
        tcp.set_read_timeout(Some(self.timeout))?;
        tcp.set_write_timeout(Some(self.timeout))?;
        if let Some((tls_cfg, server_name)) = &self.tls_ctx {
            let mut conn = ClientConnection::new(tls_cfg.clone(), server_name.clone())
                .context("创建 FTPS 数据通道 TLS 会话失败")?;
            let mut tcp_hs = tcp;
            while conn.is_handshaking() {
                conn.complete_io(&mut tcp_hs)
                    .context("FTPS 数据通道 TLS 握手失败")?;
            }
            Ok(FtpStream::Tls(Box::new(StreamOwned::new(conn, tcp_hs))))
        } else {
            Ok(FtpStream::Plain(tcp))
        }
    }

    pub fn list(&mut self, remote_dir: Option<&str>) -> Result<Vec<FtpEntry>> {
        if let Some(dir) = remote_dir
            && !dir.is_empty()
        {
            self.cwd(dir)?;
        }
        let data_addr = self.enter_pasv()?;
        let mut data_stream = self.open_data_stream(data_addr)?;
        let (code, msg) = self.command("LIST")?;
        if code != 150 && code != 125 {
            bail!("FTP LIST 失败 ({code}): {msg}");
        }
        let mut raw = String::new();
        data_stream.read_to_string(&mut raw)?;
        drop(data_stream);
        let _ = self.read_response();

        let entries = raw.lines().filter_map(parse_ftp_list_line).collect();
        Ok(entries)
    }

    pub fn retr_bytes(&mut self, remote_path: &str, resume_offset: u64) -> Result<Vec<u8>> {
        validate_ftp_token("remote_path", remote_path)?;
        let data_addr = self.enter_pasv()?;
        let mut data_stream = self.open_data_stream(data_addr)?;
        if resume_offset > 0 {
            let (rcode, rmsg) = self.command(&format!("REST {resume_offset}"))?;
            if rcode != 350 {
                bail!("服务器不支持断点续传 REST ({rcode}): {rmsg}");
            }
        }
        let (code, msg) = self.command(&format!("RETR {remote_path}"))?;
        if code != 150 && code != 125 {
            bail!("FTP RETR 失败 ({code}): {msg}");
        }
        let mut buf = Vec::new();
        data_stream.read_to_end(&mut buf)?;
        drop(data_stream);
        let _ = self.read_response();
        Ok(buf)
    }

    pub fn quit(mut self) {
        let _ = self.command("QUIT");
    }

    fn enter_pasv(&mut self) -> Result<SocketAddr> {
        let (code, msg) = self.command("PASV")?;
        if code != 227 {
            bail!("进入被动模式 PASV 失败 ({code}): {msg}");
        }
        let parsed = parse_pasv_endpoint(&msg)?;
        if parsed.port() == 0 {
            bail!("PASV 返回了无效端口 0");
        }
        // Pin data-channel host to the control connection peer IP to prevent
        // malicious servers from redirecting PASV connections to arbitrary internal hosts.
        Ok(SocketAddr::new(self.peer_ip, parsed.port()))
    }

    fn command(&mut self, cmd: &str) -> Result<(u16, String)> {
        validate_ftp_token("command", cmd)?;
        let writer = self.stream.get_mut();
        write!(writer, "{cmd}\r\n")?;
        writer.flush()?;
        self.read_response()
    }

    fn read_response(&mut self) -> Result<(u16, String)> {
        let mut line = String::new();
        let n = self.stream.read_line(&mut line)?;
        if n == 0 {
            return Err(anyhow!("FTP 控制连接意外断开"));
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        let code: u16 = trimmed
            .get(0..3)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| anyhow!("无法解析 FTP 状态码: {trimmed}"))?;
        let is_multiline = trimmed.as_bytes().get(3) == Some(&b'-');
        let mut full = trimmed.to_string();
        if is_multiline {
            let end_prefix = format!("{code} ");
            loop {
                let mut next = String::new();
                if self.stream.read_line(&mut next)? == 0 {
                    break;
                }
                let t = next.trim_end_matches(&['\r', '\n'][..]);
                full.push('\n');
                full.push_str(t);
                if t.starts_with(&end_prefix) {
                    break;
                }
            }
        }
        Ok((code, full))
    }
}

/// Parses a standard RFC 959 `227 Entering Passive Mode (h1,h2,h3,h4,p1,p2)` reply.
pub fn parse_pasv_endpoint(reply: &str) -> Result<SocketAddr> {
    let start = reply
        .find('(')
        .ok_or_else(|| anyhow!("PASV 响应缺少地址括号: {reply}"))?;
    let end = reply[start..]
        .find(')')
        .ok_or_else(|| anyhow!("PASV 响应括号未闭合: {reply}"))?;
    let nums: Vec<u8> = reply[start + 1..start + end]
        .split(',')
        .map(|s| s.trim().parse::<u8>())
        .collect::<std::result::Result<_, _>>()
        .context("PASV 字节解析失败")?;
    if nums.len() != 6 {
        bail!("PASV 字段数无效: {}", nums.len());
    }
    let ip = std::net::Ipv4Addr::new(nums[0], nums[1], nums[2], nums[3]);
    let port = (u16::from(nums[4]) << 8) | u16::from(nums[5]);
    Ok(SocketAddr::from((ip, port)))
}

/// Parses UNIX `ls -l` or RFC 3659 `MLSD` directory listing lines.
pub fn parse_ftp_list_line(line: &str) -> Option<FtpEntry> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with("total ") {
        return None;
    }

    // RFC 3659 MLSD format: `type=file;size=1234;modify=20260101120000; filename`
    if let Some((facts, name)) = trimmed.split_once("; ")
        && facts.contains('=')
    {
        let mut is_dir = false;
        let mut size = 0u64;
        let mut modified = String::new();
        for kv in facts.split(';') {
            if let Some((k, v)) = kv.split_once('=') {
                match k.to_ascii_lowercase().as_str() {
                    "type" => is_dir = v.eq_ignore_ascii_case("dir"),
                    "size" => size = v.parse().unwrap_or(0),
                    "modify" => modified = v.to_string(),
                    _ => {}
                }
            }
        }
        let name = name.trim();
        if name == "." || name == ".." || name.is_empty() {
            return None;
        }
        return Some(FtpEntry {
            name: name.to_string(),
            is_dir,
            size,
            modified_label: modified,
        });
    }

    // Standard UNIX `ls -l`: `drwxr-xr-x 2 user group 4096 Jan 10 12:34 dirname`
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() >= 9 {
        let perms = parts[0];
        let is_dir = perms.starts_with('d');
        let size = parts[4].parse::<u64>().unwrap_or(0);
        let modified_label = format!("{} {} {}", parts[5], parts[6], parts[7]);
        let name = parts[8..].join(" ");
        if name == "." || name == ".." {
            return None;
        }
        return Some(FtpEntry {
            name,
            is_dir,
            size,
            modified_label,
        });
    }

    None
}

/// VFS adapter exposing an FTP/FTPS profile over Slufy's unified `VirtualFileSystem` trait.
/// Password is held in a `Zeroizing<String>` buffer so RAM is wiped on drop.
pub struct FtpVfs {
    pub profile: FtpProfile,
    password: Zeroizing<String>,
    pub timeout: Duration,
}

impl FtpVfs {
    pub fn new(profile: FtpProfile, password: String) -> Self {
        Self {
            profile,
            password: Zeroizing::new(password),
            timeout: Duration::from_secs(10),
        }
    }
}

impl VirtualFileSystem for FtpVfs {
    fn scheme(&self) -> &'static str {
        if self.profile.use_tls { "ftps" } else { "ftp" }
    }

    fn is_writable(&self) -> bool {
        true
    }

    fn list_dir(&self, location: &VfsLocation) -> Result<Vec<VfsEntry>> {
        let remote_dir = match location {
            VfsLocation::RemoteFtp { remote_dir, .. } => remote_dir.as_str(),
            _ => self.profile.initial_dir.as_str(),
        };
        let mut client = FtpClient::connect_with_tls(
            &self.profile.host,
            self.profile.port,
            self.profile.use_tls,
            self.timeout,
        )?;
        client.login(&self.profile.username, &self.password)?;
        let entries = client.list(Some(remote_dir))?;
        client.quit();

        Ok(entries
            .into_iter()
            .map(|e| {
                let full = format!("{}/{}", remote_dir.trim_end_matches('/'), e.name);
                VfsEntry {
                    name: e.name,
                    inner_path: full.clone(),
                    full_path: PathBuf::from(full),
                    is_dir: e.is_dir,
                    size: e.size,
                    compressed_size: None,
                    modified_epoch: 0,
                    readonly: false,
                }
            })
            .collect())
    }

    fn read_bytes(
        &self,
        location: &VfsLocation,
        entry_name: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>> {
        let remote_dir = match location {
            VfsLocation::RemoteFtp { remote_dir, .. } => remote_dir.as_str(),
            _ => bail!("FtpVfs 仅支持 RemoteFtp 位置"),
        };
        let remote_path = format!("{}/{}", remote_dir.trim_end_matches('/'), entry_name);
        let mut client = FtpClient::connect_with_tls(
            &self.profile.host,
            self.profile.port,
            self.profile.use_tls,
            self.timeout,
        )?;
        client.login(&self.profile.username, &self.password)?;
        let mut bytes = client.retr_bytes(&remote_path, 0)?;
        client.quit();
        bytes.truncate(max_bytes);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
    };

    use super::*;

    #[test]
    fn parses_unix_and_mlsd_and_pasv_and_blocks_crlf_injection() {
        let u = parse_ftp_list_line("-rw-r--r-- 1 deploy staff 12345 Dec 18 10:00 release.zip")
            .unwrap();
        assert_eq!(u.name, "release.zip");
        assert!(!u.is_dir);
        assert_eq!(u.size, 12345);

        let m = parse_ftp_list_line("type=dir;modify=20261218; docs").unwrap();
        assert_eq!(m.name, "docs");
        assert!(m.is_dir);

        let addr = parse_pasv_endpoint("227 Entering Passive Mode (127,0,0,1,19,136)").unwrap();
        assert_eq!(addr.port(), 19 * 256 + 136);

        assert!(validate_ftp_token("user", "alice\r\nDELE important.txt").is_err());
        assert!(validate_ftp_token("path", "/pub\nQUIT").is_err());
        assert!(validate_ftp_token("path", "/pub/clean").is_ok());
    }

    #[test]
    fn refuses_plaintext_downgrade_when_tls_enabled_and_server_rejects_auth_tls() {
        let ctrl_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let ctrl_port = ctrl_listener.local_addr().unwrap().port();
        let saw_plaintext_cred = Arc::new(AtomicBool::new(false));
        let cred_flag = Arc::clone(&saw_plaintext_cred);

        let server = thread::spawn(move || {
            let (stream, _) = ctrl_listener.accept().unwrap();
            let mut writer = stream.try_clone().unwrap();
            let mut reader = BufReader::new(stream);
            let _ = write!(writer, "220 Plain-Only FTP Server\r\n");

            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                let cmd = line.trim();
                if cmd == "AUTH TLS" {
                    let _ = write!(writer, "502 TLS not supported\r\n");
                } else if cmd.starts_with("USER ") || cmd.starts_with("PASS ") {
                    cred_flag.store(true, Ordering::SeqCst);
                    let _ = write!(writer, "230 Ok\r\n");
                }
            }
        });

        let profile = FtpProfile {
            id: "tls-strict".to_string(),
            name: "Strict FTPS".to_string(),
            host: "127.0.0.1".to_string(),
            port: ctrl_port,
            username: "deploy".to_string(),
            use_tls: true,
            passive_mode: true,
            initial_dir: "/".to_string(),
        };
        let vfs = FtpVfs::new(profile, "never-sent-plaintext".to_string());
        let loc = VfsLocation::RemoteFtp {
            host: "127.0.0.1".to_string(),
            port: ctrl_port,
            remote_dir: "/".to_string(),
        };
        let res = vfs.list_dir(&loc);
        assert!(res.is_err());
        server.join().unwrap();
        assert!(
            !saw_plaintext_cred.load(Ordering::SeqCst),
            "must never transmit USER/PASS over plaintext when use_tls is true"
        );
    }

    #[test]
    fn ftp_client_and_vfs_roundtrip_against_local_mock_server() {
        let ctrl_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let ctrl_port = ctrl_listener.local_addr().unwrap().port();

        let server = thread::spawn(move || {
            let (stream, _) = ctrl_listener.accept().unwrap();
            let mut writer = stream.try_clone().unwrap();
            let mut reader = BufReader::new(stream);
            let _ = write!(writer, "220 Slufy Mock FTP Ready\r\n");

            let mut data_listener: Option<TcpListener> = None;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                let cmd = line.trim();
                if cmd.starts_with("USER ") {
                    let _ = write!(writer, "331 Password required\r\n");
                } else if cmd.starts_with("PASS ") {
                    let _ = write!(writer, "230 Logged in\r\n");
                } else if cmd.starts_with("TYPE ") {
                    let _ = write!(writer, "200 Type set\r\n");
                } else if cmd.starts_with("CWD ") {
                    let _ = write!(writer, "250 Directory changed\r\n");
                } else if cmd == "PASV" {
                    let dl = TcpListener::bind("127.0.0.1:0").unwrap();
                    let p = dl.local_addr().unwrap().port();
                    // Deliberately return a spoofed RFC 5737 IP to prove `enter_pasv`
                    // pins the data channel to the control peer IP (`127.0.0.1`).
                    let _ = write!(
                        writer,
                        "227 Entering Passive Mode (198,51,100,99,{},{})\r\n",
                        p >> 8,
                        p & 0xff
                    );
                    data_listener = Some(dl);
                } else if cmd == "LIST" {
                    let _ = write!(writer, "150 Opening data channel\r\n");
                    if let Some(dl) = data_listener.take() {
                        let (mut ds, _) = dl.accept().unwrap();
                        let _ = write!(
                            ds,
                            "drwxr-xr-x 2 root root 4096 Dec 18 10:00 builds\r\n-rw-r--r-- 1 root root 512 Dec 18 10:05 notes.txt\r\n"
                        );
                    }
                    let _ = write!(writer, "226 Transfer complete\r\n");
                } else if cmd == "QUIT" {
                    let _ = write!(writer, "221 Bye\r\n");
                    break;
                }
            }
        });

        let profile = FtpProfile {
            id: "test".to_string(),
            name: "Local Test".to_string(),
            host: "127.0.0.1".to_string(),
            port: ctrl_port,
            username: "tester".to_string(),
            use_tls: false,
            passive_mode: true,
            initial_dir: "/pub".to_string(),
        };
        let vfs = FtpVfs::new(profile, "mock-pass".to_string());
        let loc = VfsLocation::RemoteFtp {
            host: "127.0.0.1".to_string(),
            port: ctrl_port,
            remote_dir: "/pub".to_string(),
        };
        let entries = vfs.list_dir(&loc).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "builds");
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].name, "notes.txt");
        assert_eq!(entries[1].size, 512);

        server.join().unwrap();
    }
}
