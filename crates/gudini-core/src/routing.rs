//! Маршрутизация, пресеты Smart Split Tunneling, crash-safe `SystemProxyGuard`
//! (с файлом `<dataFolder>\proxy_guard.json`) и быстрый сканер `AppPicker` с ленивым `IconCache`.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::{RouteProfile, RouteRule, atomic_write_bytes};
use crate::error::{GudiniError, Result};

pub const PROXY_GUARD_FILE_NAME: &str = "proxy_guard.json";
pub const DEFAULT_PROXY_OVERRIDE: &str = "localhost;127.*;[::1]";

/// Готовые пресеты раздельного туннелирования в 1 клик.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartPreset {
    /// Игры напрямую мимо VPN для минимального пинга; Discord и веб — через туннель.
    Gaming,
    /// Через VPN идут только явно выбранные приложения `.exe`.
    SelectedAppsOnly,
    /// Обход локальной сети и РФ-сервисов, остальной трафик — через VPN.
    BypassLanAndRu,
}

/// Создаёт `RouteProfile` для выбранного пресета Smart Split Tunneling.
pub fn build_smart_preset(preset: SmartPreset, selected_apps: &[String]) -> RouteProfile {
    match preset {
        SmartPreset::Gaming => {
            let mut entries = vec![
                RouteRule {
                    kind: "set".to_owned(),
                    target: "Discord".to_owned(),
                    action: "vpn".to_owned(),
                    title: Some("Discord (голос и чат)".to_owned()),
                    server: None,
                },
                RouteRule {
                    kind: "set".to_owned(),
                    target: "YouTube".to_owned(),
                    action: "vpn".to_owned(),
                    title: Some("YouTube".to_owned()),
                    server: None,
                },
                RouteRule {
                    kind: "set".to_owned(),
                    target: "Telegram".to_owned(),
                    action: "vpn".to_owned(),
                    title: Some("Telegram".to_owned()),
                    server: None,
                },
                RouteRule {
                    kind: "process".to_owned(),
                    target: "steam.exe".to_owned(),
                    action: "direct".to_owned(),
                    title: Some("Steam".to_owned()),
                    server: None,
                },
            ];
            for path in selected_apps {
                entries.push(RouteRule {
                    kind: "app".to_owned(),
                    target: path.clone(),
                    action: "direct".to_owned(),
                    title: None,
                    server: None,
                });
            }
            RouteProfile {
                name: "Игровой режим".to_owned(),
                custom: true,
                direct_default: true,
                ru_vpn: false,
                entries,
            }
        }
        SmartPreset::SelectedAppsOnly => {
            let entries = selected_apps
                .iter()
                .map(|path| RouteRule {
                    kind: "app".to_owned(),
                    target: path.clone(),
                    action: "vpn".to_owned(),
                    title: None,
                    server: None,
                })
                .collect();
            RouteProfile {
                name: "Только выбранные приложения".to_owned(),
                custom: true,
                direct_default: true,
                ru_vpn: false,
                entries,
            }
        }
        SmartPreset::BypassLanAndRu => {
            let mut entries = vec![
                RouteRule {
                    kind: "cidr".to_owned(),
                    target: "10.0.0.0/8".to_owned(),
                    action: "direct".to_owned(),
                    title: Some("LAN 10/8".to_owned()),
                    server: None,
                },
                RouteRule {
                    kind: "cidr".to_owned(),
                    target: "172.16.0.0/12".to_owned(),
                    action: "direct".to_owned(),
                    title: Some("LAN 172.16/12".to_owned()),
                    server: None,
                },
                RouteRule {
                    kind: "cidr".to_owned(),
                    target: "192.168.0.0/16".to_owned(),
                    action: "direct".to_owned(),
                    title: Some("LAN 192.168/16".to_owned()),
                    server: None,
                },
                RouteRule {
                    kind: "geoip".to_owned(),
                    target: "ru".to_owned(),
                    action: "direct".to_owned(),
                    title: Some("Россия (GeoIP)".to_owned()),
                    server: None,
                },
            ];
            for path in selected_apps {
                entries.push(RouteRule {
                    kind: "app".to_owned(),
                    target: path.clone(),
                    action: "direct".to_owned(),
                    title: None,
                    server: None,
                });
            }
            RouteProfile {
                name: "Обход LAN и РФ".to_owned(),
                custom: true,
                direct_default: false,
                ru_vpn: false,
                entries,
            }
        }
    }
}

