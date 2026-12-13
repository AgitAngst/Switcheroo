//! Пересылка URL уже работающему экземпляру: именованный канал
//! `\\.\pipe\SwitcherooSingleInstance-v1` (пространство имён сессии входа,
//! тот же пользователь). Одно сообщение на соединение: u32 LE длина + UTF-8.
//!
//! Контекст целиком живёт здесь ([`Incoming`]): адрес, необязательный источник
//! (нормализованный exe переднего окна при входе отправителя; заголовки не
//! передаются и не хранятся) и `force_picker` (Shift при открытии ссылки у
//! отправителя, по умолчанию `false`). Формат v2 — JSON-объект
//! `{"v":2,"url":…,"sourceExe":…,"forcePicker":…}` (необязательные поля
//! опускаются при значениях по умолчанию) — канонический для пары #1+#5:
//! источник и Shift едут в одном сообщении. Прежний формат — голый URL без
//! обёртки — по-прежнему читается (`source_exe: None`, `force_picker: false`);
//! заодно читается промежуточный кадр правки #5 (байт флагов + URL), биты
//! флагов кроме младшего игнорируются.
//! Сервер живёт потоком на весь процесс; канал наружу — глобальный mpsc,
//! который приложения дренируют в logic(). Не-Windows: сервер не стартует,
//! клиент всегда сообщает неудачу.

use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
pub const PIPE_NAME: &str = r"\\.\pipe\SwitcherooSingleInstance-v1";
#[cfg(any(windows, test))]
pub const MAX_FRAME: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(any(windows, test))]
pub enum FrameError {
    Oversize,
    InvalidUtf8,
    InvalidUrl,
    Truncated,
}

/// Сообщение канала целиком: адрес и переносимый с ним контекст входа.
/// `force_picker` — заготовка пункта #5 (по умолчанию `false`): получатель
/// обязан пробрасывать её дальше при замене адреса, не теряя на пересылках.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    pub url: String,
    /// Исходное приложение отправителя (нормализованный exe); `None` —
    /// неизвестно (прежний отправитель, не-Windows, переднего окна не было).
    pub source_exe: Option<String>,
    /// Для #5: показать окно выбора вместо прямого запуска по правилу.
    pub force_picker: bool,
}

impl Incoming {
    /// Голый адрес без контекста — как прежние сообщения.
    pub fn new(url: impl Into<String>) -> Self {
        Incoming {
            url: url.into(),
            source_exe: None,
            force_picker: false,
        }
    }

    /// Адрес с источником входа (`force_picker: false`).
    pub fn with_source(url: impl Into<String>, source_exe: Option<String>) -> Self {
        Incoming {
            url: url.into(),
            source_exe: source_exe.and_then(|s| crate::source_app::clean_source_exe(&s)),
            force_picker: false,
        }
    }

    /// Тот же контекст с другим адресом (замена ссылки маршрут не сбрасывает).
    #[allow(dead_code)]
    pub fn with_url(&self, url: impl Into<String>) -> Self {
        Incoming {
            url: url.into(),
            source_exe: self.source_exe.clone(),
            force_picker: self.force_picker,
        }
    }
}

/// Формат v2 на проводе (JSON); прежний формат — голый URL.
/// Только Windows/тесты упаковывают и разбирают кадр — на прочих целях
/// структура не строится, и Linux-clippy её честно помечает мёртвой.
#[cfg(any(windows, test))]
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct WireMessage {
    v: u32,
    url: String,
    #[serde(rename = "sourceExe", default, skip_serializing_if = "Option::is_none")]
    source_exe: Option<String>,
    #[serde(rename = "forcePicker", default, skip_serializing_if = "is_false")]
    force_picker: bool,
}

#[cfg(any(windows, test))]
fn is_false(value: &bool) -> bool {
    !*value
}

/// Упаковать URL в кадр: длина LE + байты; `None`, если длиннее лимита.
/// Прежний формат кадра (голый URL) — оставлен для совместимости отправителя.
#[cfg(any(windows, test))]
#[allow(dead_code)]
pub fn encode_frame(url: &str) -> Option<Vec<u8>> {
    framed(url.as_bytes())
}

