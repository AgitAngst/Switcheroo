//! Необязательный журнал решений (#14): когда маршрут решил, откуда адрес
//! пришёл, какой адрес до/после подготовки, что решило (правило, ничья,
//! запасной режим, выбор пользователя), какая цель и итог запуска. По
//! умолчанию выключен (`Settings::journal_enabled`); запись — только если
//! владелец включил её в группе «Журнал открытий» вкладки «Настройки».
//!
//! Приватность — жёсткая, проверена тестами ниже:
//! - в файл попадают только схема и хост адреса (`scheme://host`): путь,
//!   запрос, фрагмент, пользователь/пароль и порт отрезаются санитизатором
//!   ([`sanitize_url`]) при построении записи — сырой адрес в запись не
//!   кладётся вообще;
//! - приватные и оконные (`--app=`) запуски в журнал НЕ записываются:
//!   вызывающие не зовут [`record`] для таких запусков (picker — приватный
//!   гейт/окно приложения, маршрут — прямой запуск с `app_window`), а
//!   аргументы запуска в запись не входят по построению — полей под них нет;
//! - цель хранится только именем файла exe, правило — его шаблоном из
//!   настроек; тексты ошибок запуска не хранятся (только итог одной меткой).
//!
//! Хранение: `Logs\journal.jsonl` рядом с exe программы (решение владельца
//! 15.12.2026; путь от активного `settings.json` больше не зависит), одна
//! JSON-запись на строку. Лимит размера — 1 МиБ на файл; при переполнении
//! файл сдвигается в `journal.1.jsonl` (заменяя прежний), то есть суммарно не
//! больше ~2 МиБ. Каталог `Logs` создаётся при первой записи. Все ошибки
//! записи глушатся: журнал никогда не мешает запуску браузера.

use std::path::{Path, PathBuf};

/// Папка журнала рядом с exe программы.
pub const LOGS_DIR: &str = "Logs";
/// Основной файл журнала в папке `Logs`.
pub const JOURNAL_FILE: &str = "journal.jsonl";
/// Ротированная копия (предыдущий файл) рядом с основным.
pub const JOURNAL_BACKUP: &str = "journal.1.jsonl";
/// Лимит размера одного файла журнала; со сдвинутой копией — вдвое больше.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Потолок длины шаблона правила и имени exe цели в записи (защита от
/// огромных ручных правок settings.json на проводе файла).
const MAX_FIELD_CHARS: usize = 120;
/// Потолок длины хоста в записи.
const MAX_HOST_CHARS: usize = 255;

/// Откуда пришёл адрес на маршрут: аргумент команды, второе окно по IPC,
/// буфер обмена (`--clipboard`) или тест-кнопка настроек. Пересылка по IPC
/// принимающей стороне видна как `ipc`, даже если отправитель взял адрес из
/// буфера: провод контекста источника входа это не несёт.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Cli,
    Ipc,
    Clipboard,
    Settings,
}

impl Source {
    pub fn as_str(&self) -> &'static str {
        match self {
            Source::Cli => "cli",
            Source::Ipc => "ipc",
            Source::Clipboard => "clipboard",
            Source::Settings => "settings",
        }
    }
}

/// Метки решений (поле `decision` записи).
pub const DECISION_RULE: &str = "rule";
pub const DECISION_RULE_TIE: &str = "rule-tie";
pub const DECISION_FALLBACK: &str = "fallback";
pub const DECISION_ONLY_RUNNING: &str = "only-running";
pub const DECISION_PICKER: &str = "picker";
pub const DECISION_USER: &str = "user";

/// Метки итогов (поле `result` записи).
pub const RESULT_LAUNCHED: &str = "launched";
pub const RESULT_FAILED: &str = "failed";
pub const RESULT_SUPPRESSED: &str = "suppressed";
pub const RESULT_PICKER: &str = "picker";

