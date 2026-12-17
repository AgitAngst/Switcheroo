//! HTTP(S) через системный WinHTTP (Schannel): замена ureq/rustls для favicon
//! и апдейтера (`updater`). Проверка сертификатов — системная, прокси —
//! системный (automatic proxy), редиректы обрабатываются вручную с потолком.

use std::time::Duration;

/// Приёмник потока тела: (прочитано всего, content_length, кусок).
pub(crate) type ChunkSink<'a> = dyn FnMut(u64, Option<u64>, &[u8]) -> Result<(), String> + 'a;

#[derive(Debug, Clone)]
pub(crate) struct Head {
    pub status: u16,
    pub content_length: Option<u64>,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) struct Response {
    pub head: Head,
    pub body: Vec<u8>,
}

/// GET с ручным лимитом редиректов и размера тела (байт).
pub(crate) fn get(
    url: &str,
    headers: &[(&str, &str)],
    timeout: Duration,
    max_redirects: u32,
    max_bytes: usize,
) -> Result<Response, String> {
    let mut body = Vec::new();
    let head = get_stream(
        url,
        headers,
        timeout,
        max_redirects,
        Some(max_bytes as u64),
        &mut |_done, _total, chunk| {
            body.extend_from_slice(chunk);
            Ok(())
        },
    )?;
    Ok(Response { head, body })
}

/// GET с потоковой отдачей тела: `on_chunk(прочитано_всего, content_length, кусок)`.
/// Для редиректов (3xx) тело не читается, переход выполняется до `max_redirects`.
pub(crate) fn get_stream(
    url: &str,
    headers: &[(&str, &str)],
    timeout: Duration,
    max_redirects: u32,
    max_bytes: Option<u64>,
    on_chunk: &mut ChunkSink,
) -> Result<Head, String> {
    imp::get_stream(url, headers, timeout, max_redirects, max_bytes, on_chunk)
}

#[cfg(not(windows))]
mod imp {
    use super::Head;
    use std::time::Duration;

    pub(super) fn get_stream(
        _url: &str,
        _headers: &[(&str, &str)],
        _timeout: Duration,
        _max_redirects: u32,
        _max_bytes: Option<u64>,
        _on_chunk: &mut super::ChunkSink,
    ) -> Result<Head, String> {
        Err("HTTP is Windows-only".into())
    }
}

#[cfg(windows)]
mod imp {
    use super::Head;
    use std::ffi::c_void;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Networking::WinHttp::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn win_err(code: u32) -> String {
        match code {
            ERROR_WINHTTP_TIMEOUT => "timed out".into(),
            ERROR_WINHTTP_NAME_NOT_RESOLVED => "host name not resolved".into(),
            ERROR_WINHTTP_CANNOT_CONNECT | ERROR_WINHTTP_CONNECTION_ERROR => {
                "connection failed".into()
            }
            ERROR_WINHTTP_SECURE_FAILURE
            | ERROR_WINHTTP_SECURE_CERT_CN_INVALID
            | ERROR_WINHTTP_SECURE_CERT_DATE_INVALID
            | ERROR_WINHTTP_SECURE_CERT_REVOKED
            | ERROR_WINHTTP_SECURE_CERT_WRONG_USAGE
            | ERROR_WINHTTP_SECURE_INVALID_CA
            | ERROR_WINHTTP_SECURE_INVALID_CERT => format!("TLS failure ({code})"),
            ERROR_WINHTTP_INVALID_URL => "invalid URL".into(),
            _ => format!("WinHTTP error {code}"),
        }
    }