/// Упаковать сообщение в кадр v2 (JSON внутри); `None`, если длиннее лимита
/// или адрес не http/https с хостом и не абсолютный локальный файл
/// (см. [`valid_url`]). Источник нормализуется при упаковке.
#[cfg(any(windows, test))]
pub fn encode_message(message: &Incoming) -> Option<Vec<u8>> {
    if !valid_url(&message.url) {
        return None;
    }
    let wire = WireMessage {
        v: 2,
        url: message.url.clone(),
        source_exe: message
            .source_exe
            .as_deref()
            .and_then(crate::source_app::clean_source_exe),
        force_picker: message.force_picker,
    };
    let payload = serde_json::to_string(&wire).ok()?;
    framed(payload.as_bytes())
}

#[cfg(any(windows, test))]
fn framed(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > MAX_FRAME {
        return None;
    }
    let mut out = Vec::with_capacity(4 + bytes.len());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
    Some(out)
}

/// Принять ровно один кадр из буфера соединения (прежний формат: только URL).
#[cfg(any(windows, test))]
#[allow(dead_code)]
pub fn decode_frame(bytes: &[u8]) -> Result<String, FrameError> {
    Ok(decode_message(bytes)?.url)
}

/// Принять ровно один кадр сообщения: формат v2 (JSON) или прежний голый URL.
/// Неизвестная версия JSON и не-URL после разбора — `InvalidUrl`.
#[cfg(any(windows, test))]
pub fn decode_message(bytes: &[u8]) -> Result<Incoming, FrameError> {
    if bytes.len() < 4 {
        return Err(FrameError::Truncated);
    }
    let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if len > MAX_FRAME {
        return Err(FrameError::Oversize);
    }
    if bytes.len() < 4 + len {
        return Err(FrameError::Truncated);
    }
    let payload = std::str::from_utf8(&bytes[4..4 + len]).map_err(|_| FrameError::InvalidUtf8)?;
    let trimmed = payload.trim();
    // Промежуточный формат #5: байт флагов + URL (первый байт не `h` JSON/URL;
    // остаток обязан быть валидным URL, иначе кадр — прежний голый URL ниже).
    let raw = payload.as_bytes();
    if raw.len() >= 2 && raw[0] < 0x80 && !trimmed.starts_with('{') && valid_url(&payload[1..]) {
        return Ok(Incoming {
            url: payload[1..].to_string(),
            source_exe: None,
            force_picker: raw[0] & 1 != 0,
        });
    }
    if trimmed.starts_with('{') {
        let wire: WireMessage =
            serde_json::from_str(trimmed).map_err(|_| FrameError::InvalidUrl)?;
        if wire.v != 2 || !valid_url(&wire.url) {
            return Err(FrameError::InvalidUrl);
        }
        return Ok(Incoming {
            url: wire.url,
            source_exe: wire
                .source_exe
                .as_deref()
                .and_then(crate::source_app::clean_source_exe),
            force_picker: wire.force_picker,
        });
    }
    if !valid_url(payload) {
        return Err(FrameError::InvalidUrl);
    }
    Ok(Incoming::new(payload.to_string()))
}

/// Годность адреса кадра: строгий http/https вход программы либо
/// синтаксически годный абсолютный локальный файл (`file://…` или голый
/// путь диска `.html`/`.htm`, см. `file_link`). Относительный голый путь
/// кадр не везёт (у получателя чужой текущий каталог): отправитель
/// разрешает его от своего каталога до маршрута. Кадр сам настройку
/// «локальные файлы» не решает — получатель гейтит принятое сообщение по
/// своим настройкам перед заменой показа.
#[cfg(any(windows, test))]
pub fn valid_url(url: &str) -> bool {
    crate::rules::valid_http_url(url) || crate::file_link::parse_file_input(url, None).is_some()
}

static CHANNEL: OnceLock<(
    std::sync::mpsc::Sender<Incoming>,
    Mutex<std::sync::mpsc::Receiver<Incoming>>,
)> = OnceLock::new();

