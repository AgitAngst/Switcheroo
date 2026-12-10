//! Единственный экземпляр приложения (GUI-режимы): именованный мьютекс
//! `Local\SwitcherooSingleInstance` на весь жизненный цикл процесса.
//!
//! Глобальный путь хранит guard в `OnceLock` — он никогда не дропается,
//! поэтому хэндл мьютекса живёт до выхода процесса (Drop с CloseHandle
//! нужен только владеющим тестам). Не-Windows: guard всегда «захвачен».

/// Имя мьютекса песочницы-сессии (без привилегий для Global\).
pub const REAL_NAME: &str = r"Local\SwitcherooSingleInstance";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlreadyRunning;

#[cfg(windows)]
pub struct MutexGuard {
    handle: usize,
}

#[cfg(not(windows))]
pub struct MutexGuard;

impl MutexGuard {
    /// Захватить именованный мьютекс; второй захват того же имени в любом
    /// процессе (включая этот) сообщает `AlreadyRunning`.
    pub fn acquire_named(name: &str) -> Result<MutexGuard, AlreadyRunning> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
            use windows_sys::Win32::System::Threading::CreateMutexW;
            let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, wide.as_ptr()) };
            if handle.is_null() {
                // Создание мьютекса не удалось — не мешаем запуску: guard без хэндла.
                return Ok(MutexGuard { handle: 0 });
            }
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                unsafe { CloseHandle(handle) };
                return Err(AlreadyRunning);
            }
            Ok(MutexGuard {
                handle: handle as usize,
            })
        }
        #[cfg(not(windows))]
        {
            let _ = name;
            Ok(MutexGuard)
        }
    }
}

#[cfg(windows)]
impl Drop for MutexGuard {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.handle as _);
            }
        }
    }
}

static GLOBAL: std::sync::OnceLock<Option<MutexGuard>> = std::sync::OnceLock::new();

/// Захватить глобальный guard процесса однократно; повторные вызовы в том же
/// процессе (тест-открытие после настроек) идут через тот же guard.
pub fn acquire_global() -> Result<(), AlreadyRunning> {
    let cell = GLOBAL.get_or_init(|| MutexGuard::acquire_named(REAL_NAME).ok());
    match cell {
        Some(_) => Ok(()),
        None => Err(AlreadyRunning),
    }
}

/// Best-effort: поднять уже открытое окно «Switcheroo» на передний план.
pub fn foreground_existing_window() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, FindWindowW, SetForegroundWindow,
        };
        let wide: Vec<u16> = "Switcheroo"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
        if !hwnd.is_null() {
            unsafe {
                BringWindowToTop(hwnd);
                SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn second_acquire_of_same_name_reports_exists() {
        let name = format!(r"Local\SwitcherooSingleInstanceTest{}", std::process::id());
        let first = MutexGuard::acquire_named(&name).expect("первый захват успешен");
        assert!(matches!(
            MutexGuard::acquire_named(&name),
            Err(AlreadyRunning)
        ));
        drop(first);
        assert!(MutexGuard::acquire_named(&name).is_ok());
    }

    #[cfg(not(windows))]
    #[test]
    fn acquire_always_succeeds_off_windows() {
        assert!(MutexGuard::acquire_named(REAL_NAME).is_ok());
        assert!(MutexGuard::acquire_named(REAL_NAME).is_ok());
    }
}
