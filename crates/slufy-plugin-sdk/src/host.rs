use std::{
    fs::{self, File},
    io::{BufReader, Read},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use crate::abi::{
    PluginKind, SLUFY_ABI_VERSION, SlufyPluginHeader, WdxFieldValue, WlxSharedFrameHeader,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginOrigin {
    BuiltinRust,
    DynamicNative,
}

impl PluginOrigin {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::BuiltinRust, false) => "内置 Rust 模块",
            (Self::BuiltinRust, true) => "Built-in Rust Module",
            (Self::DynamicNative, false) => "外部动态库 (C ABI)",
            (Self::DynamicNative, true) => "Dynamic Library (C ABI)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PluginDescriptor {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub kind: PluginKind,
    pub origin: PluginOrigin,
    pub abi_version: u32,
    pub enabled: bool,
    pub description: String,
    pub library_path: Option<PathBuf>,
}

impl PluginDescriptor {
    pub fn display_name(&self, is_en: bool) -> &str {
        if !is_en {
            return &self.name;
        }
        match self.id.as_str() {
            "slufy.wdx.code_metrics" => "Code & Media Metadata Fields (WDX)",
            "slufy.wcx.rust_archives" => "Pure-Rust Archive Packer Engine (WCX)",
            "slufy.wfx.remote_ftp" => "FTP / FTPS Remote Virtual FS (WFX)",
            "slufy.wlx.shm_texture" => "Shared-Memory Texture Viewer Bridge (WLX)",
            _ => &self.name,
        }
    }

    pub fn display_description(&self, is_en: bool) -> String {
        if !is_en {
            return self.description.clone();
        }
        match self.id.as_str() {
            "slufy.wdx.code_metrics" => {
                "Provides line counts, encoding hints, and file categories for custom columns & search".to_string()
            }
            "slufy.wcx.rust_archives" => {
                "Native virtual browsing & packing for ZIP (AES), 7z, TAR, GZIP, Zstd, and XZ"
                    .to_string()
            }
            "slufy.wfx.remote_ftp" => {
                "Mounts remote FTP/FTPS servers as native dual-pane folders via the unified VFS API"
                    .to_string()
            }
            "slufy.wlx.shm_texture" => {
                "Out-of-process isolated renderer protocol delivering zero-copy RGBA frames to GPUI"
                    .to_string()
            }
            _ => self
                .library_path
                .as_ref()
                .map(|p| format!("Dynamically loaded from {}", p.display()))
                .unwrap_or_else(|| self.description.clone()),
        }
    }
}

/// Concrete RGBA texture frame returned by a WLX out-of-process viewer bridge.
#[derive(Debug, Clone)]
pub struct WlxFrameBuffer {
    pub header: WlxSharedFrameHeader,
    pub rgba_pixels: Vec<u8>,
}

impl WlxFrameBuffer {
    pub fn is_consistent(&self) -> bool {
        self.header.abi_version == SLUFY_ABI_VERSION
            && self.header.pixel_format().is_some()
            && self.rgba_pixels.len() == self.header.expected_payload_len()
    }
}

#[derive(Debug, Clone)]
pub struct PluginHost {
    pub plugins: Vec<PluginDescriptor>,
}

impl Default for PluginHost {
    fn default() -> Self {
        Self::with_builtin_plugins()
    }
}

impl PluginHost {
    pub fn with_builtin_plugins() -> Self {
        Self {
            plugins: vec![
                PluginDescriptor {
                    id: "slufy.wdx.code_metrics".to_string(),
                    name: "代码与媒体元数据字段 (WDX)".to_string(),
                    version: "0.1.0".to_string(),
                    author: "Slufy Core".to_string(),
                    kind: PluginKind::WdxContent,
                    origin: PluginOrigin::BuiltinRust,
                    abi_version: SLUFY_ABI_VERSION,
                    enabled: true,
                    description: "为自定义列与搜索提供文本行数、编码特征与文件类别元数据"
                        .to_string(),
                    library_path: None,
                },
                PluginDescriptor {
                    id: "slufy.wcx.rust_archives".to_string(),
                    name: "纯 Rust 归档打包引擎 (WCX)".to_string(),
                    version: "0.1.0".to_string(),
                    author: "Slufy Core".to_string(),
                    kind: PluginKind::WcxPacker,
                    origin: PluginOrigin::BuiltinRust,
                    abi_version: SLUFY_ABI_VERSION,
                    enabled: true,
                    description: "原生支持 ZIP (AES)、7z、TAR、GZIP、Zstd、XZ 虚拟目录与打包"
                        .to_string(),
                    library_path: None,
                },
                PluginDescriptor {
                    id: "slufy.wfx.remote_ftp".to_string(),
                    name: "FTP / FTPS 远程虚拟目录 (WFX)".to_string(),
                    version: "0.1.0".to_string(),
                    author: "Slufy Core".to_string(),
                    kind: PluginKind::WfxVirtualFs,
                    origin: PluginOrigin::BuiltinRust,
                    abi_version: SLUFY_ABI_VERSION,
                    enabled: true,
                    description: "通过统一 VFS 接口将远程 FTP/FTPS 服务器挂载为本地双面板目录"
                        .to_string(),
                    library_path: None,
                },
                PluginDescriptor {
                    id: "slufy.wlx.shm_texture".to_string(),
                    name: "共享内存纹理帧查看器桥接 (WLX)".to_string(),
                    version: "0.1.0".to_string(),
                    author: "Slufy Core".to_string(),
                    kind: PluginKind::WlxOutOfProcViewer,
                    origin: PluginOrigin::BuiltinRust,
                    abi_version: SLUFY_ABI_VERSION,
                    enabled: true,
                    description:
                        "进程外隔离渲染器协议，通过共享内存 RGBA 帧头向 GPUI 零拷贝呈递纹理"
                            .to_string(),
                    library_path: None,
                },
            ],
        }
    }

    pub fn toggle_enabled(&mut self, id: &str) {
        if let Some(p) = self.plugins.iter_mut().find(|p| p.id == id) {
            p.enabled = !p.enabled;
        }
    }

    /// Computes and verifies the SHA-256 digest of a dynamic plugin library on disk before loading.
    pub fn verify_plugin_library_sha256(
        lib_path: &Path,
        expected_sha256_hex: &str,
    ) -> Result<String> {
        let expected = expected_sha256_hex.trim();
        if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("动态插件缺少有效的预期 SHA-256 校验值（必须提供 64 位十六进制摘要）");
        }
        if !lib_path.is_absolute() {
            bail!(
                "动态插件库路径必须为绝对路径以防搜索路径劫持: {}",
                lib_path.display()
            );
        }
        let meta = fs::symlink_metadata(lib_path)
            .with_context(|| format!("读取动态插件库元数据失败: {}", lib_path.display()))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            bail!(
                "拒绝加载非常规文件或符号链接形式的动态插件库: {}",
                lib_path.display()
            );
        }

        let file = File::open(lib_path)
            .with_context(|| format!("打开动态插件库进行完整性校验失败: {}", lib_path.display()))?;
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = reader
                .read(&mut buf)
                .with_context(|| format!("读取动态插件库字节失败: {}", lib_path.display()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let actual_hex = hex::encode(hasher.finalize());
        let expected_lower = expected.to_ascii_lowercase();
        let diff = actual_hex
            .bytes()
            .zip(expected_lower.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        if diff != 0 {
            bail!(
                "动态插件库 SHA-256 完整性校验未通过（期望 {expected_lower}，实际 {actual_hex}）: {}",
                lib_path.display()
            );
        }
        Ok(actual_hex)
    }

    /// Rejects unverified dynamic plugin loading; callers must supply an expected SHA-256 digest
    /// via [`Self::probe_dynamic_plugin_verified`].
    pub fn probe_dynamic_plugin(&mut self, lib_path: &Path) -> Result<PluginDescriptor> {
        bail!(
            "拒绝加载未提供 SHA-256 完整性校验值的动态插件库: {}（请使用 probe_dynamic_plugin_verified）",
            lib_path.display()
        )
    }

    /// Verifies `lib_path` against `expected_sha256_hex` BEFORE invoking `libloading::Library::new`,
    /// then probes the exported `slufy_plugin_header`.
    pub fn probe_dynamic_plugin_verified(
        &mut self,
        lib_path: &Path,
        expected_sha256_hex: &str,
    ) -> Result<PluginDescriptor> {
        Self::verify_plugin_library_sha256(lib_path, expected_sha256_hex)?;

        type HeaderFn = unsafe extern "C" fn() -> SlufyPluginHeader;
        let desc = unsafe {
            let lib = libloading::Library::new(lib_path)
                .with_context(|| format!("加载动态插件库失败: {}", lib_path.display()))?;
            let symbol: libloading::Symbol<'_, HeaderFn> = lib
                .get(b"slufy_plugin_header\0")
                .context("动态库未导出标准符号 slufy_plugin_header")?;
            let header = symbol();
            let Some(kind) = header.validated_kind() else {
                bail!(
                    "插件 ABI 版本或类型枚举无效（期望 ABI v{}、kind 1..=4，实际 ABI v{}、kind {}）",
                    SLUFY_ABI_VERSION,
                    header.abi_version,
                    header.kind_raw
                );
            };
            let (id, name, version, author) = header.read_strings()?;
            PluginDescriptor {
                id,
                name,
                version,
                author,
                kind,
                origin: PluginOrigin::DynamicNative,
                abi_version: header.abi_version,
                enabled: true,
                description: format!("动态加载自 {}", lib_path.display()),
                library_path: Some(lib_path.to_path_buf()),
            }
        };
        self.plugins.push(desc.clone());
        Ok(desc)
    }

    /// Evaluates a built-in WDX content field (`lines`, `ext_group`, `size_bytes`) on a file.
    pub fn query_wdx_field(&self, path: &Path, field: &str) -> WdxFieldValue {
        let wdx_enabled = self
            .plugins
            .iter()
            .any(|p| p.kind == PluginKind::WdxContent && p.enabled);
        if !wdx_enabled {
            return WdxFieldValue::Empty;
        }
        match field {
            "lines" => {
                if let Ok(bytes) = fs::read(path)
                    && bytes.len() <= 2 * 1024 * 1024
                    && !bytes.contains(&0)
                {
                    let count = bytes.iter().filter(|&&b| b == b'\n').count() + 1;
                    return WdxFieldValue::Integer(count as i64);
                }
                WdxFieldValue::Empty
            }
            "ext_group" => {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let group = match ext.as_str() {
                    "rs" | "toml" | "py" | "ts" | "js" | "c" | "cpp" => "Source",
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => "Image",
                    "zip" | "7z" | "tar" | "gz" | "zst" | "xz" | "rar" => "Archive",
                    _ => "General",
                };
                WdxFieldValue::Text(group.to_string())
            }
            "size_bytes" => fs::metadata(path)
                .map(|m| WdxFieldValue::Bytes(m.len()))
                .unwrap_or(WdxFieldValue::Empty),
            _ => WdxFieldValue::Empty,
        }
    }

    /// Renders a deterministic WLX RGBA shared-memory preview frame (validating the frame ABI).
    pub fn render_wlx_frame(
        &self,
        width: u32,
        height: u32,
        frame_seq: u64,
    ) -> Option<WlxFrameBuffer> {
        let enabled = self
            .plugins
            .iter()
            .any(|p| p.kind == PluginKind::WlxOutOfProcViewer && p.enabled);
        if !enabled {
            return None;
        }
        let header = WlxSharedFrameHeader::new_rgba(width, height, frame_seq);
        let mut pixels = vec![0u8; header.expected_payload_len()];
        for y in 0..height {
            for x in 0..width {
                let off = ((y * width + x) * 4) as usize;
                pixels[off] = (x % 256) as u8;
                pixels[off + 1] = (y % 256) as u8;
                pixels[off + 2] = 180;
                pixels[off + 3] = 255;
            }
        }
        Some(WlxFrameBuffer {
            header,
            rgba_pixels: pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_plugins_wdx_and_wlx_frame_abi_work() {
        let mut host = PluginHost::with_builtin_plugins();
        assert_eq!(host.plugins.len(), 4);

        let dir = std::env::temp_dir().join(format!("slufy_plugin_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.rs");
        fs::write(&file, "fn main() {\n    println!(\"hi\");\n}\n").unwrap();

        assert_eq!(
            host.query_wdx_field(&file, "ext_group"),
            WdxFieldValue::Text("Source".to_string())
        );
        assert_eq!(
            host.query_wdx_field(&file, "lines"),
            WdxFieldValue::Integer(4)
        );

        let frame = host.render_wlx_frame(32, 16, 7).unwrap();
        assert!(frame.is_consistent());
        assert_eq!(frame.header.frame_seq, 7);
        assert_eq!(frame.rgba_pixels.len(), 32 * 16 * 4);

        host.toggle_enabled("slufy.wdx.code_metrics");
        assert_eq!(host.query_wdx_field(&file, "lines"), WdxFieldValue::Empty);

        // Unverified dynamic probing must unconditionally bail without loading.
        let fake_lib = dir.join("untrusted_plugin.dll");
        fs::write(&fake_lib, b"not-a-real-dll").unwrap();
        assert!(host.probe_dynamic_plugin(&fake_lib).is_err());

        // Malformed or mismatched SHA-256 must fail prior to `libloading::Library::new`.
        assert!(host.probe_dynamic_plugin_verified(&fake_lib, "").is_err());
        let wrong_hash = "0000000000000000000000000000000000000000000000000000000000000000";
        let mismatch_err = host
            .probe_dynamic_plugin_verified(&fake_lib, wrong_hash)
            .unwrap_err()
            .to_string();
        assert!(mismatch_err.contains("SHA-256"));
        assert!(
            host.probe_dynamic_plugin_verified(Path::new("relative_plugin.dll"), wrong_hash)
                .is_err()
        );

        let expected_digest = hex::encode(Sha256::digest(b"not-a-real-dll"));
        assert_eq!(
            PluginHost::verify_plugin_library_sha256(&fake_lib, &expected_digest).unwrap(),
            expected_digest
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
