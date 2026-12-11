//! Favicon сайта рядом с доменом в шапке picker (решение владельца
//! 11.12.2026): фоновая загрузка только с origin открытой ссылки
//! (`{scheme}://{host}/favicon.ico`), без Google-сервисов и без диска.
//! Кэш на жизнь процесса: host+port → иконка или `None` (негативный кэш —
//! без повторных запросов на каждое открытие). Ошибки тихие: нет иконки —
//! слот остаётся пустым, хост не прыгает (слот 16px резервируется всегда).

use eframe::egui;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Потолок тела ответа: favicon больше 256 КБ не нужен.
pub(crate) const MAX_BYTES: usize = 256 * 1024;
/// Потолок размерности до декодирования (защита от «бомб» в заголовках);
/// годная картинка дальше уменьшается до 32×32.
pub(crate) const MAX_DIM: u32 = 256;
/// Таймаут всего фетча: picker должен открываться мгновенно, favicon —
/// украшение; медленный origin просто не успевает.
const FETCH_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_REDIRECTS: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FaviconOrigin {
    /// Полный URL загрузки: `{scheme}://{authority}/favicon.ico`.
    pub fetch_url: String,
    /// Ключ кэша `host:port` (порт по умолчанию — по схеме).
    pub key: String,
}

/// Origin и ключ кэша из URL ссылки. Только http/https с непустым хостом;
/// порт — явный из authority или умолчание схемы; пользователь в authority
/// (userinfo) в URL загрузки не попадает.
pub(crate) fn favicon_origin(url: &str) -> Option<FaviconOrigin> {
    let (scheme_raw, rest) = url.split_once("://")?;
    let scheme = scheme_raw.to_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if authority.is_empty() {
        return None;
    }
    let host = crate::rules::host_of(url);
    if host.is_empty() {
        return None;
    }
    let default_port = if scheme == "https" { 443 } else { 80 };
    let (explicit_port, authority_out) = if let Some(after) = authority.strip_prefix('[') {
        // IPv6-литерал: authority как есть, порт — после `]:`.
        let close = after.find(']')?;
        let port = after[close + 1..]
            .strip_prefix(':')
            .and_then(|p| p.parse::<u32>().ok());
        (port, authority.to_string())
    } else if let Some((h, p)) = authority.rsplit_once(':')
        && !p.is_empty()
        && p.bytes().all(|b| b.is_ascii_digit())
    {
        let port = p.parse::<u32>().ok()?;
        let host_part = if port == default_port {
            h.to_string()
        } else {
            format!("{h}:{p}")
        };
        (Some(port), host_part)
    } else {
        (None, authority.to_string())
    };
    let port = explicit_port.unwrap_or(default_port);
    // Хост для ключа — из authority без userinfo и порта (host_of userinfo не режет).
    let key_host = if authority_out.starts_with('[') {
        let close = authority_out.find(']')?;
        authority_out[..=close].to_lowercase()
    } else {
        authority_out
            .split(':')
            .next()
            .unwrap_or(&authority_out)
            .to_lowercase()
            .trim_end_matches('.')
            .to_string()
    };
    if key_host.is_empty() || key_host == "[" {
        return None;
    }
    Some(FaviconOrigin {
        fetch_url: format!("{scheme}://{}/favicon.ico", authority_out.to_lowercase()),
        key: format!("{key_host}:{port}"),
    })
}

/// Размеры PNG по IHDR (байты 16..24), без декодирования; `None` — не PNG
/// или битый заголовок.
pub(crate) fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() < 24 || bytes[0..8] != SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((w, h))
}

fn is_png(bytes: &[u8]) -> bool {
    png_dimensions(bytes).is_some()
}

