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
//! Равный наивысший ранг с разными целями — ничья
//! ([`RuleResolution::Tie`], дубли одной цели сняты): вызывающие без
//! спрашивающей настройки берут первого по порядку, окно выбора —
//! соперничающие варианты (см. `resolution_for_url_source`).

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

fn flag_is_false(flag: &bool) -> bool {
    !*flag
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
    /// Открывать отдельным окном приложения Chromium без панелей
    /// (`--app=URL`): режим запуска цели правила, а не отдельное действие.
    /// Работает только для известных поддерживаемых браузеров (см.
    /// `profiles::app_window_supported`); неподдерживаемая комбинация
    /// прямого запуска не делает. Старые JSON без поля — `false`, прежнее
    /// поведение; `false` в JSON не пишется.
    #[serde(default, skip_serializing_if = "flag_is_false")]
    pub app_window: bool,
    /// Этап после выбора правила: буквальная замена адреса (`find` →
    /// `replace` по всему подготовленному адресу), ровно одно применение
    /// после совпадения правила по исходному хосту (см. `url_rewrite`).
    /// `None` — этап без замены, как раньше; старые JSON без поля читаются
    /// так же, пустая замена в файл не пишется.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rewrite: Option<crate::url_rewrite::Rewrite>,
    /// Открывать ссылку в приложении по протоколу отдельным видом цели:
    /// нормализованный префикс (`spotify:`, `zoomus://`, `tg://`); цель-
    /// браузер (`target`/`profile`) при этом не используется и редактором
    /// пишется пустой. `None` — прежняя браузерная цель. Валидируется
    /// этапом в рантайме ([`crate::url_rewrite::validate_protocol_prefix`]):
    /// битый сохранённый префикс этап отклоняет, а не запускает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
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

/// Совпадение одного шаблона с адресом (прежняя точка входа общего ранга
/// ничьи): ключ из [`evaluate_pattern`], причина промаха теряется.
fn score(target: &Target, pattern: &Pattern) -> Option<ScoreKey> {
    evaluate_pattern(target, pattern).ok()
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

/// Есть ли у правила этап после выбора (замена или протокол) — для
/// тестера, редактора и маршрутизации: `true` ещё не значит «применится»
/// (ничья при спрашивающей настройке и «Не открывать» этап пропускают).
pub fn rule_has_stage(rule: &Rule) -> bool {
    rule.rewrite.is_some() || rule.protocol.is_some()
}

/// Этап правила для подготовленного адреса: ровно одно буквальное
/// применение замены и/или протокола поверх уже выбранного правила
/// (правило выбрано резолвером по исходному подготовленному адресу;
/// результат заново не маршрутизируется — лимит одно применение).
/// Действие «Не открывать» этап не несёт никогда: явный запрет гасит
/// запуск до этапа, и под Shift в окне выбора правильная замена не
/// применяется — исходный адрес никуда не уходит без явного выбора
/// пользователя уже в окне (см. `picker`).
pub fn stage_for_rule(url: &str, rule: &Rule) -> crate::url_rewrite::StageOutcome {
    if rule.action == RuleAction::DoNothing {
        return crate::url_rewrite::StageOutcome::NoStage;
    }
    crate::url_rewrite::stage_url(url, rule.rewrite.as_ref(), rule.protocol.as_deref())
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
/// (приоритет считает общий ранг ничьи [`RuleRank`], вид — его человекочитаемая
/// часть).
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
/// из этих полей не собирается — он живёт в общем ранге ниже; здесь — только показ.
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

/// Итог проверки одного правила для адреса: выбрано оно, представитель ничьи,
/// совпало слабее, или не участвует — и почему (порядок причин как в
/// маршрутизации: выключено → источник → шаблон → хост → порт → путь).
/// `Tied` — представитель [`RuleResolution::Tie`]: равный наивысший ранг,
/// цель отлична от прочих представителей (дубли одной цели в ничью не входят).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleVerdict {
    Winner,
    Tied,
    Matched,
    Disabled,
    SourceMismatch,
    InvalidPattern,
    HostMismatch,
    PortMismatch,
    PathMismatch,
}

/// Ось приоритета, по которой совпавшее правило уступило высшему рангу: первая
/// составляющая [`RuleRank`], где ранги разошлись. `Order` — ранги равны
/// целиком (дубль той же цели выше по списку), решило положение в списке.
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

fn first_losing_axis(top: &RuleRank, other: &RuleRank) -> PriorityAxis {
    if top.class != other.class {
        PriorityAxis::Class
    } else if top.port != other.port {
        PriorityAxis::Port
    } else if top.path != other.path {
        PriorityAxis::Path
    } else if top.labels != other.labels {
        PriorityAxis::Labels
    } else if top.exact_host != other.exact_host {
        PriorityAxis::ExactHost
    } else if top.literal != other.literal {
        PriorityAxis::HostLiteral
    } else if top.source_specific != other.source_specific {
        PriorityAxis::Source
    } else {
        PriorityAxis::Order
    }
}

/// Объяснение одного правила из общего расчёта: вердикт, приоритет (когда
/// шаблон разбирается), нормализованное условие по источнику и — для
/// совпавших, но проигравших, — ось, по которой они уступили высшему рангу.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleExplanation<'a> {
    pub index: usize,
    pub rule: &'a Rule,
    pub verdict: RuleVerdict,
    pub priority: Option<RulePriority>,
    pub source_condition: Option<String>,
    pub lost_by: Option<PriorityAxis>,
}

/// Общий ранг совпавшего правила: специфичность URL (`class` exact>domain>
/// zone, затем заданность/конкретность порта и пути, метки, точный хост и
/// буквальность маски — тот же порядок, что ключ [`score`]) и совпавшее
/// условие по источнику. Больший ранг — специфичнее; равные ранги при
/// разных целях — ничья (см. [`RuleResolution`]). Порядок списка правил
/// в ранг не входит: он только разрешает ничью у вызывающих, которым
/// нужно прежнее поведение «первое побеждает» ([`best_rule_for_target_source`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RuleRank {
    /// Класс шаблона: exact — 3, domain/маска-домен — 2, zone — 1.
    pub class: u8,
    /// Заданность/конкретность порта шаблона (0 — порт не задан).
    pub port: i32,
    /// Заданность/конкретность пути шаблона (0 — путь не задан).
    pub path: i32,
    /// Число меток хоста/суффикса шаблона.
    pub labels: usize,
    /// Хост адреса равен суффиксу шаблона точно.
    pub exact_host: bool,
    /// Буквальность маски хоста: литеральные символы минус `*`/`?`.
    pub literal: i64,
    /// У правила есть условие по источнику и оно совпало с источником входа.
    pub source_specific: bool,
}