    fn last_err() -> String {
        win_err(unsafe { GetLastError() })
    }

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }

    fn ms(d: Duration) -> i32 {
        d.as_millis().clamp(1, i32::MAX as u128) as i32
    }

    struct Url {
        secure: bool,
        host: String,
        port: u16,
        path: String,
    }

    fn parse_url(url: &str) -> Result<Url, String> {
        let (scheme, rest) = url.split_once("://").ok_or("invalid URL")?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "https" => true,
            "http" => false,
            _ => return Err("unsupported URL scheme".into()),
        };
        let rest = rest.split('#').next().unwrap_or(rest);
        let end = rest.find(['/', '?']).unwrap_or(rest.len());
        let authority = &rest[..end];
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        let default_port = if secure { 443 } else { 80 };
        let (host, port) = if let Some(after) = authority.strip_prefix('[') {
            let close = after.find(']').ok_or("invalid URL")?;
            let host = format!("[{}]", &after[..close]);
            let port = after[close + 1..]
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(default_port);
            (host, port)
        } else if let Some((h, p)) = authority.rsplit_once(':')
            && !p.is_empty()
            && p.bytes().all(|b| b.is_ascii_digit())
        {
            (h.to_string(), p.parse::<u16>().map_err(|_| "invalid URL")?)
        } else {
            (authority.to_string(), default_port)
        };
        if host.is_empty() {
            return Err("invalid URL".into());
        }
        let mut path = if end < rest.len() {
            rest[end..].to_string()
        } else {
            String::new()
        };
        if !path.starts_with('/') {
            path.insert(0, '/');
        }
        Ok(Url {
            secure,
            host,
            port,
            path,
        })
    }

    fn join_url(base: &str, loc: &str) -> Result<String, String> {
        let loc = loc.trim();
        if loc.starts_with("http://") || loc.starts_with("https://") {
            return Ok(loc.to_string());
        }
        let (scheme, rest) = base.split_once("://").ok_or("invalid URL")?;
        if loc.starts_with("//") {
            return Ok(format!("{scheme}:{loc}"));
        }
        let end = rest.find(['/', '?']).unwrap_or(rest.len());
        let origin = &base[..scheme.len() + 3 + end];
        if loc.starts_with('/') {
            return Ok(format!("{origin}{loc}"));
        }
        let path = &rest[end..];
        let path = path.split(['?', '#']).next().unwrap_or("/");
        let parent = match path.rfind('/') {
            Some(i) if i > 0 => &path[..i + 1],
            _ => "/",
        };
        Ok(format!("{origin}{parent}{loc}"))
    }

    struct Reply {
        status: u16,
        headers: Vec<(String, String)>,
        content_length: Option<u64>,
        location: Option<String>,
        _session: Handle,
        _conn: Handle,
        request: Handle,
    }

    fn open(url: &Url, headers: &[(&str, &str)], timeout: Duration) -> Result<Reply, String> {
        let agent = wide("switcheroo");
        // Loopback (тесты, локальные серверы) — напрямую, без авто-прокси.
        let loopback = url.host.eq_ignore_ascii_case("localhost")
            || url.host == "127.0.0.1"
            || url.host == "[::1]";
        let access = if loopback {
            WINHTTP_ACCESS_TYPE_NO_PROXY
        } else {
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
        };
        let session_raw = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                access,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
        let session_raw = if session_raw.is_null() {
            unsafe {
                WinHttpOpen(
                    agent.as_ptr(),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                )
            }
        } else {
            session_raw
        };
        if session_raw.is_null() {
            return Err(last_err());
        }
        let session = Handle(session_raw);
        let t = ms(timeout);
        unsafe {
            WinHttpSetTimeouts(session.0, t, t, t, t);
            let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
            WinHttpSetOption(
                session.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                &never as *const u32 as *const c_void,
                4,
            );
        }
        let host = wide(&url.host);
        let conn_raw = unsafe { WinHttpConnect(session.0, host.as_ptr(), url.port, 0) };
        if conn_raw.is_null() {
            return Err(last_err());
        }
        let conn = Handle(conn_raw);
        let verb = wide("GET");
        let object = wide(&url.path);
        let flags = if url.secure { WINHTTP_FLAG_SECURE } else { 0 };
        let req_raw = unsafe {
            WinHttpOpenRequest(
                conn.0,
                verb.as_ptr(),
                object.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                flags,
            )
        };
        if req_raw.is_null() {
            return Err(last_err());
        }
        let req = Handle(req_raw);
        if !headers.is_empty() {
            let block: String = headers
                .iter()
                .map(|(k, v)| format!("{k}: {v}\r\n"))
                .collect();
            let block = wide(&block);
            let ok = unsafe {
                WinHttpAddRequestHeaders(
                    req.0,
                    block.as_ptr(),
                    u32::MAX,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                )
            };
            if ok == 0 {
                return Err(last_err());
            }
        }
        let ok =
            unsafe { WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) };
        if ok == 0 {
            return Err(last_err());
        }
        let ok = unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) };
        if ok == 0 {
            return Err(last_err());
        }
        let mut status: u32 = 0;
        let mut len = 4u32;
        let ok = unsafe {
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut status as *mut u32 as *mut c_void,
                &mut len,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(last_err());
        }
        let mut hlen = 0u32;
        unsafe {
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_RAW_HEADERS_CRLF,
                std::ptr::null(),
                std::ptr::null_mut(),
                &mut hlen,
                std::ptr::null_mut(),
            );
        }
        let mut headers_out = Vec::new();
        if hlen > 0 {
            let mut buf = vec![0u16; (hlen as usize / 2) + 2];
            let mut got = (buf.len() * 2) as u32;
            let ok = unsafe {
                WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_RAW_HEADERS_CRLF,
                    std::ptr::null(),
                    buf.as_mut_ptr() as *mut c_void,
                    &mut got,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 {
                let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
                let text = String::from_utf16_lossy(&buf[..end]);
                for line in text.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim().to_string();
                        if !key.is_empty() && !key.starts_with("http/") {
                            headers_out.push((key, val));
                        }
                    }
                }
            }
        }
        let content_length = headers_out
            .iter()
            .find(|(k, _)| k == "content-length")
            .and_then(|(_, v)| v.parse::<u64>().ok());
        let location = headers_out
            .iter()
            .find(|(k, _)| k == "location")
            .map(|(_, v)| v.clone());
        Ok(Reply {
            status: status as u16,
            headers: headers_out,
            content_length,
            location,
            _session: session,
            _conn: conn,
            request: req,
        })
    }

    pub(super) fn get_stream(
        url: &str,
        headers: &[(&str, &str)],
        timeout: Duration,
        max_redirects: u32,
        max_bytes: Option<u64>,
        on_chunk: &mut super::ChunkSink,
    ) -> Result<Head, String> {
        let deadline = Instant::now() + timeout;
        let mut current = url.to_string();
        let mut redirects = max_redirects;
        loop {
            let parsed = parse_url(&current)?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("timed out".into());
            }
            let reply = open(&parsed, headers, remaining)?;
            let is_redirect = matches!(reply.status, 301 | 302 | 303 | 307 | 308);
            if is_redirect && redirects > 0 {
                let loc = reply.location.ok_or("redirect without Location")?;
                current = join_url(&current, &loc)?;
                redirects -= 1;
                continue;
            }
            let head = Head {
                status: reply.status,
                content_length: reply.content_length,
                headers: reply.headers,
            };
            if is_redirect {
                return Ok(head);
            }
            let mut buf = vec![0u8; 64 * 1024];
            let mut done = 0u64;
            loop {
                if Instant::now() >= deadline && done > 0 {
                    return Err("timed out".into());
                }
                let mut got = 0u32;
                let ok = unsafe {
                    WinHttpReadData(
                        reply.request.0,
                        buf.as_mut_ptr() as *mut c_void,
                        buf.len() as u32,
                        &mut got,
                    )
                };
                if ok == 0 {
                    return Err(last_err());
                }
                if got == 0 {
                    break;
                }
                let n = got as usize;
                if let Some(limit) = max_bytes
                    && done + n as u64 > limit
                {
                    return Err("response too large".into());
                }
                done += n as u64;
                on_chunk(done, head.content_length, &buf[..n])?;
            }
            return Ok(head);
        }
    }
}
