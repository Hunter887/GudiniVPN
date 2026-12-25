//! Хранилище данных GudiniVPN v2 со 100% обратной совместимостью с v1.8.3:
//! - выбор `dataFolder` (Portable `<exe_dir>\Data` vs Installed `%LOCALAPPDATA%\LumaVPN`);
//! - Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`);
//! - `subscriptions.bin` (фоллбэк `profile.bin`), `.gudini` бэкапы (энтропия `b"Gudini backup 1"`);
//! - `traffic.json`;
//! - конвертация `.NET DateTime.Ticks` <-> Unix timestamp;
//! - точные генераторы `FavoriteKey` и `x-hwid`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::{Preferences, atomic_write_bytes, normalize_routes};
use crate::error::{GudiniError, Result};

/// Энтропия резервных копий `.gudini` (идентично `legacy/Behavior.cs`).
pub const BACKUP_ENTROPY: &[u8] = b"Gudini backup 1";
/// Количество 100-нс тиков .NET между `0001-01-01T00:00:00Z` и Unix epoch `1970-01-01T00:00:00Z`.
pub const DOTNET_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
/// Количество 100-нс тиков .NET в одной секунде.
pub const TICKS_PER_SECOND: i64 = 10_000_000;
/// Максимальный размер файла резервной копии `.gudini` (64 МБ).
pub const MAX_BACKUP_BYTES: usize = 67_108_864;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Installed,
    Portable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPaths {
    pub root: PathBuf,
    pub settings_json: PathBuf,
    pub subscriptions_bin: PathBuf,
    pub legacy_profile_bin: PathBuf,
    pub traffic_json: PathBuf,
    pub geo_dir: PathBuf,
    pub logs_dir: PathBuf,
}

impl DataPaths {
    pub fn from_root(root: PathBuf) -> Self {
        let settings_json = root.join("settings.json");
        let subscriptions_bin = root.join("subscriptions.bin");
        let legacy_profile_bin = root.join("profile.bin");
        let traffic_json = root.join("traffic.json");
        let geo_dir = root.join("Geo");
        let logs_dir = root.join("logs");
        Self {
            root,
            settings_json,
            subscriptions_bin,
            legacy_profile_bin,
            traffic_json,
            geo_dir,
            logs_dir,
        }
    }

    /// Определяет каталог данных:
    /// - `Portable`: `<exe_dir>\Data`
    /// - `Installed`: `%LOCALAPPDATA%\LumaVPN`
    pub fn resolve(edition: Edition) -> Result<Self> {
        let root = match edition {
            Edition::Portable => {
                let exe = std::env::current_exe()?;
                let dir = exe
                    .parent()
                    .ok_or_else(|| GudiniError::Format("Не удалось определить папку приложения.".to_owned()))?;
                dir.join("Data")
            }
            Edition::Installed => {
                let local_app_data = std::env::var_os("LOCALAPPDATA").ok_or_else(|| {
                    GudiniError::Format("Переменная окружения LOCALAPPDATA не задана.".to_owned())
                })?;
                PathBuf::from(local_app_data).join("LumaVPN")
            }
        };
        Ok(Self::from_root(root))
    }

    pub fn is_fresh_install(&self) -> bool {
        !self.settings_json.exists()
            && !self.subscriptions_bin.exists()
            && !self.legacy_profile_bin.exists()
    }
}

fn default_index() -> i32 {
    -1
}

/// Профиль подписки или отдельного ключа (`subscriptions.bin` / `profile.bin`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub input: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub list: Vec<String>,
    #[serde(default = "default_index")]
    pub index: i32,
    #[serde(default)]
    pub hwid: bool,
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub expires: i64,
    #[serde(default, rename = "nextRefresh")]
    pub next_refresh: i64,
    #[serde(default, rename = "retryAfter")]
    pub retry_after: i64,
    #[serde(default)]
    pub favorites: Vec<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            input: String::new(),
            title: String::new(),
            alias: String::new(),
            list: Vec::new(),
            index: -1,
            hwid: false,
            upload: 0,
            download: 0,
            total: 0,
            expires: 0,
            next_refresh: 0,
            retry_after: 0,
            favorites: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileLibrary {
    #[serde(default)]
    pub items: Vec<Profile>,
    #[serde(default = "default_index")]
    pub active: i32,
}