/// Достать PNG-запись из ICO-контейнера: самая крупная PNG-запись с
/// размерностью ≤ `MAX_DIM`; BMP-записи пропускаются, битые смещения —
/// `None`. Заголовок ICO: reserved u16, type u16 (1), count u16; дальше
/// записи по 16 байт (width,height,colors,reserved,planes,bitcount,
/// size u32 LE, offset u32 LE; 0 в width/height = 256).
pub(crate) fn extract_ico_png(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 6 || bytes[0] != 0 || bytes[1] != 0 || bytes[2] != 1 || bytes[3] != 0 {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let mut best: Option<(u64, Vec<u8>)> = None;
    for i in 0..count {
        let at = 6 + i * 16;
        let Some(entry) = bytes.get(at..at + 16) else {
            return None;
        };
        let dim = |b: u8| if b == 0 { 256 } else { b as u32 };
        let (w, h) = (dim(entry[0]), dim(entry[1]));
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let Some(data) = bytes.get(offset..offset.checked_add(size)?) else {
            continue;
        };
        if w > MAX_DIM || h > MAX_DIM || !is_png(data) {
            continue;
        }
        let score = (w as u64) * (h as u64);
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, data.to_vec()));
        }
    }
    best.map(|(_, data)| data)
}

/// Байты тела ответа → RGBA 32×32. Принимается ICO (PNG-запись) либо прямой
/// PNG/JPEG по адресу /favicon.ico; SVG и мусор — `None`. Размерности выше
/// `MAX_DIM` (по заголовку, до декодирования) отбрасываются.
pub(crate) fn decode_favicon(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return None;
    }
    let candidate: Vec<u8> = extract_ico_png(bytes).unwrap_or_else(|| bytes.to_vec());
    if let Some((w, h)) = png_dimensions(&candidate)
        && (w > MAX_DIM || h > MAX_DIM)
    {
        return None;
    }
    let dims_reader = image::ImageReader::new(std::io::Cursor::new(&candidate))
        .with_guessed_format()
        .ok()?;
    if let Ok(dims) = dims_reader.into_dimensions()
        && (dims.0 > MAX_DIM || dims.1 > MAX_DIM)
    {
        return None;
    }
    let img = image::ImageReader::new(std::io::Cursor::new(&candidate))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let small = img.resize(32, 32, image::imageops::FilterType::Triangle);
    Some(small.to_rgba8().into_raw())
}

/// Блокирующий фетч с origin: таймаут 1с на всё, ≤3 редиректа, тело ≤256 КБ,
/// только HTTP 200. Любой сбой — `None` (негативный кэш у вызывающего).
pub(crate) fn fetch_favicon(fetch_url: &str) -> Option<Vec<u8>> {
    let agent = ureq::Agent::config_builder()
        .timeout_connect(Some(FETCH_TIMEOUT))
        .timeout_recv_response(Some(FETCH_TIMEOUT))
        .timeout_recv_body(Some(FETCH_TIMEOUT))
        .max_redirects(MAX_REDIRECTS)
        .build()
        .new_agent();
    let mut resp = agent.get(fetch_url).call().ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    let body = resp
        .body_mut()
        .with_config()
        .limit(MAX_BYTES as u64)
        .read_to_vec()
        .ok()?;
    decode_favicon(&body)
}

enum FaviconEntry {
    Loading,
    Ready(Option<Vec<u8>>),
    Textured(Option<egui::TextureHandle>),
}

static CACHE: OnceLock<Mutex<HashMap<String, FaviconEntry>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<String, FaviconEntry>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Текстура favicon для URL (клон хэндла), если уже загружена.
/// Первый запрос на host ставит фоновою загрузку и возвращает `None`;
/// поток по готовности кладёт результат в кэш и просит repaint —
/// picker дорисует иконку в ближайшем кадре, если всё ещё открыт с тем
/// же адресом. Неудача кэшируется как `None`: повторных запросов на
/// каждое открытие нет. Текстуры создаются только в UI-потоке.
pub(crate) fn favicon_texture(ctx: &egui::Context, url: &str) -> Option<egui::TextureHandle> {
    let origin = favicon_origin(url)?;
    let mut map = cache().lock().ok()?;
    match map.get(&origin.key) {
        Some(FaviconEntry::Textured(tex)) => tex.clone(),
        Some(FaviconEntry::Ready(rgba)) => {
            let tex = rgba.as_ref().map(|rgba| {
                let pixels: Vec<egui::Color32> = rgba
                    .chunks_exact(4)
                    .map(|px| egui::Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
                    .collect();
                ctx.load_texture(
                    format!("favicon-{}", origin.key),
                    egui::ColorImage::new([32, 32], pixels),
                    egui::TextureOptions::default(),
                )
            });
            map.insert(origin.key.clone(), FaviconEntry::Textured(tex.clone()));
            tex
        }
        Some(FaviconEntry::Loading) => None,
        None => {
            map.insert(origin.key.clone(), FaviconEntry::Loading);
            drop(map);
            let key = origin.key.clone();
            let fetch_url = origin.fetch_url.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let rgba = fetch_favicon(&fetch_url);
                if let Ok(mut map) = cache().lock() {
                    map.insert(key, FaviconEntry::Ready(rgba));
                }
                ctx.request_repaint();
            });
            None
        }
    }
}

