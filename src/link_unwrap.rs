//! Распознавание и распутывание известных обёрток-редиректов — строго
//! локально, без сетевых запросов (модуль ничего не посылает наружу).
//!
//! Признаются только две известные службы:
//! - Outlook Safe Links: хост `safelinks.protection.outlook.com` или любой
//!   региональный поддомен вида `<метка>.safelinks.protection.outlook.com`
//!   (точка перед суффиксом обязательна — чужой `…outlook.com.evil.com` или
//!   `evilsafelinks.…` не подходит), путь пустой или `/`, параметр `url`.
//! - Facebook: хосты `l.facebook.com` и `lm.facebook.com`, путь ровно
//!   `/l.php`, параметр `u`.
//!
//! Строгость нарочная, чтобы не дать подменить домен: обёртка обязана быть
//! https без userinfo и без нестандартного порта; целевой параметр ровно
//! один; значение декодируется ровно один раз (двойное кодирование после
//! одного прохода не разбирается — невалидный внутренний адрес отклоняется,
//! а не декодируется второй раз); внутренний адрес — только http/https с
//! непустым хостом, без userinfo, пробелов, управляющих символов и
//! обратных слэшей. Вложенность (обёртка в обёртке) разрешена до
//! [`MAX_WRAPPER_DEPTH`] слоёв; глубже — вся цепочка не распознаётся.
//!
//! Политика запуска (корпоративная ссылка): если в цепочке есть Outlook
//! Safe Links, по умолчанию открывается исходная обёртка (браузер пройдёт
//! проверку Safe Links сам); напрямую — только явной опцией настройки или
//! явным переключением в окне выбора. Цепочка только из Facebook по
//! умолчанию открывается сразу на настоящий адрес.

/// Потолок вложенности известных обёрток: Outlook поверх Facebook — два
/// слоя, запас на ещё один известный слой; глубже не распутываем.
pub const MAX_WRAPPER_DEPTH: usize = 3;

/// Потолок длины адреса для распознавания (тот же порядок, что у IPC-канала
/// 8192 байта): длиннее — не обёртка, модуль молча отказывается.
const MAX_URL_LEN: usize = 8192;

/// Известная служба обёртки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrapperKind {
    OutlookSafeLinks,
    Facebook,
}

/// Распутанная цепочка: настоящий (внутренний) адрес и слои обёрток от
/// внешнего к внутреннему.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unwrapped {
    pub effective: String,
    pub layers: Vec<WrapperKind>,
}

impl Unwrapped {
    /// Есть ли в цепочке корпоративный слой Safe Links (хоть в глубине).
    pub fn contains_outlook(&self) -> bool {
        self.layers.contains(&WrapperKind::OutlookSafeLinks)
    }
}

/// Разобранный http(s)-адрес для строгих проверок модуля. `host` — нижний
/// регистр без завершающей точки; `query` — между `?` и `#` (фрагмент не
/// входит).
struct Parsed<'a> {
    scheme: String,
    host: String,
    explicit_port: Option<u16>,
    path: &'a str,
    query: Option<&'a str>,
}

fn host_labels_valid(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    })
}