/// Состояние системного прокси до включения GudiniVPN (`<dataFolder>\proxy_guard.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyBackupState {
    pub proxy_enable: Option<u32>,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
    pub auto_config_url: Option<String>,
    pub applied_server: String,
}

pub fn save_proxy_backup(guard_path: &Path, state: &ProxyBackupState) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(state)?;
    atomic_write_bytes(guard_path, &bytes)
}

pub fn load_proxy_backup(guard_path: &Path) -> Result<Option<ProxyBackupState>> {
    if !guard_path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(guard_path)?;
    Ok(Some(serde_json::from_str(&raw)?))
}

#[cfg(windows)]
pub(crate) fn notify_wininet_proxy_change() {
    use windows_sys::Win32::Networking::WinInet::{
        INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED, InternetSetOptionW,
    };
    // SAFETY: уведомление Windows о смене настроек прокси для текущего пользователя.
    unsafe {
        InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, std::ptr::null_mut(), 0);
        InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_REFRESH, std::ptr::null_mut(), 0);
    }
}

#[cfg(windows)]
const INTERNET_SETTINGS_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";

#[cfg(windows)]
fn open_internet_settings(write: bool) -> Result<windows_sys::Win32::System::Registry::HKEY> {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, RegOpenKeyExW,
    };
    let subkey: Vec<u16> = format!("{INTERNET_SETTINGS_KEY}\0").encode_utf16().collect();
    let access = if write {
        KEY_QUERY_VALUE | KEY_SET_VALUE
    } else {
        KEY_QUERY_VALUE
    };
    let mut hkey: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
    // SAFETY: стандартное открытие HKCU ключа настроек прокси Windows.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, access, &mut hkey) };
    if status != 0 {
        return Err(GudiniError::AccessDenied(format!(
            "Не удалось открыть настройки прокси Windows (код {status})."
        )));
    }
    Ok(hkey)
}

#[cfg(windows)]
fn reg_read_dword(hkey: windows_sys::Win32::System::Registry::HKEY, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{REG_DWORD, RegQueryValueExW};
    let wname: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let mut val: u32 = 0;
    let mut val_type: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            wname.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            &mut val as *mut u32 as *mut u8,
            &mut size,
        )
    };
    if status == 0 && val_type == REG_DWORD {
        Some(val)
    } else {
        None
    }
}

#[cfg(windows)]
fn reg_read_sz(hkey: windows_sys::Win32::System::Registry::HKEY, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{REG_EXPAND_SZ, REG_SZ, RegQueryValueExW};
    let wname: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let mut buf = vec![0u16; 512];
    let mut val_type: u32 = 0;
    let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            wname.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            buf.as_mut_ptr() as *mut u8,
            &mut size,
        )
    };
    if status == 0 && (val_type == REG_SZ || val_type == REG_EXPAND_SZ) {
        let units = (size as usize) / std::mem::size_of::<u16>();
        let end = buf[..units.min(buf.len())]
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(units.min(buf.len()));
        String::from_utf16(&buf[..end]).ok()
    } else {
        None
    }
}

