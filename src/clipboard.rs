//! Режим `--clipboard`: одна ссылка http/https из буфера обмена — в окно
//! выбора, без автозапуска по правилам.
//!
//! Буфер читается ровно один раз, в момент запуска процесса (нажатие
//! горячей клавиши ярлыка или ручной `--clipboard`); постоянного чтения
//! буфера и фонового процесса нет. Валидность — та же строгая проверка,
//! что у входа программы (`rules::valid_http_url`): явная схема
//! http/https, непустой хост, без пробелов и управляющих символов.
//! Текст обязан быть одной ссылкой целиком (краевые пробелы обрезаются):
//! несколько токенов, текст рядом со ссылкой и пустой буфер — отказ с
//! кодом выхода 1 и строкой в журнал, окно не открывается.
//!
//! Сообщение маршруту: `source_exe: None` (источник для ссылки из буфера
//! не определяется — это действие пользователя, а не переход по ссылке
//! из приложения) и `force_picker: true` — как удержанный Shift при
//! открытии ссылки: совпавшее общее правило только предвыбирает цель в
//! окне выбора, прямого запуска и «Не открывать» не происходит
//! (`effective_route` в main, `incoming_may_direct_launch` в picker).
//! Уже открытому экземпляру сообщение уходит тем же именованным каналом
//! (`run_url` → IPC), что и ссылка аргументом.

use std::fmt;

/// Верхняя граница длины принятой ссылки: буфер целиком с одним адресом
/// длиннее этого не считается «одной ссылкой»; заодно принятый адрес
/// всегда укладывается в кадр канала (максимум 8192 байта JSON).
pub const MAX_CLIPBOARD_URL_CHARS: usize = 8000;

/// Отказ разбора буфера одной ссылкой. Тексты — журнальные (консоль
/// по-английски), причина одна на каждый случай.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardUrlError {
    /// Буфер пуст или состоит только из пробелов.
    Empty,
    /// В буфере больше одного токена (текст, вторая ссылка, перенос внутри).
    NotSingleLink,
    /// Один токен, но не валидный http/https адрес.
    InvalidHttpUrl,
    /// Одна ссылка, но длиннее [`MAX_CLIPBOARD_URL_CHARS`].
    TooLong,
}

impl fmt::Display for ClipboardUrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ClipboardUrlError::Empty => "the clipboard is empty",
            ClipboardUrlError::NotSingleLink => "the clipboard does not contain exactly one link",
            ClipboardUrlError::InvalidHttpUrl => {
                "the clipboard text is not a valid http/https link"
            }
            ClipboardUrlError::TooLong => "the link in the clipboard is too long",
        };
        f.write_str(text)
    }
}

impl std::error::Error for ClipboardUrlError {}

/// Разобрать текст буфера в одну ссылку: краевые пробелы обрезаются,
/// внутри пробелов и управляющих символов быть не должно (иначе это уже
/// не «одна ссылка»), дальше — строгая проверка входа программы.
pub fn parse_clipboard_url(text: &str) -> Result<String, ClipboardUrlError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(ClipboardUrlError::Empty);
    }
    if trimmed.chars().count() > MAX_CLIPBOARD_URL_CHARS {
        return Err(ClipboardUrlError::TooLong);
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ClipboardUrlError::NotSingleLink);
    }
    if !crate::rules::valid_http_url(trimmed) {
        return Err(ClipboardUrlError::InvalidHttpUrl);
    }
    Ok(trimmed.to_string())
}

/// Сообщение маршруту для ссылки из буфера: без источника и с
/// принудительным окном выбора (правила ничего не запускают сами).
pub fn message_for(url: String) -> crate::ipc::Incoming {
    crate::ipc::Incoming {
        url,
        source_exe: None,
        force_picker: true,
    }
}

/// Прочитать текст буфера обмена (CF_UNICODETEXT): открыть, скопировать
/// под замок глобальной памяти, закрыть — одним снимком на вызов.
/// Не-Windows: честный отказ, буфера там нет.
pub fn read_clipboard_text() -> Result<String, String> {
    #[cfg(windows)]
    {
        read_clipboard_text_windows()
    }
    #[cfg(not(windows))]
    {
        Err("the clipboard is only available on Windows".to_string())
    }
}