/// Строгий разбор http/https-адреса: схема, authority без userinfo и `%`,
/// валидный порт, метки хоста. Всё остальное (`\`, пробелы, управляющие
/// символы, пустой хост, другой scheme) — отказ.
fn parse_http_url(url: &str) -> Option<Parsed<'_>> {
    if url.is_empty() || url.len() > MAX_URL_LEN {
        return None;
    }
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let (scheme_raw, rest) = url.split_once("://")?;
    if scheme_raw.is_empty()
        || !scheme_raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let scheme = scheme_raw.to_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') || authority.contains('%') {
        return None;
    }
    let tail = &rest[authority_end..];
    let (path, query) = if let Some(stripped) = tail.strip_prefix('/') {
        // Путь — до `?`/`#`; запрос — между `?` и `#`.
        let path_end = stripped.find(['?', '#']).unwrap_or(stripped.len());
        let path = &tail[..1 + path_end];
        let after_path = &tail[1 + path_end..];
        let query = if let Some(q) = after_path.strip_prefix('?') {
            Some(q.split('#').next().unwrap_or(q))
        } else {
            None
        };
        (path, query)
    } else if let Some(q) = tail.strip_prefix('?') {
        ("", Some(q.split('#').next().unwrap_or(q)))
    } else {
        ("", None)
    };
    let (host_raw, explicit_port) = if let Some(after) = authority.strip_prefix('[') {
        // IPv6-литерал: `[…]` и необязательный `:порт` следом.
        let close = after.find(']')?;
        let inside = &after[..close];
        if inside.is_empty()
            || !inside
                .chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'))
        {
            return None;
        }
        let port = match after[close + 1..].strip_prefix(':') {
            Some(p) => Some(parse_port(p)?),
            None if after[close + 1..].is_empty() => None,
            None => return None,
        };
        (inside.to_string(), port)
    } else {
        if authority.matches(':').count() > 1 {
            return None;
        }
        match authority.split_once(':') {
            Some((h, p)) => (h.to_string(), Some(parse_port(p)?)),
            None => (authority.to_string(), None),
        }
    };
    let mut host = host_raw.to_lowercase();
    // Одна завершающая точка — тот же хост; две и больше — мусор.
    if let Some(stripped) = host.strip_suffix('.') {
        if stripped.ends_with('.') {
            return None;
        }
        host = stripped.to_string();
    }
    if !authority.starts_with('[') && !host_labels_valid(&host) {
        return None;
    }
    Some(Parsed {
        scheme,
        host,
        explicit_port,
        path,
        query,
    })
}

fn parse_port(raw: &str) -> Option<u16> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port: u32 = raw.parse().ok()?;
    if port == 0 || port > 65535 {
        return None;
    }
    Some(port as u16)
}

fn is_outlook_host(host: &str) -> bool {
    host == "safelinks.protection.outlook.com"
        || host.ends_with(".safelinks.protection.outlook.com")
}

fn is_facebook_host(host: &str) -> bool {
    matches!(host, "l.facebook.com" | "lm.facebook.com")
}

