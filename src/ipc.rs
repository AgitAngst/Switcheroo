//! Пересылка URL уже работающему экземпляру: именованный канал
//! `\\.\pipe\SwitcherooSingleInstance-v1` (пространство имён сессии входа,
//! тот же пользователь). Одно сообщение на соединение: u32 LE длина полезной
//! нагрузки + нагрузка. Нагрузка нового формата: байт флагов (бит 0 —
//! `force_picker`: Shift был удержан в отправляющем процессе при открытии
//! ссылки) + UTF-8 URL; старый формат (только URL, без байта флагов) при
//! приёме читается как `force_picker: false` — первый байт URL всегда `h`,
//! поэтому форматы не путаются. Точка стыковки параллельной правки #1:
//! сообщение несёт поле `force_picker: bool` в [`IncomingUrl`].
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

/// Сообщение канала: адрес и одноразовый запрос окна выбора поверх правил
/// (`force_picker` — Shift удерживался при открытии в отправляющем процессе).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingUrl {
    pub url: String,
    pub force_picker: bool,
}

impl IncomingUrl {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            force_picker: false,
        }
    }
}

/// Упаковать сообщение в кадр: длина LE + [байт флагов][URL]; `None`, если URL
/// длиннее лимита. Байт флагов: бит 0 — `force_picker`, остальные пока нули
/// (приём неизвестные биты игнорирует — запас на правку #1).
#[cfg(any(windows, test))]
pub fn encode_frame(msg: &IncomingUrl) -> Option<Vec<u8>> {
    let bytes = msg.url.as_bytes();
    if bytes.len() > MAX_FRAME {
        return None;
    }
    let flags: u8 = if msg.force_picker { 1 } else { 0 };
    let mut out = Vec::with_capacity(4 + 1 + bytes.len());
    out.extend_from_slice(&((bytes.len() + 1) as u32).to_le_bytes());
    out.push(flags);
    out.extend_from_slice(bytes);
    Some(out)
}

/// Принять ровно один кадр из буфера соединения. Новый формат — с байтом
/// флагов; прежний (только URL) — `force_picker: false`.
#[cfg(any(windows, test))]
pub fn decode_frame(bytes: &[u8]) -> Result<IncomingUrl, FrameError> {
    if bytes.len() < 4 {
        return Err(FrameError::Truncated);
    }
    let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if len > MAX_FRAME + 1 {
        return Err(FrameError::Oversize);
    }
    if bytes.len() < 4 + len {
        return Err(FrameError::Truncated);
    }
    let payload = &bytes[4..4 + len];
    // Новый формат: байт флагов + URL. Детект по остатку: у прежнего кадра
    // (только URL) остаток после первого байта `h` валидным URL не бывает, а
    // неизвестные биты флагов игнорируются (запас на правку #1).
    if payload.len() >= 2
        && let Ok(rest) = std::str::from_utf8(&payload[1..])
        && valid_url(rest)
    {
        return Ok(IncomingUrl {
            url: rest.to_string(),
            force_picker: payload[0] & 1 != 0,
        });
    }
    let url = std::str::from_utf8(payload).map_err(|_| FrameError::InvalidUtf8)?;
    if !valid_url(url) {
        return Err(FrameError::InvalidUrl);
    }
    Ok(IncomingUrl::new(url))
}

#[cfg(any(windows, test))]
pub fn valid_url(url: &str) -> bool {
    let lower = url.to_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    !crate::rules::host_of(url).is_empty()
}

static CHANNEL: OnceLock<(
    std::sync::mpsc::Sender<IncomingUrl>,
    Mutex<std::sync::mpsc::Receiver<IncomingUrl>>,
)> = OnceLock::new();

/// Запустить сервер канала один раз на процесс (только экземпляр, выигравший мьютекс,
/// доходит сюда). Повторные вызовы того же процесса переиспользуют канал.
pub fn start_server_once() {
    CHANNEL.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<IncomingUrl>();
        spawn_server(tx.clone());
        (tx, Mutex::new(rx))
    });
}

pub fn server_alive() -> bool {
    CHANNEL.get().is_some()
}

/// Забрать все накопленные сообщения (вызывающий решает last-wins сам).
pub fn drain_incoming() -> Vec<IncomingUrl> {
    let Some((_, rx)) = CHANNEL.get() else {
        return Vec::new();
    };
    let Ok(rx) = rx.lock() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Ok(url) = rx.try_recv() {
        out.push(url);
    }
    out
}