/// CF_UNICODETEXT (формат 13 из Win32_System_Ole не тянем ради одной
/// константы: у `windows-sys` фича Ole не включена, а значение стабильно).
#[cfg(windows)]
const CF_UNICODETEXT: u32 = 13;

#[cfg(windows)]
fn read_clipboard_text_windows() -> Result<String, String> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    // Буфер мог держать другой процесс в момент нажатия: несколько
    // коротких попыток открытия, дальше — отказ с причиной, без зависания.
    let mut opened = false;
    for attempt in 0..10 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            opened = true;
            break;
        }
    }
    if !opened {
        return Err(format!("could not open the clipboard (error {})", unsafe {
            GetLastError()
        }));
    }
    // Дальше буфер закрывается на любом выходе — снимок успешен только
    // с закрытым буфером (иначе владелец буфера зависнет для других).
    let result = (|| {
        if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } == 0 {
            return Err("the clipboard does not contain text".to_string());
        }
        let handle = unsafe { GetClipboardData(CF_UNICODETEXT) };
        if handle.is_null() {
            return Err(format!("could not read the clipboard (error {})", unsafe {
                GetLastError()
            }));
        }
        let size = unsafe { GlobalSize(handle) };
        if size == 0 {
            return Err("the clipboard is empty".to_string());
        }
        let locked = unsafe { GlobalLock(handle) };
        if locked.is_null() {
            return Err(format!(
                "could not lock the clipboard contents (error {})",
                unsafe { GetLastError() }
            ));
        }
        let units = size / 2;
        let slice = unsafe { std::slice::from_raw_parts(locked.cast::<u16>(), units) };
        let end = slice.iter().position(|&u| u == 0).unwrap_or(units);
        let text = String::from_utf16_lossy(&slice[..end]);
        unsafe { GlobalUnlock(handle) };
        // Потерянные единицы (битый UTF-16) ссылкой не станут: проверка
        // выше по валидности это и без того отрежет.
        Ok(text)
    })();
    unsafe { CloseClipboard() };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_link_with_edge_whitespace_is_accepted() {
        assert_eq!(
            parse_clipboard_url("  https://example.com/a?b=1\r\n").unwrap(),
            "https://example.com/a?b=1"
        );
        assert_eq!(
            parse_clipboard_url("HTTP://Example.COM/Path").unwrap(),
            "HTTP://Example.COM/Path"
        );
    }

    #[test]
    fn empty_and_whitespace_only_are_empty() {
        assert_eq!(parse_clipboard_url(""), Err(ClipboardUrlError::Empty));
        assert_eq!(
            parse_clipboard_url(" \t\r\n"),
            Err(ClipboardUrlError::Empty)
        );
    }

    #[test]
    fn text_around_link_is_not_a_single_link() {
        // Текст рядом, вторая ссылка и перенос внутри — не «одна ссылка»:
        // молча вырезать адрес из буфера режим не обещает.
        for text in [
            "open https://example.com/",
            "https://example.com/ and https://example.org/",
            "https://example.com/\nhttps://example.org/",
            "см. https://example.com/",
        ] {
            assert_eq!(
                parse_clipboard_url(text),
                Err(ClipboardUrlError::NotSingleLink),
                "{text}"
            );
        }
    }

    #[test]
    fn non_http_single_token_is_an_invalid_link() {
        for text in [
            "ftp://example.com/",
            "example.com/page",
            "https://",
            "mailto:someone@example.com",
        ] {
            assert_eq!(
                parse_clipboard_url(text),
                Err(ClipboardUrlError::InvalidHttpUrl),
                "{text}"
            );
        }
        // Пробел внутри токена — это уже два токена, а не «плохая ссылка».
        assert_eq!(
            parse_clipboard_url("https://exa mple.com/"),
            Err(ClipboardUrlError::NotSingleLink)
        );
    }

    #[test]
    fn overly_long_single_link_is_rejected() {
        let long = format!("https://example.com/{}", "a".repeat(8100));
        assert_eq!(parse_clipboard_url(&long), Err(ClipboardUrlError::TooLong));
    }

    #[test]
    fn clipboard_message_forces_picker_without_source() {
        let message = message_for("https://example.com/".to_string());
        assert_eq!(message.url, "https://example.com/");
        assert_eq!(message.source_exe, None);
        assert!(message.force_picker);
    }
}