impl Default for ProfileLibrary {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            active: -1,
        }
    }
}

/// Суточный объём трафика (`traffic.json`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrafficVolume {
    #[serde(default)]
    pub down: i64,
    #[serde(default)]
    pub up: i64,
}

pub type TrafficHistory = BTreeMap<String, TrafficVolume>;

/// Структура зашифрованной резервной копии `.gudini`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupData {
    pub version: i32,
    pub settings: Preferences,
    pub profiles: ProfileLibrary,
    #[serde(default)]
    pub startup: bool,
}

/// Конвертирует `.NET DateTime.UtcNow.Ticks` в Unix seconds.
/// Возвращает `None` для нулевых/отрицательных значений или дат до Unix epoch.
pub fn dotnet_ticks_to_unix_secs(ticks: i64) -> Option<i64> {
    if ticks < DOTNET_EPOCH_TICKS {
        return None;
    }
    Some((ticks - DOTNET_EPOCH_TICKS) / TICKS_PER_SECOND)
}

/// Конвертирует Unix seconds в `.NET DateTime.Ticks` (UTC).
pub fn unix_secs_to_dotnet_ticks(unix_secs: i64) -> Option<i64> {
    unix_secs
        .checked_mul(TICKS_PER_SECOND)
        .and_then(|v| v.checked_add(DOTNET_EPOCH_TICKS))
}

/// Десериализует содержимое `subscriptions.bin` или legacy `profile.bin`:
/// поддерживает `ProfileLibrary` (JSON с `"items"`), одиночный `Profile` или голую строку ссылки.
pub fn deserialize_profiles(raw: &str) -> Result<ProfileLibrary> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    if trimmed.starts_with('{') {
        let value: serde_json::Value = serde_json::from_str(trimmed)?;
        if value
            .as_object()
            .is_some_and(|map| map.contains_key("items"))
        {
            let lib: ProfileLibrary = serde_json::from_value(value)?;
            return Ok(lib);
        }
        let single: Profile = serde_json::from_value(value)?;
        return Ok(ProfileLibrary {
            active: 0,
            items: vec![single],
        });
    }
    Ok(ProfileLibrary {
        active: 0,
        items: vec![Profile {
            input: trimmed.to_owned(),
            ..Profile::default()
        }],
    })
}

