//! Пересылка URL уже работающему экземпляру: именованный канал
//! `\\.\pipe\SwitcherooSingleInstance-v1` (пространство имён сессии входа,
//! тот же пользователь). Одно сообщение на соединение: u32 LE длина + UTF-8 URL.
//! Сервер живёт потоком на весь процесс; канал наружу — глобальный mpsc,
//! который приложения дренируют в logic(). Не-Windows: сервер не стартует,
//! клиент всегда сообщает неудачу.

use std::sync::{Mutex, OnceLock};

#[cfg(any(windows, test))]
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

/// Упаковать URL в кадр: длина LE + байты; `None`, если длиннее лимита.
#[cfg(any(windows, test))]
pub fn encode_frame(url: &str) -> Option<Vec<u8>> {
    let bytes = url.as_bytes();
    if bytes.len() > MAX_FRAME {
        return None;
    }
    let mut out = Vec::with_capacity(4 + bytes.len());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
    Some(out)
}

/// Принять ровно один кадр из буфера соединения.
#[cfg(any(windows, test))]
pub fn decode_frame(bytes: &[u8]) -> Result<String, FrameError> {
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
    let url = std::str::from_utf8(&bytes[4..4 + len]).map_err(|_| FrameError::InvalidUtf8)?;
    if !valid_url(url) {
        return Err(FrameError::InvalidUrl);
    }
    Ok(url.to_string())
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
    std::sync::mpsc::Sender<String>,
    Mutex<std::sync::mpsc::Receiver<String>>,
)> = OnceLock::new();

/// Запустить сервер канала один раз на процесс (только экземпляр, выигравший мьютекс,
/// доходит сюда). Повторные вызовы того же процесса переиспользуют канал.
pub fn start_server_once() {
    CHANNEL.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        spawn_server(tx.clone());
        (tx, Mutex::new(rx))
    });
}

pub fn server_alive() -> bool {
    CHANNEL.get().is_some()
}

/// Забрать все накопленные URL (вызывающий решает last-wins сам).
pub fn drain_incoming() -> Vec<String> {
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
fn spawn_server(tx: std::sync::mpsc::Sender<String>) {
    std::thread::spawn(move || server_loop(tx));
}

#[cfg(not(windows))]
fn spawn_server(_tx: std::sync::mpsc::Sender<String>) {}

/// Клиент: отправить URL работающему экземпляру. Успех — только при полной записи кадра.
pub fn send_url(url: &str) -> bool {
    #[cfg(windows)]
    {
        send_url_windows(url)
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        false
    }
}

#[cfg(windows)]
fn send_url_windows(url: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_NONE, OPEN_EXISTING, WriteFile,
    };
    const GENERIC_WRITE: u32 = 0x4000_0000;
    let Some(frame) = encode_frame(url) else {
        return false;
    };
    if !valid_url(url) {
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
fn server_loop(tx: std::sync::mpsc::Sender<String>) {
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
    tx: &std::sync::mpsc::Sender<String>,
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
    if let Ok(url) = decode_frame(&framed) {
        let _ = tx.send(url);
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
    }

    #[test]
    fn truncated_rejected() {
        assert_eq!(decode_frame(&[1, 2]), Err(FrameError::Truncated));
        let mut framed = 10u32.to_le_bytes().to_vec();
        framed.extend_from_slice(b"abc");
        assert_eq!(decode_frame(&framed), Err(FrameError::Truncated));
    }
}