/// Одна запись журнала: одна строка JSON в файле. Адреса — уже только
/// `scheme://host` (см. [`JournalEntry::build`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JournalEntry {
    /// Момент решения, UTC ISO-8601 (`2026-12-13T09:00:00Z`).
    pub ts: String,
    /// Откуда адрес: `cli` / `ipc` / `clipboard` / `settings`.
    pub source: String,
    /// Адрес до подготовки (распаковки/очистки): только схема и хост.
    pub url_before: String,
    /// Адрес после подготовки (очищенный настоящий): только схема и хост.
    pub url_after: String,
    /// Что решило: `rule` / `rule-tie` / `fallback` / `only-running` /
    /// `picker` / `user`.
    pub decision: String,
    /// Шаблон решившего правила из настроек, если решение принял он.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// Цель: только имя файла exe браузера (без пути).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Итог: `launched` / `failed` / `suppressed` / `picker` (окно показано,
    /// запуск — отдельным выбором пользователя, если был).
    pub result: String,
}

impl JournalEntry {
    /// Запись с явным моментом (unix-секунды UTC) — тесты и демо снимков;
    /// живые маршруты зовут [`JournalEntry::now`].
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        ts_unix: i64,
        source: Source,
        url_before: &str,
        url_after: &str,
        decision: &str,
        rule: Option<&str>,
        target_exe: Option<&str>,
        result: &str,
    ) -> Self {
        JournalEntry {
            ts: format_ts(ts_unix),
            source: source.as_str().to_string(),
            url_before: sanitize_url(url_before),
            url_after: sanitize_url(url_after),
            decision: decision.to_string(),
            rule: rule.map(truncate_field),
            target: target_exe
                .map(exe_file_name)
                .filter(|name| !name.is_empty())
                .map(|name| truncate_field(&name)),
            result: result.to_string(),
        }
    }

    /// Запись на текущий момент.
    #[allow(clippy::too_many_arguments)]
    pub fn now(
        source: Source,
        url_before: &str,
        url_after: &str,
        decision: &str,
        rule: Option<&str>,
        target_exe: Option<&str>,
        result: &str,
    ) -> Self {
        Self::build(
            now_unix(),
            source,
            url_before,
            url_after,
            decision,
            rule,
            target_exe,
            result,
        )
    }
}

/// Каталог журнала: папка `Logs` рядом с exe программы (решение владельца
/// 15.12.2026). От портативного режима настроек путь больше не зависит;
/// каталог exe определить не удалось — журнала нет.
pub fn journal_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()));
    resolve_logs_dir(exe_dir.as_deref())
}

/// Каталог `Logs` по каталогу exe (чистая часть [`journal_dir`], тесты).
pub fn resolve_logs_dir(exe_dir: Option<&Path>) -> Option<PathBuf> {
    exe_dir.map(|dir| dir.join(LOGS_DIR))
}

/// Активный файл журнала в каталоге.
pub fn journal_path_in(dir: &Path) -> PathBuf {
    dir.join(JOURNAL_FILE)
}

/// Ротированная копия в каталоге.
pub fn backup_path_in(dir: &Path) -> PathBuf {
    dir.join(JOURNAL_BACKUP)
}

/// Живой путь файла журнала, если каталог определён.
pub fn journal_path() -> Option<PathBuf> {
    journal_dir().map(|dir| journal_path_in(&dir))
}

/// Строка записи для файла (JSON без перевода строки — его добавляет запись).
pub fn entry_line(entry: &JournalEntry) -> Option<String> {
    serde_json::to_string(entry).ok()
}

/// Записать запись в живой файл журнала. Ошибки — только `false` вызывающему
/// в никуда: запись журнала не значащая, маршрут она не меняет никогда.
pub fn record(entry: &JournalEntry) -> bool {
    let Some(dir) = journal_dir() else {
        return false;
    };
    record_to(
        &journal_path_in(&dir),
        &backup_path_in(&dir),
        entry,
        MAX_FILE_BYTES,
    )
}

