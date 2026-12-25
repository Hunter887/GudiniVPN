//! Платформенные утилиты Windows для `gudini-app`: буфер обмена и однократная
//! установка `gudini-service.exe --install` через `ShellExecuteW("runas")`.

use std::path::Path;

use gudini_core::error::{GudiniError, Result};

/// Читает текст из системного буфера обмена Windows (только `CF_UNICODETEXT`).
#[cfg(windows)]
pub fn read_clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;

    // SAFETY: стандартная работа с буфером обмена Windows; гарантированный CloseClipboard.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let result = if !handle.is_null() {
            let ptr = GlobalLock(handle) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while len < 65_536 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(handle);
                Some(text)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

#[cfg(not(windows))]
pub fn read_clipboard_text() -> Option<String> {
    None
}

/// Записывает UTF-8 текст в системный буфер обмена Windows.
#[cfg(windows)]
pub fn write_clipboard_text(text: &str) -> Result<()> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };

    const CF_UNICODETEXT: u32 = 13;

    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    // SAFETY: выделяем GlobalAlloc(GMEM_MOVEABLE), копируем UTF-16, передаём владение SetClipboardData.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err(GudiniError::Format("Буфер обмена Windows занят.".to_owned()));
        }
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if mem.is_null() {
            CloseClipboard();
            return Err(GudiniError::Format(
                "Не удалось выделить память для буфера обмена.".to_owned(),
            ));
        }
        let ptr = GlobalLock(mem) as *mut u16;
        if ptr.is_null() {
            CloseClipboard();
            return Err(GudiniError::Format(
                "Не удалось записать данные в буфер обмена.".to_owned(),
            ));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        GlobalUnlock(mem);
        SetClipboardData(CF_UNICODETEXT, mem);
        CloseClipboard();
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn write_clipboard_text(_text: &str) -> Result<()> {
    Err(GudiniError::Format(
        "Буфер обмена поддерживается только на Windows.".to_owned(),
    ))
}

/// Однократно запускает `gudini-service.exe --install` с запросом UAC (`runas`).
#[cfg(windows)]
pub fn launch_service_install_elevated(service_exe: &Path) -> Result<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    if !gudini_core::service_ipc::installed_service_path(service_exe) {
        return Err(GudiniError::CoreLaunch("Установка службы доступна только после установки Gudini через setup.exe.".to_owned()));
    }
    if !service_exe.exists() {
        return Err(GudiniError::CoreLaunch(format!(
            "Файл службы не найден: {}",
            service_exe.display()
        )));
    }
    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = format!("{}\0", service_exe.display()).encode_utf16().collect();
    let params: Vec<u16> = "--install\0".encode_utf16().collect();

    // SAFETY: стандартный запуск дочернего процесса с UAC через ShellExecuteW.
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_HIDE,
        )
    } as isize;
    if res <= 32 {
        return Err(GudiniError::AccessDenied(
            "Установка службы отменена или отклонена системой Windows.".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_service_install_elevated(_service_exe: &Path) -> Result<()> {
    Err(GudiniError::AccessDenied(
        "Установка службы Windows недоступна на этой платформе.".to_owned(),
    ))
}

#[cfg(windows)]
fn build_dialog_filter(label: &str, pattern: &str) -> Vec<u16> {
    let mut filter = Vec::new();
    filter.extend(label.encode_utf16());
    filter.push(0);
    filter.extend(pattern.encode_utf16());
    filter.push(0);
    filter.push(0);
    filter
}

/// Открывает нативный диалог выбора файла Windows (`GetOpenFileNameW`).
#[cfg(windows)]
pub fn pick_file_dialog(title: &str, filter_label: &str, filter_pattern: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let mut file_buf = vec![0u16; 1024];
    let filter = build_dialog_filter(filter_label, filter_pattern);
    let wtitle: Vec<u16> = format!("{title}\0").encode_utf16().collect();

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrTitle = wtitle.as_ptr();
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

    // SAFETY: все указатели валидны на время вызова GetOpenFileNameW.
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    if len == 0 {
        None
    } else {
        Some(String::from_utf16_lossy(&file_buf[..len]))
    }
}

#[cfg(not(windows))]
pub fn pick_file_dialog(_title: &str, _filter_label: &str, _filter_pattern: &str) -> Option<String> {
    None
}

/// Открывает нативный диалог сохранения файла Windows (`GetSaveFileNameW`).
#[cfg(windows)]
pub fn save_file_dialog(
    title: &str,
    filter_label: &str,
    filter_pattern: &str,
    default_name: &str,
) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let mut file_buf = vec![0u16; 1024];
    let default_u16: Vec<u16> = default_name.encode_utf16().collect();
    let copy_len = default_u16.len().min(file_buf.len() - 1);
    file_buf[..copy_len].copy_from_slice(&default_u16[..copy_len]);

    let filter = build_dialog_filter(filter_label, filter_pattern);
    let wtitle: Vec<u16> = format!("{title}\0").encode_utf16().collect();

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrTitle = wtitle.as_ptr();
    ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

    // SAFETY: все указатели валидны на время вызова GetSaveFileNameW.
    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    if len == 0 {
        None
    } else {
        Some(String::from_utf16_lossy(&file_buf[..len]))
    }
}

#[cfg(not(windows))]
pub fn save_file_dialog(
    _title: &str,
    _filter_label: &str,
    _filter_pattern: &str,
    _default_name: &str,
) -> Option<String> {
    None
}