/// Декодирование процента ровно один раз: `%XX` — байт, `+` остаётся
/// литеральным плюсом (адрес закодирован процентно, а не формой, и плюс в
/// настоящем адресе значим). Битый `%`, не-UTF8 результат — отказ.
fn percent_decode_once(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = *bytes.get(i + 1)?;
            let lo = *bytes.get(i + 2)?;
            let hex = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            out.push((hex(hi)? << 4) | hex(lo)?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Один слой известной обёртки: `(вид, настоящий адрес слоя)`. Неизвестный
/// или подозрительный адрес — `None` (модуль не угадывает).
fn classify_layer(url: &str) -> Option<(WrapperKind, String)> {
    let parsed = parse_http_url(url)?;
    // Известные службы — только https и, если порт указан, ровно 443:
    // http-обёртка или чужой порт — не та служба.
    if parsed.scheme != "https" || parsed.explicit_port.is_some_and(|p| p != 443) {
        return None;
    }
    let (kind, param) = if is_outlook_host(&parsed.host) {
        if !(parsed.path.is_empty() || parsed.path == "/") {
            return None;
        }
        (WrapperKind::OutlookSafeLinks, "url")
    } else if is_facebook_host(&parsed.host) {
        if parsed.path != "/l.php" {
            return None;
        }
        (WrapperKind::Facebook, "u")
    } else {
        return None;
    };
    let query = parsed.query?;
    // Целевой параметр ровно один и с точным именем: дубль или чужой регистр
    // — не распознаём, а не выбираем первый попавшийся.
    let mut found: Option<&str> = None;
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        if name == param {
            if found.is_some() {
                return None;
            }
            found = Some(value);
        }
    }
    let raw = found?;
    if raw.is_empty() {
        return None;
    }
    let decoded = percent_decode_once(raw)?;
    // Внутренний адрес обязан пройти тот же строгий разбор (только
    // http/https). Двойно закодированный адрес здесь не разбирается:
    // после одного прохода там буквально `https%3A…`, и разбор отказывает.
    parse_http_url(&decoded)?;
    if decoded == url {
        return None;
    }
    Some((kind, decoded))
}

/// Распутать цепочку известных обёрток до настоящего адреса. Обычный адрес
/// — `None`. Цепочка глубже [`MAX_WRAPPER_DEPTH`] — тоже `None`: частично
/// распутанная обёртка хуже, чем честный отказ (показывать внешнюю обёртку
/// под видом настоящего адреса нельзя).
pub fn unwrap_known(url: &str) -> Option<Unwrapped> {
    let mut layers: Vec<WrapperKind> = Vec::new();
    let mut current = url.to_string();
    while layers.len() < MAX_WRAPPER_DEPTH {
        match classify_layer(&current) {
            Some((kind, target)) => {
                layers.push(kind);
                current = target;
            }
            None => break,
        }
    }
    if layers.is_empty() {
        return None;
    }
    if classify_layer(&current).is_some() {
        return None;
    }
    Some(Unwrapped {
        effective: current,
        layers,
    })
}

/// Итог разрешения адреса по настройкам: что показать/матчить правилами
/// (`effective`), что было на входе (`original`) и политика запуска по
/// умолчанию (`open_original` — открывать исходную обёртку).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLink {
    pub effective: String,
    pub original: String,
    pub wrapped: Option<Unwrapped>,
    /// По умолчанию запускать исходную обёртку: цепочка с Outlook Safe
    /// Links при выключенном прямом переходе. Facebook-only цепочка —
    /// `false` (сразу на настоящий адрес).
    pub open_original: bool,
}

impl ResolvedLink {
    /// Разрешить с настройками программы.
    pub fn resolve(original: &str, unwrap_enabled: bool, outlook_direct: bool) -> Self {
        let wrapped = if unwrap_enabled {
            unwrap_known(original)
        } else {
            None
        };
        let effective = wrapped
            .as_ref()
            .map(|w| w.effective.clone())
            .unwrap_or_else(|| original.to_string());
        let open_original =
            !outlook_direct && wrapped.as_ref().is_some_and(|w| w.contains_outlook());
        ResolvedLink {
            effective,
            original: original.to_string(),
            wrapped,
            open_original,
        }
    }

    /// Есть ли слой Outlook Safe Links.
    #[allow(dead_code)] // единый путь запуска идёт через PreparedUrl; метод — политика модуля для тестов и прямых вызывающих
    pub fn contains_outlook(&self) -> bool {
        self.wrapped.as_ref().is_some_and(|w| w.contains_outlook())
    }

    /// Адрес запуска: явный прямой переход (`explicit_direct` — настройка
    /// или переключение в picker) всегда ведёт на настоящий адрес; без
    /// него корпоративная цепочка идёт через исходную обёртку.
    #[allow(dead_code)] // единый путь запуска идёт через PreparedUrl::launch_url
    pub fn launch_url(&self, explicit_direct: bool) -> &str {
        if explicit_direct || !self.open_original {
            &self.effective
        } else {
            &self.original
        }
    }
}