#[cfg(windows)]
fn spawn_server(tx: std::sync::mpsc::Sender<IncomingUrl>) {
    std::thread::spawn(move || server_loop(tx));
}

#[cfg(not(windows))]
fn spawn_server(_tx: std::sync::mpsc::Sender<IncomingUrl>) {}

/// Клиент: отправить сообщение (с `force_picker`) работающему экземпляру.
/// Успех — только при полной записи кадра.
pub fn send_incoming(msg: &IncomingUrl) -> bool {
    #[cfg(windows)]
    {
        send_url_windows(msg)
    }
    #[cfg(not(windows))]
    {
        let _ = msg;
        false
    }
}

#[cfg(windows)]
fn send_url_windows(msg: &IncomingUrl) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_NONE, OPEN_EXISTING, WriteFile,
    };
    const GENERIC_WRITE: u32 = 0x4000_0000;
    let Some(frame) = encode_frame(msg) else {
        return false;
    };
    if !valid_url(&msg.url) {
        return false;
    }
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
fn server_loop(tx: std::sync::mpsc::Sender<IncomingUrl>) {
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
    tx: &std::sync::mpsc::Sender<IncomingUrl>,
) {
    let mut len_buf = [0u8; 4];
    if !read_exact(handle, &mut len_buf) {
        return;
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME + 1 {
        return; // oversize: соединение закрывается, цикл сервера продолжается
    }
    let mut buf = vec![0u8; len];
    if !read_exact(handle, &mut buf) {
        return;
    }
    let mut framed = Vec::with_capacity(4 + len);
    framed.extend_from_slice(&len_buf);
    framed.extend_from_slice(&buf);
    if let Ok(msg) = decode_frame(&framed) {
        let _ = tx.send(msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let frame = encode_frame(&IncomingUrl::new("https://ru.youtube.com/watch?v=1")).unwrap();
        assert_eq!(
            decode_frame(&frame).unwrap(),
            IncomingUrl::new("https://ru.youtube.com/watch?v=1")
        );
    }

    #[test]
    fn frame_roundtrip_carries_force_picker() {
        let forced = IncomingUrl {
            url: "https://example.com/".to_string(),
            force_picker: true,
        };
        let frame = encode_frame(&forced).unwrap();
        assert_eq!(decode_frame(&frame).unwrap(), forced);
        // Байт флагов равен 1, длина полезной нагрузки — URL + 1.
        assert_eq!(frame[4], 1);
    }

    #[test]
    fn legacy_frame_without_flags_byte_decodes_as_not_forced() {
        // Прежний формат: длина + только URL — читается с force_picker=false,
        // чтобы уже работающий экземпляр прежней сборки принял новый кадр
        // неправильно не мог, а новый — старый мог (смешанный запуск на обновлении).
        let url = "https://example.com/a";
        let mut framed = (url.len() as u32).to_le_bytes().to_vec();
        framed.extend_from_slice(url.as_bytes());
        assert_eq!(decode_frame(&framed).unwrap(), IncomingUrl::new(url));
        // Неизвестные биты флагов (запас на правку #1) игнорируются, бит 0 читается.
        let mut future = ((url.len() + 1) as u32).to_le_bytes().to_vec();
        future.push(0b0000_0011);
        future.extend_from_slice(url.as_bytes());
        assert_eq!(
            decode_frame(&future).unwrap(),
            IncomingUrl {
                url: url.to_string(),
                force_picker: true,
            }
        );
    }

    #[test]
    fn oversize_rejected() {
        let big = format!("https://example.com/{}", "a".repeat(9000));
        assert!(encode_frame(&IncomingUrl::new(&big)).is_none());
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
            decode_frame(&encode_frame(&IncomingUrl::new("ftp://example.com/")).unwrap()),
            Err(FrameError::InvalidUrl)
        );
        assert_eq!(
            decode_frame(&encode_frame(&IncomingUrl::new("example.com")).unwrap()),
            Err(FrameError::InvalidUrl)
        );
        assert!(!valid_url("https://"));
    }

    #[test]
    fn truncated_rejected() {
        assert_eq!(decode_frame(&[1, 2]), Err(FrameError::Truncated));
        let mut framed = 10u32.to_le_bytes().to_vec();
        framed.extend_from_slice(b"abc");
        assert_eq!(decode_frame(&framed), Err(FrameError::Truncated));
    }
}
