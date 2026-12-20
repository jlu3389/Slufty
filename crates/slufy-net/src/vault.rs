use std::collections::BTreeMap;

use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultBackendKind {
    /// Ephemeral process-memory vault wiped with `zeroize` on overwrite, delete, and exit.
    SessionMemory,
}

impl VaultBackendKind {
    pub fn platform_default() -> Self {
        Self::SessionMemory
    }

    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::SessionMemory, false) => "当前会话内存暂存（退出自动擦除，不写入磁盘）",
            (Self::SessionMemory, true) => {
                "Session RAM only (zeroized on exit, never written to disk)"
            }
        }
    }
}

/// Session-only in-memory credential store backed by `zeroize::Zeroizing` buffers so
/// remote credentials are never persisted to `config.toml` and are wiped from RAM on drop.
#[derive(Debug, Clone)]
pub struct CredentialVault {
    pub backend: VaultBackendKind,
    secrets: BTreeMap<String, Zeroizing<String>>,
}

impl Default for CredentialVault {
    fn default() -> Self {
        Self::new()
    }
}

impl CredentialVault {
    pub fn new() -> Self {
        Self {
            backend: VaultBackendKind::platform_default(),
            secrets: BTreeMap::new(),
        }
    }

    pub fn store_secret(&mut self, profile_id: &str, secret: String) {
        if secret.is_empty() {
            self.secrets.remove(profile_id);
        } else {
            self.secrets
                .insert(profile_id.to_string(), Zeroizing::new(secret));
        }
    }

    pub fn get_secret(&self, profile_id: &str) -> Option<&str> {
        self.secrets.get(profile_id).map(|s| s.as_str())
    }

    pub fn delete_secret(&mut self, profile_id: &str) {
        self.secrets.remove(profile_id);
    }

    pub fn has_secret(&self, profile_id: &str) -> bool {
        self.secrets.contains_key(profile_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_vault_stores_reads_and_deletes_secrets() {
        let mut v = CredentialVault::new();
        assert_eq!(v.backend, VaultBackendKind::SessionMemory);
        v.store_secret("site-a", "ephemeral-value".to_string());
        assert!(v.has_secret("site-a"));
        assert_eq!(v.get_secret("site-a"), Some("ephemeral-value"));
        v.delete_secret("site-a");
        assert!(!v.has_secret("site-a"));
    }
}