impl RuleRank {
    fn from_key(key: (ScoreKey, bool)) -> Self {
        let ((class, port, path, labels, exact_host, literal), source_specific) = key;
        RuleRank {
            class,
            port,
            path,
            labels,
            exact_host,
            literal,
            source_specific,
        }
    }
}

/// Одно совпавшее включённое правило с его общим рангом и позицией в
/// исходном списке (индекс — тай-брейкер порядка и доказательство для
/// тестера: при равном ранге раньше в списке то, у кого индекс меньше).
#[derive(Debug, Clone, Copy)]
pub struct RankedRule<'a> {
    pub rule: &'a Rule,
    pub index: usize,
    pub rank: RuleRank,
}

/// Все совпавшие включённые правила адреса при известном источнике,
/// упорядоченные единым расчётом ранга: сначала больший ранг
/// (специфичность URL, затем совпадение источника), при равном ранге —
/// раньше в списке. Выключенные, с несовпавшим источником, с
/// неразбираемым шаблоном и не совпавшие с адресом не участвуют — ровно
/// те же исключения, что у [`best_rule_for_target_source`].
pub fn ranked_rules_for_target_source<'a>(
    target: &Target,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> Vec<RankedRule<'a>> {
    let mut ranked: Vec<RankedRule<'a>> = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        if !rule.enabled {
            continue;
        }
        let rule_source = rule_source(rule);
        if rule_source.is_some()
            && !crate::source_app::source_matches(rule_source.as_deref(), source_exe)
        {
            continue;
        }
        let Ok(pattern) = classify(&rule.pattern) else {
            continue;
        };
        let Some(found) = score(target, &pattern) else {
            continue;
        };
        ranked.push(RankedRule {
            rule,
            index,
            rank: RuleRank::from_key((found, rule_source.is_some())),
        });
    }
    ranked.sort_by(|a, b| b.rank.cmp(&a.rank).then_with(|| a.index.cmp(&b.index)));
    ranked
}

/// Все совпавшие правила для текста ссылки при известном источнике —
/// точка входа тестера проверки ссылки и окна выбора (общий расчёт
/// ранга один: [`ranked_rules_for_target_source`]).
#[allow(dead_code)] // API тестера проверки ссылки (#11) и тестов; живой путь идёт через resolution_for_url_source
pub fn ranked_rules_for_url_source<'a>(
    url: &str,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> Vec<RankedRule<'a>> {
    ranked_rules_for_target_source(&target_of(url), rules, source_exe)
}

