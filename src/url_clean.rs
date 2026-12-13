//! Опциональная очистка URL от рекламных/трекинг-параметров до маршрутизации.
//!
//! Выключено по умолчанию (`Settings::clean_tracking`); включается переключателем
//! «Очищать параметры отслеживания» во вкладке «Настройки». Чистится только запрос
//! (`?…`) http/https-адреса: удаляются сегменты с именами `utm_*`, `mtm_*`, `hsa_*`
//! и известными рекламными метками ([`TRACKING_NAMES`]). Всё остальное сохраняется
//! побайтно как есть: чужие параметры и их значения, кодирование (`%XX`, `+`),
//! повторы имён, порядок, пустые сегменты, разделитель `;` внутри значения и сам
//! фрагмент (`#…`, включая похожий на параметры текст) не меняются. Если запрос
//! стал пустым, маркер `?` отбрасывается. Сопоставление имён — без учёта регистра
//! и после мягкого %-декодирования имени (`%75tm_source` — тоже `utm_source`).
//!
//! Ссылки с распознанной подписью исключены целиком: подпись распознаётся
//! только по известным именам параметров (`signature`, `sig`, семейства `X-Amz-*`,
//! `AWSAccessKeyId`, `GoogleAccessId`, `hmac`) — при наличии любого из них адрес
//! не меняется вовсе: удаление любого параметра сломало бы подпись. Подпись,
//! не распознанная по этим именам, от обычной ссылки не отличается и чистится
//! по общим правилам. Не http/https — без изменений. Точка стыковки с
//! распаковкой обёрток (#4): вызывающие сначала распаковывают обёртку и чистят
//! уже итоговый адрес этим модулем.

/// Префиксы имён параметров наблюдения (как `utm_*` у Google): сегмент удаляется,
/// если его имя начинается с любого из них (после декодирования и в нижнем регистре).
const TRACKING_PREFIXES: &[&str] = &["utm_", "mtm_", "hsa_", "matomo_"];

/// Известные рекламные/трекинг-имена параметров целиком (нижний регистр).
/// Сюда не входят родовые `ref`/`source`/`campaign`: они бывают функциональными.
const TRACKING_NAMES: &[&str] = &[
    "fbclid",
    "gclid",
    "dclid",
    "gbraid",
    "wbraid",
    "gad_source",
    "msclkid",
    "twclid",
    "ttclid",
    "yclid",
    "igshid",
    "li_fat_id",
    "epik",
    "srsltid",
    "mc_cid",
    "mc_eid",
    "_ga",
    "_gl",
    "__hssc",
    "__hstc",
    "__hsfp",
    "pk_campaign",
    "pk_kwd",
    "pk_source",
    "pk_medium",
    "pk_cid",
    "pk_content",
    "piwik_campaign",
    "piwik_kwd",
    "piwik_source",
    "piwik_medium",
    "piwik_cid",
    "piwik_content",
];

/// Имена параметров распознанной подписи: наличие любого — очистка запрещена.
/// Подписи по другим именам не распознаются и не защищают ссылку от очистки.
const SIGNATURE_NAMES: &[&str] = &[
    "signature",
    "sig",
    "awsaccesskeyid",
    "googleaccessid",
    "x-amz-signature",
    "x-amz-credential",
    "x-amz-algorithm",
    "x-amz-date",
    "x-amz-expires",
    "x-amz-signedheaders",
    "hmac",
];

/// Итог очистки одного адреса: очищенный адрес, исходный адрес и что удалено.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanedUrl {
    /// Адрес после очистки; равен исходному, если удалять было нечего,
    /// ссылка подписана, не http/https или очистка выключена вызывающим.
    pub url: String,
    /// Исходный адрес целиком (для индикатора и доступа к оригиналу в picker).
    pub original: String,
    /// Имена удалённых параметров в порядке следования (декодированные, как в адресе).
    pub removed: Vec<String>,
    /// `true`, если очистка пропущена из-за подписи в запросе.
    pub signed: bool,
}

impl CleanedUrl {
    /// Что-то действительно удалено (адрес изменился).
    pub fn changed(&self) -> bool {
        self.url != self.original
    }

    fn untouched(original: &str, signed: bool) -> Self {
        CleanedUrl {
            url: original.to_string(),
            original: original.to_string(),
            removed: Vec::new(),
            signed,
        }
    }
}

/// Очистить адрес, если очистка включена; при выключенной — исходный как есть.
pub fn clean_if_enabled(url: &str, enabled: bool) -> CleanedUrl {
    if enabled {
        clean_url(url)
    } else {
        CleanedUrl::untouched(url, false)
    }
}