/// Запустить сервер канала один раз на процесс (только экземпляр, выигравший мьютекс,
/// доходит сюда). Повторные вызовы того же процесса переиспользуют канал.
pub fn start_server_once() {
    CHANNEL.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Incoming>();
        spawn_server(tx.clone());
        (tx, Mutex::new(rx))
    });
}

pub fn server_alive() -> bool {
    CHANNEL.get().is_some()
}

/// Забрать все накопленные сообщения целиком (вызывающий решает last-wins сам).
pub fn drain_incoming() -> Vec<Incoming> {
    let Some((_, rx)) = CHANNEL.get() else {
        return Vec::new();
    };
    let Ok(rx) = rx.lock() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Ok(message) = rx.try_recv() {
        out.push(message);
    }
    out
}

#[cfg(windows)]
fn spawn_server(tx: std::sync::mpsc::Sender<Incoming>) {
    std::thread::spawn(move || server_loop(tx));
}

#[cfg(not(windows))]
fn spawn_server(_tx: std::sync::mpsc::Sender<Incoming>) {}

/// Клиент: отправить URL работающему экземпляру без контекста (прежний путь).
/// Успех — только при полной записи кадра. Сохранён как прежний входной путь
/// канала; основной путь с контекстом — [`send_message`].
#[allow(dead_code)]
pub fn send_url(url: &str) -> bool {
    send_message(&Incoming::new(url))
}

/// Клиент: отправить сообщение с контекстом работающему экземпляру.
pub fn send_message(message: &Incoming) -> bool {
    #[cfg(windows)]
    {
        send_message_windows(message)
    }
    #[cfg(not(windows))]
    {
        let _ = message;
        false
    }
}