/// Шифрует байты через Windows DPAPI (`CurrentUser`, без диалогов UI).
#[cfg(windows)]
pub fn dpapi_protect(plaintext: &[u8], entropy: Option<&[u8]>) -> Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    let data_in = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plaintext.len())
            .map_err(|_| GudiniError::Dpapi("Слишком большой объём данных для DPAPI.".to_owned()))?,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let entropy_blob = entropy.map(|e| CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(e.len()).unwrap_or(u32::MAX),
        pbData: e.as_ptr() as *mut u8,
    });
    let entropy_ptr = entropy_blob
        .as_ref()
        .map_or(std::ptr::null(), |b| b as *const CRYPT_INTEGER_BLOB);
    let mut data_out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    // SAFETY: указатели валидны на время вызова, выходной буфер освобождается через LocalFree.
    let ok = unsafe {
        CryptProtectData(
            &data_in,
            std::ptr::null(),
            entropy_ptr,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if ok == 0 {
        let code = std::io::Error::last_os_error();
        return Err(GudiniError::Dpapi(format!("CryptProtectData: {code}")));
    }

    let result = if data_out.pbData.is_null() || data_out.cbData == 0 {
        Vec::new()
    } else {
        // SAFETY: pbData и cbData заполнены Windows CryptProtectData.
        let slice = unsafe { std::slice::from_raw_parts(data_out.pbData, data_out.cbData as usize) };
        slice.to_vec()
    };
    if !data_out.pbData.is_null() {
        // SAFETY: память выделена CryptProtectData и должна быть освобождена через LocalFree.
        unsafe {
            LocalFree(data_out.pbData as _);
        }
    }
    Ok(result)
}

#[cfg(not(windows))]
pub fn dpapi_protect(_plaintext: &[u8], _entropy: Option<&[u8]>) -> Result<Vec<u8>> {
    Err(GudiniError::Dpapi(
        "DPAPI поддерживается только на Windows.".to_owned(),
    ))
}

/// Расшифровывает байты через Windows DPAPI (`CurrentUser`, без диалогов UI).
#[cfg(windows)]
pub fn dpapi_unprotect(ciphertext: &[u8], entropy: Option<&[u8]>) -> Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let data_in = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(ciphertext.len())
            .map_err(|_| GudiniError::Dpapi("Слишком большой объём данных для DPAPI.".to_owned()))?,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let entropy_blob = entropy.map(|e| CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(e.len()).unwrap_or(u32::MAX),
        pbData: e.as_ptr() as *mut u8,
    });
    let entropy_ptr = entropy_blob
        .as_ref()
        .map_or(std::ptr::null(), |b| b as *const CRYPT_INTEGER_BLOB);
    let mut data_out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    // SAFETY: указатели валидны на время вызова, выходной буфер освобождается через LocalFree.
    let ok = unsafe {
        CryptUnprotectData(
            &data_in,
            std::ptr::null_mut(),
            entropy_ptr,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if ok == 0 {
        let code = std::io::Error::last_os_error();
        return Err(GudiniError::Dpapi(format!("CryptUnprotectData: {code}")));
    }

    let result = if data_out.pbData.is_null() || data_out.cbData == 0 {
        Vec::new()
    } else {
        // SAFETY: pbData и cbData заполнены Windows CryptUnprotectData.
        let slice = unsafe { std::slice::from_raw_parts(data_out.pbData, data_out.cbData as usize) };
        slice.to_vec()
    };
    if !data_out.pbData.is_null() {
        // SAFETY: память выделена CryptUnprotectData и должна быть освобождена через LocalFree.
        unsafe {
            LocalFree(data_out.pbData as _);
        }
    }
    Ok(result)
}

#[cfg(not(windows))]
pub fn dpapi_unprotect(_ciphertext: &[u8], _entropy: Option<&[u8]>) -> Result<Vec<u8>> {
    Err(GudiniError::Dpapi(
        "DPAPI поддерживается только на Windows.".to_owned(),
    ))
}

/// Читает `subscriptions.bin` (с фоллбэком на legacy `profile.bin`) и расшифровывает через DPAPI.
pub fn load_library(paths: &DataPaths) -> Result<ProfileLibrary> {
    let source = if paths.subscriptions_bin.exists() {
        &paths.subscriptions_bin
    } else if paths.legacy_profile_bin.exists() {
        &paths.legacy_profile_bin
    } else {
        return Ok(ProfileLibrary::default());
    };
    let encrypted = fs::read(source)?;
    let decrypted = dpapi_unprotect(&encrypted, None)?;
    let text = String::from_utf8(decrypted)
        .map_err(|_| GudiniError::Format("Некорректная кодировка UTF-8 в профилях.".to_owned()))?;
    deserialize_profiles(&text)
}

/// Шифрует и атомарно сохраняет библиотеку профилей в `subscriptions.bin`.
pub fn save_library(paths: &DataPaths, library: &ProfileLibrary) -> Result<()> {
    let json = serde_json::to_vec(library)?;
    let encrypted = dpapi_protect(&json, None)?;
    atomic_write_bytes(&paths.subscriptions_bin, &encrypted)
}

/// Упаковывает резервную копию `.gudini` (DPAPI + `BACKUP_ENTROPY`).
pub fn pack_backup(data: &BackupData) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(data)?;
    dpapi_protect(&json, Some(BACKUP_ENTROPY))
}

