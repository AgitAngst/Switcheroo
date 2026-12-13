//! Правила «сайт → браузер»: чистый матчер без окна и реестра.
//!
//! Семантика (решение владельца 10.12.2026, отчёт §12; порт/путь/маски —
//! 13.12.2026): хост-часть шаблона нормализуется (нижний регистр, завершающая
//! точка отбрасывается), путь — как введён (чувствителен к регистру); голый
//! шаблон из двух и больше меток и `*.<суффикс из 2+ меток>` — домен (хост и
//! все поддомены); `*.<одна метка>` — зона (любой хост с этим окончанием);
//! `=<хост>` — точный хост без поддоменов. После хоста допустимы порт
//! (`:3000`, цифры с `*`/`?`) и путь (`/docs/*`): без порта/пути шаблон
//! прежний (любой порт, любой путь). Порт `3000` — только этот порт адреса
//! (у http/https без явного порта — порт схемы); путь — glob по пути адреса
//! без запроса и фрагмента. `*`/`?` в хосте — маска внутри метки: `*` — любая
//! последовательность без точки, `?` — один символ кроме точки; маска
//! сравнивается с хостом целиком (строгие границы меток). В пути `*` проходит
//! через `/`, `?` — один символ кроме `/`. Единый резолвер полного адреса и
//! источника (`best_rule_for_url_source`): побеждает класс exact>domain>zone,
//! затем заданность/конкретность порта и пути, затем большее число меток,
//! при равенстве — точное совпадение хоста, затем буквальность маски, при
//! полном равенстве шаблона — совпавшее условие по исходному приложению
//! сильнее общего правила, далее — более раннее правило в списке;
//! выключенные не участвуют, правило с несовпавшим источником не участвует.
//! Шаблоны без порта/пути/масок сравниваются ровно как раньше.

use serde::{Deserialize, Serialize};

/// Ссылка на профиль (и необязательный контейнер) внутри целевого браузера:
/// идентичность профиля — папка Chromium или нормализованный путь Firefox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRef {
    pub profile: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
}

/// Что делать при совпадении правила: открыть сразу (прежнее поведение),
/// показать окно выбора с предвыбором цели или не открывать вовсе.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuleAction {
    #[default]
    Open,
    ShowPicker,
    DoNothing,
}

fn action_is_open(action: &RuleAction) -> bool {
    *action == RuleAction::Open
}

/// Одно правило из настроек: шаблон, целевой браузер (нормализованный exe), включённость.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub pattern: String,
    pub target: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// Выбранный профиль/контейнер целевого браузера; `None` — профиль по умолчанию браузера.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<ProfileRef>,
    /// Действие при совпадении; старые JSON без поля — `Open` (как раньше).
    #[serde(default, skip_serializing_if = "action_is_open")]
    pub action: RuleAction,
    /// Необязательное условие по исходному приложению: нормализованный exe
    /// приложения, открывшего ссылку (оценка по переднему окну при входе);
    /// `None` — любое приложение, как прежние правила. Старые JSON без поля
    /// читаются так же; заголовки окон не хранятся — только путь exe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_exe: Option<String>,
}

fn default_enabled() -> bool {
    true
}

/// Ошибка разбора шаблона для подсветки поля в диалоге.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternError {
    Empty,
    Invalid,
}

/// Разобранный шаблон: точный хост (префикс `=`), домен (хост и поддомены),
/// зона (одна метка после `*.`) или маска хоста (`*`/`?` вне ведущего `*.`).
/// `port`/`path` — необязательные уточнения после хоста; `None` — как раньше
/// (любой порт/путь). Равенство шаблонов — семантическое: `path` чувствителен
/// к регистру, `port` значим (`host:3000` ≠ голый `host`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Exact {
        host: String,
        labels: usize,
        port: Option<String>,
        path: Option<String>,
    },
    Domain {
        suffix: String,
        labels: usize,
        port: Option<String>,
        path: Option<String>,
    },
    Zone {
        suffix: String,
        port: Option<String>,
        path: Option<String>,
    },
    Mask {
        glob: String,
        exact: bool,
        labels: usize,
        port: Option<String>,
        path: Option<String>,
    },
}

impl Pattern {
    /// Число меток суффикса/маски — ось приоритета после порта и пути.
    fn labels(&self) -> usize {
        match self {
            Pattern::Exact { labels, .. }
            | Pattern::Domain { labels, .. }
            | Pattern::Mask { labels, .. } => *labels,
            Pattern::Zone { .. } => 1,
        }
    }

    /// Класс шаблона — главная ось приоритета: exact > domain > zone.
    /// Голый шаблон-маска — как домен, маска с `=` — как точный хост.
    fn rank(&self) -> u8 {
        match self {
            Pattern::Exact { .. } => 3,
            Pattern::Mask { exact: true, .. } => 3,
            Pattern::Domain { .. } | Pattern::Mask { exact: false, .. } => 2,
            Pattern::Zone { .. } => 1,
        }
    }

    fn suffix(&self) -> &str {
        match self {
            Pattern::Exact { host, .. } => host,
            Pattern::Domain { suffix, .. } | Pattern::Zone { suffix, .. } => suffix,
            Pattern::Mask { glob, .. } => glob,
        }
    }

    /// Вид шаблона для объяснения проверки ссылки (тестер настроек).
    fn kind(&self) -> PatternKind {
        match self {
            Pattern::Exact { .. } => PatternKind::Exact,
            Pattern::Domain { .. } => PatternKind::Domain,
            Pattern::Zone { .. } => PatternKind::Zone,
            Pattern::Mask { .. } => PatternKind::Mask,
        }
    }

    /// Заданный порт шаблона (канонический: без ведущих нулей у точного).
    pub fn port(&self) -> Option<&str> {
        match self {
            Pattern::Exact { port, .. }
            | Pattern::Domain { port, .. }
            | Pattern::Zone { port, .. }
            | Pattern::Mask { port, .. } => port.as_deref(),
        }
    }

    /// Заданный путь шаблона (как введён, регистр значим).
    pub fn path(&self) -> Option<&str> {
        match self {
            Pattern::Exact { path, .. }
            | Pattern::Domain { path, .. }
            | Pattern::Zone { path, .. }
            | Pattern::Mask { path, .. } => path.as_deref(),
        }
    }
}

/// Подсказка интерпретации под полем шаблона в диалоге правила.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hint {
    ExactHost,
    DomainAllSubdomains,
    Zone(String),
    MaskHost,
}

pub fn hint(pattern: &Pattern) -> Hint {
    match pattern {
        Pattern::Exact { .. } => Hint::ExactHost,
        Pattern::Domain { .. } => Hint::DomainAllSubdomains,
        Pattern::Zone { suffix, .. } => Hint::Zone(suffix.clone()),
        Pattern::Mask { .. } => Hint::MaskHost,
    }
}

/// Нормализованный вид шаблона для хранения и показа: хост и порт — в нижнем
/// регистре, завершающая точка хоста отбрасывается, точный числовой порт — без
/// ведущих нулей; путь сохраняется как введён (регистр значим). Звёздочка-
/// префикс и ведущий `=` сохраняются как введены (после нормализации).
pub fn normalize_pattern_text(raw: &str) -> String {
    let trimmed = raw.trim();
    let (head, path) = match trimmed.find('/') {
        Some(at) => (&trimmed[..at], &trimmed[at..]),
        None => (trimmed, ""),
    };
    let head_lower = head.to_lowercase();
    let (host_part, port_part): (&str, Option<String>) = if head_lower.starts_with('[') {
        match head_lower.find(']') {
            Some(close) => {
                let rest = &head_lower[close + 1..];
                match rest.strip_prefix(':') {
                    Some(port) => (&head_lower[..=close], Some(port.to_string())),
                    None => (&head_lower[..], None),
                }
            }
            None => (&head_lower[..], None),
        }
    } else if let Some(at) = head_lower.find(':') {
        (&head_lower[..at], Some(head_lower[at + 1..].to_string()))
    } else {
        (&head_lower[..], None)
    };
    // Завершающие точки хоста — не точки пути (путь уже отрезан) и не точка
    // голого `*.` (суффикс шаблона пуст — это неловкий ввод, не нормализация).
    let mut host_part = host_part.to_string();
    while host_part.len() > 1 && host_part.ends_with('.') && !host_part.ends_with("*.") {
        host_part.pop();
    }
    let port_part = port_part.map(|port| {
        if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
            let stripped = port.trim_start_matches('0');
            if stripped.is_empty() {
                "0".to_string()
            } else {
                stripped.to_string()
            }
        } else {
            port
        }
    });
    match port_part {
        Some(port) => format!("{host_part}:{port}{path}"),
        None => format!("{host_part}{path}"),
    }
}

fn labels_valid(labels: &[&str]) -> bool {
    !labels.is_empty()
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        })
}

fn mask_labels_valid(labels: &[&str]) -> bool {
    !labels.is_empty()
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == '*' || c == '?')
        })
}