/// Записать запись в заданные файлы с заданным лимитом (ядро [`record`],
/// тесты ротации на маленьком лимите). `false` — отказана запись или строка
/// длиннее лимита; вызывающий это игнорирует.
pub fn record_to(path: &Path, backup: &Path, entry: &JournalEntry, max_bytes: u64) -> bool {
    let Some(mut line) = entry_line(entry) else {
        return false;
    };
    line.push('\n');
    append_line(path, backup, line.as_bytes(), max_bytes)
}

/// Дописать строку с ротацией: место кончилось — текущий файл сдвигается в
/// ротированную копию (прежняя заменяется), строка пишется в новый файл.
/// Сбой сдвига (файл занят) оставляет строку в текущем файле сверх лимита —
/// лучше лишняя строка, чем потерянная запись запуска.
fn append_line(path: &Path, backup: &Path, line: &[u8], max_bytes: u64) -> bool {
    if line.len() as u64 > max_bytes {
        return false;
    }
    if let Ok(meta) = std::fs::metadata(path)
        && meta.len() + line.len() as u64 > max_bytes
    {
        let _ = std::fs::remove_file(backup);
        let _ = std::fs::rename(path, backup);
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut file = match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        Ok(file) => file,
        Err(_) => return false,
    };
    use std::io::Write;
    file.write_all(line).is_ok()
}

/// Все записи каталога в хронологическом порядке: сначала ротированная
/// копия, затем текущий файл; битые строки пропускаются молча.
pub fn load_all(dir: &Path) -> Vec<JournalEntry> {
    let mut out = Vec::new();
    for path in [backup_path_in(dir), journal_path_in(dir)] {
        out.extend(load_file(&path));
    }
    out
}

/// Записи одного файла: нет файла / не читается — пусто, битые строки мимо.
pub fn load_file(path: &Path) -> Vec<JournalEntry> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<JournalEntry>(line).ok())
        .collect()
}

/// Счётчики для `--doctor` и группы «Журнал открытий»: число годных записей и
/// суммарный размер обоих файлов. Содержимое записей наружу не отдаётся.
pub fn stats_in(dir: &Path) -> (usize, u64) {
    let mut bytes = 0u64;
    for path in [backup_path_in(dir), journal_path_in(dir)] {
        if let Ok(meta) = std::fs::metadata(&path) {
            bytes += meta.len();
        }
    }
    (load_all(dir).len(), bytes)
}

/// Счётчики по живому каталогу; каталога нет — нули.
pub fn stats() -> (usize, u64) {
    match journal_dir() {
        Some(dir) => stats_in(&dir),
        None => (0, 0),
    }
}

/// Очистить журнал каталога: удалить оба файла. Отсутствующий файл — успех.
pub fn clear_in(dir: &Path) -> bool {
    let mut ok = true;
    for path in [backup_path_in(dir), journal_path_in(dir)] {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => ok = false,
        }
    }
    ok
}

/// Живая очистка (группа «Журнал открытий»); каталога нет — отказ.
pub fn clear() -> bool {
    match journal_dir() {
        Some(dir) => clear_in(&dir),
        None => false,
    }
}

/// Поиск по журналу: подстрока без учёта регистра по всем полям записи
/// (время, источник, адреса-хосты, решение, правило, цель, итог). Пустой
/// запрос — все записи. Порядок файла сохраняется.
pub fn filter_entries(entries: &[JournalEntry], query: &str) -> Vec<JournalEntry> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return entries.to_vec();
    }
    entries
        .iter()
        .filter(|e| {
            let haystack = format!(
                "{} {} {} {} {} {} {} {}",
                e.ts,
                e.source,
                e.url_before,
                e.url_after,
                e.decision,
                e.rule.as_deref().unwrap_or(""),
                e.target.as_deref().unwrap_or(""),
                e.result,
            )
            .to_lowercase();
            haystack.contains(&needle)
        })
        .cloned()
        .collect()
}