/// Итог единого резолвера с ничьей: несколько правил с одинаковой
/// наивысшей специфичностью URL и источника, но разными целями
/// (целевой браузер плюс профиль/контейнер), — ничья, а не молчаливый
/// первый по порядку. Точка входа тестера (#11) и окна выбора:
/// [`resolution_for_url_source`].
#[derive(Debug, Clone)]
pub enum RuleResolution<'a> {
    /// Ни одно включённое правило адреса не совпало.
    None,
    /// Одно лучше всех по рангу — или высшая группа после снятия дублей
    /// по цели свелась к одному варианту (тот же браузер, профиль и
    /// контейнер у нескольких правил не дублируются).
    Winner(Match<'a>),
    /// Несколько разных целей при одинаковом наивысшем ранге. Представители
    /// — по одному на цель (нормализованный exe цели + профиль/контейнер),
    /// в порядке списка правил; первый — тот же победитель, что у
    /// [`best_rule_for_url_source`] (прежний порядок), остальные —
    /// соперничающие варианты равной силы. Действие (`Open`/`ShowPicker`/
    /// `DoNothing`) в ничью не входит: оно маршрутное свойство правила,
    /// и вызывающий решает ничью целиком (окно без прямого запуска).
    Tie(Vec<Match<'a>>),
}

impl<'a> RuleResolution<'a> {
    /// Победитель прежнего порядка (первый среди равных) — для маршрутов
    /// старого поведения и предвыбора в окне; `None` при отсутствии совпадений.
    pub fn winner_rule(&self) -> Option<&'a Rule> {
        match self {
            RuleResolution::None => None,
            RuleResolution::Winner(hit) => Some(hit.rule),
            RuleResolution::Tie(reps) => reps.first().map(|hit| hit.rule),
        }
    }

    /// Ничья разных целей при одинаковом наивысшем ранге.
    pub fn is_tie(&self) -> bool {
        matches!(self, RuleResolution::Tie(_))
    }

    /// Представители соперничающих целей ничьи в порядке списка; пусто вне ничьи.
    pub fn tied_rules(&self) -> &[Match<'a>] {
        match self {
            RuleResolution::Tie(reps) => reps,
            _ => &[],
        }
    }
}

/// Ключ цели правила для снятия дублей ничьи: нормализованный exe цели
/// плюс выбранный профиль/контейнер как есть. Тот же браузер с другим
/// профилем или контейнером — другая цель; тот же профиль/контейнер —
/// одна и та же, даже если шаблоны записаны по-разному (ранги при этом
/// уже равны — иначе правило не попало в высшую группу).
fn tie_target_key(rule: &Rule) -> (String, Option<ProfileRef>) {
    (
        crate::browsers::normalize_exe(&rule.target),
        rule.profile.clone(),
    )
}

/// Резолвер адреса и источника с ничьей — единый путь маршрутизации,
/// IPC, тестера и превью запоминания: сначала специфичность URL (класс
/// exact>domain>zone, порт, путь, метки, точный хост, буквальность
/// маски), при полном равенстве шаблона — совпавшее условие по
/// источнику сильнее общего правила. Оставшиеся равные с разными
/// целями — [`RuleResolution::Tie`] (дубли одной цели сняты); прежний
/// порядок списка решает только внутри [`RuleResolution::winner_rule`].
pub fn best_resolution_for_target_source<'a>(
    target: &Target,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> RuleResolution<'a> {
    let ranked = ranked_rules_for_target_source(target, rules, source_exe);
    let Some(top) = ranked.first() else {
        return RuleResolution::None;
    };
    let top_rank = top.rank;
    let mut reps: Vec<Match<'a>> = Vec::new();
    let mut seen: Vec<(String, Option<ProfileRef>)> = Vec::new();
    for entry in ranked.iter().filter(|entry| entry.rank == top_rank) {
        let key = tie_target_key(entry.rule);
        if !seen.contains(&key) {
            seen.push(key);
            reps.push(Match { rule: entry.rule });
        }
    }
    if reps.len() > 1 {
        RuleResolution::Tie(reps)
    } else {
        RuleResolution::Winner(Match { rule: top.rule })
    }
}

/// Резолвер для текста ссылки при известном источнике — точка входа
/// тестера проверки ссылки (#11) и окна выбора при ничьей.
pub fn resolution_for_url_source<'a>(
    url: &str,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> RuleResolution<'a> {
    best_resolution_for_target_source(&target_of(url), rules, source_exe)
}

