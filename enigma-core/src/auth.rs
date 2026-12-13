//! Accounts. Offline accounts work now; Microsoft accounts come next.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    /// `msa` for Microsoft accounts, `legacy` for offline names.
    pub user_type: String,
}

impl Account {
    /// Offline account with the same UUID algorithm Mojang clients use.
    pub fn offline(username: &str) -> Self {
        Self {
            username: username.to_string(),
            uuid: offline_uuid(username),
            access_token: "0".to_string(),
            user_type: "legacy".to_string(),
        }
    }
}

pub fn offline_uuid(username: &str) -> String {
    use md5::{Digest, Md5};
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{username}").as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest);
    // Version 3 (name based) and RFC 4122 variant.
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Microsoft device code flow, step 1. Kept minimal and dependency free;
/// the UI polls `check_msa_login` until it returns a token.
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    pub device_code: String,
    pub interval: u64,
}

pub fn start_msa_login(_http: &crate::download::HttpClient, _client_id: &str) -> Result<DeviceCode> {
    Err(Error::Other(
        "Microsoft hesabi henuz bagli degil. Simdilik cevrimdisi hesap kullan.".into(),
    ))
}