/// Только схема и хост адреса: `scheme://host` в нижнем регистре. Путь,
/// запрос, фрагмент, пользователь/пароль и порт отрезаются; завершающая
/// точка хоста снимается. Адрес без схемы даёт голый хост; без хоста —
/// пустую строку. IPv6-хост остаётся в скобках, порт отрезается.
pub fn sanitize_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let (scheme, rest) = match trimmed.find("://") {
        Some(idx) => {
            let raw_scheme = &trimmed[..idx];
            let scheme = raw_scheme.to_lowercase();
            let valid = !scheme.is_empty()
                && scheme
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
            (if valid { Some(scheme) } else { None }, &trimmed[idx + 3..])
        }
        None => (None, trimmed),
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    // Пользователь/пароль при входе: хост — после последнего `@`.
    let host_port = match authority.rfind('@') {
        Some(at) => &authority[at + 1..],
        None => authority,
    };
    let host = if let Some(stripped) = host_port.strip_prefix('[') {
        match stripped.find(']') {
            Some(end) => format!("[{}]", &stripped[..end]),
            None => host_port.to_string(),
        }
    } else {
        host_port.split(':').next().unwrap_or("").to_string()
    };
    let host = truncate_chars(&host.to_lowercase(), MAX_HOST_CHARS);
    let host = host.trim_end_matches('.');
    if host.is_empty() {
        return String::new();
    }
    match scheme {
        Some(scheme) => format!("{scheme}://{host}"),
        None => host.to_string(),
    }
}

/// Имя файла exe из пути (разделители `\` и `/`); пустой путь — пусто.
pub fn exe_file_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Обрезать строку по числу символов (не байт) — поле журнала не должно
/// раздувать файл ручной правкой настроек.
fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn truncate_field(text: &str) -> String {
    truncate_chars(text, MAX_FIELD_CHARS)
}

/// Текущий момент unix-секундами; системные часы недоступны — 0.
pub fn now_unix() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH) {
        Ok(dur) => dur.as_secs().min(i64::MAX as u64) as i64,
        Err(_) => 0,
    }
}

/// Момент unix-секунд → `YYYY-MM-DDTHH:MM:SSZ` (UTC, гражданский календарь).
/// Отрицательные значения клампятся в эпоху: журнал с битой меткой лучше,
/// чем паника сортировки дат.
pub fn format_ts(unix_secs: i64) -> String {
    let secs = unix_secs.max(0);
    let days = secs.div_euclid(86_400);
    let day_secs = secs.rem_euclid(86_400);
    let (hour, minute, second) = (day_secs / 3600, (day_secs % 3600) / 60, day_secs % 60);
    // Алгоритм Говарда Хайннанта: дни от 1970-01-01 → гражданская дата.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100 + yoe / 400);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Человеческое время записи для интерфейса: `2026-12-13T10:10:00Z` →
/// `2026-12-13 10:10` (без `T`, секунд и `Z`, как в остальном интерфейсе).
/// Непохожая строка возвращается как есть.
pub fn short_time(ts: &str) -> String {
    let mut chars: Vec<char> = ts.chars().collect();
    if chars.len() >= 16 && chars[10] == 'T' {
        chars[10] = ' ';
        chars.truncate(16);
        chars.into_iter().collect()
    } else {
        ts.to_string()
    }
}

/// Метка решения для показа окна: причина ядра + был ли победитель правила +
/// режим «если нет совпадений». Прямой запуск метку даёт
/// [`direct_decision_label`], подавление — всегда правило.
pub fn picker_decision_label(
    reason: crate::no_match::PickerReason,
    has_winner_rule: bool,
    mode: crate::config::NoMatchAction,
) -> &'static str {
    use crate::config::NoMatchAction;
    use crate::no_match::PickerReason;
    match reason {
        PickerReason::RuleTie => DECISION_RULE_TIE,
        PickerReason::RuleBrowserUnavailable | PickerReason::RuleProfileUnavailable => {
            DECISION_RULE
        }
        PickerReason::FallbackNotSelected
        | PickerReason::FallbackUnavailable
        | PickerReason::FallbackProfileUnavailable => DECISION_FALLBACK,
        PickerReason::MultipleRunningBrowsers | PickerReason::NoRunningBrowser => {
            DECISION_ONLY_RUNNING
        }
        PickerReason::Plain => {
            if has_winner_rule {
                DECISION_RULE
            } else {
                match mode {
                    NoMatchAction::Picker => DECISION_PICKER,
                    NoMatchAction::OnlyRunningBrowser => DECISION_ONLY_RUNNING,
                    NoMatchAction::FallbackBrowser => DECISION_FALLBACK,
                }
            }
        }
    }
}