/// Очистить адрес безусловно (вызывающий сам решает, включена ли настройка).
pub fn clean_url(url: &str) -> CleanedUrl {
    let lower = url.to_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return CleanedUrl::untouched(url, false);
    }
    // Фрагмент начинается с первого '#': всё после него не запрос и не трогается.
    let (before_fragment, fragment) = match url.find('#') {
        Some(at) => (&url[..at], &url[at..]),
        None => (url, ""),
    };
    let Some(qmark) = before_fragment.find('?') else {
        return CleanedUrl::untouched(url, false);
    };
    let (head, query) = before_fragment.split_at(qmark);
    let query = &query[1..];
    if query.is_empty() {
        return CleanedUrl::untouched(url, false);
    }
    let segments: Vec<&str> = query.split('&').collect();
    if has_signature(&segments) {
        return CleanedUrl::untouched(url, true);
    }
    let mut kept: Vec<&str> = Vec::with_capacity(segments.len());
    let mut removed: Vec<String> = Vec::new();
    for segment in &segments {
        if is_tracking_segment(segment) {
            removed.push(segment_name_display(segment));
        } else {
            kept.push(segment);
        }
    }
    if removed.is_empty() {
        return CleanedUrl::untouched(url, false);
    }
    let joined = kept.join("&");
    let cleaned = if joined.is_empty() {
        format!("{head}{fragment}")
    } else {
        format!("{head}?{joined}{fragment}")
    };
    CleanedUrl {
        url: cleaned,
        original: url.to_string(),
        removed,
        signed: false,
    }
}

/// Имя сегмента для сопоставления: часть до первого `=` (или весь сегмент),
/// %-декодированная мягко и в нижнем регистре.
fn segment_name_key(segment: &str) -> String {
    let raw = segment.split('=').next().unwrap_or("");
    percent_decode_lenient(raw).to_lowercase()
}

/// Имя сегмента для показа пользователю: декодированное, в исходном регистре адреса.
fn segment_name_display(segment: &str) -> String {
    let raw = segment.split('=').next().unwrap_or("");
    percent_decode_lenient(raw)
}

/// Сегмент запроса — трекинг: его имя (ключ) под префиксом наблюдения или в списке меток.
fn is_tracking_segment(segment: &str) -> bool {
    if segment.is_empty() {
        return false;
    }
    let key = segment_name_key(segment);
    TRACKING_PREFIXES.iter().any(|p| key.starts_with(p)) || TRACKING_NAMES.contains(&key.as_str())
}

/// Есть ли в запросе подпись: имя сегмента в [`SIGNATURE_NAMES`] или семейства `x-amz-`.
fn has_signature(segments: &[&str]) -> bool {
    segments.iter().any(|segment| {
        if segment.is_empty() {
            return false;
        }
        let key = segment_name_key(segment);
        SIGNATURE_NAMES.contains(&key.as_str()) || key.starts_with("x-amz-")
    })
}