/// Распаковывает и валидирует резервную копию `.gudini`.
pub fn unpack_backup(bytes: &[u8]) -> Result<BackupData> {
    if bytes.len() > MAX_BACKUP_BYTES {
        return Err(GudiniError::Format("Размер резервной копии превышает 64 МБ.".to_owned()));
    }
    let decrypted = dpapi_unprotect(bytes, Some(BACKUP_ENTROPY))?;
    let text = String::from_utf8(decrypted)
        .map_err(|_| GudiniError::Format("Некорректная кодировка резервной копии.".to_owned()))?;
    let mut data: BackupData = serde_json::from_str(&text)?;
    if data.version != 1 {
        return Err(GudiniError::Format("Неподдерживаемая версия резервной копии.".to_owned()));
    }
    let lib = &data.profiles;
    let min_active = if lib.items.is_empty() { -1 } else { 0 };
    if lib.active < min_active || lib.active >= lib.items.len() as i32 {
        return Err(GudiniError::Format("Некорректный индекс активного профиля в копии.".to_owned()));
    }
    for p in &lib.items {
        let max_index = p.list.len().max(1) as i32;
        if p.index < -1 || p.index >= max_index {
            return Err(GudiniError::Format("Некорректный индекс сервера в копии.".to_owned()));
        }
    }
    data.settings.Network.normalize();
    normalize_routes(&mut data.settings)?;
    Ok(data)
}

/// Загружает историю суточного трафика `traffic.json`.
pub fn load_traffic(path: &Path) -> Result<TrafficHistory> {
    if !path.exists() {
        return Ok(TrafficHistory::new());
    }
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(raw.trim_start_matches('\u{feff}'))?)
}

/// Атомарно сохраняет историю суточного трафика `traffic.json`.
pub fn save_traffic(path: &Path, history: &TrafficHistory) -> Result<()> {
    let bytes = serde_json::to_vec(history)?;
    atomic_write_bytes(path, &bytes)
}

/// Возвращает query-параметр без учёта регистра (как `HttpUtility.ParseQueryString` в .NET).
fn query_param<'a>(url: &'a url::Url, name: &str) -> std::borrow::Cow<'a, str> {
    for (k, v) in url.query_pairs() {
        if k.eq_ignore_ascii_case(name) {
            return v;
        }
    }
    std::borrow::Cow::Borrowed("")
}

/// Формирует `Uri.Authority` как в .NET: `host` (+ `:port`, если порт не является стандартным для схемы).
fn dotnet_authority(url: &url::Url) -> Result<String> {
    let host = url
        .host_str()
        .ok_or_else(|| GudiniError::InvalidUri("Отсутствует хост в ссылке.".to_owned()))?;
    let host_lower = host.to_ascii_lowercase();
    match url.port() {
        Some(port) => Ok(format!("{host_lower}:{port}")),
        None => Ok(host_lower),
    }
}

