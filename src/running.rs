//! Запущены ли браузеры: один снимок процессов на показ окна выбора.
//!
//! Windows: `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` один раз за показ
//! (не на кадр, как кэш значков exe); совпадение — по имени файла exe без
//! регистра. Не Windows или сбой снимка — пустой набор, и running-меток нет.
//! Сравнение только по имени файла: путь, сессия и главное окно не проверяются
//! (осознанно проще mortenn, см. гайдлайн §11).

use std::collections::HashSet;

/// Имя файла exe для сравнения: без каталога и кавычек, в нижнем регистре.
pub(crate) fn exe_file_name(exe: &str) -> String {
    let file = exe
        .trim()
        .trim_matches('"')
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(exe);
    file.trim().trim_matches('"').to_lowercase()
}

/// Запущен ли exe с этим именем файла среди имён снимка (без регистра).
pub(crate) fn is_running(exe: &str, running_names: &HashSet<String>) -> bool {
    let wanted = exe_file_name(exe);
    !wanted.is_empty()
        && running_names
            .iter()
            .any(|name| exe_file_name(name) == wanted)
}

/// Флаги «запущен» по порядку exe списка браузеров.
pub(crate) fn running_flags(exes: &[String], running_names: &HashSet<String>) -> Vec<bool> {
    exes.iter()
        .map(|exe| is_running(exe, running_names))
        .collect()
}

/// Один снимок имён процессов сейчас; вне Windows — пустой набор.
#[cfg(windows)]
pub(crate) fn snapshot_running_names() -> HashSet<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut names = HashSet::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return names;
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
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            let normalized = exe_file_name(&name);
            if !normalized.is_empty() {
                names.insert(normalized);
            }
            ok = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    names
}

#[cfg(not(windows))]
pub(crate) fn snapshot_running_names() -> HashSet<String> {
    HashSet::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> HashSet<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn matches_by_file_name_case_insensitive() {
        let running = names(&["Chrome.EXE", "firefox.exe", "msedge.exe"]);
        assert!(is_running(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            &running
        ));
        assert!(is_running(r"C:\FF\FIREFOX.EXE", &running));
        assert!(!is_running(r"C:\X\brave.exe", &running));
        // Голое имя в снимке против полного пути и наоборот.
        assert!(is_running(
            "chrome.exe",
            &names(&[r"D:\Browsers\Chrome.exe"])
        ));
    }

    #[test]
    fn flags_follow_browser_order() {
        let exes = vec![
            r"C:\X\chrome.exe".to_string(),
            r"C:\X\brave.exe".to_string(),
            r"C:\X\firefox.exe".to_string(),
        ];
        assert_eq!(
            running_flags(&exes, &names(&["firefox.exe", "chrome.exe"])),
            [true, false, true]
        );
        assert_eq!(running_flags(&exes, &HashSet::new()), [false, false, false]);
    }

    #[test]
    fn empty_names_never_match() {
        assert!(!is_running("", &names(&["chrome.exe"])));
        assert!(!is_running(r"C:\X\chrome.exe", &names(&[""])));
    }
}
