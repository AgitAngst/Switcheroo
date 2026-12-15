//! Этап после выбора правила: замена адреса по шаблону и открытие в
//! приложении по протоколу. Чистые функции без окна, реестра и сети.
//!
//! Порядок один для всех входов: адрес сначала готовится обычным путём
//! (распаковка известной обёртки, затем очистка трекинг-параметров — см.
//! `picker::PreparedUrl`), правило выбирается по уже подготовленному
//! (очищенному) адресу и его исходному хосту, и только потом — ровно один
//! раз — применяется этот этап ([`stage_url`]). Повторной маршрутизации
//! результата нет: этап резолвер правил не зовёт и не зацикливается —
//! новый хост результата другое правило не выбирает (лимит — одно
//! применение на маршрут).
//!
//! Замена — буквальная по всему адресу целиком (`str::replace`: все
//! непересекающиеся вхождения слева направо), без регулярных выражений:
//! crate `regex` нет среди разрешённых зависимостей программы, а новых
//! зависимостей задача не вводит. Пустой `find` недопустим, `replace`
//! может быть пустым (удаление). Результат длиннее [`MAX_STAGE_URL_LEN`]
//! не запускается: этап честно возвращает ошибку вместо обрезки.
//!
//! Цель по протоколу (`protocol` правила — префикс вида `spotify:`,
//! `zoomus://`, `tg://`): без замены префикс строится сменой схемы
//! ([`build_protocol_url`]); с заменой результат замены обязан начинаться
//! с того же префикса, иначе этап отказывает. Открытие —
//! `explorer.exe` с адресом одним аргументом ([`open_protocol_url`]),
//! валидация до запуска обязательна; сети модуль не касается.
//!
//! Исходный адрес наружу не уходит: на запуск идёт только результат
//! этапа; вызывающие в журнал пишут причину отказа, а не сам адрес.

use serde::{Deserialize, Serialize};

/// Потолок длины адреса после этапа (тот же порядок, что у IPC-кадра,
/// 8192 байта): длиннее — отказ этапа, а не обрезка.
pub const MAX_STAGE_URL_LEN: usize = 8192;

/// Одна буквальная замена правила: найти `find`, заменить на `replace`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rewrite {
    pub find: String,
    pub replace: String,
}

/// Отказ проверки замены.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewriteError {
    EmptyFind,
    InvalidChars,
    TooLong,
}

/// Итог буквальной замены: адрес и число заменённых вхождений.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewriteOutcome {
    pub url: String,
    pub occurrences: usize,
}

impl RewriteOutcome {
    #[allow(dead_code)] // API тестов этапа; живой путь читает occurrences напрямую
    pub fn changed(&self) -> bool {
        self.occurrences > 0
    }
}

fn has_forbidden_chars(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
}

/// Проверка замены перед сохранением и применением: `find` непустой,
/// оба текста без пробелов, управляющих символов и обратных слэшей.
pub fn validate_rewrite(rewrite: &Rewrite) -> Result<(), RewriteError> {
    if rewrite.find.is_empty() {
        return Err(RewriteError::EmptyFind);
    }
    if has_forbidden_chars(&rewrite.find) || has_forbidden_chars(&rewrite.replace) {
        return Err(RewriteError::InvalidChars);
    }
    if rewrite.find.len() > MAX_STAGE_URL_LEN || rewrite.replace.len() > MAX_STAGE_URL_LEN {
        return Err(RewriteError::TooLong);
    }
    Ok(())
}

/// Применить буквальную замену ко всему адресу (все вхождения).
/// Результат за потолком длины — отказ, адрес не режется.
pub fn apply_rewrite(url: &str, rewrite: &Rewrite) -> Result<RewriteOutcome, RewriteError> {
    validate_rewrite(rewrite)?;
    if url.len() > MAX_STAGE_URL_LEN {
        return Err(RewriteError::TooLong);
    }
    let occurrences = url.matches(rewrite.find.as_str()).count();
    let replaced = url.replace(rewrite.find.as_str(), &rewrite.replace);
    if replaced.len() > MAX_STAGE_URL_LEN {
        return Err(RewriteError::TooLong);
    }
    Ok(RewriteOutcome {
        url: replaced,
        occurrences,
    })
}

