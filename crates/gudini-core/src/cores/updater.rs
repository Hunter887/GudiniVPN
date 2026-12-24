//! Проверка целостности и безопасная докачка ядер (`sing-box.exe`, `xray.exe`,
//! `mihomo.exe`, `libcronet.dll`) с обязательной проверкой SHA-256.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{GudiniError, Result};

const HASH_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CoreBinaryKind {
    SingBox,
    Xray,
    Mihomo,
    LibCronet,
}

impl CoreBinaryKind {
    pub fn file_name(self) -> &'static str {
        match self {
            Self::SingBox => "sing-box.exe",
            Self::Xray => "xray.exe",
            Self::Mihomo => "mihomo.exe",
            Self::LibCronet => "libcronet.dll",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreManifestEntry {
    pub kind: CoreBinaryKind,
    pub version: String,
    pub sha256: String,
    pub download_url: String,
}

/// Эталонные версии и SHA-256 боевых Windows x64 ядер для оффлайн-проверки целостности.
pub fn default_core_manifest_entries() -> Vec<CoreManifestEntry> {
    vec![
        CoreManifestEntry {
            kind: CoreBinaryKind::SingBox,
            version: "1.14.11".to_owned(),
            sha256: "221a7ecb4e3caa723f77976ed4e085d625f54d776d1425492aeef4a90cb814d6".to_owned(),
            download_url: "https://github.com/SagerNet/sing-box/releases/download/v1.14.11/sing-box-1.14.11-windows-amd64.zip".to_owned(),
        },
        CoreManifestEntry {
            kind: CoreBinaryKind::Xray,
            version: "26.12.22".to_owned(),
            sha256: "ae822a90c80378365c4656b6606b3f226d36aa7cd4c1255c37fb8f031fcab3eb".to_owned(),
            download_url: "https://github.com/XTLS/Xray-core/releases/download/v26.12.22/Xray-windows-64.zip".to_owned(),
        },
        CoreManifestEntry {
            kind: CoreBinaryKind::Mihomo,
            version: "1.19.36".to_owned(),
            sha256: "b52a72e207ada0074425e75e7bdf8c0cfdf30d5db507a6d9bc52acd7efa1a74b".to_owned(),
            download_url: "https://github.com/MetaCubeX/mihomo/releases/download/v1.19.36/mihomo-windows-amd64-compatible-v1.19.36.zip".to_owned(),
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CoreVerificationStatus {
    Missing,
    Valid,
    HashMismatch { expected: String, actual: String },
}

fn to_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Потоково вычисляет SHA-256 файла чанками по 64 КБ.
pub fn compute_file_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; HASH_CHUNK_SIZE];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(to_hex_lower(&hasher.finalize()))
}

/// Проверяет наличие и SHA-256 бинарника ядра.
pub fn verify_core_binary(path: &Path, expected_sha256: &str) -> Result<CoreVerificationStatus> {
    if !path.exists() {
        return Ok(CoreVerificationStatus::Missing);
    }
    let expected = expected_sha256.trim().to_ascii_lowercase();
    let actual = compute_file_sha256(path)?;
    if actual == expected {
        Ok(CoreVerificationStatus::Valid)
    } else {
        Ok(CoreVerificationStatus::HashMismatch { expected, actual })
    }
}

/// Скачивает бинарник ядра во временный файл, сверяет SHA-256 на лету и атомарно заменяет цель.
pub async fn download_and_verify_core(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha256: &str,
) -> Result<()> {
    if !url.starts_with("https://") {
        return Err(GudiniError::InvalidUri(
            "Загрузка ядер разрешена только по HTTPS.".to_owned(),
        ));
    }
    let expected = expected_sha256.trim().to_ascii_lowercase();
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        "{}.{}.tmp",
        dest.file_name().and_then(|n| n.to_str()).unwrap_or("core"),
        uuid::Uuid::new_v4().simple()
    ));

    let result: Result<()> = async {
        let mut resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| GudiniError::Network(format!("Не удалось скачать ядро: {e}")))?;
        if !resp.status().is_success() {
            return Err(GudiniError::Network(format!(
                "Сервер вернул HTTP {} при загрузке ядра.",
                resp.status().as_u16()
            )));
        }

        let mut file = File::create(&tmp)?;
        let mut hasher = Sha256::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| GudiniError::Network(format!("Ошибка чтения загрузки ядра: {e}")))?
        {
            file.write_all(&chunk)?;
            hasher.update(&chunk);
        }
        file.flush()?;
        drop(file);

        let actual = to_hex_lower(&hasher.finalize());
        if actual != expected {
            return Err(GudiniError::Format(format!(
                "Не совпал SHA-256 ядра (ожидалось {expected}, получено {actual})."
            )));
        }

        fs::rename(&tmp, dest)?;
        Ok(())
    }
    .await;

    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_missing_valid_and_mismatched_sha256() {
        let dir = std::env::temp_dir().join(format!("gudini-upd-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("sing-box.exe");

        assert_eq!(
            verify_core_binary(&file, "abc").expect("missing"),
            CoreVerificationStatus::Missing
        );

        fs::write(&file, b"gudini-core-test").expect("write");
        let good_hash = to_hex_lower(&Sha256::digest(b"gudini-core-test"));
        assert_eq!(
            verify_core_binary(&file, &good_hash.to_ascii_uppercase()).expect("valid"),
            CoreVerificationStatus::Valid
        );
        match verify_core_binary(&file, "0000").expect("mismatch") {
            CoreVerificationStatus::HashMismatch { expected, actual } => {
                assert_eq!(expected, "0000");
                assert_eq!(actual, good_hash);
            }
            other => panic!("expected HashMismatch, got {other:?}"),
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