/// Порт шаблона после `:`: цифры (0..=65535, канонически без ведущих нулей)
/// или маска из цифр и `*`/`?`. Пустой и с прочими символами — недопустим.
fn valid_port(raw: &str) -> Result<String, PatternError> {
    if raw.is_empty()
        || !raw
            .chars()
            .all(|c| c.is_ascii_digit() || c == '*' || c == '?')
    {
        return Err(PatternError::Invalid);
    }
    if raw.chars().all(|c| c.is_ascii_digit()) {
        let value: u32 = raw.parse().map_err(|_| PatternError::Invalid)?;
        if value > 65535 {
            return Err(PatternError::Invalid);
        }
        return Ok(value.to_string());
    }
    Ok(raw.to_string())
}

/// Разобрать шаблон пользователя; ошибки — для строк под полем.
/// Форма: `[=]хост[:порт][/путь]`; хост — литерал, домен/зона (`*.…`) или
/// маска с `*`/`?` по меткам; путь — glob (чувствителен к регистру).
pub fn classify(raw: &str) -> Result<Pattern, PatternError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PatternError::Empty);
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        || trimmed.contains("://")
        || trimmed.contains('#')
    {
        return Err(PatternError::Invalid);
    }
    let p = normalize_pattern_text(trimmed);
    let (hostport, path) = match p.find('/') {
        Some(at) => (&p[..at], Some(p[at..].to_string())),
        None => (&p[..], None),
    };
    if hostport.is_empty() {
        return Err(PatternError::Invalid);
    }
    // Точный хост: одиночный ведущий `=` (`=ru.youtube.com`); `=` в любом
    // другом месте хост-части (середина, второй `=` после префикса) недопустим.
    let (exact, hostport) = match hostport.strip_prefix('=') {
        Some(rest) => (true, rest),
        None => (false, hostport),
    };
    if hostport.is_empty() || hostport.contains('=') {
        return Err(PatternError::Invalid);
    }
    // Квадратный хост (IPv6-литерал): только литерал, порт — после `]:`.
    if let Some(rest) = hostport.strip_prefix('[') {
        let Some(close) = rest.find(']') else {
            return Err(PatternError::Invalid);
        };
        let inside = &rest[..close];
        let after = &rest[close + 1..];
        if inside.is_empty()
            || !inside
                .chars()
                .all(|c| c.is_alphanumeric() || ":.-_".contains(c))
        {
            return Err(PatternError::Invalid);
        }
        let port = match after.strip_prefix(':') {
            Some(raw_port) => Some(valid_port(raw_port)?),
            None if after.is_empty() => None,
            None => return Err(PatternError::Invalid),
        };
        return Ok(Pattern::Exact {
            labels: 1,
            host: format!("[{inside}]"),
            port,
            path,
        });
    }
    let (host, port) = match hostport.find(':') {
        Some(at) => (&hostport[..at], Some(valid_port(&hostport[at + 1..])?)),
        None => (hostport, None),
    };
    if host.is_empty() || host.starts_with('.') {
        return Err(PatternError::Invalid);
    }
    let has_wild = host.contains('*') || host.contains('?');
    // Прежний ведущий `*.`: литеральный суффикс — домен/зона, как раньше
    // (`*.youtube.com` равен голому `youtube.com`); с `=` или масками в
    // суффиксе это уже общая маска хоста ниже.
    if !exact
        && let Some(suffix) = host.strip_prefix("*.")
        && !suffix.contains('*')
        && !suffix.contains('?')
    {
        let labels: Vec<&str> = suffix.split('.').collect();
        if !labels_valid(&labels) {
            return Err(PatternError::Invalid);
        }
        return Ok(if labels.len() == 1 {
            Pattern::Zone {
                suffix: suffix.to_string(),
                port,
                path,
            }
        } else {
            Pattern::Domain {
                labels: labels.len(),
                suffix: suffix.to_string(),
                port,
                path,
            }
        });
    }
    if has_wild {
        let labels: Vec<&str> = host.split('.').collect();
        if !mask_labels_valid(&labels) {
            return Err(PatternError::Invalid);
        }
        return Ok(Pattern::Mask {
            labels: labels.len(),
            glob: host.to_string(),
            exact,
            port,
            path,
        });
    }
    let labels: Vec<&str> = host.split('.').collect();
    if !labels_valid(&labels) {
        return Err(PatternError::Invalid);
    }
    // Одна метка без порта и пути — по-прежнему недопустима (голый `com`);
    // с уточнениями (`localhost:3000`, `server/docs`) — точный хост.
    if exact || labels.len() > 1 || port.is_some() || path.is_some() {
        if exact || labels.len() == 1 {
            return Ok(Pattern::Exact {
                labels: labels.len(),
                host: host.to_string(),
                port,
                path,
            });
        }
        return Ok(Pattern::Domain {
            labels: labels.len(),
            suffix: host.to_string(),
            port,
            path,
        });
    }
    Err(PatternError::Invalid)
}

/// Хост из текста адреса: схема, путь, порт и завершающая точка отбрасываются,
/// регистр нижний. Голый хост без схемы тоже разбирается.
pub fn host_of(text: &str) -> String {
    let mut s = text.trim().to_lowercase();
    if let Some(at) = s.find("://") {
        s = s[at + 3..].to_string();
    }
    let end = s.find(['/', '?', '#']).unwrap_or(s.len());
    s.truncate(end);
    if let Some(at) = s.find(':') {
        s.truncate(at);
    }
    while s.ends_with('.') {
        s.pop();
    }
    s
}

/// Строгая годность адреса для входа программы: явная схема http/https
/// (регистр не важен), непустой хост из [`host_of`] и ни одного пробела или
/// управляющего символа внутри. Голый хост без схемы входом не считается —
/// схема обязана быть в тексте (IPC кадр и правка адреса в picker).
pub fn valid_http_url(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let lower = url.to_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    !host_of(url).is_empty()
}

/// Адрес для матчера: хост (нижний регистр, без завершающей точки), порт
/// (каноническая строка цифр; у http/https без явного порта — порт схемы,
/// у голого хоста без схемы — `None`) и путь (как в адресе, минимум `/`,
/// без запроса и фрагмента).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: Option<String>,
    pub path: String,
}

/// Канонический порт адреса: цифры без ведущих нулей, прочее — как есть.
fn canonical_port(raw: &str) -> String {
    if !raw.is_empty() && raw.chars().all(|c| c.is_ascii_digit()) {
        let stripped = raw.trim_start_matches('0');
        if stripped.is_empty() {
            "0".to_string()
        } else {
            stripped.to_string()
        }
    } else {
        raw.to_string()
    }
}

/// Разобрать текст адреса в [`Target`] для матчера правил. Схема необязательна
/// (голый `host:port/path` тоже разбирается; порт по умолчанию тогда None),
/// userinfo отбрасывается. Путь процентами не декодируется — сравнение как есть.
pub fn target_of(text: &str) -> Target {
    let trimmed = text.trim();
    let (scheme_port, rest) = match trimmed.find("://") {
        Some(at) => {
            let scheme = trimmed[..at].to_ascii_lowercase();
            let port = match scheme.as_str() {
                "http" => Some("80".to_string()),
                "https" => Some("443".to_string()),
                _ => None,
            };
            (port, &trimmed[at + 3..])
        }
        None => (None, trimmed),
    };
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let path = if auth_end < rest.len() && rest.as_bytes()[auth_end] == b'/' {
        let end = rest[auth_end..]
            .find(['?', '#'])
            .map(|i| auth_end + i)
            .unwrap_or(rest.len());
        rest[auth_end..end].to_string()
    } else {
        "/".to_string()
    };
    let authority = match authority.rfind('@') {
        Some(at) => &authority[at + 1..],
        None => authority,
    };
    let (host_raw, port_raw): (&str, Option<&str>) = if authority.starts_with('[') {
        match authority.find(']') {
            Some(close) => {
                let after = &authority[close + 1..];
                (&authority[..=close], after.strip_prefix(':'))
            }
            None => (authority, None),
        }
    } else {
        match authority.find(':') {
            Some(at) => (&authority[..at], Some(&authority[at + 1..])),
            None => (authority, None),
        }
    };
    let mut host = host_raw.to_lowercase();
    while host.ends_with('.') {
        host.pop();
    }
    let port = match port_raw {
        Some(raw) if !raw.is_empty() => Some(canonical_port(raw)),
        _ => scheme_port,
    };
    Target { host, port, path }
}