/// Лучшее включённое правило для адреса при известном источнике — единый
/// резолвер маршрутизации, IPC, тестера и превью запоминания: сначала
/// специфичность URL (класс exact>domain>zone, порт, путь, метки, точный
/// хост, буквальность маски), при полном равенстве шаблона — совпавшее
/// условие по источнику сильнее общего правила, затем раньше в списке.
/// Шаблоны с портом/путём, не совпавшие с адресом, и правила с условием,
/// не совпавшим с источником (или источник неизвестен), не участвуют.
/// Семантика прежняя (первый среди равных); ничью разных целей видит
/// [`best_resolution_for_target_source`].
pub fn best_rule_for_target_source<'a>(
    target: &Target,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> Option<Match<'a>> {
    ranked_rules_for_target_source(target, rules, source_exe)
        .first()
        .map(|entry| Match { rule: entry.rule })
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

/// Проверка адреса с объяснением каждого правила: общий итог маршрутизации
/// с ничьей ([`RuleResolution`] — тот же расчёт, что у окна выбора: хозяин
/// выбора при ничьей и ранга — этот модуль) плюс вердикты по всем правилам,
/// включая неучаствующие и их причины. Ничья и ранги не пересчитываются
/// копией логики: победитель/представители берутся из
/// [`best_resolution_for_target_source`], ранги совпавших — из
/// [`ranked_rules_for_target_source`]; здесь только присоединяются причины
/// неучастия остальных (выключено/источник/шаблон/хост/порт/путь) через тот
/// же [`evaluate_pattern`], что питает общий ранг.
#[derive(Debug, Clone)]
pub struct RuleCheck<'a> {
    pub resolution: RuleResolution<'a>,
    pub explanations: Vec<RuleExplanation<'a>>,
}

/// Проверка адреса при известном источнике (тестер настроек): общий расчёт
/// [`RuleCheck`] по разобранному адресу.
#[allow(dead_code)]
pub fn check_rules<'a>(
    target: &Target,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> RuleCheck<'a> {
    let ranked = ranked_rules_for_target_source(target, rules, source_exe);
    let resolution = best_resolution_for_target_source(target, rules, source_exe);
    let top_rank = ranked.first().map(|entry| entry.rank);
    let mut rank_of: Vec<Option<RuleRank>> = vec![None; rules.len()];
    for entry in &ranked {
        rank_of[entry.index] = Some(entry.rank);
    }
    let winner_index = resolution
        .winner_rule()
        .and_then(|winner| rules.iter().position(|rule| std::ptr::eq(rule, winner)));
    let tied_indices: Vec<usize> = resolution
        .tied_rules()
        .iter()
        .filter_map(|hit| rules.iter().position(|rule| std::ptr::eq(rule, hit.rule)))
        .collect();
    let explanations = rules
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let source_condition = rule_source(rule);
            let source_specific = source_condition.is_some();
            let parsed = classify(&rule.pattern).ok();
            let priority = parsed
                .as_ref()
                .map(|p| pattern_priority(target, p, source_specific));
            let explain = |verdict: RuleVerdict, lost_by: Option<PriorityAxis>| RuleExplanation {
                index,
                rule,
                verdict,
                priority: priority.clone(),
                source_condition: source_condition.clone(),
                lost_by,
            };
            if !rule.enabled {
                return explain(RuleVerdict::Disabled, None);
            }
            if source_specific
                && !crate::source_app::source_matches(source_condition.as_deref(), source_exe)
            {
                return explain(RuleVerdict::SourceMismatch, None);
            }
            let Some(pattern) = parsed else {
                return explain(RuleVerdict::InvalidPattern, None);
            };
            match evaluate_pattern(target, &pattern) {
                Err(miss) => explain(
                    match miss {
                        MissReason::Host => RuleVerdict::HostMismatch,
                        MissReason::Port => RuleVerdict::PortMismatch,
                        MissReason::Path => RuleVerdict::PathMismatch,
                    },
                    None,
                ),
                Ok(_) => {
                    if resolution.is_tie() && tied_indices.contains(&index) {
                        explain(RuleVerdict::Tied, None)
                    } else if !resolution.is_tie() && Some(index) == winner_index {
                        explain(RuleVerdict::Winner, None)
                    } else {
                        let lost_by = match (top_rank, rank_of[index]) {
                            (Some(top), Some(rank)) => Some(first_losing_axis(&top, &rank)),
                            _ => None,
                        };
                        explain(RuleVerdict::Matched, lost_by)
                    }
                }
            }
        })
        .collect();
    RuleCheck {
        resolution,
        explanations,
    }
}

