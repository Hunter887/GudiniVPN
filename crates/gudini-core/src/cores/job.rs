//! Zero-orphan обёртка над Windows Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`).
//! При падении или принудительном завершении клиента Windows автоматически закрывает
//! все дочерние процессы `sing-box`, `xray` и `mihomo`.

use crate::error::{GudiniError, Result};

#[cfg(windows)]
pub struct JobObject {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

// SAFETY: HANDLE Windows Job Object безопасен для передачи и использования из разных потоков.
#[cfg(windows)]
unsafe impl Send for JobObject {}
#[cfg(windows)]
unsafe impl Sync for JobObject {}

#[cfg(windows)]
impl JobObject {
    pub fn new() -> Result<Self> {
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        // SAFETY: создание безымянного Job Object с параметрами по умолчанию.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(GudiniError::CoreLaunch(format!(
                "CreateJobObjectW: {}",
                std::io::Error::last_os_error()
            )));
        }

        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

        // SAFETY: размер и указатель соответствуют структуре `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`.
        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(handle);
            }
            return Err(GudiniError::CoreLaunch(format!(
                "SetInformationJobObject: {err}"
            )));
        }

        Ok(Self { handle })
    }

    pub fn assign_pid(&self, pid: u32) -> Result<()> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        // SAFETY: запрашиваем минимальные права, нужные для `AssignProcessToJobObject`.
        let proc_handle =
            unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
        if proc_handle.is_null() {
            return Err(GudiniError::CoreLaunch(format!(
                "OpenProcess({pid}): {}",
                std::io::Error::last_os_error()
            )));
        }

        // SAFETY: оба дескриптора валидны; `proc_handle` гарантированно закрывается ниже.
        let ok = unsafe { AssignProcessToJobObject(self.handle, proc_handle) };
        let err = if ok == 0 {
            Some(std::io::Error::last_os_error())
        } else {
            None
        };
        unsafe {
            CloseHandle(proc_handle);
        }

        if let Some(e) = err {
            return Err(GudiniError::CoreLaunch(format!(
                "AssignProcessToJobObject({pid}): {e}"
            )));
        }
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for JobObject {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: дескриптор принадлежит `JobObject` и закрывается ровно один раз.
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

#[cfg(not(windows))]
pub struct JobObject;

#[cfg(not(windows))]
impl JobObject {
    pub fn new() -> Result<Self> {
        Ok(Self)
    }

    pub fn assign_pid(&self, _pid: u32) -> Result<()> {
        let _ = GudiniError::CoreLaunch;
        Ok(())
    }
}