/// Снимки `--favicon`: готовая текстура в кэш для host демо-URL (только сцены).
pub(crate) fn seed_shot_texture(ctx: &egui::Context, url: &str, rgba: Vec<u8>) {
    let Some(origin) = favicon_origin(url) else {
        return;
    };
    let pixels: Vec<egui::Color32> = rgba
        .chunks_exact(4)
        .map(|px| egui::Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
        .collect();
    let tex = ctx.load_texture(
        format!("favicon-shot-{}", origin.key),
        egui::ColorImage::new([32, 32], pixels),
        egui::TextureOptions::default(),
    );
    if let Ok(mut map) = cache().lock() {
        map.insert(origin.key, FaviconEntry::Textured(Some(tex)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn png_bytes(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .expect("encode png fixture");
        bytes
    }

    fn ico(entries: &[(u8, u8, Vec<u8>)]) -> Vec<u8> {
        let mut out = vec![0u8, 0, 1, 0];
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        let mut offset = 6 + entries.len() * 16;
        for (w, h, data) in entries {
            out.extend_from_slice(&[*w, *h, 0, 0, 1, 0, 32, 0]);
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += data.len();
        }
        for (_, _, data) in entries {
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn origin_from_url_variants() {
        let o = favicon_origin("https://Example.COM/some/path?q=1").unwrap();
        assert_eq!(o.fetch_url, "https://example.com/favicon.ico");
        assert_eq!(o.key, "example.com:443");
        let o = favicon_origin("http://127.0.0.1:8080/a").unwrap();
        assert_eq!(o.fetch_url, "http://127.0.0.1:8080/favicon.ico");
        assert_eq!(o.key, "127.0.0.1:8080");
        // Явный порт по умолчанию в URL загрузки опускается, ключ тот же.
        let o = favicon_origin("https://example.com:443/x").unwrap();
        assert_eq!(o.fetch_url, "https://example.com/favicon.ico");
        assert_eq!(o.key, "example.com:443");
        let o = favicon_origin("http://user@example.com/x").unwrap();
        assert_eq!(o.fetch_url, "http://example.com/favicon.ico");
        assert!(favicon_origin("ftp://example.com/x").is_none());
        assert!(favicon_origin("https:///x").is_none());
        assert!(favicon_origin("example.com").is_none());
    }

    #[test]
    fn ico_png_extraction_picks_largest_png() {
        let small = png_bytes(16, 16, [255, 0, 0, 255]);
        let big = png_bytes(48, 48, [0, 255, 0, 255]);
        let bmp_junk = vec![40u8, 0, 0, 0, 16, 0]; // не PNG — пропуск
        let bytes = ico(&[
            (16, 16, small.clone()),
            (48, 48, big.clone()),
            (32, 32, bmp_junk),
        ]);
        assert_eq!(extract_ico_png(&bytes), Some(big));
        assert!(extract_ico_png(b"not an ico").is_none());
        assert!(extract_ico_png(&bytes[..10]).is_none());
    }

    #[test]
    fn decode_accepts_ico_and_direct_png_rejects_garbage() {
        let png = png_bytes(32, 32, [10, 20, 30, 255]);
        let ico_bytes = ico(&[(32, 32, png)]);
        let rgba = decode_favicon(&ico_bytes).expect("ico png");
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert_eq!(&rgba[0..4], &[10, 20, 30, 255]);
        let direct = decode_favicon(&png_bytes(16, 16, [1, 2, 3, 255])).expect("direct");
        assert_eq!(&direct[0..4], &[1, 2, 3, 255]);
        assert!(decode_favicon(b"<svg xmlns='x'></svg>").is_none());
        assert!(decode_favicon(b"garbage").is_none());
        assert!(decode_favicon(&[]).is_none());
        // Размерность заголовка выше потолка — отказ до декодирования.
        assert!(decode_favicon(&png_bytes(300, 300, [0, 0, 0, 255])).is_none());
    }
}