/// Glob-совпадение по символам: `*` — любая последовательность (не содержащая
/// `star_forbidden`), `?` — один символ кроме `q_forbidden`; остальное —
/// литерально. Совпадение полное (якоря с обоих концов).
fn wild_match(
    pattern: &str,
    text: &str,
    star_forbidden: Option<char>,
    q_forbidden: Option<char>,
) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut last_star, mut star_match): (Option<usize>, usize) = (None, 0);
    while ti < t.len() {
        if pi < p.len() && p[pi] == '?' && Some(t[ti]) != q_forbidden {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            last_star = Some(pi);
            star_match = ti;
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(sp) = last_star {
            if star_forbidden == Some(t[star_match]) {
                return false;
            }
            pi = sp + 1;
            star_match += 1;
            ti = star_match;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn port_matches(pattern_port: &str, target_port: &str) -> bool {
    if pattern_port.chars().all(|c| c.is_ascii_digit()) {
        pattern_port == target_port
    } else {
        wild_match(pattern_port, target_port, None, None)
    }
}

/// Ось приоритета: заданный порт конкретнее незаданного, точный конкретнее маски.
fn port_score(port: Option<&str>) -> i32 {
    match port {
        None => 0,
        Some(p) => {
            let literal = p.chars().filter(|c| c.is_ascii_digit()).count() as i32;
            let wild = p.chars().filter(|c| *c == '*' || *c == '?').count() as i32;
            100 + literal - wild
        }
    }
}

/// Ось приоритета: заданный путь конкретнее незаданного; длиннее литеральная
/// часть и меньше масок — конкретнее.
fn path_score(path: Option<&str>) -> i32 {
    match path {
        None => 0,
        Some(p) => {
            let literal = p.chars().filter(|c| *c != '*' && *c != '?').count() as i32;
            let wild = p.chars().filter(|c| *c == '*' || *c == '?').count() as i32;
            100 + 2 * literal - wild
        }
    }
}

/// Совпадение одного шаблона с адресом; ключ приоритета больше — специфичнее:
/// (класс, порт, путь, метки, точно ли хост равен суффиксу, буквальность хоста).
/// Для шаблонов без порта/пути/масок ключ сводится к прежнему порядку.
type ScoreKey = (u8, i32, i32, usize, bool, i64);

/// Часть адреса, по которой шаблон не совпал (порядок проверок — хост, порт,
/// путь — как в маршрутизации: первая несовпавшая часть и есть причина).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissReason {
    Host,
    Port,
    Path,
}

/// Совпадение одного шаблона с адресом или причина нес совпадения; ключ
/// приоритета больше — специфичнее (см. [`ScoreKey`]).
fn evaluate_pattern(target: &Target, pattern: &Pattern) -> Result<ScoreKey, MissReason> {
    let host = &target.host;
    let (matched, exact_host) = match pattern {
        Pattern::Exact { host: ph, .. } => (host == ph, true),
        Pattern::Domain { suffix, .. } => {
            if host == suffix {
                (true, true)
            } else if host.ends_with(&format!(".{suffix}")) {
                (true, false)
            } else {
                (false, false)
            }
        }
        Pattern::Zone { suffix, .. } => (host.ends_with(&format!(".{suffix}")), false),
        Pattern::Mask { glob, .. } => (wild_match(glob, host, Some('.'), Some('.')), false),
    };
    if !matched {
        return Err(MissReason::Host);
    }
    if let Some(pp) = pattern.port() {
        match target.port.as_deref() {
            // Голый `:*` — любой порт, включая отсутствие явного.
            Some(tp) if port_matches(pp, tp) => {}
            None if pp == "*" => {}
            _ => return Err(MissReason::Port),
        }
    }
    if let Some(pathp) = pattern.path()
        && !wild_match(pathp, &target.path, None, Some('/'))
    {
        return Err(MissReason::Path);
    }
    let host_part = pattern.suffix();
    let literal = host_part.chars().filter(|c| *c != '*' && *c != '?').count() as i64;
    let wild = host_part.chars().filter(|c| *c == '*' || *c == '?').count() as i64;
    Ok((
        pattern.rank(),
        port_score(pattern.port()),
        path_score(pattern.path()),
        pattern.labels(),
        exact_host,
        literal - wild,
    ))
}

/// Результат поиска: правило и факт точного совпадения хоста с суффиксом.
#[derive(Debug, Clone, Copy)]
pub struct Match<'a> {
    pub rule: &'a Rule,
}

/// Приведённое условие правила по источнику: хранимое значение после
/// нормализации ([`crate::source_app::clean_source_exe`]); пустое/отсутствует —
/// общего правила (`None`).
pub fn rule_source(rule: &Rule) -> Option<String> {
    rule.source_exe
        .as_deref()
        .and_then(crate::source_app::clean_source_exe)
}

/// Дубликат редактора правила: другое правило (индекс не `exclude`) с тем же
/// разобранным шаблоном, тем же профилем и тем же условием по источнику.
/// Сравнение шаблонов — семантическое ([`classify`]): регистр хоста и
/// завершающая точка нормализуются им же, `*.youtube.com` равен голому
/// `youtube.com`, а `=youtube.com` — нет; порт значим (`youtube.com:8443` ≠
/// `youtube.com`), путь значим целиком и чувствителен к регистру
/// (`/Docs/*` ≠ `/docs/*`).
/// Профиль и источник входят в идентичность правила — как в
/// `config::upsert_rule`: тот же шаблон с другим профилем или источником
/// дублем не считается. Редактирование самого себя (`exclude` — индекс
/// редактируемого) дублем не является.
pub fn find_duplicate_rule(
    rules: &[Rule],
    exclude: Option<usize>,
    pattern: &Pattern,
    profile: Option<&ProfileRef>,
    source_exe: Option<&str>,
) -> Option<usize> {
    let wanted = source_exe.and_then(crate::source_app::clean_source_exe);
    rules.iter().enumerate().position(|(i, r)| {
        Some(i) != exclude
            && r.profile.as_ref() == profile
            && rule_source(r) == wanted
            && classify(&r.pattern).is_ok_and(|existing| existing == *pattern)
    })
}

/// Вид шаблона для объяснения: только подпись, порядок приоритета не несёт
/// (приоритет считает ключ [`ScoreKey`], вид — его человекочитаемая часть).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternKind {
    Exact,
    Domain,
    Zone,
    Mask,
}

/// Человекочитаемые составляющие приоритета правила: вид шаблона, заданные
/// порт/путь, число меток, точное ли совпадение хоста с суффиксом и есть ли
/// у правила совпавшее условие по источнику. Числовой ключ маршрутизации
/// (`ScoreKey` + флаг источника) из этих полей не собирается — он живёт в
/// общем расчёте ниже; здесь — только показ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulePriority {
    pub kind: PatternKind,
    pub port: Option<String>,
    pub path: Option<String>,
    pub labels: usize,
    pub exact_host: bool,
    pub source_specific: bool,
}

fn pattern_priority(target: &Target, pattern: &Pattern, source_specific: bool) -> RulePriority {
    let exact_host = match pattern {
        Pattern::Exact { host, .. } => target.host == *host,
        Pattern::Domain { suffix, .. } => target.host == *suffix,
        Pattern::Zone { .. } | Pattern::Mask { .. } => false,
    };
    RulePriority {
        kind: pattern.kind(),
        port: pattern.port().map(str::to_string),
        path: pattern.path().map(str::to_string),
        labels: pattern.labels(),
        exact_host,
        source_specific,
    }
}

/// Итог проверки одного правила для адреса: выбрано оно, совпало, но слабее
/// выбранного, или не участвует — и почему (порядок причин как в
/// маршрутизации: выключено → источник → шаблон → хост → порт → путь).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleVerdict {
    Winner,
    Matched,
    Disabled,
    SourceMismatch,
    InvalidPattern,
    HostMismatch,
    PortMismatch,
    PathMismatch,
}

/// Ось приоритета, по которой совпавшее правило уступило выбранному: первая
/// составляющая ключа, где ключи разошлись. `Order` — ключи равны целиком,
/// решило положение в списке.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorityAxis {
    Class,
    Port,
    Path,
    Labels,
    ExactHost,
    HostLiteral,
    Source,
    Order,
}

fn first_losing_axis(winner_key: &(ScoreKey, bool), key: &(ScoreKey, bool)) -> PriorityAxis {
    let (w, l) = (winner_key.0, key.0);
    if w.0 != l.0 {
        PriorityAxis::Class
    } else if w.1 != l.1 {
        PriorityAxis::Port
    } else if w.2 != l.2 {
        PriorityAxis::Path
    } else if w.3 != l.3 {
        PriorityAxis::Labels
    } else if w.4 != l.4 {
        PriorityAxis::ExactHost
    } else if w.5 != l.5 {
        PriorityAxis::HostLiteral
    } else if winner_key.1 != key.1 {
        PriorityAxis::Source
    } else {
        PriorityAxis::Order
    }
}

/// Объяснение одного правила из общего расчёта: вердикт, приоритет (когда
/// шаблон разбирается), нормализованное условие по источнику и — для
/// совпавших, но проигравших — ось, по которой они уступили выбранному.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleExplanation<'a> {
    pub index: usize,
    pub rule: &'a Rule,
    pub verdict: RuleVerdict,
    pub priority: Option<RulePriority>,
    pub source_condition: Option<String>,
    pub lost_by: Option<PriorityAxis>,
}