/// Отказ разбора префикса протокола / построения адреса по нему.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolError {
    Empty,
    Invalid,
    TooLong,
}

/// Нормализовать и проверить префикс протокола: схема
/// `[a-z][a-z0-9+.-]*` (в нижнем регистре), затем `:` и необязательный
/// `//`, и конец строки — ничего лишнего (пробелы, путь, порт недопустимы).
pub fn validate_protocol_prefix(raw: &str) -> Result<String, ProtocolError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ProtocolError::Empty);
    }
    if trimmed.len() > MAX_STAGE_URL_LEN || has_forbidden_chars(trimmed) {
        return Err(if trimmed.len() > MAX_STAGE_URL_LEN {
            ProtocolError::TooLong
        } else {
            ProtocolError::Invalid
        });
    }
    let lower = trimmed.to_lowercase();
    let (scheme, rest) = lower.split_once(':').ok_or(ProtocolError::Invalid)?;
    if scheme.is_empty()
        || !scheme.as_bytes()[0].is_ascii_lowercase()
        || !scheme.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.')
        })
    {
        return Err(ProtocolError::Invalid);
    }
    if !(rest.is_empty() || rest == "//") {
        return Err(ProtocolError::Invalid);
    }
    Ok(format!("{scheme}:{rest}"))
}

/// Схема префикса протокола (часть до `:`) у уже валидного префикса.
fn prefix_scheme(prefix: &str) -> &str {
    prefix.split(':').next().unwrap_or(prefix)
}

/// Адрес годен как адрес приложения по протоколу: валидная схема, непустой
/// остаток, без пробелов, управляющих символов и обратных слэшей до потолка.
pub fn validate_protocol_url(url: &str) -> bool {
    if url.is_empty() || url.len() > MAX_STAGE_URL_LEN || has_forbidden_chars(url) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        && !rest.is_empty()
}

/// Начинается ли адрес со схемы префикса (сравнение схемы без учёта
/// регистра; сам адрес не нормализуется).
pub fn is_protocol_url(url: &str, prefix: &str) -> bool {
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    scheme.eq_ignore_ascii_case(prefix_scheme(prefix)) && validate_protocol_url(url)
}

/// Построить адрес по протоколу из http/https-адреса сменой схемы:
/// префикс с `//` (`zoomus://`) сохраняет authority и хвост как есть;
/// префикс без `//` (`spotify:`) отбрасывает authority — остаётся путь
/// с запросом и фрагментом без ведущего `/` (`spotify:track/…`).
pub fn build_protocol_url(http_url: &str, prefix_raw: &str) -> Result<String, ProtocolError> {
    let prefix = validate_protocol_prefix(prefix_raw)?;
    if http_url.len() > MAX_STAGE_URL_LEN || has_forbidden_chars(http_url) {
        return Err(ProtocolError::Invalid);
    }
    let rest = http_url
        .split_once("://")
        .and_then(|(scheme, rest)| {
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
                Some(rest)
            } else {
                None
            }
        })
        .ok_or(ProtocolError::Invalid)?;
    let built = if prefix.ends_with("://") {
        format!("{prefix}{rest}")
    } else {
        let tail = match rest.find('/') {
            Some(at) => rest[at..].trim_start_matches('/'),
            None => "",
        };
        format!("{prefix}{tail}")
    };
    if built.len() > MAX_STAGE_URL_LEN || !validate_protocol_url(&built) {
        return Err(ProtocolError::Invalid);
    }
    Ok(built)
}

/// Готовый пресет приложения по протоколу редактора правила: префикс и
/// предлагаемая замена, превращающая веб-адрес в адрес приложения.
/// Замена остаётся обычной буквой правила — её видно и можно поправить.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolPreset {
    /// Имя приложения для списка редактора (одинаково в RU/EN — имя собственное).
    pub name: &'static str,
    pub prefix: &'static str,
    pub find: &'static str,
    pub replace: &'static str,
    /// Пример веб-адреса для живого теста редактора.
    pub example: &'static str,
}