#[cfg(windows)]
fn reg_write_dword(hkey: windows_sys::Win32::System::Registry::HKEY, name: &str, value: u32) -> Result<()> {
    use windows_sys::Win32::System::Registry::{REG_DWORD, RegSetValueExW};
    let wname: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let status = unsafe {
        RegSetValueExW(
            hkey,
            wname.as_ptr(),
            0,
            REG_DWORD,
            &value as *const u32 as *const u8,
            std::mem::size_of::<u32>() as u32,
        )
    };
    if status != 0 {
        return Err(GudiniError::AccessDenied(format!(
            "Ошибка записи {name} в реестр (код {status})."
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn reg_write_sz(hkey: windows_sys::Win32::System::Registry::HKEY, name: &str, value: &str) -> Result<()> {
    use windows_sys::Win32::System::Registry::{REG_SZ, RegSetValueExW};
    let wname: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    let wval: Vec<u16> = format!("{value}\0").encode_utf16().collect();
    let status = unsafe {
        RegSetValueExW(
            hkey,
            wname.as_ptr(),
            0,
            REG_SZ,
            wval.as_ptr() as *const u8,
            (wval.len() * std::mem::size_of::<u16>()) as u32,
        )
    };
    if status != 0 {
        return Err(GudiniError::AccessDenied(format!(
            "Ошибка записи {name} в реестр (код {status})."
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn reg_delete_value(hkey: windows_sys::Win32::System::Registry::HKEY, name: &str) {
    use windows_sys::Win32::System::Registry::RegDeleteValueW;
    let wname: Vec<u16> = format!("{name}\0").encode_utf16().collect();
    unsafe {
        RegDeleteValueW(hkey, wname.as_ptr());
    }
}

#[cfg(windows)]
pub(crate) fn read_windows_proxy_state() -> (bool, Option<String>) {
    use windows_sys::Win32::System::Registry::RegCloseKey;
    let Ok(hkey) = open_internet_settings(false) else {
        return (false, None);
    };
    let enabled = reg_read_dword(hkey, "ProxyEnable").unwrap_or(0) == 1;
    let server = reg_read_sz(hkey, "ProxyServer");
    unsafe {
        RegCloseKey(hkey);
    }
    (enabled, server)
}

#[cfg(not(windows))]
pub(crate) fn read_windows_proxy_state() -> (bool, Option<String>) {
    (false, None)
}

#[cfg(windows)]
fn apply_backup_state_to_registry(state: &ProxyBackupState) -> Result<()> {
    use windows_sys::Win32::System::Registry::RegCloseKey;
    let hkey = open_internet_settings(true)?;
    let apply = (|| -> Result<()> {
        match state.proxy_enable {
            Some(v) => reg_write_dword(hkey, "ProxyEnable", v)?,
            None => reg_delete_value(hkey, "ProxyEnable"),
        }
        match &state.proxy_server {
            Some(v) => reg_write_sz(hkey, "ProxyServer", v)?,
            None => reg_delete_value(hkey, "ProxyServer"),
        }
        match &state.proxy_override {
            Some(v) => reg_write_sz(hkey, "ProxyOverride", v)?,
            None => reg_delete_value(hkey, "ProxyOverride"),
        }
        match &state.auto_config_url {
            Some(v) => reg_write_sz(hkey, "AutoConfigURL", v)?,
            None => reg_delete_value(hkey, "AutoConfigURL"),
        }
        Ok(())
    })();
    unsafe {
        RegCloseKey(hkey);
    }
    notify_wininet_proxy_change();
    apply
}

/// Принудительно отключает системный прокси Windows (`ProxyEnable = 0`).
#[cfg(windows)]
pub(crate) fn force_disable_windows_proxy() -> Result<()> {
    use windows_sys::Win32::System::Registry::RegCloseKey;
    let hkey = open_internet_settings(true)?;
    let res = reg_write_dword(hkey, "ProxyEnable", 0);
    unsafe {
        RegCloseKey(hkey);
    }
    notify_wininet_proxy_change();
    res
}

#[cfg(not(windows))]
pub(crate) fn force_disable_windows_proxy() -> Result<()> {
    Ok(())
}

/// Проверяет наличие оставшегося после сбоя `proxy_guard.json` и восстанавливает реестр.
pub fn recover_crashed_proxy_guard(guard_path: &Path) -> Result<bool> {
    let Some(backup) = load_proxy_backup(guard_path)? else {
        return Ok(false);
    };
    #[cfg(windows)]
    apply_backup_state_to_registry(&backup)?;
    #[cfg(not(windows))]
    let _ = backup;
    let _ = fs::remove_file(guard_path);
    Ok(true)
}

/// Crash-safe RAII-обёртка над системным прокси Windows.
pub struct SystemProxyGuard {
    guard_path: PathBuf,
    backup: ProxyBackupState,
    restored: bool,
}

impl SystemProxyGuard {
    #[cfg(windows)]
    pub fn enable(guard_path: PathBuf, proxy_server: &str) -> Result<Self> {
        use windows_sys::Win32::System::Registry::RegCloseKey;

        let hkey = open_internet_settings(true)?;
        let backup = ProxyBackupState {
            proxy_enable: reg_read_dword(hkey, "ProxyEnable"),
            proxy_server: reg_read_sz(hkey, "ProxyServer"),
            proxy_override: reg_read_sz(hkey, "ProxyOverride"),
            auto_config_url: reg_read_sz(hkey, "AutoConfigURL"),
            applied_server: proxy_server.to_owned(),
        };

        // Сначала атомарно фиксируем бэкап на диск на случай краша / выключения питания.
        if let Err(err) = save_proxy_backup(&guard_path, &backup) {
            unsafe {
                RegCloseKey(hkey);
            }
            return Err(err);
        }

        let apply = (|| -> Result<()> {
            reg_write_sz(hkey, "ProxyServer", proxy_server)?;
            reg_write_sz(hkey, "ProxyOverride", DEFAULT_PROXY_OVERRIDE)?;
            reg_delete_value(hkey, "AutoConfigURL");
            reg_write_dword(hkey, "ProxyEnable", 1)?;
            Ok(())
        })();
        unsafe {
            RegCloseKey(hkey);
        }
        if let Err(err) = apply {
            let _ = apply_backup_state_to_registry(&backup);
            let _ = fs::remove_file(&guard_path);
            return Err(err);
        }
        notify_wininet_proxy_change();
        Ok(Self {
            guard_path,
            backup,
            restored: false,
        })
    }

    #[cfg(not(windows))]
    pub fn enable(guard_path: PathBuf, proxy_server: &str) -> Result<Self> {
        let backup = ProxyBackupState {
            proxy_enable: Some(0),
            proxy_server: None,
            proxy_override: None,
            auto_config_url: None,
            applied_server: proxy_server.to_owned(),
        };
        save_proxy_backup(&guard_path, &backup)?;
        Ok(Self {
            guard_path,
            backup,
            restored: false,
        })
    }

    pub fn restore(&mut self) -> Result<()> {
        if self.restored {
            return Ok(());
        }
        #[cfg(windows)]
        apply_backup_state_to_registry(&self.backup)?;
        let _ = fs::remove_file(&self.guard_path);
        self.restored = true;
        Ok(())
    }
}

impl Drop for SystemProxyGuard {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

/// Запись приложения для UI `AppPicker` (без тяжёлых байтов иконок в основном списке).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppEntry {
    pub file_name: String,
    pub name: String,
    pub running: bool,
    pub path_hash: String,
}

pub fn hash_app_path(path: &str) -> String {
    let digest = Sha256::digest(path.to_ascii_lowercase().as_bytes());
    let mut out = String::with_capacity(16);
    for b in &digest[..8] {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Ленивый кэш иконок (PNG байты по `path_hash`) с ограничением числа записей.
#[derive(Debug, Clone)]
pub struct IconCache {
    max_entries: usize,
    items: HashMap<String, Vec<u8>>,
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new(256)
    }
}

impl IconCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(16),
            items: HashMap::new(),
        }
    }

    pub fn get(&self, path_hash: &str) -> Option<&[u8]> {
        self.items.get(path_hash).map(Vec::as_slice)
    }

    pub fn insert(&mut self, path_hash: String, png_bytes: Vec<u8>) {
        if self.items.len() >= self.max_entries && !self.items.contains_key(&path_hash)
            && let Some(first_key) = self.items.keys().next().cloned() {
                self.items.remove(&first_key);
            }
        self.items.insert(path_hash, png_bytes);
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn resolve_or_extract(&mut self, path_hash: &str, exe_path: Option<&str>) -> Option<Vec<u8>> {
        if let Some(bytes) = self.items.get(path_hash) {
            return Some(bytes.clone());
        }
        let path = exe_path?;
        let png = extract_exe_icon_png(path)?;
        self.insert(path_hash.to_owned(), png.clone());
        Some(png)
    }
}

/// Извлекает реальную иконку `.exe` (32×32 PNG RGBA) через WinAPI `SHGetFileInfoW` + `GetDIBits`.
#[cfg(windows)]
pub fn extract_exe_icon_png(exe_path: &str) -> Option<Vec<u8>> {
    use std::io::Cursor;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
        ReleaseDC,
    };
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFileInfoW(
            pszpath: *const u16,
            dwfileattributes: u32,
            psfi: *mut SHFILEINFOW,
            cbfileinfo: u32,
            uflags: u32,
        ) -> usize;
    }

    let trimmed = exe_path.trim();
    if trimmed.is_empty() || !Path::new(trimmed).exists() {
        return None;
    }

    let wide: Vec<u16> = format!("{trimmed}\0").encode_utf16().collect();
    let mut shfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || shfi.hIcon.is_null() {
        return None;
    }

    let mut icon_info: ICONINFO = unsafe { std::mem::zeroed() };
    let got_info = unsafe { GetIconInfo(shfi.hIcon, &mut icon_info) } != 0;
    if !got_info {
        unsafe {
            DestroyIcon(shfi.hIcon);
        }
        return None;
    }

    const SIZE: i32 = 32;
    let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = SIZE;
    bmi.bmiHeader.biHeight = -SIZE; // top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bgra = vec![0u8; (SIZE * SIZE * 4) as usize];
    let hdc = unsafe { GetDC(std::ptr::null_mut()) };
    let lines = if !hdc.is_null() && !icon_info.hbmColor.is_null() {
        unsafe {
            GetDIBits(
                hdc,
                icon_info.hbmColor,
                0,
                SIZE as u32,
                bgra.as_mut_ptr() as *mut core::ffi::c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        }
    } else {
        0
    };

    unsafe {
        if !hdc.is_null() {
            ReleaseDC(std::ptr::null_mut(), hdc);
        }
        if !icon_info.hbmColor.is_null() {
            DeleteObject(icon_info.hbmColor);
        }
        if !icon_info.hbmMask.is_null() {
            DeleteObject(icon_info.hbmMask);
        }
        DestroyIcon(shfi.hIcon);
    }

    if lines == 0 {
        return None;
    }

    // BGRA -> RGBA и проверка на полностью нулевой alpha-канал.
    let mut has_alpha = false;
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        if px[3] != 0 {
            has_alpha = true;
        }
    }
    if !has_alpha {
        for px in bgra.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }

    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(Cursor::new(&mut out), SIZE as u32, SIZE as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&bgra).ok()?;
    }
    Some(out)
}

#[cfg(not(windows))]
pub fn extract_exe_icon_png(_exe_path: &str) -> Option<Vec<u8>> {
    None
}

fn should_skip_exe(path: &str, own_exe: Option<&str>, windows_dir: &str, is_running: bool) -> bool {
    let lower = path.to_ascii_lowercase();
    if !lower.ends_with(".exe") || path.len() < 7 || path.len() > 512 {
        return true;
    }
    if let Some(me) = own_exe
        && lower == me.to_ascii_lowercase() {
            return true;
        }
    if lower.contains("\\core\\")
        || lower.contains("\\appdata\\local\\temp\\")
        || lower.contains("\\windows\\")
        || lower.contains("crashpad")
        || lower.contains("crashreporter")
    {
        return true;
    }
    if is_running && !windows_dir.is_empty() && lower.starts_with(&windows_dir.to_ascii_lowercase()) {
        return true;
    }
    let file_name = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if file_name == "gudini.exe" || file_name == "gudini-service.exe" {
        return true;
    }
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    stem.starts_with("unins") || stem == "update" || stem.starts_with("setup")
}

#[cfg(windows)]
fn collect_app_paths_from_registry(
    root: windows_sys::Win32::System::Registry::HKEY,
    own_exe: Option<&str>,
    windows_dir: &str,
    found: &mut HashMap<String, AppEntry>,
    seen_lower: &mut HashSet<String>,
) {
    use windows_sys::Win32::System::Registry::{
        KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW,
    };

    let base_key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\0"
        .encode_utf16()
        .collect();
    let mut hbase: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(root, base_key.as_ptr(), 0, KEY_ENUMERATE_SUB_KEYS, &mut hbase) } != 0 {
        return;
    }

    let mut idx = 0u32;
    let mut name_buf = vec![0u16; 260];
    loop {
        let mut name_len = name_buf.len() as u32;
        let st = unsafe {
            RegEnumKeyExW(
                hbase,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if st != 0 || idx > 512 {
            break;
        }
        idx += 1;
        let sub_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        let wsub: Vec<u16> = format!("{sub_name}\0").encode_utf16().collect();
        let mut hsub: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(hbase, wsub.as_ptr(), 0, KEY_QUERY_VALUE, &mut hsub) } == 0 {
            if let Some(raw_val) = reg_read_sz(hsub, "") {
                let cleaned = raw_val.trim().trim_matches('"').to_owned();
                let key = cleaned.to_ascii_lowercase();
                if Path::new(&cleaned).exists()
                    && !should_skip_exe(&cleaned, own_exe, windows_dir, false)
                    && seen_lower.insert(key.clone())
                {
                    let name = Path::new(&cleaned)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("App")
                        .to_owned();
                    let path_hash = hash_app_path(&cleaned);
                    found.insert(
                        key,
                        AppEntry {
                            file_name: cleaned,
                            name,
                            running: false,
                            path_hash,
                        },
                    );
                }
            }
            unsafe {
                RegCloseKey(hsub);
            }
        }
    }
    unsafe {
        RegCloseKey(hbase);
    }
}

/// Быстро собирает список запущенных пользовательских `.exe` (без reparse-петель и загрузки иконок).
#[cfg(windows)]
pub fn discover_running_apps() -> Vec<AppEntry> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    let own_exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    let windows_dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_owned());

    let mut found: HashMap<String, AppEntry> = HashMap::new();
    let mut seen_lower: HashSet<String> = HashSet::new();

    // SAFETY: снимок процессов Windows, дескриптор закрывается перед выходом.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return Vec::new();
    }

    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut has_item = unsafe { Process32FirstW(snap, &mut entry) } != 0;

    while has_item {
        let pid = entry.th32ProcessID;
        if pid > 4 {
            let ph = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
            if !ph.is_null() {
                let mut buf = vec![0u16; 512];
                let mut len = buf.len() as u32;
                let ok = unsafe { QueryFullProcessImageNameW(ph, 0, buf.as_mut_ptr(), &mut len) };
                unsafe {
                    CloseHandle(ph);
                }
                if ok != 0 && len > 0 {
                    let path = String::from_utf16_lossy(&buf[..len as usize]);
                    let key = path.to_ascii_lowercase();
                    if seen_lower.insert(key.clone())
                        && !should_skip_exe(&path, own_exe.as_deref(), &windows_dir, true)
                    {
                        let name = Path::new(&path)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("App")
                            .to_owned();
                        let path_hash = hash_app_path(&path);
                        found.insert(
                            key,
                            AppEntry {
                                file_name: path,
                                name,
                                running: true,
                                path_hash,
                            },
                        );
                    }
                }
            }
        }
        has_item = unsafe { Process32NextW(snap, &mut entry) } != 0;
    }

    unsafe {
        CloseHandle(snap);
    }

    // Дополняем список установленными программами из App Paths (HKLM и HKCU).
    {
        use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        collect_app_paths_from_registry(
            HKEY_LOCAL_MACHINE,
            own_exe.as_deref(),
            &windows_dir,
            &mut found,
            &mut seen_lower,
        );
        collect_app_paths_from_registry(
            HKEY_CURRENT_USER,
            own_exe.as_deref(),
            &windows_dir,
            &mut found,
            &mut seen_lower,
        );
    }

    let mut out: Vec<AppEntry> = found.into_values().collect();
    out.sort_by(|a, b| {
        b.running
            .cmp(&a.running)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    out
}

#[cfg(not(windows))]
pub fn discover_running_apps() -> Vec<AppEntry> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_presets_produce_expected_routing_profiles() {
        let game = build_smart_preset(SmartPreset::Gaming, &["C:\\Games\\CS2.exe".to_owned()]);
        assert!(game.custom);
        assert!(game.direct_default);
        assert!(!game.ru_vpn);
        assert!(game.entries.iter().any(|e| e.kind == "set" && e.target == "Discord" && e.action == "vpn"));
        assert!(game.entries.iter().any(|e| e.kind == "app" && e.action == "direct"));

        let only = build_smart_preset(SmartPreset::SelectedAppsOnly, &["C:\\Apps\\Browser.exe".to_owned()]);
        assert!(only.direct_default);
        assert_eq!(only.entries.len(), 1);
        assert_eq!(only.entries[0].action, "vpn");

        let bypass = build_smart_preset(SmartPreset::BypassLanAndRu, &[]);
        assert!(!bypass.direct_default);
        assert!(!bypass.ru_vpn);
        assert!(bypass.entries.iter().any(|e| e.kind == "cidr" && e.target == "192.168.0.0/16"));
        assert!(bypass.entries.iter().any(|e| e.kind == "geoip" && e.target == "ru"));
    }

    #[test]
    fn proxy_guard_backup_round_trip() {
        let dir = std::env::temp_dir().join(format!("gudini-pg-{}", uuid::Uuid::new_v4().simple()));
        let guard_file = dir.join(PROXY_GUARD_FILE_NAME);
        let state = ProxyBackupState {
            proxy_enable: Some(0),
            proxy_server: Some("127.0.0.1:8080".to_owned()),
            proxy_override: Some("localhost".to_owned()),
            auto_config_url: None,
            applied_server: "127.0.0.1:7897".to_owned(),
        };
        save_proxy_backup(&guard_file, &state).expect("save backup");
        let loaded = load_proxy_backup(&guard_file)
            .expect("load backup")
            .expect("some backup");
        assert_eq!(loaded, state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn icon_cache_respects_capacity() {
        let mut cache = IconCache::new(16);
        for i in 0..20 {
            cache.insert(format!("h{i}"), vec![1, 2, 3]);
        }
        assert!(cache.len() <= 16);
    }
}