/// Полный итог общего расчёта правил для адреса: индекс выбранного правила,
/// индексы равноценных ему кандидатов (тот же ключ целиком) и объяснение
/// каждого правила в порядке списка.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleResolution<'a> {
    pub winner: Option<usize>,
    pub equivalent: Vec<usize>,
    pub explanations: Vec<RuleExplanation<'a>>,
}

/// Одно разобранное правило общего расчёта до выбора победителя.
struct Evaluated<'a> {
    index: usize,
    rule: &'a Rule,
    verdict: RuleVerdict,
    key: Option<(ScoreKey, bool)>,
    priority: Option<RulePriority>,
    source_condition: Option<String>,
}

/// Общий расчёт правил для адреса: маршрутизация (`best_rule_*`) и
/// объяснение проверки ссылки (`resolve_rules`) читают один и тот же проход —
/// отдельную копию логики совпадения/приоритета не заводить.
fn evaluate_rules<'a>(
    target: &Target,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> Vec<Evaluated<'a>> {
    rules
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let source_condition = rule_source(rule);
            let source_specific = source_condition.is_some();
            // Приоритет для показа собираем и у неучаствующих (шаблон
            // разбирается) — вердикт при этом решает порядок маршрутизации:
            // выключенное правило не участвует, каким бы конкретным ни было.
            let parsed = classify(&rule.pattern).ok();
            let priority = parsed
                .as_ref()
                .map(|p| pattern_priority(target, p, source_specific));
            if !rule.enabled {
                return Evaluated {
                    index,
                    rule,
                    verdict: RuleVerdict::Disabled,
                    key: None,
                    priority,
                    source_condition,
                };
            }
            if source_specific
                && !crate::source_app::source_matches(source_condition.as_deref(), source_exe)
            {
                return Evaluated {
                    index,
                    rule,
                    verdict: RuleVerdict::SourceMismatch,
                    key: None,
                    priority,
                    source_condition,
                };
            }
            let Some(pattern) = parsed else {
                return Evaluated {
                    index,
                    rule,
                    verdict: RuleVerdict::InvalidPattern,
                    key: None,
                    priority: None,
                    source_condition,
                };
            };
            match evaluate_pattern(target, &pattern) {
                Ok(found) => Evaluated {
                    index,
                    rule,
                    verdict: RuleVerdict::Matched,
                    key: Some((found, source_specific)),
                    priority,
                    source_condition,
                },
                Err(miss) => Evaluated {
                    index,
                    rule,
                    verdict: match miss {
                        MissReason::Host => RuleVerdict::HostMismatch,
                        MissReason::Port => RuleVerdict::PortMismatch,
                        MissReason::Path => RuleVerdict::PathMismatch,
                    },
                    key: None,
                    priority,
                    source_condition,
                },
            }
        })
        .collect()
}

/// Выбирает ли кандидат взамен текущего лучшего. Точка стыковки с выбором
/// равноценных кандидатов (#12): равенство ключа целиком сегодня решает
/// порядок списка (строго большее — замена, при равенстве остаётся более
/// раннее); объяснение читает тот же ключ, поэтому поменяется оно здесь же.
fn beats(candidate: &(ScoreKey, bool), current: &(ScoreKey, bool)) -> bool {
    candidate > current
}

/// Общий расчёт правил для адреса с объяснением каждого: маршрутизация
/// берёт `winner`, проверка ссылки в настройках показывает все вердикты.
pub fn resolve_rules<'a>(
    target: &Target,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> RuleResolution<'a> {
    let evaluated = evaluate_rules(target, rules, source_exe);
    let mut winner: Option<usize> = None;
    let mut winner_key: Option<(ScoreKey, bool)> = None;
    for item in &evaluated {
        let Some(key) = &item.key else { continue };
        let replace = match &winner_key {
            None => true,
            Some(current) => beats(key, current),
        };
        if replace {
            winner = Some(item.index);
            winner_key = Some(*key);
        }
    }
    let equivalent: Vec<usize> = match (winner, &winner_key) {
        (Some(w), Some(wk)) => evaluated
            .iter()
            .filter(|item| item.index != w && item.key.as_ref() == Some(wk))
            .map(|item| item.index)
            .collect(),
        _ => Vec::new(),
    };
    let explanations = evaluated
        .into_iter()
        .map(|item| {
            let is_winner = Some(item.index) == winner;
            let lost_by = match (&item.key, &winner_key) {
                (Some(key), Some(wk)) if !is_winner => Some(first_losing_axis(wk, key)),
                _ => None,
            };
            RuleExplanation {
                index: item.index,
                rule: item.rule,
                verdict: if is_winner {
                    RuleVerdict::Winner
                } else {
                    item.verdict
                },
                priority: item.priority,
                source_condition: item.source_condition,
                lost_by,
            }
        })
        .collect();
    RuleResolution {
        winner,
        equivalent,
        explanations,
    }
}

/// Объяснение правил для текста ссылки при известном источнике входа:
/// тот же общий расчёт (`resolve_rules`), адрес разобран [`target_of`].
#[allow(dead_code)]
pub fn explain_url_source<'a>(
    url: &str,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> RuleResolution<'a> {
    resolve_rules(&target_of(url), rules, source_exe)
}

/// Лучшее включённое правило для адреса при известном источнике — единый
/// резолвер маршрутизации, IPC, тестера и превью запоминания: сначала
/// специфичность URL (класс exact>domain>zone, порт, путь, метки, точный
/// хост, буквальность маски), при полном равенстве шаблона — совпавшее
/// условие по источнику сильнее общего правила, затем раньше в списке.
/// Шаблоны с портом/путём, не совпавшие с адресом, и правила с условием,
/// не совпавшим с источником (или источник неизвестен), не участвуют.
pub fn best_rule_for_target_source<'a>(
    target: &Target,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> Option<Match<'a>> {
    let resolution = resolve_rules(target, rules, source_exe);
    resolution.winner.map(|index| Match {
        rule: &rules[index],
    })
}

/// Лучшее включённое правило для адреса без известного источника.
#[allow(dead_code)]
pub fn best_rule_for_target<'a>(target: &Target, rules: &'a [Rule]) -> Option<Match<'a>> {
    best_rule_for_target_source(target, rules, None)
}

/// Лучшее включённое правило для текста ссылки (порт и путь из неё же)
/// при известном источнике входа.
pub fn best_rule_for_url_source<'a>(
    url: &str,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> Option<Match<'a>> {
    best_rule_for_target_source(&target_of(url), rules, source_exe)
}

/// Лучшее включённое правило для текста ссылки без источника.
#[allow(dead_code)]
pub fn best_rule_for_url<'a>(url: &str, rules: &'a [Rule]) -> Option<Match<'a>> {
    best_rule_for_url_source(url, rules, None)
}

/// Лучшее включённое правило для голого хоста при известном источнике
/// (порт адреса неизвестен — шаблоны с портом/путём не совпадают).
#[allow(dead_code)]
pub fn best_rule_for_source<'a>(
    host: &str,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> Option<Match<'a>> {
    let mut host = host.trim().to_lowercase();
    while host.ends_with('.') {
        host.pop();
    }
    best_rule_for_target_source(
        &Target {
            host,
            port: None,
            path: "/".to_string(),
        },
        rules,
        source_exe,
    )
}