/// Пресеты: Spotify, Zoom, Telegram, Steam, Twitch, Discord (Steam, Twitch и
/// Discord добавлены 15.12.2026 по выбору владельца). Шаблоны — только
/// https-формы адресов; замена — буквальная замена префикса адреса.
pub const PROTOCOL_PRESETS: &[ProtocolPreset] = &[
    ProtocolPreset {
        name: "Spotify",
        prefix: "spotify:",
        find: "https://open.spotify.com/",
        replace: "spotify:",
        example: "https://open.spotify.com/track/example",
    },
    ProtocolPreset {
        name: "Zoom",
        prefix: "zoomus://",
        find: "https://zoom.us/",
        replace: "zoomus://zoom.us/",
        example: "https://zoom.us/j/123456789",
    },
    ProtocolPreset {
        name: "Telegram",
        prefix: "tg://",
        find: "https://t.me/",
        replace: "tg://resolve?domain=",
        example: "https://t.me/example",
    },
    ProtocolPreset {
        // Магазин и страницы Steam целиком уходят клиенту: steam://openurl/
        // принимает любой адрес Steam, поэтому хвост ссылки не разбирается.
        name: "Steam",
        prefix: "steam://",
        find: "https://store.steampowered.com",
        replace: "steam://openurl/https://store.steampowered.com",
        example: "https://store.steampowered.com/app/730/",
    },
    ProtocolPreset {
        // Только каналы: канал — первый сегмент пути (twitch://stream/<имя>).
        // Записи (/v/<id>) и клипы (/clip/) пресет не покрывает.
        name: "Twitch",
        prefix: "twitch://",
        find: "https://www.twitch.tv/",
        replace: "twitch://stream/",
        example: "https://www.twitch.tv/example",
    },
    ProtocolPreset {
        // Канал Discord: сервер и канал остаются в пути как есть
        // (discord://discord.com/channels/<сервер>/<канал>).
        name: "Discord",
        prefix: "discord://",
        find: "https://discord.com/channels/",
        replace: "discord://discord.com/channels/",
        example: "https://discord.com/channels/123456789/987654321",
    },
];

/// Пресет по уже нормализованному префиксу.
pub fn preset_for_prefix(prefix: &str) -> Option<&'static ProtocolPreset> {
    PROTOCOL_PRESETS.iter().find(|p| p.prefix == prefix)
}

/// Причина отказа этапа (для журнала — только вариант причины, без адреса).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageError {
    EmptyFind,
    InvalidChars,
    TooLong,
    NotHttp,
    BadProtocolPrefix,
    ProtocolMismatch,
    BadProtocolUrl,
    InvalidInput,
}

/// Итог этапа после правила для одного адреса.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageOutcome {
    /// У правила нет ни замены, ни протокола — запуск как раньше.
    NoStage,
    /// Годный http/https-адрес запуска в браузере (с заменой или без
    /// вхождений — `occurrences` различает).
    Http { url: String, occurrences: usize },
    /// Годный адрес приложения по протоколу.
    Protocol { url: String, occurrences: usize },
    /// Этап задан, но результат запускать нельзя — вызывающий уходит в
    /// окно выбора, исходный адрес молча не запускает.
    Invalid { reason: StageError },
}

impl StageOutcome {
    /// Адрес прямого запуска любого вида (`Http`/`Protocol`).
    pub fn direct_url(&self) -> Option<&str> {
        match self {
            StageOutcome::Http { url, .. } | StageOutcome::Protocol { url, .. } => Some(url),
            StageOutcome::NoStage | StageOutcome::Invalid { .. } => None,
        }
    }

    /// Адрес для окна выбора: только http-вид (протокольный в браузер не
    /// уходит — показ идёт с подготовленным адресом как раньше).
    pub fn picker_http_url(&self) -> Option<String> {
        match self {
            StageOutcome::Http { url, .. } => Some(url.clone()),
            _ => None,
        }
    }