#[cfg(windows)]
fn send_message_windows(message: &Incoming) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_NONE, OPEN_EXISTING, WriteFile,
    };
    const GENERIC_WRITE: u32 = 0x4000_0000;
    let Some(frame) = encode_message(message) else {
        return false;
    };
    let wide: Vec<u16> = PIPE_NAME.encode_utf16().chain(std::iter::once(0)).collect();
    for _attempt in 0..30 {
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_WRITE,
                FILE_SHARE_NONE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle as isize != -1 {
            let mut written_total = 0usize;
            let mut ok = true;
            while written_total < frame.len() {
                let mut written: u32 = 0;
                let chunk = &frame[written_total..];
                let res = unsafe {
                    WriteFile(
                        handle,
                        chunk.as_ptr(),
                        chunk.len() as u32,
                        &mut written,
                        std::ptr::null_mut(),
                    )
                };
                if res == 0 || written == 0 {
                    ok = false;
                    break;
                }
                written_total += written as usize;
            }
            unsafe { CloseHandle(handle) };
            if ok {
                return true;
            }
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

#[cfg(windows)]
fn read_exact(handle: windows_sys::Win32::Foundation::HANDLE, buf: &mut [u8]) -> bool {
    use windows_sys::Win32::Storage::FileSystem::ReadFile;
    let mut read_total = 0usize;
    while read_total < buf.len() {
        let mut read: u32 = 0;
        let chunk = &mut buf[read_total..];
        let res = unsafe {
            ReadFile(
                handle,
                chunk.as_mut_ptr(),
                chunk.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        };
        if res == 0 || read == 0 {
            return false;
        }
        read_total += read as usize;
    }
    true
}

#[cfg(windows)]
fn server_loop(tx: std::sync::mpsc::Sender<Incoming>) {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    // Серверный поток живёт весь процесс (detached): канал в пространстве имён
    // сессии входа принадлежит только этому пользователю; битые/большие кадры
    // отбрасываются без прекращения цикла.
    let wide: Vec<u16> = PIPE_NAME.encode_utf16().chain(std::iter::once(0)).collect();
    loop {
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                1, // PIPE_ACCESS_INBOUND
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                8192,
                4096,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            std::thread::sleep(std::time::Duration::from_millis(250));
            continue;
        }
        let connected = unsafe { ConnectNamedPipe(handle, std::ptr::null_mut()) };
        let already = unsafe { GetLastError() } == 535; // ERROR_PIPE_CONNECTED
        if connected == 0 && !already {
            unsafe { CloseHandle(handle) };
            continue;
        }
        handle_one_client(handle, &tx);
        unsafe {
            DisconnectNamedPipe(handle);
            CloseHandle(handle);
        }
    }
}

#[cfg(windows)]
fn handle_one_client(
    handle: windows_sys::Win32::Foundation::HANDLE,
    tx: &std::sync::mpsc::Sender<Incoming>,
) {
    let mut len_buf = [0u8; 4];
    if !read_exact(handle, &mut len_buf) {
        return;
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME {
        return; // oversize: соединение закрывается, цикл сервера продолжается
    }
    let mut buf = vec![0u8; len];
    if !read_exact(handle, &mut buf) {
        return;
    }
    let mut framed = Vec::with_capacity(4 + len);
    framed.extend_from_slice(&len_buf);
    framed.extend_from_slice(&buf);
    if let Ok(message) = decode_message(&framed) {
        let _ = tx.send(message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let frame = encode_frame("https://ru.youtube.com/watch?v=1").unwrap();
        assert_eq!(
            decode_frame(&frame).unwrap(),
            "https://ru.youtube.com/watch?v=1"
        );
    }

    #[test]
    fn oversize_rejected() {
        let big = format!("https://example.com/{}", "a".repeat(9000));
        assert!(encode_frame(&big).is_none());
        let mut framed = (9000u32).to_le_bytes().to_vec();
        framed.extend_from_slice(big.as_bytes());
        assert_eq!(decode_frame(&framed), Err(FrameError::Oversize));
    }

    #[test]
    fn invalid_utf8_rejected() {
        let mut framed = 2u32.to_le_bytes().to_vec();
        framed.extend_from_slice(&[0xFF, 0xFE]);
        assert_eq!(decode_frame(&framed), Err(FrameError::InvalidUtf8));
    }

    #[test]
    fn non_http_rejected() {
        assert_eq!(
            decode_frame(&encode_frame("ftp://example.com/").unwrap()),
            Err(FrameError::InvalidUrl)
        );
        assert_eq!(
            decode_frame(&encode_frame("example.com").unwrap()),
            Err(FrameError::InvalidUrl)
        );
        assert!(!valid_url("https://"));
        assert!(!valid_url("https://example.com/a b"));
    }

    #[test]
    fn truncated_rejected() {
        assert_eq!(decode_frame(&[1, 2]), Err(FrameError::Truncated));
        let mut framed = 10u32.to_le_bytes().to_vec();
        framed.extend_from_slice(b"abc");
        assert_eq!(decode_frame(&framed), Err(FrameError::Truncated));
    }

    #[test]
    fn message_roundtrip_carries_source_and_force_picker() {
        let message = Incoming {
            url: "https://ru.youtube.com/watch?v=1".to_string(),
            source_exe: Some("C:/Tools/Mail.EXE".to_string()),
            force_picker: true,
        };
        let frame = encode_message(&message).unwrap();
        assert_eq!(
            decode_message(&frame).unwrap(),
            Incoming {
                url: message.url,
                source_exe: Some(r"c:\tools\mail.exe".to_string()),
                force_picker: true,
            }
        );
    }

    #[test]
    fn message_defaults_omit_optional_fields_on_wire() {
        let frame = encode_message(&Incoming::new("https://example.com/")).unwrap();
        let payload = String::from_utf8_lossy(&frame[4..]).to_string();
        assert!(payload.contains("\"v\":2"), "{payload}");
        assert!(!payload.contains("sourceExe"), "{payload}");
        assert!(!payload.contains("forcePicker"), "{payload}");
        assert_eq!(
            decode_message(&frame).unwrap(),
            Incoming::new("https://example.com/")
        );
        // Пустой источник при упаковке — как отсутствующий.
        let blank = Incoming::with_source("https://example.com/", Some("  ".to_string()));
        assert_eq!(blank.source_exe, None);
    }

    #[test]
    fn legacy_plain_frame_reads_as_context_free_message() {
        // Прежний отправитель: кадр — голый URL; читатель видит defaults.
        let frame = encode_frame("https://example.com/a?b=1").unwrap();
        assert_eq!(
            decode_message(&frame).unwrap(),
            Incoming {
                url: "https://example.com/a?b=1".to_string(),
                source_exe: None,
                force_picker: false,
            }
        );
        // И прежний читатель URL видит тот же адрес в новом кадре v2.
        let modern = encode_message(&Incoming {
            url: "https://example.com/a".to_string(),
            source_exe: Some(r"c:\tools\mail.exe".to_string()),
            force_picker: true,
        })
        .unwrap();
        assert_eq!(decode_frame(&modern).unwrap(), "https://example.com/a");
    }

    #[test]
    fn bad_json_and_unknown_version_rejected() {
        let bad = framed(b"{not json").unwrap();
        assert_eq!(decode_message(&bad), Err(FrameError::InvalidUrl));
        let future = framed(br#"{"v":3,"url":"https://example.com/"}"#).unwrap();
        assert_eq!(decode_message(&future), Err(FrameError::InvalidUrl));
        let bad_url = framed(br#"{"v":2,"url":"ftp://example.com/"}"#).unwrap();
        assert_eq!(decode_message(&bad_url), Err(FrameError::InvalidUrl));
        assert!(encode_message(&Incoming::new("ftp://example.com/")).is_none());
    }

    #[test]
    fn flag_byte_frame_from_shift_build_reads_as_forced_without_source() {
        // Промежуточный формат #5: [байт флагов][URL], неизвестные биты
        // игнорируются, бит 0 — force_picker; источника в нём нет.
        let url = "https://example.com/a";
        let mut framed = ((url.len() + 1) as u32).to_le_bytes().to_vec();
        framed.push(0b0000_0011);
        framed.extend_from_slice(url.as_bytes());
        assert_eq!(
            decode_message(&framed).unwrap(),
            Incoming {
                url: url.to_string(),
                source_exe: None,
                force_picker: true,
            }
        );
        let mut plain = ((url.len() + 1) as u32).to_le_bytes().to_vec();
        plain.push(0);
        plain.extend_from_slice(url.as_bytes());
        assert_eq!(decode_message(&plain).unwrap(), Incoming::new(url));
    }

    #[test]
    fn file_frame_roundtrip_and_network_or_relative_rejected() {
        // Абсолютный файл едет кадром v2 как http-адрес; маршрутное решение
        // (настройка) — за получателем, кадр лишь не теряет форму.
        let message = Incoming {
            url: "file:///C:/docs/a.html".to_string(),
            source_exe: None,
            force_picker: true,
        };
        let frame = encode_message(&message).unwrap();
        assert_eq!(decode_message(&frame).unwrap(), message);
        let bare = encode_frame(r"C:\docs\a.html").unwrap();
        assert_eq!(decode_frame(&bare).unwrap(), r"C:\docs\a.html");
        // Сетевой путь в кадре негоден в обе стороны.
        assert!(encode_message(&Incoming::new("file://server/share/a.html")).is_none());
        assert!(encode_message(&Incoming::new(r"\\server\share\a.html")).is_none());
        let net = framed(br#"{"v":2,"url":"file://server/share/a.html"}"#).unwrap();
        assert_eq!(decode_message(&net), Err(FrameError::InvalidUrl));
        // Относительный голый путь кадр не везёт.
        assert!(encode_message(&Incoming::new("page.html")).is_none());
        assert!(encode_message(&Incoming::new(r"docs\a.html")).is_none());
        assert!(valid_url("file:///C:/docs/a.htm"));
        assert!(!valid_url("file:///C:/docs/a.txt"));
    }

    #[test]
    fn with_url_preserves_context() {
        let message = Incoming {
            url: "https://example.com/a".to_string(),
            source_exe: Some(r"c:\tools\mail.exe".to_string()),
            force_picker: true,
        };
        let replaced = message.with_url("https://example.com/b");
        assert_eq!(replaced.url, "https://example.com/b");
        assert_eq!(replaced.source_exe, message.source_exe);
        assert!(replaced.force_picker);
    }
}