/// Лучшее включённое правило для голого хоста (прежняя точка входа): порт
/// адреса неизвестен (`None`, путь `/`) — шаблоны с портом/путём не совпадают,
/// прежние хост-шаблоны ведут себя как раньше.
#[allow(dead_code)]
pub fn best_rule<'a>(host: &str, rules: &'a [Rule]) -> Option<Match<'a>> {
    let mut host = host.trim().to_lowercase();
    while host.ends_with('.') {
        host.pop();
    }
    best_rule_for_target(
        &Target {
            host,
            port: None,
            path: "/".to_string(),
        },
        rules,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(pattern: &str) -> Rule {
        Rule {
            pattern: pattern.to_string(),
            target: "target".to_string(),
            enabled: true,
            profile: None,
            action: RuleAction::Open,
            source_exe: None,
        }
    }

    fn best<'a>(host: &str, rules: &'a [Rule]) -> Option<&'a str> {
        best_rule(host, rules).map(|m| m.rule.pattern.as_str())
    }

    fn best_url<'a>(url: &str, rules: &'a [Rule]) -> Option<&'a str> {
        best_rule_for_url(url, rules).map(|m| m.rule.pattern.as_str())
    }

    #[test]
    fn normalization_case_port_trailing_dot() {
        assert_eq!(
            host_of("HTTPS://RU.YouTube.COM:8443/watch?v=1"),
            "ru.youtube.com"
        );
        assert_eq!(host_of("https://youtube.com./"), "youtube.com");
        assert_eq!(host_of("www.youtube.com/path"), "www.youtube.com");
        assert_eq!(
            classify("YouTube.COM.").unwrap(),
            classify("youtube.com").unwrap()
        );
        // Порт теперь значим: с портом шаблон не равен голому; ведущие
        // нули точного порта канонизируются.
        assert_ne!(
            classify("youtube.com:8443").unwrap(),
            classify("youtube.com").unwrap()
        );
        assert_eq!(
            classify("youtube.com:08443").unwrap(),
            classify("youtube.com:8443").unwrap()
        );
        assert_eq!(classify("youtube.com:8443").unwrap().port(), Some("8443"));
    }

    #[test]
    fn valid_http_url_strict_scheme_host_no_whitespace() {
        assert!(valid_http_url("https://example.com/a?b=1"));
        assert!(valid_http_url("HTTP://Example.COM:8080/"));
        assert!(valid_http_url("http://localhost/x"));
        assert!(!valid_http_url("ftp://example.com/"));
        assert!(!valid_http_url("example.com/path"));
        assert!(!valid_http_url("https://"));
        assert!(!valid_http_url("https:///path"));
        assert!(!valid_http_url("https://example.com/a b"));
        assert!(!valid_http_url(" https://example.com/"));
        assert!(!valid_http_url(""));
    }

    #[test]
    fn three_label_bare_pattern_covers_host_and_subdomains() {
        let parsed = classify("ru.youtube.com").unwrap();
        assert_eq!(hint(&parsed), Hint::DomainAllSubdomains);
        let rules = [rule("ru.youtube.com")];
        assert_eq!(best("ru.youtube.com", &rules), Some("ru.youtube.com"));
        assert_eq!(best("deep.ru.youtube.com", &rules), Some("ru.youtube.com"));
    }

    #[test]
    fn more_labels_beats_shorter_and_zone() {
        let rules = [rule("*.com"), rule("youtube.com"), rule("ru.youtube.com")];
        assert_eq!(best("ru.youtube.com", &rules), Some("ru.youtube.com"));
        assert_eq!(best("www.youtube.com", &rules), Some("youtube.com"));
        assert_eq!(best("example.com", &rules), Some("*.com"));
    }

    #[test]
    fn zone_does_not_match_bare_tld() {
        let rules = [rule("*.com")];
        assert_eq!(best("com", &rules), None);
        assert_eq!(best("example.com", &rules), Some("*.com"));
    }

    #[test]
    fn wildcard_domain_normalizes_to_bare_domain() {
        assert_eq!(
            classify("*.youtube.com").unwrap(),
            classify("youtube.com").unwrap()
        );
        let rules = [rule("*.youtube.com")];
        assert_eq!(best("youtube.com", &rules), Some("*.youtube.com"));
        assert_eq!(best("m.youtube.com", &rules), Some("*.youtube.com"));
    }

    #[test]
    fn suffix_domain_two_labels() {
        let rules = [rule("*.co.uk")];
        assert_eq!(classify("*.co.uk").unwrap().labels(), 2);
        assert_eq!(best("bbc.co.uk", &rules), Some("*.co.uk"));
        assert_eq!(best("co.uk", &rules), Some("*.co.uk"));
        assert_eq!(best("example.com", &rules), None);
    }

    #[test]
    fn label_boundary_is_required() {
        let rules = [rule("youtube.com")];
        assert_eq!(best("evil-youtube.com", &rules), None);
        assert_eq!(best("youtube.com.evil.com", &rules), None);
        let with_zone = [rule("youtube.com"), rule("*.com")];
        assert_eq!(best("youtube.com.evil.com", &with_zone), Some("*.com"));
    }

    #[test]
    fn tie_goes_to_first_rule() {
        let mut first = rule("youtube.com");
        first.target = "first".to_string();
        let mut second = rule("*.youtube.com");
        second.target = "second".to_string();
        let rules = [first, second];
        let hit = best_rule("youtube.com", &rules).unwrap();
        assert_eq!(hit.rule.target, "first");
    }

    #[test]
    fn disabled_rule_is_skipped() {
        let mut off = rule("ru.youtube.com");
        off.enabled = false;
        let rules = [off, rule("youtube.com")];
        assert_eq!(best("ru.youtube.com", &rules), Some("youtube.com"));
    }

    #[test]
    fn invalid_patterns() {
        for bad in [
            "",
            "   ",
            "you tube.com",
            "https://youtube.com",
            ".youtube.com",
            "youtube..com",
            "com",
            "*.",
            "youtube.com:bad/x",
            "youtube.com:",
            "youtube.com:99999",
            "youtube.com:/docs",
            "youtube.com:80:90",
            "youtube.com/docs#frag",
            "/docs/*",
            ":3000/docs",
            "youtube.com/docs/a b",
        ] {
            assert!(
                classify(bad).is_err(),
                "{bad:?} должен быть недопустим: {:?}",
                classify(bad)
            );
        }
        assert_eq!(classify(""), Err(PatternError::Empty));
        assert_eq!(classify("  "), Err(PatternError::Empty));
        assert_eq!(classify("com"), Err(PatternError::Invalid));
    }

    #[test]
    fn unparsable_stored_rule_never_matches() {
        let rules = [rule("not a host"), rule("youtube.com")];
        assert_eq!(best("youtube.com", &rules), Some("youtube.com"));
    }

    #[test]
    fn exact_matches_only_that_host_and_hint() {
        let parsed = classify("=ru.youtube.com").unwrap();
        assert_eq!(hint(&parsed), Hint::ExactHost);
        // Порт значим и у точного хоста; без порта тот же точный хост равен.
        assert_eq!(classify("=RU.YouTube.COM.").unwrap(), parsed);
        assert_ne!(classify("=RU.YouTube.COM:8443").unwrap(), parsed);
        let rules = [rule("=ru.youtube.com")];
        assert_eq!(best("ru.youtube.com", &rules), Some("=ru.youtube.com"));
        assert_eq!(best("deep.ru.youtube.com", &rules), None);
        assert_eq!(best("youtube.com", &rules), None);
        // Голый шаблон по-прежнему домен: хост и поддомены.
        let bare = [rule("ru.youtube.com")];
        assert_eq!(best("deep.ru.youtube.com", &bare), Some("ru.youtube.com"));
    }

    #[test]
    fn exact_beats_domain_same_and_more_labels_and_zone() {
        // Позже в списке, но класс exact сильнее домена той же длины меток.
        let rules = [rule("ru.youtube.com"), rule("=ru.youtube.com")];
        assert_eq!(best("ru.youtube.com", &rules), Some("=ru.youtube.com"));
        // Домен шире (2 метки) против exact-хоста: exact всё равно первый класс.
        let rules = [rule("youtube.com"), rule("=ru.youtube.com")];
        assert_eq!(best("ru.youtube.com", &rules), Some("=ru.youtube.com"));
        // Поддомену exact не достаётся: выигрывает домен.
        let rules = [rule("=ru.youtube.com"), rule("youtube.com")];
        assert_eq!(best("www.ru.youtube.com", &rules), Some("youtube.com"));
        let rules = [rule("*.com"), rule("=ru.youtube.com")];
        assert_eq!(best("ru.youtube.com", &rules), Some("=ru.youtube.com"));
    }

    #[test]
    fn equals_only_as_single_leading_prefix() {
        for bad in [
            "ru=.youtube.com",
            "ru.youtube=.com",
            "==ru.youtube.com",
            "=",
            "*.yo=utube.com",
            "youtube.com=",
        ] {
            assert!(
                classify(bad).is_err(),
                "{bad:?} должен быть недопустим: {:?}",
                classify(bad)
            );
        }
        assert!(classify("=ru.youtube.com").is_ok());
        // `=` с маской — точная маска хоста (раньше недопустима, теперь маска).
        assert!(classify("=*.youtube.com").is_ok());
        assert!(classify("=exam?le.com").is_ok());
        // Нормализация хранения сохраняет ведущий `=`.
        assert_eq!(
            normalize_pattern_text("=RU.YouTube.COM."),
            "=ru.youtube.com"
        );
    }

    #[test]
    fn action_defaults_open_in_old_json_and_roundtrips() {
        let old: Rule = serde_json::from_str(
            r#"{"pattern":"example.com","target":"c:\\x\\a.exe","enabled":true}"#,
        )
        .unwrap();
        assert_eq!(old.action, RuleAction::Open);
        let picker: Rule = serde_json::from_str(
            r#"{"pattern":"=example.com","target":"t","enabled":true,"action":"showPicker"}"#,
        )
        .unwrap();
        assert_eq!(picker.action, RuleAction::ShowPicker);
        assert_eq!(picker.pattern, "=example.com");
        let nothing: Rule = serde_json::from_str(
            r#"{"pattern":"example.com","target":"t","enabled":true,"action":"doNothing"}"#,
        )
        .unwrap();
        assert_eq!(nothing.action, RuleAction::DoNothing);
        // Open не пишется в JSON (пропуск), прежний формат не меняется.
        let mut open = rule("example.com");
        open.action = RuleAction::Open;
        assert!(!serde_json::to_string(&open).unwrap().contains("action"));
    }

    #[test]
    fn duplicate_rule_normalized_and_self_excluded() {
        let rules = [rule("YouTube.COM."), rule("=example.com")];
        let bare = classify("youtube.com").unwrap();
        // Тот же домен в другой записи — дубль; себя пропускаем.
        assert_eq!(
            find_duplicate_rule(&rules, None, &bare, None, None),
            Some(0)
        );
        assert_eq!(
            find_duplicate_rule(&rules, Some(0), &bare, None, None),
            None
        );
        // Порт значим: тот же домен с портом дублем голого не является.
        let with_port = classify("YOUTUBE.COM:8443").unwrap();
        assert_eq!(
            find_duplicate_rule(&rules, None, &with_port, None, None),
            None
        );
        let port_rules = [rule("youtube.com:8443")];
        assert_eq!(
            find_duplicate_rule(&port_rules, None, &with_port, None, None),
            Some(0)
        );
        // Wildcard-форма того же домена семантически равна голому шаблону.
        let wildcard = classify("*.youtube.com").unwrap();
        assert_eq!(bare, wildcard);
        assert_eq!(
            find_duplicate_rule(&rules, None, &wildcard, None, None),
            Some(0)
        );
        // Точный хост — другой шаблон, с голым не дублируется.
        let exact = classify("=youtube.com").unwrap();
        assert_eq!(find_duplicate_rule(&rules, None, &exact, None, None), None);
        let exact_example = classify("=example.com").unwrap();
        assert_eq!(
            find_duplicate_rule(&rules, None, &exact_example, None, None),
            Some(1)
        );
        assert_eq!(
            find_duplicate_rule(&rules, Some(1), &exact_example, None, None),
            None
        );
    }

    #[test]
    fn duplicate_rule_profile_is_part_of_identity() {
        let mut with_profile = rule("youtube.com");
        with_profile.profile = Some(ProfileRef {
            profile: "Profile 1".to_string(),
            container: None,
        });
        let rules = [with_profile];
        let pattern = classify("youtube.com").unwrap();
        // Без профиля и с другим профилем это не дубль (как upsert).
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, None, None),
            None
        );
        let other = ProfileRef {
            profile: "Profile 2".to_string(),
            container: None,
        };
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, Some(&other), None),
            None
        );
        let same = ProfileRef {
            profile: "Profile 1".to_string(),
            container: None,
        };
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, Some(&same), None),
            Some(0)
        );
        // Контейнер тоже различает правила.
        let with_container = ProfileRef {
            profile: "Profile 1".to_string(),
            container: Some("2".to_string()),
        };
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, Some(&with_container), None),
            None
        );
    }

    #[test]
    fn target_of_parses_host_port_path() {
        let t = target_of("https://user@EXAMPLE.com:8443/Docs/A?x=1#frag");
        assert_eq!(t.host, "example.com");
        assert_eq!(t.port.as_deref(), Some("8443"));
        assert_eq!(t.path, "/Docs/A");
        // Без явного порта http/https берут порт схемы; голый хост — без порта.
        assert_eq!(
            target_of("https://example.com/").port.as_deref(),
            Some("443")
        );
        assert_eq!(target_of("http://example.com").port.as_deref(), Some("80"));
        assert_eq!(target_of("example.com").port, None);
        assert_eq!(target_of("example.com").path, "/");
        assert_eq!(target_of("example.com?x=1").path, "/");
        assert_eq!(target_of("http://[::1]:3000/x").host, "[::1]");
        assert_eq!(
            target_of("http://[::1]:3000/x").port.as_deref(),
            Some("3000")
        );
    }

    #[test]
    fn normalize_keeps_port_and_path_case() {
        assert_eq!(
            normalize_pattern_text("*.EXAMPLE.org:3000/Docs/*"),
            "*.example.org:3000/Docs/*"
        );
        assert_eq!(
            normalize_pattern_text("EXAMPLE.org./Docs"),
            "example.org/Docs"
        );
        assert_eq!(normalize_pattern_text("example.org:080"), "example.org:80");
        assert_eq!(
            normalize_pattern_text("=EXAMPLE.org:3000/docs/*"),
            "=example.org:3000/docs/*"
        );
    }

    #[test]
    fn port_rule_matches_explicit_port_only() {
        let rules = [rule("example.org"), rule("example.org:3000")];
        // Заданный порт конкретнее голого домена на том же хосте.
        assert_eq!(
            best_url("http://example.org:3000/x", &rules),
            Some("example.org:3000")
        );
        assert_eq!(
            best_url("http://example.org:3001/x", &rules),
            Some("example.org")
        );
        assert_eq!(
            best_url("http://www.example.org:3000/x", &rules),
            Some("example.org:3000")
        );
        // Голый хост через прежнюю точку входа порт-шаблону не совпадает.
        assert_eq!(best("example.org", &rules), Some("example.org"));
    }

    #[test]
    fn localhost_with_port_and_path() {
        let parsed = classify("localhost:3000").unwrap();
        assert_eq!(hint(&parsed), Hint::ExactHost);
        assert_eq!(parsed.port(), Some("3000"));
        let rules = [rule("localhost:3000"), rule("localhost:3000/docs/*")];
        assert_eq!(
            best_url("http://localhost:3000/docs/a", &rules),
            Some("localhost:3000/docs/*")
        );
        assert_eq!(
            best_url("http://localhost:3000/other", &rules),
            Some("localhost:3000")
        );
        assert_eq!(best_url("http://localhost:3001/docs/a", &rules), None);
        assert_eq!(best_url("https://localhost/docs/a", &rules), None);
    }

    #[test]
    fn scheme_default_port_matches_pattern_port() {
        let rules = [rule("example.com:443")];
        assert_eq!(
            best_url("https://example.com/page", &rules),
            Some("example.com:443")
        );
        assert_eq!(best_url("http://example.com/page", &rules), None);
        let rules = [rule("example.com:80")];
        assert_eq!(
            best_url("http://example.com/", &rules),
            Some("example.com:80")
        );
    }

    #[test]
    fn port_mask_and_any_port() {
        let rules = [rule("example.org:30*0")];
        assert_eq!(
            best_url("http://example.org:3000/", &rules),
            Some("example.org:30*0")
        );
        assert_eq!(best_url("http://example.org:3100/", &rules), None);
        let rules = [rule("example.org:*")];
        assert_eq!(
            best_url("example.org/no-scheme", &rules),
            Some("example.org:*")
        );
        assert_eq!(
            best_url("https://example.org/", &rules),
            Some("example.org:*")
        );
    }

    #[test]
    fn path_glob_case_sensitive_and_anchored() {
        let rules = [rule("example.org/docs/*")];
        assert_eq!(
            best_url("https://example.org/docs/a/b?x=1#f", &rules),
            Some("example.org/docs/*")
        );
        assert_eq!(
            best_url("https://example.org/docs/", &rules),
            Some("example.org/docs/*")
        );
        // Путь чувствителен к регистру; без завершающего слэша — не совпадение.
        assert_eq!(best_url("https://example.org/Docs/a", &rules), None);
        assert_eq!(best_url("https://example.org/docs", &rules), None);
        assert_eq!(best_url("https://example.org/other", &rules), None);
        // Поддомен доменного шаблона с путём работает, как раньше без пути.
        assert_eq!(
            best_url("https://www.example.org/docs/a", &rules),
            Some("example.org/docs/*")
        );
    }

    #[test]
    fn path_question_mark_is_one_non_slash_char() {
        let rules = [rule("example.org/docs/?")];
        assert_eq!(
            best_url("https://example.org/docs/a", &rules),
            Some("example.org/docs/?")
        );
        assert_eq!(best_url("https://example.org/docs/ab", &rules), None);
        assert_eq!(best_url("https://example.org/docs/", &rules), None);
        let rules = [rule("example.org/docs/?/edit")];
        assert_eq!(
            best_url("https://example.org/docs/a/edit", &rules),
            Some("example.org/docs/?/edit")
        );
        assert_eq!(best_url("https://example.org/docs//edit", &rules), None);
    }

    #[test]
    fn path_specificity_beats_bare_and_shorter_path() {
        let rules = [
            rule("example.org"),
            rule("example.org/docs/reports/*"),
            rule("example.org/docs/*"),
        ];
        assert_eq!(
            best_url("https://example.org/docs/reports/q1", &rules),
            Some("example.org/docs/reports/*")
        );
        assert_eq!(
            best_url("https://example.org/docs/other", &rules),
            Some("example.org/docs/*")
        );
        assert_eq!(
            best_url("https://example.org/home", &rules),
            Some("example.org")
        );
        // Точный путь конкретнее пути с маской того же префикса.
        let rules = [rule("example.org/docs/*"), rule("example.org/docs/a")];
        assert_eq!(
            best_url("https://example.org/docs/a", &rules),
            Some("example.org/docs/a")
        );
    }

    #[test]
    fn port_specificity_before_more_labels() {
        // Домен с портом позже и короче, но порт задан — он специфичнее.
        let rules = [rule("ru.example.org"), rule("example.org:3000")];
        assert_eq!(
            best_url("http://ru.example.org:3000/", &rules),
            Some("example.org:3000")
        );
        assert_eq!(
            best_url("http://ru.example.org:4000/", &rules),
            Some("ru.example.org")
        );
    }

    #[test]
    fn host_mask_stays_inside_label() {
        let rules = [rule("exam?le.org")];
        assert_eq!(
            best_url("https://example.org/", &rules),
            Some("exam?le.org")
        );
        // Маска сравнивается с хостом целиком и не пересекает границу метки.
        assert_eq!(best_url("https://sub.example.org/", &rules), None);
        assert_eq!(best_url("https://examle.org/", &rules), None);
        assert_eq!(best_url("https://example.org.evil.com/", &rules), None);
        let rules = [rule("*.*.example.org")];
        assert_eq!(
            best_url("https://a.b.example.org/", &rules),
            Some("*.*.example.org")
        );
        assert_eq!(best_url("https://a.example.org/", &rules), None);
        assert_eq!(best_url("https://a.b.c.example.org/", &rules), None);
        // Ведущий `*.` литерального суффикса — прежний домен любой глубины.
        let rules = [rule("*.example.org")];
        assert_eq!(
            best_url("https://a.b.example.org/", &rules),
            Some("*.example.org")
        );
        // Ведущий `*.` с маской в суффиксе — уже не прежний домен, а маска.
        let prefixed = classify("*.exam?le.org").unwrap();
        assert_eq!(hint(&prefixed), Hint::MaskHost);
        assert_eq!(
            best_url("https://x.example.org/", &[rule("*.exam?le.org")]),
            Some("*.exam?le.org")
        );
        assert_eq!(
            best_url("https://example.org/", &[rule("*.exam?le.org")]),
            None
        );
    }

    #[test]
    fn host_mask_priority_by_labels_and_literals() {
        // Маска из трёх меток специфичнее домена из двух на поддомене.
        let rules = [rule("example.com"), rule("*.exam?le.com")];
        assert_eq!(
            best_url("https://x.example.com/", &rules),
            Some("*.exam?le.com")
        );
        assert_eq!(
            best_url("https://example.com/", &rules),
            Some("example.com")
        );
        // Точная маска сильнее голого домена того же хоста.
        let rules = [rule("example.com"), rule("=exam?le.com")];
        assert_eq!(
            best_url("https://example.com/", &rules),
            Some("=exam?le.com")
        );
        // Литеральный точный хост сильнее точной маски (буквальность).
        let rules = [rule("=exam?le.com"), rule("=example.com")];
        assert_eq!(
            best_url("https://example.com/", &rules),
            Some("=example.com")
        );
    }

    #[test]
    fn mask_hint_and_pattern_accessors() {
        let parsed = classify("exam?le.org:3000/Docs/*").unwrap();
        assert_eq!(hint(&parsed), Hint::MaskHost);
        assert_eq!(parsed.port(), Some("3000"));
        assert_eq!(parsed.path(), Some("/Docs/*"));
        let zone = classify("*.com:3000/docs").unwrap();
        assert_eq!(hint(&zone), Hint::Zone("com".to_string()));
        assert_eq!(zone.port(), Some("3000"));
        assert_eq!(zone.path(), Some("/docs"));
    }

    #[test]
    fn exact_host_with_port_and_path() {
        let rules = [
            rule("example.org/docs/*"),
            rule("=www.example.org:3000/docs/*"),
        ];
        assert_eq!(
            best_url("http://www.example.org:3000/docs/a", &rules),
            Some("=www.example.org:3000/docs/*")
        );
        assert_eq!(
            best_url("http://www.example.org:4000/docs/a", &rules),
            Some("example.org/docs/*")
        );
        assert_eq!(
            best_url("http://deep.www.example.org:3000/docs/a", &rules),
            Some("example.org/docs/*")
        );
    }

    #[test]
    fn zone_with_port_and_path() {
        let rules = [rule("*.com:3000/docs/*")];
        assert_eq!(
            best_url("http://anything.com:3000/docs/x", &rules),
            Some("*.com:3000/docs/*")
        );
        assert_eq!(best_url("http://anything.com:3000/other", &rules), None);
        assert_eq!(best_url("http://anything.com/docs/x", &rules), None);
    }

    #[test]
    fn ipv6_literal_host_with_port() {
        let rules = [rule("[::1]:3000")];
        assert_eq!(best_url("http://[::1]:3000/x", &rules), Some("[::1]:3000"));
        assert_eq!(best_url("http://[::1]:3001/x", &rules), None);
        assert!(classify("[::1").is_err());
        assert!(classify("[*]").is_err());
    }

    #[test]
    fn previously_valid_host_patterns_still_match_any_port_and_path() {
        // Совместимость: шаблоны без порта/пути не изменились.
        let rules = [rule("youtube.com")];
        assert_eq!(
            best_url("https://youtube.com:8443/watch?v=1", &rules),
            Some("youtube.com")
        );
        assert_eq!(
            best_url("https://m.youtube.com/deep/path", &rules),
            Some("youtube.com")
        );
        let rules = [rule("*.com")];
        assert_eq!(
            best_url("http://example.com:8080/a/b", &rules),
            Some("*.com")
        );
        // Ничья прежних шаблонов по-прежнему за более ранним правилом.
        let mut first = rule("youtube.com");
        first.target = "first".to_string();
        let mut second = rule("*.youtube.com");
        second.target = "second".to_string();
        let rules = [first, second];
        let hit = best_rule_for_url("https://youtube.com/watch", &rules).unwrap();
        assert_eq!(hit.rule.target, "first");
    }

    #[test]
    fn duplicate_distinguishes_port_and_path_case() {
        let rules = [rule("example.org/docs/*")];
        let same = classify("EXAMPLE.ORG/docs/*").unwrap();
        assert_eq!(
            find_duplicate_rule(&rules, None, &same, None, None),
            Some(0)
        );
        let path_case = classify("example.org/Docs/*").unwrap();
        assert_eq!(
            find_duplicate_rule(&rules, None, &path_case, None, None),
            None
        );
        let with_port = classify("example.org:3000/docs/*").unwrap();
        assert_eq!(
            find_duplicate_rule(&rules, None, &with_port, None, None),
            None
        );
        let bare = classify("example.org").unwrap();
        assert_eq!(find_duplicate_rule(&rules, None, &bare, None, None), None);
    }

    #[test]
    fn old_saved_json_port_pattern_narrows_not_expands() {
        // Совместимость 0.5.x → 0.6. На 608759b штатный редактор порт при
        // сохранении отрезал (`normalize_pattern_text` в `settings.rs:2099`
        // резала по первому `:`), поэтому в файле порт мог оказаться только
        // из ручной правки/импорта; там он игнорировался (`classify` тоже
        // нормализовал срезкой порта) — правило совпадало с любым портом.
        // Теперь тот же сохранённый текст совпадает только со своим портом:
        // сужение прежнего поведения, расширения нет.
        let saved: Rule =
            serde_json::from_str(r#"{"pattern":"youtube.com:8443","target":"t","enabled":true}"#)
                .unwrap();
        let rules = [saved];
        assert_eq!(
            best_url("https://youtube.com:8443/watch", &rules),
            Some("youtube.com:8443")
        );
        assert_eq!(best_url("https://youtube.com:9999/watch", &rules), None);
        // Без явного порта https — 443, не 8443: прежний «любой порт» сузился.
        assert_eq!(best_url("https://youtube.com/watch", &rules), None);
    }

    #[test]
    fn old_saved_json_path_pattern_matches_only_its_path() {
        // На 608759b путь в шаблоне отклонялся (`classify`: `/` → Invalid),
        // и сохранённое вручную правило с путём никогда не срабатывало.
        // Теперь тот же текст жив: домен + только этот путь (хост-часть
        // по-прежнему домен с поддоменами), прочие пути/хосты не трогает.
        let saved: Rule =
            serde_json::from_str(r#"{"pattern":"youtube.com/watch","target":"t","enabled":true}"#)
                .unwrap();
        let rules = [saved];
        assert_eq!(
            best_url("https://youtube.com/watch", &rules),
            Some("youtube.com/watch")
        );
        assert_eq!(
            best_url("https://m.youtube.com/watch?v=1", &rules),
            Some("youtube.com/watch")
        );
        assert_eq!(best_url("https://youtube.com/other", &rules), None);
        assert_eq!(best_url("https://example.com/watch", &rules), None);
        assert_eq!(best_url("https://youtube.com/watch/extra", &rules), None);
    }

    fn rule_from(pattern: &str, source: Option<&str>) -> Rule {
        let mut r = rule(pattern);
        r.source_exe = source.map(str::to_string);
        r
    }

    #[test]
    fn source_exe_defaults_none_in_old_json_and_roundtrips() {
        let old: Rule = serde_json::from_str(
            r#"{"pattern":"example.com","target":"c:\\x\\a.exe","enabled":true}"#,
        )
        .unwrap();
        assert_eq!(old.source_exe, None);
        assert!(
            !serde_json::to_string(&rule("example.com"))
                .unwrap()
                .contains("source_exe")
        );
        let with_source = rule_from("example.com", Some(r"c:\tools\mail.exe"));
        let json = serde_json::to_string(&with_source).unwrap();
        assert!(
            json.contains(r#""source_exe":"c:\\tools\\mail.exe""#),
            "{json}"
        );
        let back: Rule = serde_json::from_str(&json).unwrap();
        assert_eq!(back.source_exe.as_deref(), Some(r"c:\tools\mail.exe"));
    }

    #[test]
    fn source_specific_beats_generic_only_at_equal_url_specificity() {
        // Равная URL-специфичность (тот же шаблон): совпавшее условие сильнее
        // общего, в любом порядке списка.
        let mut generic = rule("youtube.com/docs/*");
        generic.target = "generic".to_string();
        let mut specific = rule_from("youtube.com/docs/*", Some("mail.exe"));
        specific.target = "specific".to_string();
        for rules in [
            [generic.clone(), specific.clone()],
            [specific.clone(), generic.clone()],
        ] {
            let hit = best_rule_for_url_source(
                "https://youtube.com/docs/a",
                &rules,
                Some(r"c:\tools\mail.exe"),
            )
            .unwrap();
            assert_eq!(hit.rule.target, "specific");
        }
        // Но специфичность URL старше источника: общий домен с портом бьёт
        // зональное правило источника без порта.
        let mut zone = rule_from("*.com", Some("mail.exe"));
        zone.target = "zone".to_string();
        let mut ported = rule("youtube.com:8443");
        ported.target = "ported".to_string();
        let rules = [zone, ported];
        let hit = best_rule_for_url_source(
            "https://youtube.com:8443/watch",
            &rules,
            Some(r"c:\tools\mail.exe"),
        )
        .unwrap();
        assert_eq!(hit.rule.target, "ported");
    }

    #[test]
    fn source_mismatch_and_unknown_fall_back_to_generic_url_rule() {
        let mut specific = rule_from("youtube.com:8443/docs/*", Some(r"c:\tools\mail.exe"));
        specific.target = "specific".to_string();
        let mut generic = rule("youtube.com");
        generic.target = "generic".to_string();
        let rules = [specific, generic];
        // Свой источник и свой порт/путь — источниковое правило.
        let hit = best_rule_for_url_source(
            "https://youtube.com:8443/docs/a",
            &rules,
            Some(r"c:\tools\mail.exe"),
        )
        .unwrap();
        assert_eq!(hit.rule.target, "specific");
        // Чужой источник — общее; неизвестный источник — то же (`best_rule`),
        // и URL-часть при этом всё равно работает.
        let hit = best_rule_for_url_source(
            "https://youtube.com:8443/docs/a",
            &rules,
            Some(r"c:\tools\chat.exe"),
        )
        .unwrap();
        assert_eq!(hit.rule.target, "generic");
        assert_eq!(
            best_rule("youtube.com", &rules).map(|m| m.rule.target.as_str()),
            Some("generic")
        );
        // Только источниковое портовое правило при чужом источнике — нет совпадения.
        let only = [rule_from("youtube.com:8443", Some("mail.exe"))];
        assert!(
            best_rule_for_url_source(
                "https://youtube.com:8443/watch",
                &only,
                Some(r"d:\x\other.exe")
            )
            .is_none()
        );
        assert!(best_rule_for_url("https://youtube.com:8443/watch", &only).is_none());
    }

    #[test]
    fn resolution_explains_winner_and_loser_axes() {
        let rules = [
            rule("*.com"),
            rule("youtube.com"),
            rule("=ru.youtube.com"),
            rule("example.org"),
        ];
        let resolution = explain_url_source("https://ru.youtube.com/watch", &rules, None);
        assert_eq!(resolution.winner, Some(2));
        assert!(resolution.equivalent.is_empty());
        let verdicts: Vec<RuleVerdict> =
            resolution.explanations.iter().map(|e| e.verdict).collect();
        assert_eq!(
            verdicts,
            [
                RuleVerdict::Matched,
                RuleVerdict::Matched,
                RuleVerdict::Winner,
                RuleVerdict::HostMismatch,
            ]
        );
        // Оба проигравших уступили уже классом шаблона.
        assert_eq!(
            resolution.explanations[0].lost_by,
            Some(PriorityAxis::Class)
        );
        assert_eq!(
            resolution.explanations[1].lost_by,
            Some(PriorityAxis::Class)
        );
        assert_eq!(resolution.explanations[2].lost_by, None);
        // Приоритет победителя читается по-человечески.
        let priority = resolution.explanations[2].priority.as_ref().unwrap();
        assert_eq!(priority.kind, PatternKind::Exact);
        assert_eq!(priority.labels, 3);
        assert!(priority.exact_host);
        assert!(!priority.source_specific);
        assert_eq!(priority.port, None);
        assert_eq!(priority.path, None);
    }

    #[test]
    fn resolution_reports_port_and_path_misses() {
        let rules = [rule("example.org:3000/docs/*"), rule("example.org/docs/*")];
        let by_port = explain_url_source("https://example.org/docs/a", &rules, None);
        assert_eq!(by_port.winner, Some(1));
        assert_eq!(by_port.explanations[0].verdict, RuleVerdict::PortMismatch);
        let by_path = explain_url_source("https://example.org:3000/other", &rules, None);
        assert_eq!(by_path.winner, None);
        assert_eq!(by_path.explanations[0].verdict, RuleVerdict::PathMismatch);
        assert_eq!(by_path.explanations[1].verdict, RuleVerdict::PathMismatch);
        // Порт и путь видны в приоритете разобранного шаблона.
        let priority = by_path.explanations[0].priority.as_ref().unwrap();
        assert_eq!(priority.port.as_deref(), Some("3000"));
        assert_eq!(priority.path.as_deref(), Some("/docs/*"));
    }

    #[test]
    fn resolution_reports_disabled_source_and_invalid() {
        let mut disabled = rule("=youtube.com");
        disabled.enabled = false;
        let sourced = rule_from("youtube.com", Some("mail.exe"));
        let rules = [disabled, sourced, rule("not a host"), rule("youtube.com")];
        // Неизвестный источник: источниковое не участвует, общее выигрывает;
        // выключенное точное и непарсимое объяснены своими причинами.
        let resolution = explain_url_source("https://youtube.com/", &rules, None);
        let verdicts: Vec<RuleVerdict> =
            resolution.explanations.iter().map(|e| e.verdict).collect();
        assert_eq!(
            verdicts,
            [
                RuleVerdict::Disabled,
                RuleVerdict::SourceMismatch,
                RuleVerdict::InvalidPattern,
                RuleVerdict::Winner,
            ]
        );
        assert_eq!(
            resolution.explanations[1].source_condition.as_deref(),
            Some("mail.exe")
        );
        // Выключенное правило приоритет для показа всё равно несёт.
        assert_eq!(
            resolution.explanations[0].priority.as_ref().unwrap().kind,
            PatternKind::Exact
        );
        // Свой источник: источниковое правило побеждает общее тем же шаблоном.
        let with_source =
            explain_url_source("https://youtube.com/", &rules, Some(r"c:\tools\mail.exe"));
        assert_eq!(with_source.winner, Some(1));
        assert_eq!(
            with_source.explanations[3].lost_by,
            Some(PriorityAxis::Source)
        );
        assert!(
            with_source.explanations[1]
                .priority
                .as_ref()
                .unwrap()
                .source_specific
        );
    }

    #[test]
    fn resolution_lists_equivalent_candidates() {
        let mut first = rule("youtube.com");
        first.target = "first".to_string();
        let mut second = rule("*.youtube.com");
        second.target = "second".to_string();
        let rules = [first, second];
        let resolution = explain_url_source("https://youtube.com/watch", &rules, None);
        assert_eq!(resolution.winner, Some(0));
        assert_eq!(resolution.equivalent, [1]);
        assert_eq!(
            resolution.explanations[1].lost_by,
            Some(PriorityAxis::Order)
        );
        // Общий расчёт и прежняя точка входа дают того же победителя.
        assert_eq!(
            best_rule_for_url("https://youtube.com/watch", &rules)
                .unwrap()
                .rule
                .target,
            "first"
        );
    }

    #[test]
    fn duplicate_rule_source_is_part_of_identity_with_port_path() {
        let rules = [
            rule("example.org:3000/docs/*"),
            rule_from("example.org:3000/docs/*", Some(r"c:\tools\mail.exe")),
        ];
        let pattern = classify("example.org:3000/docs/*").unwrap();
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, None, None),
            Some(0)
        );
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, None, Some("C:/Tools/MAIL.EXE")),
            Some(1)
        );
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, None, Some(r"c:\tools\chat.exe")),
            None
        );
    }
}
