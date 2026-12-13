//! Исходное приложение при входе: оценка по переднему окну Windows.
//!
//! Вызывающий определяет источник в самом начале маршрута, пока окно
//! Switcheroo ещё не забрало фокус: переднее окно принадлежит приложению,
//! которое открыло ссылку (или оболочке/терминалу — оценка, а не обещание).
//! Заголовки окон здесь не читаются и нигде не хранятся: нужен только
//! нормализованный путь exe процесса переднего окна.
//!
//! Неизвестный источник (`None`: нет переднего окна, процесс не открылся,
//! это сам Switcheroo, вне Windows) совпадает только с правилами без
//! условия по источнику — правило с условием на нём не срабатывает
//! (см. `rules::best_rule_for_source`).

use crate::browsers::normalize_exe;

/// Привести путь exe источника к хранимой форме: нормализация в стиле
/// `normalize_exe` (нижний регистр, `\`, без кавычек и пробелов по краям);
/// пустой после нормализации — `None` (условие «любое приложение»).
pub fn clean_source_exe(raw: &str) -> Option<String> {
    let normalized = normalize_exe(raw);
    if normalized.is_empty() || normalized == "\"" {
        None
    } else {
        Some(normalized)
    }
}

/// Имя файла из уже нормализованного пути (после последнего `\`).
fn file_part(normalized: &str) -> &str {
    normalized.rsplit('\\').next().unwrap_or(normalized)
}

/// Совпадает ли условие правила с обнаруженным источником.
///
/// `rule_source` — хранимое условие (`None`/пустое — любое приложение,
/// совпадает всегда, даже при неизвестном источнике). При заданном условии
/// неизвестный источник (`None`) не совпадает никогда. Полный путь сравнивается
/// целиком (разделители и регистр нормализованы в [`clean_source_exe`]);
/// условие без каталога (только имя файла, как ввели текстом) совпадает по
/// имени файла с любым каталогом обнаруженного exe.
pub fn source_matches(rule_source: Option<&str>, detected: Option<&str>) -> bool {
    let Some(rule_source) = rule_source.and_then(clean_source_exe) else {
        return true;
    };
    let Some(detected) = detected.and_then(clean_source_exe) else {
        return false;
    };
    if rule_source.contains('\\') {
        rule_source == detected
    } else {
        file_part(&rule_source) == file_part(&detected)
    }
}

/// Определить exe приложения переднего окна сейчас; `None` — неизвестно.
///
/// Windows: `GetForegroundWindow` → pid (`GetWindowThreadProcessId`) →
/// `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` →
/// `QueryFullProcessImageNameW`. Переднее окно самого Switcheroo источником
/// не считается (запуск из открытого окна/настроек дал бы вечный само-совпадение).
/// Вне Windows источника нет — всегда `None`.
pub fn detect_source_exe() -> Option<String> {
    #[cfg(windows)]
    {
        detect_source_exe_windows()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn detect_source_exe_windows() -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut buffer = vec![0u16; 32768];
    let mut size = buffer.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size) };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        return None;
    }
    let end = (size as usize).min(buffer.len());
    let raw = String::from_utf16_lossy(&buffer[..end]);
    let source = clean_source_exe(&raw)?;
    // Собственное переднее окно — не источник (см. док выше модуля).
    if let Ok(current) = std::env::current_exe()
        && clean_source_exe(&current.to_string_lossy()) == Some(source.clone())
    {
        return None;
    }
    Some(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_normalizes_and_rejects_empty() {
        assert_eq!(
            clean_source_exe(r#"  "C:/Tools/Mail.EXE"  "#),
            Some(r"c:\tools\mail.exe".to_string())
        );
        assert_eq!(clean_source_exe(""), None);
        assert_eq!(clean_source_exe("   "), None);
        assert_eq!(clean_source_exe("\"\""), None);
    }

    #[test]
    fn generic_rule_matches_even_unknown_source() {
        assert!(source_matches(None, None));
        assert!(source_matches(None, Some(r"c:\tools\mail.exe")));
        assert!(source_matches(Some(""), None));
    }

    #[test]
    fn source_rule_never_matches_unknown_source() {
        assert!(!source_matches(Some(r"c:\tools\mail.exe"), None));
        assert!(!source_matches(Some("mail.exe"), None));
    }

    #[test]
    fn full_path_requires_same_path_case_and_slash_insensitive() {
        assert!(source_matches(
            Some(r"C:\Tools\Mail.exe"),
            Some(r"c:/tools/mail.exe")
        ));
        assert!(!source_matches(
            Some(r"c:\tools\mail.exe"),
            Some(r"d:\other\mail.exe")
        ));
        assert!(!source_matches(
            Some(r"c:\tools\mail.exe"),
            Some(r"c:\tools\other.exe")
        ));
    }

    #[test]
    fn bare_file_name_matches_any_directory() {
        assert!(source_matches(Some("MAIL.EXE"), Some(r"c:\tools\mail.exe")));
        assert!(!source_matches(
            Some("mail.exe"),
            Some(r"c:\tools\other.exe")
        ));
    }
}