/// Метка решения для прямого запуска по его причине.
pub fn direct_decision_label(cause: crate::no_match::DirectCause) -> &'static str {
    match cause {
        crate::no_match::DirectCause::Rule => DECISION_RULE,
        crate::no_match::DirectCause::OnlyRunningBrowser => DECISION_ONLY_RUNNING,
        crate::no_match::DirectCause::FallbackBrowser => DECISION_FALLBACK,
    }
}

/// Выдуманные записи для сцен снимков окна настроек: только example-хосты,
/// настоящие файлы снимковый запуск не читает и не пишет. Записей восемь —
/// список группы «Журнал открытий» переполняет свою область 200px, и на
/// снимках видна внутренняя прокрутка.
pub fn demo_entries() -> Vec<JournalEntry> {
    // 2026-12-13T09:00:00Z = 1797152400 (шаг 10 минут между записями).
    let base = 1_797_152_400;
    // (источник, адрес до, адрес после, решение, правило, цель, итог)
    type Spec<'a> = (
        Source,
        &'a str,
        &'a str,
        &'a str,
        Option<&'a str>,
        &'a str,
        &'a str,
    );
    let specs: [Spec<'_>; 8] = [
        (
            Source::Cli,
            "https://ru.youtube.com/watch?v=secret",
            "https://ru.youtube.com/watch",
            DECISION_RULE,
            Some("ru.youtube.com"),
            r"C:\Example\chrome.exe",
            RESULT_LAUNCHED,
        ),
        (
            Source::Ipc,
            "https://example.org/news?utm_source=x",
            "https://example.org/news",
            DECISION_RULE_TIE,
            Some("example.org"),
            r"C:\Example\firefox.exe",
            RESULT_PICKER,
        ),
        (
            Source::Clipboard,
            "https://example.com/",
            "https://example.com/",
            DECISION_USER,
            None,
            r"C:\Example\ExampleBrowser.exe",
            RESULT_LAUNCHED,
        ),
        (
            Source::Settings,
            "https://example.net/docs/",
            "https://example.net/docs/",
            DECISION_PICKER,
            None,
            r"C:\Example\brave.exe",
            RESULT_PICKER,
        ),
        (
            Source::Cli,
            "https://example.com/",
            "https://example.com/",
            DECISION_FALLBACK,
            None,
            r"C:\Example\vivaldi.exe",
            RESULT_FAILED,
        ),
        (
            Source::Ipc,
            "https://example.org/",
            "https://example.org/",
            DECISION_ONLY_RUNNING,
            None,
            r"C:\Example\opera.exe",
            RESULT_LAUNCHED,
        ),
        (
            Source::Cli,
            "https://example.net/",
            "https://example.net/",
            DECISION_RULE,
            Some("example.net"),
            r"C:\Example\msedge.exe",
            RESULT_SUPPRESSED,
        ),
        (
            Source::Clipboard,
            "https://example.com/start",
            "https://example.com/start",
            DECISION_USER,
            None,
            r"C:\Example\chromium.exe",
            RESULT_LAUNCHED,
        ),
    ];
    specs
        .iter()
        .enumerate()
        .map(
            |(i, (source, before, after, decision, rule, target, result))| {
                JournalEntry::build(
                    base + i as i64 * 600,
                    *source,
                    before,
                    after,
                    decision,
                    *rule,
                    Some(target),
                    result,
                )
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("switcheroo-journal-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn sanitize_keeps_only_scheme_and_host() {
        // Путь/запрос/фрагмент/порт/учётные данные не проходят; регистр
        // схемы и хоста — нижний; завершающая точка снята.
        assert_eq!(
            sanitize_url("HTTPS://User:Pass@Example.COM.:8443/path?q=secret#frag"),
            "https://example.com"
        );
        assert_eq!(
            sanitize_url("http://sub.example.org:80/a/b?x=1"),
            "http://sub.example.org"
        );
        assert_eq!(sanitize_url("https://example.com"), "https://example.com");
        assert_eq!(
            sanitize_url("https://[2001:db8::1]:8443/x"),
            "https://[2001:db8::1]"
        );
        // Голый хост без схемы — только хост; пустой хост — пусто.
        assert_eq!(sanitize_url("Example.COM/path?q=1"), "example.com");
        assert_eq!(sanitize_url("https:///path"), "");
        assert_eq!(sanitize_url(""), "");
        assert_eq!(sanitize_url("   "), "");
    }

    #[test]
    fn sanitize_file_addresses_leak_no_local_path() {
        // Пересечение с локальными файлами (#15×#14): путь файла в журнал
        // не попадает ни в какой форме — ни `file://`-адрес с диском и
        // папками, ни голый абсолютный Windows-путь. Относительный путь
        // сюда не доходит по построению: вызывающий маршрута файла пишет
        // пустые адреса (см. ветку файла в `main::route_once`).
        for url in [
            "file:///C:/Users/SecretName/docs/page.html",
            "file://localhost/C:/Users/SecretName/page.html",
            r"C:\Users\SecretName\docs\page.html",
        ] {
            let clean = sanitize_url(url);
            assert!(
                !clean.contains("SecretName") && !clean.contains("docs") && !clean.contains('\\'),
                "{url:?} -> {clean:?}"
            );
        }
        // Протокольный этап (#13×#14): только схема приложения без остатка.
        assert_eq!(
            sanitize_url("spotify:track:4uLU6hMCjMI75M1A2tKUQC"),
            "spotify"
        );
        assert_eq!(
            sanitize_url("zoomus://join.example.net/j/123?pwd=x"),
            "zoomus://join.example.net"
        );
    }

    #[test]
    fn entry_never_contains_url_params_or_launch_flags() {
        // Приватность построением: запись не имеет полей под аргументы
        // запуска, а адреса санитизируются при build — ни секретов запроса,
        // ни флагов приватных/оконных запусков в строке быть не может.
        let entry = JournalEntry::build(
            1_797_152_400,
            Source::Cli,
            "https://example.com/secret/path?token=TOPSECRET&utm_source=x#frag",
            "https://example.com/secret/path?token=TOPSECRET",
            DECISION_RULE,
            Some("example.com"),
            Some(r"C:\Users\user\chrome.exe"),
            RESULT_LAUNCHED,
        );
        let line = entry_line(&entry).expect("serializes");
        for banned in [
            "TOPSECRET",
            "utm_source",
            "/secret/path",
            "#frag",
            "token=",
            "--incognito",
            "-inprivate",
            "-private-window",
            "--private",
            "--app=",
            "C:\\Users\\user",
        ] {
            assert!(!line.contains(banned), "{banned} leaked into: {line}");
        }
        assert_eq!(entry.url_before, "https://example.com");
        assert_eq!(entry.url_after, "https://example.com");
        assert_eq!(entry.target.as_deref(), Some("chrome.exe"));
        assert_eq!(entry.ts, "2026-12-13T09:00:00Z");
    }

    #[test]
    fn format_ts_known_moments() {
        assert_eq!(format_ts(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_ts(1_700_000_000), "2023-11-14T22:13:20Z");
        // Високосный день 2024-02-29T00:00:00Z.
        assert_eq!(format_ts(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(format_ts(1_797_152_400), "2026-12-13T09:00:00Z");
        // Отрицательное — эпоха, без паники и минусовых годов.
        assert_eq!(format_ts(-5), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn short_time_drops_t_seconds_and_z() {
        assert_eq!(short_time("2026-12-13T10:10:00Z"), "2026-12-13 10:10");
        assert_eq!(short_time("1970-01-01T00:00:00Z"), "1970-01-01 00:00");
        assert_eq!(short_time("garbage"), "garbage");
        assert_eq!(short_time(""), "");
    }

    #[test]
    fn picker_and_direct_labels_cover_reasons() {
        use crate::config::NoMatchAction;
        use crate::no_match::{DirectCause, PickerReason};
        assert_eq!(
            picker_decision_label(PickerReason::RuleTie, true, NoMatchAction::Picker),
            DECISION_RULE_TIE
        );
        assert_eq!(
            picker_decision_label(
                PickerReason::RuleBrowserUnavailable,
                true,
                NoMatchAction::Picker
            ),
            DECISION_RULE
        );
        assert_eq!(
            picker_decision_label(
                PickerReason::FallbackUnavailable,
                false,
                NoMatchAction::FallbackBrowser
            ),
            DECISION_FALLBACK
        );
        assert_eq!(
            picker_decision_label(
                PickerReason::NoRunningBrowser,
                false,
                NoMatchAction::OnlyRunningBrowser
            ),
            DECISION_ONLY_RUNNING
        );
        // Plain: правило старше режима, иначе режим, иначе голый picker.
        assert_eq!(
            picker_decision_label(PickerReason::Plain, true, NoMatchAction::FallbackBrowser),
            DECISION_RULE
        );
        assert_eq!(
            picker_decision_label(PickerReason::Plain, false, NoMatchAction::FallbackBrowser),
            DECISION_FALLBACK
        );
        assert_eq!(
            picker_decision_label(PickerReason::Plain, false, NoMatchAction::Picker),
            DECISION_PICKER
        );
        assert_eq!(direct_decision_label(DirectCause::Rule), DECISION_RULE);
        assert_eq!(
            direct_decision_label(DirectCause::OnlyRunningBrowser),
            DECISION_ONLY_RUNNING
        );
        assert_eq!(
            direct_decision_label(DirectCause::FallbackBrowser),
            DECISION_FALLBACK
        );
    }

    #[test]
    fn logs_dir_sits_next_to_exe() {
        let exe_dir = Path::new(r"C:\Tools\Switcheroo");
        assert_eq!(
            resolve_logs_dir(Some(exe_dir)),
            Some(PathBuf::from(r"C:\Tools\Switcheroo\Logs"))
        );
        assert_eq!(
            resolve_logs_dir(None),
            None,
            "каталога exe нет — журнала нет"
        );
    }

    #[test]
    fn live_journal_dir_is_logs_beside_exe() {
        let dir = journal_dir().expect("каталог exe у тестового бинарника есть");
        assert_eq!(dir.file_name().and_then(|n| n.to_str()), Some(LOGS_DIR));
        let exe = std::env::current_exe().expect("current exe");
        assert_eq!(dir.parent(), exe.parent(), "Logs лежит рядом с exe");
    }

    fn sample_entry(ts: i64, host: &str) -> JournalEntry {
        JournalEntry::build(
            ts,
            Source::Cli,
            &format!("https://{host}/p?q=secret"),
            &format!("https://{host}/p"),
            DECISION_RULE,
            Some(host),
            Some(r"C:\Example\chrome.exe"),
            RESULT_LAUNCHED,
        )
    }

    #[test]
    fn record_load_filter_and_clear_roundtrip() {
        let dir = temp_dir("roundtrip");
        let path = journal_path_in(&dir);
        let backup = backup_path_in(&dir);
        assert!(record_to(
            &path,
            &backup,
            &sample_entry(1_797_152_400, "example.com"),
            1 << 20
        ));
        assert!(record_to(
            &path,
            &backup,
            &sample_entry(1_797_066_600, "example.org"),
            1 << 20
        ));
        let loaded = load_all(&dir);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].url_after, "https://example.com");
        assert_eq!(loaded[1].rule.as_deref(), Some("example.org"));
        // Поиск без регистра по хосту/цели; пустой запрос — всё.
        assert_eq!(filter_entries(&loaded, "EXAMPLE.ORG").len(), 1);
        assert_eq!(filter_entries(&loaded, "chrome.EXE").len(), 2);
        assert_eq!(filter_entries(&loaded, "nope").len(), 0);
        assert_eq!(filter_entries(&loaded, "  ").len(), 2);
        assert_eq!(filter_entries(&loaded, "secret").len(), 0);
        let (count, bytes) = stats_in(&dir);
        assert_eq!(count, 2);
        assert!(bytes > 0);
        assert!(clear_in(&dir));
        assert!(load_all(&dir).is_empty());
        assert!(clear_in(&dir), "повторная очистка пустого — успех");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_keeps_size_bounded_and_older_file() {
        let dir = temp_dir("rotation");
        let path = journal_path_in(&dir);
        let backup = backup_path_in(&dir);
        // Лимит 400 байт: каждая запись ~180 байт — после пары записей файл
        // сдвигается в ротированную копию и начинается заново.
        for i in 0..6 {
            let entry = sample_entry(1_797_152_400 + i * 60, "example.com");
            assert!(record_to(&path, &backup, &entry, 400), "entry {i}");
        }
        let cur_len = std::fs::metadata(&path).expect("current exists").len();
        let bak_len = std::fs::metadata(&backup).expect("backup exists").len();
        assert!(cur_len <= 400, "current {cur_len} over limit");
        assert!(bak_len <= 400, "backup {bak_len} over limit");
        let loaded = load_all(&dir);
        assert!(
            loaded.len() >= 2 && loaded.len() <= 4,
            "loaded {}",
            loaded.len()
        );
        // Хронология: ротированная копия старше текущей.
        assert!(loaded.first().expect("first").ts <= loaded.last().expect("last").ts);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_skips_broken_lines_and_missing_file_is_empty() {
        let dir = temp_dir("broken");
        assert!(load_all(&dir).is_empty());
        let path = journal_path_in(&dir);
        std::fs::write(&path, "not json\n\n{\"ts\":\"broken\"}\n").expect("seed");
        assert!(load_all(&dir).is_empty(), "битые строки пропускаются");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exe_file_name_takes_last_component() {
        assert_eq!(exe_file_name(r"C:\Tools\chrome.exe"), "chrome.exe");
        assert_eq!(exe_file_name("C:/Tools/Firefox.EXE"), "Firefox.EXE");
        assert_eq!(exe_file_name("chrome.exe"), "chrome.exe");
        assert_eq!(exe_file_name(""), "");
        assert_eq!(exe_file_name(r"C:\Tools\"), "");
    }

    #[test]
    fn demo_entries_are_sanitized() {
        let entries = demo_entries();
        assert_eq!(entries.len(), 8);
        for entry in &entries {
            let line = entry_line(entry).expect("serializes");
            assert!(!line.contains("secret"), "{line}");
            assert!(!line.contains("?"), "записи без запроса: {line}");
        }
    }
}