/// Мягкое %-декодирование одного имени: пары `%XX` — в байты, прочее как есть;
/// невалидный UTF-8 на выходе заменяется так же, как `from_utf8_lossy` (имя только
/// сравнивается и показывается, адрес из декодированного заново не собирается).
fn percent_decode_lenient(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{clean_if_enabled, clean_url};

    fn cleaned(url: &str) -> String {
        clean_url(url).url
    }

    #[test]
    fn utm_family_removed_case_insensitively() {
        assert_eq!(
            cleaned("https://example.com/p?utm_source=news&id=42"),
            "https://example.com/p?id=42"
        );
        assert_eq!(
            cleaned("https://example.com/p?UTM_MEDIUM=x&UtM_Campaign=y&id=1"),
            "https://example.com/p?id=1"
        );
        assert!(clean_url("https://example.com/p?utm_source=news").removed == ["utm_source"]);
    }

    #[test]
    fn known_advertising_labels_removed() {
        let url = "https://example.com/p?fbclid=a&gclid=b&dclid=c&msclkid=d&twclid=e&ttclid=f&\
                   yclid=g&igshid=h&gbraid=i&wbraid=j&gad_source=k&srsltid=l&mc_cid=m&mc_eid=n\
                   &_ga=o&_gl=p&keep=1";
        let out = clean_url(url);
        assert_eq!(out.url, "https://example.com/p?keep=1");
        assert_eq!(out.removed.len(), 16);
        assert_eq!(out.removed[0], "fbclid");
        assert_eq!(out.removed[15], "_gl");
    }

    #[test]
    fn matomo_and_hubspot_and_google_ads_families_removed() {
        assert_eq!(
            cleaned("https://example.com/?mtm_campaign=x&matomo_source=y&hsa_acc=z&__hstc=w&id=1"),
            "https://example.com/?id=1"
        );
        assert_eq!(
            cleaned("https://example.com/?pk_campaign=x&piwik_kwd=y&id=1"),
            "https://example.com/?id=1"
        );
    }

    #[test]
    fn other_params_preserved_byte_for_byte() {
        // Кодирование, повторы, порядок, пустые сегменты и '=' в значении целы.
        let url = "https://example.com/p?next=a%3Db%26c&utm_source=x&id=1&id=2&empty&note=hello+world%20z&&tail=a=b";
        assert_eq!(
            cleaned(url),
            "https://example.com/p?next=a%3Db%26c&id=1&id=2&empty&note=hello+world%20z&&tail=a=b"
        );
    }

    #[test]
    fn generic_and_lookalike_names_preserved() {
        // Родовые и похожие имена не трогаем: ref/source функциональны, utm без
        // подчёркивания и имена с трекингом внутри — не трекинг.
        let url = "https://example.com/?ref=abc&source=news&campaign=spring&utm=1&xutm_source=2&fbclid2=3&myfbclid=4";
        let out = clean_url(url);
        assert_eq!(out.url, url);
        assert!(out.removed.is_empty());
        assert!(!out.changed());
    }

    #[test]
    fn tracking_name_in_value_only_is_preserved() {
        let url = "https://example.com/?next=utm_source&fbclid=zzz";
        assert_eq!(cleaned(url), "https://example.com/?next=utm_source");
    }

    #[test]
    fn fragment_never_touched() {
        let url = "https://example.com/p?utm_source=x&id=1#frag?utm_medium=y&fbclid=z";
        assert_eq!(
            cleaned(url),
            "https://example.com/p?id=1#frag?utm_medium=y&fbclid=z"
        );
        // Только фрагмент без запроса — менять нечего.
        let url = "https://example.com/p#?utm_source=x";
        assert_eq!(cleaned(url), url);
    }

    #[test]
    fn all_tracking_drops_question_mark() {
        assert_eq!(
            cleaned("https://example.com/p?utm_source=x&fbclid=y"),
            "https://example.com/p"
        );
        assert_eq!(
            cleaned("https://example.com/p?utm_source=x#sec"),
            "https://example.com/p#sec"
        );
    }

    #[test]
    fn bare_tracking_flag_without_value_removed() {
        assert_eq!(
            cleaned("https://example.com/?utm_source&id=1&fbclid"),
            "https://example.com/?id=1"
        );
    }

    #[test]
    fn no_query_and_empty_query_unchanged() {
        for url in [
            "https://example.com/path",
            "https://example.com/path?",
            "https://example.com/path#frag",
            "https://example.com/path?id=1",
        ] {
            let out = clean_url(url);
            assert_eq!(out.url, url);
            assert!(!out.changed() && !out.signed);
        }
    }

    #[test]
    fn semicolon_is_not_a_separator() {
        // ';' внутри значения запроса началом параметра не считается.
        let url = "https://example.com/?a=1;utm_source=x";
        assert_eq!(cleaned(url), url);
    }

    #[test]
    fn percent_encoded_tracking_names_removed() {
        let out = clean_url("https://example.com/?%75tm_source=x&%66bclid=y&id=1");
        assert_eq!(out.url, "https://example.com/?id=1");
        assert_eq!(out.removed, ["utm_source", "fbclid"]);
    }

    #[test]
    fn signed_links_excluded_entirely() {
        for url in [
            "https://example.com/p?utm_source=x&signature=abc&id=1",
            "https://example.com/p?sig=abc&utm_medium=x",
            "https://example.com/p?X-Amz-Signature=abc&utm_source=x&X-Amz-Expires=300",
            "https://example.com/p?AWSAccessKeyId=AK&utm_source=x",
            "https://example.com/p?GoogleAccessId=g&Expires=1&utm_source=x",
            "https://example.com/p?hmac=deadbeef&utm_source=x",
        ] {
            let out = clean_url(url);
            assert_eq!(out.url, url, "подписанная ссылка тронута: {url}");
            assert!(out.signed, "подпись не распознана: {url}");
            assert!(out.removed.is_empty());
        }
    }

    #[test]
    fn non_http_unchanged() {
        for url in [
            "ftp://example.com/?utm_source=x",
            "example.com?utm_source=x",
        ] {
            let out = clean_url(url);
            assert_eq!(out.url, url);
            assert!(!out.changed());
        }
    }

    #[test]
    fn disabled_setting_is_noop_and_enabled_cleans() {
        let url = "https://example.com/?utm_source=x&id=1";
        let off = clean_if_enabled(url, false);
        assert_eq!(off.url, url);
        assert!(!off.changed() && !off.signed);
        let on = clean_if_enabled(url, true);
        assert_eq!(on.url, "https://example.com/?id=1");
        assert!(on.changed());
        assert_eq!(on.original, url);
    }

    #[test]
    fn cleaning_is_idempotent() {
        let once = clean_url("https://example.com/p?utm_source=x&id=1&fbclid=y#s");
        let twice = clean_url(&once.url);
        assert_eq!(twice.url, once.url);
        assert!(twice.removed.is_empty());
    }

    #[test]
    fn removed_names_recorded_in_order_with_repeats() {
        let out = clean_url("https://example.com/?utm_a=1&id=9&utm_a=2&gclid=3");
        assert_eq!(out.removed, ["utm_a", "utm_a", "gclid"]);
        assert_eq!(out.url, "https://example.com/?id=9");
    }
}