    /// Этап вообще задан (есть замена или протокол), независимо от итога.
    #[allow(dead_code)] // API тестов этапа; живой путь различает варианты напрямую
    pub fn is_staged(&self) -> bool {
        !matches!(self, StageOutcome::NoStage)
    }
}

fn map_rewrite_error(err: RewriteError) -> StageError {
    match err {
        RewriteError::EmptyFind => StageError::EmptyFind,
        RewriteError::InvalidChars => StageError::InvalidChars,
        RewriteError::TooLong => StageError::TooLong,
    }
}

/// Применить этап правила к подготовленному адресу ровно один раз.
/// Результат не перемаршрутизируется: вызывающий зовёт функцию один раз
/// на вход, и новый адрес в резолвер правил заново не подаётся.
pub fn stage_url(url: &str, rewrite: Option<&Rewrite>, protocol: Option<&str>) -> StageOutcome {
    let prefix_raw = protocol.filter(|p| !p.trim().is_empty());
    if rewrite.is_none() && prefix_raw.is_none() {
        return StageOutcome::NoStage;
    }
    if url.is_empty() || url.len() > MAX_STAGE_URL_LEN || has_forbidden_chars(url) {
        return StageOutcome::Invalid {
            reason: StageError::InvalidInput,
        };
    }
    let prefix = match prefix_raw {
        Some(raw) => match validate_protocol_prefix(raw) {
            Ok(prefix) => Some(prefix),
            Err(_) => {
                return StageOutcome::Invalid {
                    reason: StageError::BadProtocolPrefix,
                };
            }
        },
        None => None,
    };
    let (mut working, mut occurrences) = (url.to_string(), 0usize);
    if let Some(rewrite) = rewrite {
        match apply_rewrite(url, rewrite) {
            Ok(outcome) => {
                occurrences = outcome.occurrences;
                working = outcome.url;
            }
            Err(err) => {
                return StageOutcome::Invalid {
                    reason: map_rewrite_error(err),
                };
            }
        }
    }
    match prefix {
        Some(prefix) => {
            if rewrite.is_some() {
                if is_protocol_url(&working, &prefix) {
                    StageOutcome::Protocol {
                        url: working,
                        occurrences,
                    }
                } else {
                    StageOutcome::Invalid {
                        reason: StageError::ProtocolMismatch,
                    }
                }
            } else {
                match build_protocol_url(url, &prefix) {
                    Ok(built) => StageOutcome::Protocol {
                        url: built,
                        occurrences,
                    },
                    Err(_) => StageOutcome::Invalid {
                        reason: StageError::BadProtocolUrl,
                    },
                }
            }
        }
        None => {
            if crate::rules::valid_http_url(&working) {
                StageOutcome::Http {
                    url: working,
                    occurrences,
                }
            } else {
                StageOutcome::Invalid {
                    reason: StageError::NotHttp,
                }
            }
        }
    }
}

/// Применяется ли этап при данном итоге резолвера: спрашивающая ничья
/// (несколько разных целей равной силы) этап не применяет — сначала выбор
/// варианта в окне; без спрашивающей настройки побеждает прежний первый,
/// и его этап применяется как у единственного победителя.
pub fn stage_applies(ask_on_tie: bool, is_tie: bool) -> bool {
    !(ask_on_tie && is_tie)
}

/// Зарегистрирован ли обработчик протокола в Windows: ключ
/// `Software\Classes\<scheme>` (HKCU или HKLM) со значением `URL Protocol`.
/// Без него `explorer.exe` адрес молча не откроет — вызывающий обязан
/// показать отказ, а не обещать приложение. Не-Windows — всегда `false`.
pub fn protocol_handler_registered(prefix: &str) -> bool {
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
        let Ok(normalized) = validate_protocol_prefix(prefix) else {
            return false;
        };
        let scheme = prefix_scheme(&normalized);
        let path = format!("Software\\Classes\\{scheme}");
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|&hive| {
            RegKey::predef(hive)
                .open_subkey_with_flags(&path, KEY_READ)
                .and_then(|key| key.get_value::<String, _>("URL Protocol"))
                .is_ok()
        })
    }
    #[cfg(not(windows))]
    {
        let _ = prefix;
        false
    }
}

