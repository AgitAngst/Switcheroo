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

static GLOBAL: std::sync::OnceLock<std::sync::Mutex<Option<MutexGuard>>> =
    std::sync::OnceLock::new();

/// Захватить глобальный guard процесса; повторные вызовы в том же процессе
/// (тест-открытие после настроек) идут через тот же guard. Неудачная попытка
/// не запоминается: после выхода прежнего экземпляра (обновление/перезапуск)
/// захват можно повторить.
pub fn acquire_global() -> Result<(), AlreadyRunning> {
    let slot = GLOBAL.get_or_init(|| std::sync::Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return Ok(());
    }
    let acquired = MutexGuard::acquire_named(REAL_NAME)?;
    *guard = Some(acquired);
    Ok(())
}

/// Есть ли окно «Switcheroo» (видимое или скрытое/свёрнутое) у какого-либо
/// экземпляра.
pub fn existing_window_present() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
        let wide: Vec<u16> = "Switcheroo"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        !unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) }.is_null()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Best-effort: поднять уже открытое окно «Switcheroo» на передний план,
/// скрытое показать, свёрнутое восстановить. `true` — окно нашлось.
pub fn foreground_existing_window() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, FindWindowW, IsIconic, IsWindowVisible, SW_RESTORE, SW_SHOW,
            SetForegroundWindow, ShowWindow,
        };
        let wide: Vec<u16> = "Switcheroo"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
        if !hwnd.is_null() {
            unsafe {
                if IsWindowVisible(hwnd) == 0 {
                    ShowWindow(hwnd, SW_SHOW);
                }
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                BringWindowToTop(hwnd);
                SetForegroundWindow(hwnd);
            }
            true
        } else {
            false
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Завершить зависшие фоновые экземпляры Switcheroo без окна (держат мьютекс
/// единственного экземпляра, из-за чего новые запуски молча выходят, а ссылки
/// теряются). Вызывается только когда мьютекс занят, а окна «Switcheroo» нет
/// даже после ожидания; текущий процесс и процессы с другим именем не трогаются.
pub fn stop_stale_background_instances() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcessId, OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };
        let me = unsafe { GetCurrentProcessId() };
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snapshot, &mut entry) != 0;
            while ok {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
                if entry.th32ProcessID != me
                    && (name == "switcheroo.exe" || name == "switcheroo-gpui.exe")
                {
                    let handle = OpenProcess(PROCESS_TERMINATE, 0, entry.th32ProcessID);
                    if !handle.is_null() {
                        TerminateProcess(handle, 1);
                        CloseHandle(handle);
                    }
                }
                ok = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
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