/// Эффективный адрес для правил/показа при включённом распознавании;
/// иначе исходный как есть.
#[allow(dead_code)] // единый путь подготовки идёт через PreparedUrl::prepare
pub fn effective_url(original: &str, unwrap_enabled: bool) -> String {
    if unwrap_enabled {
        unwrap_known(original).map_or_else(|| original.to_string(), |w| w.effective)
    } else {
        original.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Процентная кодировка фикстур: кодируем всё, кроме `[A-Za-z0-9-._~]`.
    fn enc(raw: &str) -> String {
        let mut out = String::new();
        for b in raw.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    fn outlook(target: &str) -> String {
        format!(
            "https://safelinks.protection.outlook.com/?url={}&data=04|01&sdata=abc",
            enc(target)
        )
    }

    fn outlook_hosted(host: &str, target: &str) -> String {
        format!("https://{host}/?url={}", enc(target))
    }

    fn facebook(target: &str) -> String {
        format!("https://l.facebook.com/l.php?u={}&h=AT123", enc(target))
    }

    fn layered(depth: usize, target: &str) -> String {
        let mut cur = target.to_string();
        for _ in 0..depth {
            cur = outlook(&cur);
        }
        cur
    }

    #[test]
    fn outlook_safelinks_unwraps_to_real_url() {
        let wrapped = outlook("https://example.com/path/page?x=1&y=2");
        let got = unwrap_known(&wrapped).expect("safelinks recognised");
        assert_eq!(got.effective, "https://example.com/path/page?x=1&y=2");
        assert_eq!(got.layers, vec![WrapperKind::OutlookSafeLinks]);
        assert!(got.contains_outlook());
        assert_eq!(got.layers.first(), Some(&WrapperKind::OutlookSafeLinks));
    }

    #[test]
    fn outlook_regional_subdomains_recognised() {
        for host in [
            "nam04.safelinks.protection.outlook.com",
            "eur03.safelinks.protection.outlook.com",
            "apc01.safelinks.protection.outlook.com",
        ] {
            let got = unwrap_known(&outlook_hosted(host, "https://example.com/"))
                .expect("regional safelinks recognised");
            assert_eq!(got.effective, "https://example.com/");
        }
    }

    #[test]
    fn outlook_without_trailing_slash_recognised() {
        let wrapped = format!(
            "https://safelinks.protection.outlook.com?url={}",
            enc("http://example.com/a")
        );
        assert_eq!(
            unwrap_known(&wrapped).unwrap().effective,
            "http://example.com/a"
        );
    }

    #[test]
    fn facebook_unwraps_l_php() {
        let got = unwrap_known(&facebook("https://example.org/article?id=7"))
            .expect("facebook recognised");
        assert_eq!(got.effective, "https://example.org/article?id=7");
        assert_eq!(got.layers, vec![WrapperKind::Facebook]);
        assert!(!got.contains_outlook());
        let mobile = format!(
            "https://lm.facebook.com/l.php?u={}",
            enc("https://example.org/")
        );
        assert_eq!(
            unwrap_known(&mobile).unwrap().effective,
            "https://example.org/"
        );
    }

    #[test]
    fn nested_outlook_over_facebook_unwraps_both_layers() {
        let wrapped = outlook(&facebook("https://example.net/deep"));
        let got = unwrap_known(&wrapped).expect("nested recognised");
        assert_eq!(got.effective, "https://example.net/deep");
        assert_eq!(
            got.layers,
            vec![WrapperKind::OutlookSafeLinks, WrapperKind::Facebook]
        );
        assert!(got.contains_outlook());
    }

    #[test]
    fn depth_limit_allows_max_and_rejects_deeper() {
        let at_max = layered(MAX_WRAPPER_DEPTH, "https://example.com/");
        assert_eq!(
            unwrap_known(&at_max).unwrap().effective,
            "https://example.com/"
        );
        let too_deep = layered(MAX_WRAPPER_DEPTH + 1, "https://example.com/");
        assert!(
            unwrap_known(&too_deep).is_none(),
            "цепочка глубже лимита не распознаётся целиком"
        );
    }

    #[test]
    fn lookalike_domains_are_not_wrappers() {
        for host in [
            "safelinks.protection.outlook.com.evil.com",
            "evilsafelinks.protection.outlook.com.evil.com",
            "not-safelinks.protection.outlook.com",
            "safelinks.protection.outlook.com.evil.com",
            "protection.outlook.com",
            "outlook.com",
        ] {
            // `not-safelinks.…` формально поддомен outlook.com, но не служба
            // Safe Links по полному имени хоста — не признаём.
            assert!(
                unwrap_known(&outlook_hosted(host, "https://example.com/")).is_none(),
                "{host} не должен распознаваться"
            );
        }
        for host in [
            "l.facebook.com.evil.com",
            "facebook.com.evil.com",
            "evil-facebook.com",
            "l.facebook.com.evil.com",
        ] {
            let wrapped = format!("https://{host}/l.php?u={}", enc("https://example.com/"));
            assert!(unwrap_known(&wrapped).is_none(), "{host} не обёртка");
        }
    }

    #[test]
    fn userinfo_and_port_tricks_are_rejected() {
        // userinfo прячет настоящий хост за `@` — отказ.
        let userinfo = format!(
            "https://safelinks.protection.outlook.com@evil.example/?url={}",
            enc("https://example.com/")
        );
        assert!(unwrap_known(&userinfo).is_none());
        let with_path_userinfo = format!(
            "https://user:pass@safelinks.protection.outlook.com/?url={}",
            enc("https://example.com/")
        );
        assert!(unwrap_known(&with_path_userinfo).is_none());
        // Нестандартный порт — не та служба.
        let port = format!(
            "https://safelinks.protection.outlook.com:8443/?url={}",
            enc("https://example.com/")
        );
        assert!(unwrap_known(&port).is_none());
        let port443 = format!(
            "https://safelinks.protection.outlook.com:443/?url={}",
            enc("https://example.com/")
        );
        assert_eq!(
            unwrap_known(&port443).unwrap().effective,
            "https://example.com/"
        );
        // http-обёртка не признаётся: службы живут на https.
        let http_wrap = format!(
            "http://safelinks.protection.outlook.com/?url={}",
            enc("https://example.com/")
        );
        assert!(unwrap_known(&http_wrap).is_none());
    }

    #[test]
    fn non_http_targets_are_rejected() {
        for target in [
            "javascript:alert(1)",
            "data:text/html;base64,SGVsbG8=",
            "ftp://example.com/file",
            "file:///etc/passwd",
            "//example.com/scheme-relative",
            "/relative/path",
            "https://user@example.com/with-userinfo",
            "https:\\\\example.com\\backslash",
            "https://exa mple.com/space",
            "",
        ] {
            assert!(
                unwrap_known(&outlook(target)).is_none(),
                "цель {target:?} должна отклоняться"
            );
            assert!(unwrap_known(&facebook(target)).is_none());
        }
    }

    #[test]
    fn double_encoding_is_not_decoded_twice() {
        // Цель закодирована дважды: после одного прохода остаётся
        // `https%3A%2F%2F…` — это не адрес, и второй проход запрещён.
        let once = enc("https://example.com/page");
        let twice = enc(&once);
        let wrapped = format!("https://safelinks.protection.outlook.com/?url={twice}");
        assert!(unwrap_known(&wrapped).is_none());
    }

    #[test]
    fn duplicate_or_missing_param_is_rejected() {
        let dup = format!(
            "https://safelinks.protection.outlook.com/?url={}&url={}",
            enc("https://example.com/"),
            enc("https://other.example/")
        );
        assert!(unwrap_known(&dup).is_none());
        let missing = "https://safelinks.protection.outlook.com/?data=04".to_string();
        assert!(unwrap_known(&missing).is_none());
        let wrong_case = format!(
            "https://safelinks.protection.outlook.com/?URL={}",
            enc("https://example.com/")
        );
        assert!(unwrap_known(&wrong_case).is_none());
        let empty = "https://safelinks.protection.outlook.com/?url=&data=1".to_string();
        assert!(unwrap_known(&empty).is_none());
        let fb_dup = format!(
            "https://l.facebook.com/l.php?u={}&u={}",
            enc("https://example.com/"),
            enc("https://example.com/")
        );
        assert!(unwrap_known(&fb_dup).is_none());
    }

    #[test]
    fn wrong_paths_are_rejected() {
        let outlook_path = format!(
            "https://safelinks.protection.outlook.com/evil?url={}",
            enc("https://example.com/")
        );
        assert!(unwrap_known(&outlook_path).is_none());
        let fb_path = format!(
            "https://l.facebook.com/other?u={}",
            enc("https://example.com/")
        );
        assert!(unwrap_known(&fb_path).is_none());
        let fb_suffix = format!(
            "https://l.facebook.com/l.php.evil?u={}",
            enc("https://example.com/")
        );
        assert!(unwrap_known(&fb_suffix).is_none());
    }

    #[test]
    fn malformed_percent_and_utf8_are_rejected() {
        for bad in ["%zz", "%2", "%", "https%3A%2F%2F%FF.example.com"] {
            let wrapped = format!("https://l.facebook.com/l.php?u={bad}");
            assert!(unwrap_known(&wrapped).is_none(), "{bad} должен отклоняться");
        }
    }

    #[test]
    fn plus_is_literal_not_space() {
        // Плюс в настоящем адресе значим: `%2B` после одного прохода —
        // плюс, а сырой `+` в значении параметра тоже не пробел.
        let target = "https://example.com/a+b?q=1+2";
        assert_eq!(unwrap_known(&outlook(target)).unwrap().effective, target);
        let raw_plus = "https://l.facebook.com/l.php?u=https://example.com/a+b";
        assert_eq!(
            unwrap_known(raw_plus).unwrap().effective,
            "https://example.com/a+b"
        );
    }

    #[test]
    fn plain_urls_are_not_wrappers() {
        for plain in [
            "https://example.com/?url=https%3A%2F%2Fother.example%2F",
            "https://example.com/l.php?u=https%3A%2F%2Fother.example%2F",
            "https://www.youtube.com/watch?v=1",
            "not a url",
            "",
        ] {
            assert!(unwrap_known(plain).is_none(), "{plain:?} не обёртка");
        }
    }

    #[test]
    fn inner_fragment_and_port_preserved() {
        let target = "https://example.com:8443/p#section";
        assert_eq!(unwrap_known(&outlook(target)).unwrap().effective, target);
    }

    #[test]
    fn resolve_launch_policy_by_kind_and_settings() {
        let corporate = outlook("https://example.com/doc");
        // По умолчанию корпоративная — через Safe Links (оригинал).
        let resolved = ResolvedLink::resolve(&corporate, true, false);
        assert_eq!(resolved.effective, "https://example.com/doc");
        assert_eq!(resolved.launch_url(false), corporate.as_str());
        // Явная опция (настройка) — напрямую.
        let direct = ResolvedLink::resolve(&corporate, true, true);
        assert_eq!(direct.launch_url(false), "https://example.com/doc");
        // Явное переключение показа — тоже напрямую.
        assert_eq!(resolved.launch_url(true), "https://example.com/doc");
        // Facebook — сразу на настоящий адрес.
        let fb = facebook("https://example.com/post");
        let resolved_fb = ResolvedLink::resolve(&fb, true, false);
        assert_eq!(resolved_fb.launch_url(false), "https://example.com/post");
        assert_eq!(resolved_fb.launch_url(true), "https://example.com/post");
        // Распознавание выключено настройкой — всё как прежде.
        let off = ResolvedLink::resolve(&corporate, false, false);
        assert!(off.wrapped.is_none());
        assert_eq!(off.effective, corporate);
        assert_eq!(off.launch_url(false), corporate.as_str());
        // Обычная ссылка не трогается любой политикой.
        let plain = ResolvedLink::resolve("https://example.com/x", true, false);
        assert_eq!(plain.launch_url(false), "https://example.com/x");
        assert_eq!(plain.launch_url(true), "https://example.com/x");
    }

    #[test]
    fn effective_url_helper_respects_toggle() {
        let corporate = outlook("https://example.com/doc");
        assert_eq!(effective_url(&corporate, true), "https://example.com/doc");
        assert_eq!(effective_url(&corporate, false), corporate);
        assert_eq!(
            effective_url("https://example.com/x", true),
            "https://example.com/x"
        );
    }
}