/// Открыть адрес в приложении по протоколу. На Windows — `explorer.exe`
/// с адресом одним аргументом (тот же приём, что у `ms-settings:`);
/// адрес и префикс валидируются ДО запуска, обработчик проверяется
/// реестром: пустой, безсхемный, чужой-схемный или http-адрес в
/// `explorer.exe` не уходит никогда (исходный адрес открывается браузером
/// только явным выбором пользователя в окне выбора, не этим путём).
/// Не-Windows — ошибка (вызывающий уходит в окно выбора).
pub fn open_protocol_url(url: &str, prefix: &str) -> Result<(), String> {
    if validate_protocol_prefix(prefix).is_err() || !is_protocol_url(url, prefix) {
        return Err("invalid protocol address".to_string());
    }
    if !protocol_handler_registered(prefix) {
        return Err("protocol handler is not registered".to_string());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("protocol opening is unavailable".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewrite(find: &str, replace: &str) -> Rewrite {
        Rewrite {
            find: find.to_string(),
            replace: replace.to_string(),
        }
    }

    #[test]
    fn literal_replace_all_occurrences_and_count() {
        let out = apply_rewrite(
            "https://example.com/old/page?next=/old",
            &rewrite("/old", "/new"),
        )
        .unwrap();
        assert_eq!(out.url, "https://example.com/new/page?next=/new");
        assert_eq!(out.occurrences, 2);
        assert!(out.changed());
        // Нет вхождения — адрес тот же, изменений нет.
        let miss = apply_rewrite("https://example.com/a", &rewrite("/old", "/new")).unwrap();
        assert_eq!(miss.url, "https://example.com/a");
        assert_eq!(miss.occurrences, 0);
        assert!(!miss.changed());
        // Пустой replace — удаление.
        let deleted = apply_rewrite(
            "https://example.com/a?utm_source=x",
            &rewrite("?utm_source=x", ""),
        )
        .unwrap();
        assert_eq!(deleted.url, "https://example.com/a");
    }

    #[test]
    fn invalid_rewrite_rejected_before_apply() {
        assert_eq!(
            validate_rewrite(&rewrite("", "x")),
            Err(RewriteError::EmptyFind)
        );
        assert_eq!(
            validate_rewrite(&rewrite("a b", "x")),
            Err(RewriteError::InvalidChars)
        );
        assert_eq!(
            validate_rewrite(&rewrite("a", "x\ty")),
            Err(RewriteError::InvalidChars)
        );
        assert_eq!(
            validate_rewrite(&rewrite(r"a\b", "x")),
            Err(RewriteError::InvalidChars)
        );
        // Результат за потолком — отказ, не обрезка.
        let big = "x".repeat(MAX_STAGE_URL_LEN);
        assert_eq!(
            apply_rewrite("https://example.com/a", &rewrite("a", &big)),
            Err(RewriteError::TooLong)
        );
    }

    #[test]
    fn protocol_prefix_validation_table() {
        for (raw, want) in [
            ("spotify:", "spotify:"),
            ("Spotify:", "spotify:"),
            (" zoomus:// ", "zoomus://"),
            ("tg://", "tg://"),
            ("zoommtg://", "zoommtg://"),
            ("a+b-c.d:", "a+b-c.d:"),
        ] {
            assert_eq!(validate_protocol_prefix(raw).unwrap(), want, "{raw:?}");
        }
        for bad in [
            "",
            "   ",
            "1app:",
            ":",
            "no-colon",
            "app:/path",
            "app://host",
            "app: //",
            "app name:",
            "app:\\\\",
            "app::",
        ] {
            assert!(
                validate_protocol_prefix(bad).is_err(),
                "{bad:?} должен отклоняться"
            );
        }
        assert_eq!(validate_protocol_prefix(""), Err(ProtocolError::Empty));
    }

    #[test]
    fn protocol_url_building_both_prefix_forms() {
        // С `//` — authority и хвост целиком.
        assert_eq!(
            build_protocol_url("https://zoom.us/j/123?pwd=x", "zoomus://").unwrap(),
            "zoomus://zoom.us/j/123?pwd=x"
        );
        assert_eq!(
            build_protocol_url("https://t.me/alice", "tg://").unwrap(),
            "tg://t.me/alice"
        );
        // Без `//` — authority отброшена, остался путь.
        assert_eq!(
            build_protocol_url("https://open.spotify.com/track/7?si=x", "spotify:").unwrap(),
            "spotify:track/7?si=x"
        );
        // Голый корень без пути — пустой остаток, адрес не строится.
        assert!(build_protocol_url("https://open.spotify.com/", "spotify:").is_err());
        // Не http/https вход отклоняется.
        assert!(build_protocol_url("ftp://example.com/x", "tg://").is_err());
        assert!(build_protocol_url("example.com/x", "tg://").is_err());
    }

    #[test]
    fn presets_convert_web_addresses_end_to_end() {
        let cases = [
            (
                "https://open.spotify.com/track/7?si=x",
                "spotify:track/7?si=x",
            ),
            (
                "https://zoom.us/j/123?pwd=x",
                "zoomus://zoom.us/j/123?pwd=x",
            ),
            ("https://t.me/alice", "tg://resolve?domain=alice"),
            (
                "https://store.steampowered.com/app/730/",
                "steam://openurl/https://store.steampowered.com/app/730/",
            ),
            ("https://www.twitch.tv/example", "twitch://stream/example"),
            (
                "https://discord.com/channels/123456789/987654321",
                "discord://discord.com/channels/123456789/987654321",
            ),
        ];
        for (preset, (url, want)) in PROTOCOL_PRESETS.iter().zip(cases) {
            let rw = rewrite(preset.find, preset.replace);
            let got = stage_url(url, Some(&rw), Some(preset.prefix));
            assert_eq!(
                got,
                StageOutcome::Protocol {
                    url: want.to_string(),
                    occurrences: 1,
                },
                "{}: {url}",
                preset.name
            );
            assert_eq!(preset_for_prefix(preset.prefix), Some(preset));
        }
    }

    #[test]
    fn stage_browser_rewrite_requires_http_result() {
        // Замена внутри http — годный адрес запуска в браузере.
        assert_eq!(
            stage_url(
                "https://example.com/old",
                Some(&rewrite("/old", "/new")),
                None
            ),
            StageOutcome::Http {
                url: "https://example.com/new".to_string(),
                occurrences: 1,
            }
        );
        // Замена убрала схему http — в браузер такой адрес не уходит.
        assert_eq!(
            stage_url(
                "https://example.com/old",
                Some(&rewrite("https://", "spotify:")),
                None
            ),
            StageOutcome::Invalid {
                reason: StageError::NotHttp,
            }
        );
        // Нет этапа — NoStage.
        assert_eq!(
            stage_url("https://example.com/", None, None),
            StageOutcome::NoStage
        );
        assert_eq!(
            stage_url("https://example.com/", None, Some("  ")),
            StageOutcome::NoStage
        );
    }

    #[test]
    fn stage_protocol_requires_matching_scheme_after_rewrite() {
        // Замена не нашла вхождение: остался http — не протокол.
        assert_eq!(
            stage_url(
                "http://open.spotify.com/track/7",
                Some(&rewrite("https://open.spotify.com/", "spotify:")),
                Some("spotify:")
            ),
            StageOutcome::Invalid {
                reason: StageError::ProtocolMismatch,
            }
        );
        // Чужая схема результата — тоже отказ.
        assert_eq!(
            stage_url(
                "https://example.com/",
                Some(&rewrite("https://", "tg://")),
                Some("spotify:")
            ),
            StageOutcome::Invalid {
                reason: StageError::ProtocolMismatch,
            }
        );
        // Битый префикс в сохранённом правиле — отказ этапа, не запуск.
        assert_eq!(
            stage_url("https://example.com/", None, Some("1bad:")),
            StageOutcome::Invalid {
                reason: StageError::BadProtocolPrefix,
            }
        );
    }

    #[test]
    fn stage_applies_truth_table_for_tie() {
        assert!(stage_applies(true, false));
        assert!(stage_applies(false, false));
        assert!(stage_applies(false, true));
        assert!(
            !stage_applies(true, true),
            "спрашивающая ничья пропускает этап"
        );
    }

    #[test]
    fn picker_and_direct_views_of_outcome() {
        let http = stage_url(
            "https://example.com/old",
            Some(&rewrite("/old", "/new")),
            None,
        );
        assert_eq!(http.direct_url(), Some("https://example.com/new"));
        assert_eq!(
            http.picker_http_url().as_deref(),
            Some("https://example.com/new")
        );
        let proto = stage_url("https://zoom.us/j/1", None, Some("zoomus://"));
        assert_eq!(proto.direct_url(), Some("zoomus://zoom.us/j/1"));
        assert_eq!(
            proto.picker_http_url(),
            None,
            "протокол в браузер не уходит"
        );
        assert!(proto.is_staged());
        assert!(!StageOutcome::NoStage.is_staged());
    }

    #[test]
    fn protocol_url_validation_rejects_tricks() {
        assert!(validate_protocol_url("spotify:track/7"));
        assert!(validate_protocol_url("zoomus://zoom.us/j/1"));
        // https — валидная схема вообще, но не префикс приложения.
        assert!(validate_protocol_url("https://example.com/"));
        assert!(!is_protocol_url("https://example.com/", "spotify:"));
        assert!(is_protocol_url("SPOTIFY:track/7", "spotify:"));
        assert!(!is_protocol_url("spotify:track/7", "tg:"));
        for bad in [
            "",
            "spotify:",
            "no scheme",
            "a b:c",
            "spotify:tra ck",
            r"spotify:track\7",
        ] {
            assert!(!validate_protocol_url(bad), "{bad:?}");
        }
    }

    #[test]
    fn open_protocol_rejects_invalid_before_any_spawn() {
        // Всё ниже обязано отказать валидацией до запуска: explorer.exe
        // такой адрес не получает, исходный http не уходит по протоколу.
        for (url, prefix) in [
            ("", "spotify:"),
            ("spotify:", "spotify:"),
            ("track/7", "spotify:"),
            ("https://open.spotify.com/track/7", "spotify:"),
            ("tg://resolve?domain=x", "spotify:"),
            ("spotify:tra ck/7", "spotify:"),
            ("spotify:track/7", ""),
            ("spotify:track/7", "1bad:"),
            ("spotify:track/7", "spotify:/path"),
        ] {
            assert!(
                open_protocol_url(url, prefix).is_err(),
                "{url:?} с префиксом {prefix:?} должен отклоняться"
            );
        }
        // Несуществующая схема обработчика не имеет на любой машине.
        assert!(!protocol_handler_registered("switcheroo-nosuchproto9x:"));
        assert!(
            open_protocol_url(
                "switcheroo-nosuchproto9x:track/7",
                "switcheroo-nosuchproto9x:"
            )
            .is_err()
        );
    }

    #[test]
    fn stage_after_cleaning_uses_cleaned_address() {
        // Очистка трекинга — до этапа (единый порядок подготовки): этап
        // видит уже очищенный адрес, utm в результат не возвращается.
        let cleaned = crate::url_clean::clean_url("https://example.com/old?utm_source=x&id=1");
        assert_eq!(cleaned.url, "https://example.com/old?id=1");
        let got = stage_url(&cleaned.url, Some(&rewrite("/old", "/new")), None);
        assert_eq!(
            got,
            StageOutcome::Http {
                url: "https://example.com/new?id=1".to_string(),
                occurrences: 1,
            }
        );
    }
}