/// Вычисляет `FavoriteKey` со 100% совместимостью с `legacy/ServerCards.cs`.
///
/// Формат:
/// `Base64(SHA256("[scheme| если scheme != \"vless\"]authority|type|security|sni|host|path|serviceName|fragment"))`
pub fn favorite_key(raw_uri: &str) -> Result<String> {
    let url = url::Url::parse(raw_uri.trim())
        .map_err(|_| GudiniError::InvalidUri("Не удалось разобрать ссылку сервера.".to_owned()))?;
    let authority = dotnet_authority(&url)?;
    let kind = {
        let v = query_param(&url, "type");
        if v.is_empty() {
            "tcp".to_owned()
        } else {
            v.into_owned()
        }
    };
    let security = {
        let v = query_param(&url, "security");
        if v.is_empty() {
            "none".to_owned()
        } else {
            v.into_owned()
        }
    };
    let sni = query_param(&url, "sni");
    let host = query_param(&url, "host");
    let path = query_param(&url, "path");
    let service_name = query_param(&url, "serviceName");
    let fragment = match url.fragment() {
        Some(f) if !f.is_empty() => format!("#{f}"),
        _ => String::new(),
    };

    let core = [
        authority.as_str(),
        kind.as_str(),
        security.as_str(),
        sni.as_ref(),
        host.as_ref(),
        path.as_ref(),
        service_name.as_ref(),
        fragment.as_str(),
    ]
    .join("|");

    let scheme = url.scheme().to_ascii_lowercase();
    let payload = if scheme != "vless" {
        format!("{scheme}|{core}")
    } else {
        core
    };

    let digest = Sha256::digest(payload.as_bytes());
    Ok(BASE64_STANDARD.encode(digest))
}

/// Вычисляет `x-hwid` по формуле `legacy/Extensions.cs`:
/// первые 16 байт (32 hex в нижнем регистре) от `SHA256("LumaVPN/" + domain_lower + "/" + MachineGuid)`.
pub fn compute_hwid(domain: &str, machine_guid: &str) -> String {
    let input = format!("LumaVPN/{}/{}", domain.to_ascii_lowercase(), machine_guid);
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(32);
    for byte in &digest[..16] {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Читает `MachineGuid` из реестра `HKLM\SOFTWARE\Microsoft\Cryptography`.
#[cfg(windows)]
pub fn read_machine_guid() -> Result<String> {
    use windows_sys::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };

    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Cryptography\0".encode_utf16().collect();
    let value_name: Vec<u16> = "MachineGuid\0".encode_utf16().collect();
    let mut buf = vec![0u16; 128];
    let mut size_bytes = (buf.len() * std::mem::size_of::<u16>()) as u32;

    // SAFETY: буферы корректно выровнены и завершены нулём для WinAPI RegGetValueW.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut core::ffi::c_void,
            &mut size_bytes,
        )
    };
    if status != 0 {
        return Err(GudiniError::Format(
            "Не удалось получить идентификатор Windows (MachineGuid).".to_owned(),
        ));
    }
    let units = (size_bytes as usize) / std::mem::size_of::<u16>();
    let end = buf[..units.min(buf.len())]
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(units.min(buf.len()));
    let guid = String::from_utf16(&buf[..end])
        .map_err(|_| GudiniError::Format("Некорректный MachineGuid в реестре Windows.".to_owned()))?;
    if guid.trim().is_empty() {
        return Err(GudiniError::Format(
            "Идентификатор Windows (MachineGuid) пуст.".to_owned(),
        ));
    }
    Ok(guid)
}

#[cfg(not(windows))]
pub fn read_machine_guid() -> Result<String> {
    Err(GudiniError::Format(
        "Чтение MachineGuid поддерживается только на Windows.".to_owned(),
    ))
}