/// Проверка текста ссылки при известном источнике входа: тот же общий расчёт
/// ([`check_rules`]), адрес разобран [`target_of`].
#[allow(dead_code)]
pub fn check_url_source<'a>(
    url: &str,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> RuleCheck<'a> {
    check_rules(&target_of(url), rules, source_exe)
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
            app_window: false,
            rewrite: None,
            protocol: None,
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
    fn app_window_defaults_false_in_old_json_and_roundtrips() {
        // Старый settings.json без поля: окно приложения выключено, как раньше.
        let old: Rule = serde_json::from_str(
            r#"{"pattern":"example.com","target":"c:\\x\\a.exe","enabled":true}"#,
        )
        .unwrap();
        assert!(!old.app_window);
        assert!(
            !serde_json::to_string(&old).unwrap().contains("app_window"),
            "false в JSON не пишется: прежний формат не меняется"
        );
        let app: Rule = serde_json::from_str(
            r#"{"pattern":"example.com","target":"t","enabled":true,"app_window":true}"#,
        )
        .unwrap();
        assert!(app.app_window);
        assert!(
            serde_json::to_string(&app)
                .unwrap()
                .contains("\"app_window\":true")
        );
        // Явный false в файле читается как отсутствие флага.
        let off: Rule = serde_json::from_str(
            r#"{"pattern":"example.com","target":"t","enabled":true,"app_window":false}"#,
        )
        .unwrap();
        assert!(!off.app_window);
    }

    #[test]
    fn stage_fields_default_in_old_json_and_roundtrip() {
        let old: Rule = serde_json::from_str(
            r#"{"pattern":"example.com","target":"c:\\x\\a.exe","enabled":true}"#,
        )
        .unwrap();
        assert_eq!(old.rewrite, None);
        assert_eq!(old.protocol, None);
        assert!(!rule_has_stage(&old));
        let mut staged = rule("example.com");
        staged.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "/old".to_string(),
            replace: "/new".to_string(),
        });
        staged.protocol = Some("spotify:".to_string());
        let text = serde_json::to_string(&staged).unwrap();
        assert!(text.contains("\"rewrite\""), "{text}");
        assert!(text.contains("\"protocol\":\"spotify:\""), "{text}");
        let loaded: Rule = serde_json::from_str(&text).unwrap();
        assert_eq!(loaded, staged);
        // Этапа нет — прежний вид файла не меняется.
        assert!(!serde_json::to_string(&old).unwrap().contains("rewrite"));
    }

    #[test]
    fn stage_after_rule_once_by_original_host_no_reroute() {
        use crate::url_rewrite::StageOutcome;
        // Spotify: правило выбрано по исходному https-хосту, этап даёт
        // протокольный адрес; тот же вызов повторно не маршрутизируется.
        let mut spotify = rule("open.spotify.com");
        spotify.target = String::new();
        spotify.protocol = Some("spotify:".to_string());
        spotify.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "https://open.spotify.com/".to_string(),
            replace: "spotify:".to_string(),
        });
        let rules = [spotify];
        let url = "https://open.spotify.com/track/7?si=x";
        let hit = best_rule_for_url(url, &rules).unwrap();
        assert_eq!(
            stage_for_rule(url, hit.rule),
            StageOutcome::Protocol {
                url: "spotify:track/7?si=x".to_string(),
                occurrences: 1,
            }
        );
        // Пинг-понг хозяев: этап A один раз ведёт на B-хост; резолвер
        // результата выбрал бы B — доказательство, что без повторного
        // вызова в маршруте (лимит одно применение) цепочка не идёт.
        let mut a = rule("example.com");
        a.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "example.com".to_string(),
            replace: "other.example".to_string(),
        });
        let mut b = rule("other.example");
        b.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "other.example".to_string(),
            replace: "example.com".to_string(),
        });
        let pair = [a, b];
        let url = "https://example.com/x";
        let hit = best_rule_for_url(url, &pair).unwrap();
        let staged = stage_for_rule(url, hit.rule);
        assert_eq!(
            staged,
            StageOutcome::Http {
                url: "https://other.example/x".to_string(),
                occurrences: 1,
            }
        );
        assert_eq!(
            best_rule_for_url("https://other.example/x", &pair)
                .unwrap()
                .rule
                .pattern,
            "other.example",
            "результат резолвился бы в B при повторной маршрутизации — этап её не делает"
        );
        // Явный запрет: «Не открывать» этап не несёт никогда.
        let mut nothing = rule("example.com");
        nothing.action = RuleAction::DoNothing;
        nothing.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "/old".to_string(),
            replace: "/new".to_string(),
        });
        assert_eq!(
            stage_for_rule("https://example.com/old", &nothing),
            StageOutcome::NoStage
        );
        assert!(
            rule_has_stage(&nothing),
            "сохранённый этап у запрета виден тестеру"
        );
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
    fn check_explains_winner_and_loser_axes() {
        let rules = [
            rule("*.com"),
            rule("youtube.com"),
            rule("=ru.youtube.com"),
            rule("example.org"),
        ];
        let check = check_url_source("https://ru.youtube.com/watch", &rules, None);
        assert!(!check.resolution.is_tie());
        assert_eq!(
            check.resolution.winner_rule().unwrap().pattern,
            "=ru.youtube.com"
        );
        let verdicts: Vec<RuleVerdict> = check.explanations.iter().map(|e| e.verdict).collect();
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
        assert_eq!(check.explanations[0].lost_by, Some(PriorityAxis::Class));
        assert_eq!(check.explanations[1].lost_by, Some(PriorityAxis::Class));
        assert_eq!(check.explanations[2].lost_by, None);
        // Приоритет победителя читается по-человечески.
        let priority = check.explanations[2].priority.as_ref().unwrap();
        assert_eq!(priority.kind, PatternKind::Exact);
        assert_eq!(priority.labels, 3);
        assert!(priority.exact_host);
        assert!(!priority.source_specific);
        assert_eq!(priority.port, None);
        assert_eq!(priority.path, None);
    }

    #[test]
    fn check_reports_port_and_path_misses() {
        let rules = [rule("example.org:3000/docs/*"), rule("example.org/docs/*")];
        let by_port = check_url_source("https://example.org/docs/a", &rules, None);
        assert_eq!(
            by_port.resolution.winner_rule().unwrap().pattern,
            "example.org/docs/*"
        );
        assert_eq!(by_port.explanations[0].verdict, RuleVerdict::PortMismatch);
        let by_path = check_url_source("https://example.org:3000/other", &rules, None);
        assert!(matches!(by_path.resolution, RuleResolution::None));
        assert_eq!(by_path.explanations[0].verdict, RuleVerdict::PathMismatch);
        assert_eq!(by_path.explanations[1].verdict, RuleVerdict::PathMismatch);
        // Порт и путь видны в приоритете разобранного шаблона.
        let priority = by_path.explanations[0].priority.as_ref().unwrap();
        assert_eq!(priority.port.as_deref(), Some("3000"));
        assert_eq!(priority.path.as_deref(), Some("/docs/*"));
    }

    #[test]
    fn check_reports_disabled_source_and_invalid() {
        let mut disabled = rule("=youtube.com");
        disabled.enabled = false;
        let sourced = rule_from("youtube.com", Some("mail.exe"));
        let rules = [disabled, sourced, rule("not a host"), rule("youtube.com")];
        // Неизвестный источник: источниковое не участвует, общее выигрывает;
        // выключенное точное и непарсимое объяснены своими причинами.
        let check = check_url_source("https://youtube.com/", &rules, None);
        let verdicts: Vec<RuleVerdict> = check.explanations.iter().map(|e| e.verdict).collect();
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
            check.explanations[1].source_condition.as_deref(),
            Some("mail.exe")
        );
        // Выключенное правило приоритет для показа всё равно несёт.
        assert_eq!(
            check.explanations[0].priority.as_ref().unwrap().kind,
            PatternKind::Exact
        );
        // Свой источник: источниковое правило побеждает общее тем же шаблоном
        // (ранг источника выше — не ничья).
        let with_source =
            check_url_source("https://youtube.com/", &rules, Some(r"c:\tools\mail.exe"));
        assert!(!with_source.resolution.is_tie());
        assert_eq!(
            with_source
                .resolution
                .winner_rule()
                .unwrap()
                .source_exe
                .as_deref(),
            Some("mail.exe")
        );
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
    fn check_marks_tie_representatives_and_same_target_order() {
        let mut first = rule("youtube.com");
        first.target = "first".to_string();
        let mut second = rule("*.youtube.com");
        second.target = "second".to_string();
        let rules = [first, second];
        let check = check_url_source("https://youtube.com/watch", &rules, None);
        // Равный ранг, разные цели — ничья #12: оба представителя Tied,
        // прежний победитель по порядку — первый (для выключенной настройки).
        assert!(check.resolution.is_tie());
        let tied: Vec<&str> = check
            .resolution
            .tied_rules()
            .iter()
            .map(|hit| hit.rule.target.as_str())
            .collect();
        assert_eq!(tied, ["first", "second"]);
        assert_eq!(check.resolution.winner_rule().unwrap().target, "first");
        assert_eq!(check.explanations[0].verdict, RuleVerdict::Tied);
        assert_eq!(check.explanations[1].verdict, RuleVerdict::Tied);
        assert_eq!(
            best_rule_for_url("https://youtube.com/watch", &rules)
                .unwrap()
                .rule
                .target,
            "first"
        );
        // Равный ранг, одна цель — не ничья: первый Winner, дубль Matched/Order.
        let mut dup_first = rule("youtube.com");
        dup_first.target = "same".to_string();
        let mut dup_second = rule("*.youtube.com");
        dup_second.target = "same".to_string();
        let dups = [dup_first, dup_second];
        let check = check_url_source("https://youtube.com/watch", &dups, None);
        assert!(!check.resolution.is_tie());
        assert_eq!(check.explanations[0].verdict, RuleVerdict::Winner);
        assert_eq!(check.explanations[1].verdict, RuleVerdict::Matched);
        assert_eq!(check.explanations[1].lost_by, Some(PriorityAxis::Order));
    }

    #[test]
    fn check_tie_after_source_and_port_axes() {
        // Совместный кейс: порт+путь у всех равны, источник поднимает два
        // правила над общим; два источниковых с разными целями — ничья.
        let mut generic = rule("example.org:3000/docs/*");
        generic.target = "generic".to_string();
        let mut sourced1 = rule_from("example.org:3000/docs/*", Some("mail.exe"));
        sourced1.target = "sourced1".to_string();
        let mut sourced2 = rule_from("example.org:3000/docs/*", Some("mail.exe"));
        sourced2.target = "sourced2".to_string();
        let rules = [generic, sourced1, sourced2];
        let check = check_url_source(
            "https://example.org:3000/docs/a",
            &rules,
            Some(r"c:\tools\mail.exe"),
        );
        assert!(check.resolution.is_tie());
        let tied: Vec<&str> = check
            .resolution
            .tied_rules()
            .iter()
            .map(|hit| hit.rule.target.as_str())
            .collect();
        assert_eq!(tied, ["sourced1", "sourced2"]);
        let verdicts: Vec<RuleVerdict> = check.explanations.iter().map(|e| e.verdict).collect();
        assert_eq!(
            verdicts,
            [RuleVerdict::Matched, RuleVerdict::Tied, RuleVerdict::Tied]
        );
        // Общее правило уступило высшему рангу по оси источника.
        assert_eq!(check.explanations[0].lost_by, Some(PriorityAxis::Source));
        // Без источника те же правила: источниковые не участвуют, ничьей нет.
        let anonymous = check_url_source("https://example.org:3000/docs/a", &rules, None);
        assert!(!anonymous.resolution.is_tie());
        assert_eq!(
            anonymous.resolution.winner_rule().unwrap().target,
            "generic"
        );
        assert_eq!(
            anonymous.explanations[1].verdict,
            RuleVerdict::SourceMismatch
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

    fn rule_to(pattern: &str, target: &str) -> Rule {
        let mut r = rule(pattern);
        r.target = target.to_string();
        r
    }

    #[test]
    fn resolution_ties_equal_rank_distinct_targets_in_list_order() {
        // Разная запись одного домена (`example.com` и `*.example.com`) —
        // один ранг; разные цели — ничья, первый прежний победитель.
        let rules = [
            rule_to("example.com", "first"),
            rule_to("*.example.com", "second"),
        ];
        let resolution = resolution_for_url_source("https://example.com/page", &rules, None);
        assert!(resolution.is_tie());
        assert_eq!(resolution.winner_rule().unwrap().target, "first");
        let tied: Vec<&str> = resolution
            .tied_rules()
            .iter()
            .map(|hit| hit.rule.target.as_str())
            .collect();
        assert_eq!(tied, ["first", "second"]);
        // Прежняя точка входа семантику не меняет: первый по порядку.
        assert_eq!(
            best_rule_for_url("https://example.com/page", &rules)
                .unwrap()
                .rule
                .target,
            "first"
        );
        // Ранги представителей равны (общий расчёт один на всех).
        let ranked = ranked_rules_for_url_source("https://example.com/page", &rules, None);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].rank, ranked[1].rank);
        assert_eq!((ranked[0].index, ranked[1].index), (0, 1));
    }

    #[test]
    fn resolution_dedupes_same_target_and_profile_only() {
        let profile = |name: &str| ProfileRef {
            profile: name.to_string(),
            container: None,
        };
        // Тот же браузер и профиль у двух равных правил — один вариант.
        let mut first = rule_to("example.com", "same");
        first.profile = Some(profile("Profile 1"));
        let mut second = rule_to("*.example.com", "same");
        second.profile = Some(profile("Profile 1"));
        second.action = RuleAction::ShowPicker;
        let rules = [first, second];
        let resolution = resolution_for_url_source("https://example.com/", &rules, None);
        assert!(!resolution.is_tie(), "дубль цели ничьей не даёт");
        assert_eq!(resolution.winner_rule().unwrap().target, "same");
        assert_eq!(
            ranked_rules_for_url_source("https://example.com/", &rules, None).len(),
            2
        );
        // Тот же браузер, другой профиль — уже разные цели.
        let mut other_profile = rule_to("example.com", "same");
        other_profile.profile = Some(profile("Profile 2"));
        let rules = [rules[0].clone(), other_profile];
        let resolution = resolution_for_url_source("https://example.com/", &rules, None);
        assert!(resolution.is_tie());
        assert_eq!(resolution.tied_rules().len(), 2);
        // Контейнер тоже различает цели.
        let mut with_container = rules[0].clone();
        with_container.profile = Some(ProfileRef {
            profile: "Profile 1".to_string(),
            container: Some("2".to_string()),
        });
        let rules = [rules[0].clone(), with_container];
        assert!(resolution_for_url_source("https://example.com/", &rules, None).is_tie());
    }

    #[test]
    fn resolution_higher_specificity_wins_over_later_equal_group() {
        // Точный хост позже домена, но классом выше: ничьей нет.
        let rules = [
            rule_to("example.com", "domain"),
            rule_to("=example.com", "exact"),
        ];
        let resolution = resolution_for_url_source("https://example.com/", &rules, None);
        assert!(!resolution.is_tie());
        assert_eq!(resolution.winner_rule().unwrap().target, "exact");
        // Порт конкретнее голого домена на том же адресе.
        let rules = [
            rule_to("example.com", "bare"),
            rule_to("example.com:8443", "ported"),
        ];
        let resolution = resolution_for_url_source("https://example.com:8443/x", &rules, None);
        assert_eq!(resolution.winner_rule().unwrap().target, "ported");
        // Два портовых с разными целями на своём порту — ничья.
        let rules = [
            rule_to("example.com:8443", "one"),
            rule_to("*.example.com:8443", "two"),
        ];
        assert!(resolution_for_url_source("https://example.com:8443/x", &rules, None).is_tie());
        assert!(
            resolution_for_url_source("https://example.com:9999/x", &rules, None)
                .winner_rule()
                .is_none()
        );
    }

    #[test]
    fn resolution_source_specificity_breaks_then_ties_at_equal_source() {
        let generic = rule_to("example.com", "generic");
        let mut specific = rule_from("example.com", Some(r"c:\tools\mail.exe"));
        specific.target = "specific".to_string();
        let rules = [generic.clone(), specific.clone()];
        // Совпавший источник старше общего при равном URL — не ничья.
        let resolution =
            resolution_for_url_source("https://example.com/", &rules, Some(r"c:\tools\mail.exe"));
        assert!(!resolution.is_tie());
        assert_eq!(resolution.winner_rule().unwrap().target, "specific");
        // Чужой источник: источниковое исключено, общее одно.
        let resolution =
            resolution_for_url_source("https://example.com/", &rules, Some(r"c:\tools\chat.exe"));
        assert_eq!(resolution.winner_rule().unwrap().target, "generic");
        // Два источниковых правила одного источника и URL — ничья.
        let mut second_specific = specific.clone();
        second_specific.target = "specific-two".to_string();
        let rules = [specific, second_specific];
        let resolution =
            resolution_for_url_source("https://example.com/", &rules, Some(r"c:\tools\mail.exe"));
        assert!(resolution.is_tie());
        assert_eq!(resolution.winner_rule().unwrap().target, "specific");
    }

    #[test]
    fn ranked_rules_sort_by_rank_then_index_and_skip_ineligible() {
        let mut disabled = rule_to("=example.com", "disabled-exact");
        disabled.enabled = false;
        let rules = [
            rule_to("example.com", "domain-first"),
            disabled,
            rule_to("not a host", "invalid"),
            rule_to("*.com", "zone"),
            rule_to("*.example.com", "domain-second"),
        ];
        let ranked = ranked_rules_for_url_source("https://example.com/", &rules, None);
        let targets: Vec<&str> = ranked
            .iter()
            .map(|entry| entry.rule.target.as_str())
            .collect();
        // Доменная пара (равный ранг, по индексу), затем зона классом ниже;
        // выключенный exact и неразбираемый шаблон не участвуют.
        assert_eq!(targets, ["domain-first", "domain-second", "zone"]);
        assert_eq!(ranked[0].rank.class, 2);
        assert_eq!(ranked[2].rank.class, 1);
        assert!(ranked[0].rank > ranked[2].rank);
        assert_eq!(ranked[1].index, 4);
    }
}