/// Вычисляет `x-hwid` для домена, используя текущий `MachineGuid` Windows.
pub fn hwid_for_domain(domain: &str) -> Result<String> {
    let guid = read_machine_guid()?;
    Ok(compute_hwid(domain, &guid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotnet_ticks_conversion() {
        assert_eq!(dotnet_ticks_to_unix_secs(0), None);
        assert_eq!(dotnet_ticks_to_unix_secs(DOTNET_EPOCH_TICKS - 1), None);
        assert_eq!(dotnet_ticks_to_unix_secs(DOTNET_EPOCH_TICKS), Some(0));
        assert_eq!(unix_secs_to_dotnet_ticks(0), Some(DOTNET_EPOCH_TICKS));

        // 2026-01-01T00:00:00Z = 1767225600
        let unix = 1_767_225_600_i64;
        let ticks = unix_secs_to_dotnet_ticks(unix).expect("ticks");
        assert_eq!(dotnet_ticks_to_unix_secs(ticks), Some(unix));
        // Доп. дробные тики (< 1 сек) усекаются к секунде.
        assert_eq!(dotnet_ticks_to_unix_secs(ticks + 9_999_999), Some(unix));
    }

    #[test]
    fn compute_hwid_matches_legacy_sha256_formula() {
        let h1 = compute_hwid("Example.ORG", "11111111-2222-3333-4444-555555555555");
        let h2 = compute_hwid("example.org", "11111111-2222-3333-4444-555555555555");
        let h3 = compute_hwid("example.net", "11111111-2222-3333-4444-555555555555");
        assert_eq!(h1.len(), 32);
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);

        let raw_hash = Sha256::digest(b"LumaVPN/example.org/11111111-2222-3333-4444-555555555555");
        let expected: String = raw_hash[..16].iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(h1, expected);
    }

    #[test]
    fn favorite_key_matches_legacy_spec() {
        let vless = "vless://11111111-2222-4444-8888-555555555555@192.0.2.1:443";
        let expected_vless = BASE64_STANDARD.encode(Sha256::digest(b"192.0.2.1:443|tcp|none|||||"));
        assert_eq!(favorite_key(vless).expect("vless key"), expected_vless);

        let trojan = "trojan://pass@example.org:443?type=ws&security=tls&sni=cdn.example.org&host=cdn.example.org&path=%2Fws#Berlin";
        let expected_trojan = BASE64_STANDARD.encode(Sha256::digest(
            b"trojan|example.org:443|ws|tls|cdn.example.org|cdn.example.org|/ws||#Berlin",
        ));
        assert_eq!(favorite_key(trojan).expect("trojan key"), expected_trojan);
    }

    #[test]
    fn deserialize_profiles_supports_library_single_and_raw_string() {
        let lib_json = r#"{"active":0,"items":[{"input":"https://example.org/sub","list":["vless://a@1.1.1.1:443"],"index":0}]}"#;
        let lib = deserialize_profiles(lib_json).expect("library");
        assert_eq!(lib.items.len(), 1);
        assert_eq!(lib.active, 0);

        let single_json = r#"{"input":"https://example.org/sub","list":["vless://a@1.1.1.1:443"],"index":0}"#;
        let single = deserialize_profiles(single_json).expect("single");
        assert_eq!(single.items.len(), 1);
        assert_eq!(single.active, 0);

        let raw = "vless://11111111-2222-4444-8888-555555555555@192.0.2.1:443";
        let legacy = deserialize_profiles(raw).expect("legacy string");
        assert_eq!(legacy.items.len(), 1);
        assert_eq!(legacy.items[0].input, raw);
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_and_backup_round_trip() {
        let secret = b"gudini-v2-secret-payload";
        let enc = dpapi_protect(secret, None).expect("protect");
        assert_ne!(enc.as_slice(), secret);
        let dec = dpapi_unprotect(&enc, None).expect("unprotect");
        assert_eq!(dec.as_slice(), secret);

        // С энтропией бэкапа
        let enc_e = dpapi_protect(secret, Some(BACKUP_ENTROPY)).expect("protect entropy");
        assert!(dpapi_unprotect(&enc_e, None).is_err());
        assert_eq!(
            dpapi_unprotect(&enc_e, Some(BACKUP_ENTROPY)).expect("unprotect entropy"),
            secret
        );

        let backup = BackupData {
            version: 1,
            settings: Preferences::default(),
            profiles: ProfileLibrary {
                active: 0,
                items: vec![Profile {
                    input: "https://example.org/sub".to_owned(),
                    list: vec!["vless://11111111-2222-4444-8888-555555555555@192.0.2.1:443".to_owned()],
                    index: 0,
                    ..Profile::default()
                }],
            },
            startup: true,
        };
        let packed = pack_backup(&backup).expect("pack");
        let unpacked = unpack_backup(&packed).expect("unpack");
        assert_eq!(unpacked, backup);
    }
}
