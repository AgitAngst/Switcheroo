//! Правила «сайт → браузер»: чистый матчер без окна и реестра.
//!
//! Семантика (решение владельца 10.12.2026, отчёт §12): шаблон нормализуется
//! (нижний регистр, порт и завершающая точка отбрасываются); голый шаблон из
//! двух и больше меток и `*.<суффикс из 2+ меток>` — домен (хост и все
//! поддомены); `*.<одна метка>` — зона (любой хост с этим окончанием);
//! `=<хост>` — точный хост без поддоменов. Побеждает класс
//! exact>domain>zone, затем большее число меток, при равенстве — точное
//! совпадение хоста, затем правило с условием по исходному приложению
//! (совпавшее условие конкретнее общего правила), при полном равенстве —
//! более раннее правило в списке; выключенные не участвуют. Правило с
//! условием по источнику при неизвестном или несовпавшем источнике не
//! участвует вовсе (см. [`best_rule_for_source`]).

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

/// Разобранный шаблон: точный хост (префикс `=`), домен (хост и поддомены)
/// или зона (одна метка после `*.`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Exact { host: String, labels: usize },
    Domain { suffix: String, labels: usize },
    Zone { suffix: String },
}

impl Pattern {
    /// Число меток суффикса — вторая ось приоритета после класса шаблона.
    fn labels(&self) -> usize {
        match self {
            Pattern::Exact { labels, .. } | Pattern::Domain { labels, .. } => *labels,
            Pattern::Zone { .. } => 1,
        }
    }

    /// Класс шаблона — главная ось приоритета: exact > domain > zone.
    fn rank(&self) -> u8 {
        match self {
            Pattern::Exact { .. } => 2,
            Pattern::Domain { .. } => 1,
            Pattern::Zone { .. } => 0,
        }
    }

    fn suffix(&self) -> &str {
        match self {
            Pattern::Exact { host, .. } => host,
            Pattern::Domain { suffix, .. } | Pattern::Zone { suffix } => suffix,
        }
    }
}

/// Подсказка интерпретации под полем шаблона в диалоге правила.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hint {
    ExactHost,
    DomainAllSubdomains,
    Zone(String),
}

pub fn hint(pattern: &Pattern) -> Hint {
    match pattern {
        Pattern::Exact { .. } => Hint::ExactHost,
        Pattern::Domain { .. } => Hint::DomainAllSubdomains,
        Pattern::Zone { suffix } => Hint::Zone(suffix.clone()),
    }
}

/// Нормализованный вид шаблона для хранения и показа: нижний регистр, без порта
/// и завершающих точек; звёздочка-префикс сохраняется как введена (после нормализации).
pub fn normalize_pattern_text(raw: &str) -> String {
    let mut p = raw.trim().to_lowercase();
    if let Some(at) = p.find(':') {
        p.truncate(at);
    }
    while p.ends_with('.') {
        p.pop();
    }
    p
}

fn labels_valid(labels: &[&str]) -> bool {
    !labels.is_empty()
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        })
}

/// Разобрать шаблон пользователя; ошибки — для строк под полем.
pub fn classify(raw: &str) -> Result<Pattern, PatternError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PatternError::Empty);
    }
    if trimmed.chars().any(|c| c.is_whitespace())
        || trimmed.contains("://")
        || trimmed.contains('/')
    {
        return Err(PatternError::Invalid);
    }
    let p = normalize_pattern_text(trimmed);
    if p.is_empty() || p.starts_with('.') {
        return Err(PatternError::Invalid);
    }
    // Точный хост: одиночный ведущий `=` (`=ru.youtube.com`); `=` в любом
    // другом месте (середина, второй `=` после префикса) недопустим.
    if let Some(host) = p.strip_prefix('=') {
        if host.is_empty() || host.starts_with('.') || host.contains('=') || host.contains('*') {
            return Err(PatternError::Invalid);
        }
        let labels: Vec<&str> = host.split('.').collect();
        if !labels_valid(&labels) {
            return Err(PatternError::Invalid);
        }
        return Ok(Pattern::Exact {
            labels: labels.len(),
            host: host.to_string(),
        });
    }
    if p.contains('=') {
        return Err(PatternError::Invalid);
    }
    let (wildcard, suffix) = if let Some(rest) = p.strip_prefix("*.") {
        if rest.contains('*') {
            return Err(PatternError::Invalid);
        }
        (true, rest.to_string())
    } else if p.contains('*') {
        return Err(PatternError::Invalid);
    } else {
        (false, p.clone())
    };
    let labels: Vec<&str> = suffix.split('.').collect();
    if !labels_valid(&labels) {
        return Err(PatternError::Invalid);
    }
    if wildcard {
        if labels.len() == 1 {
            return Ok(Pattern::Zone { suffix });
        }
        return Ok(Pattern::Domain {
            labels: labels.len(),
            suffix,
        });
    }
    if labels.len() == 1 {
        return Err(PatternError::Invalid);
    }
    Ok(Pattern::Domain {
        labels: labels.len(),
        suffix,
    })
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

/// Совпадение одного шаблона с хостом:
/// (класс exact>domain>zone, метки, точно ли хост равен суффиксу).
fn score(host: &str, pattern: &Pattern) -> Option<(u8, usize, bool)> {
    let suffix = pattern.suffix();
    match pattern {
        Pattern::Exact { .. } => {
            if host == suffix {
                Some((pattern.rank(), pattern.labels(), true))
            } else {
                None
            }
        }
        Pattern::Domain { .. } => {
            if host == suffix {
                Some((pattern.rank(), pattern.labels(), true))
            } else if host.ends_with(&format!(".{suffix}")) {
                Some((pattern.rank(), pattern.labels(), false))
            } else {
                None
            }
        }
        Pattern::Zone { .. } => {
            if host.ends_with(&format!(".{suffix}")) {
                Some((pattern.rank(), 1, false))
            } else {
                None
            }
        }
    }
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
/// Сравнение шаблонов — семантическое ([`classify`]): регистр, порт и
/// завершающая точка нормализуются им же, `*.youtube.com` равен голому
/// `youtube.com`, а `=youtube.com` — нет. Профиль и источник входят в
/// идентичность правила — как в `config::upsert_rule`: тот же шаблон с другим
/// профилем или другим источником дублем не считается (такие правила могут
/// сосуществовать и разрешаются приоритетом источника, см. модуль).
/// Редактирование самого себя (`exclude` — индекс редактируемого) дублем не
/// является.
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

/// Лучшее включённое правило для хоста без известного источника: правила с
/// условием по исходному приложению не участвуют (неизвестный источник с
/// условием не совпадает), остальные — прежняя семантика целиком.
/// Оценка совпадения шаблона плюс тай-брейк источника: класс, метки, точный
/// хост, условие по источнику задано (совпавшее).
type RuleScore = (u8, usize, bool, bool);

#[allow(dead_code)] // прежний вход; живой путь — `best_rule_for_source`
pub fn best_rule<'a>(host: &str, rules: &'a [Rule]) -> Option<Match<'a>> {
    best_rule_for_source(host, rules, None)
}

/// Лучшее включённое правило для хоста при известном источнике
/// (`source_exe` — нормализованный exe переднего окна при входе; `None` —
/// источник неизвестен). Порядок: класс exact>domain>zone, затем больше
/// меток, затем точный хост, затем совпавшее условие по источнику сильнее
/// общего правила без условия, затем раньше в списке. Правило с условием,
/// не совпавшим с источником (или источник неизвестен), пропускается.
pub fn best_rule_for_source<'a>(
    host: &str,
    rules: &'a [Rule],
    source_exe: Option<&str>,
) -> Option<Match<'a>> {
    let mut best: Option<(RuleScore, &Rule)> = None;
    for rule in rules {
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
        let Some((rank, labels, exact)) = score(host, &pattern) else {
            continue;
        };
        let found = (rank, labels, exact, rule_source.is_some());
        let replace = match best {
            None => true,
            Some((current, _)) => found > current,
        };
        if replace {
            best = Some((found, rule));
        }
    }
    best.map(|(_, rule)| Match { rule })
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

    fn rule_from(pattern: &str, source: Option<&str>) -> Rule {
        let mut r = rule(pattern);
        r.source_exe = source.map(str::to_string);
        r
    }

    fn best<'a>(host: &str, rules: &'a [Rule]) -> Option<&'a str> {
        best_rule(host, rules).map(|m| m.rule.pattern.as_str())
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
        assert_eq!(
            classify("youtube.com:8443").unwrap(),
            classify("youtube.com").unwrap()
        );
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
            "youtube.com/path",
            ".youtube.com",
            "youtube..com",
            "*youtube.com",
            "*.*.com",
            "you*.com",
            "com",
            "*.",
            "youtube.com:bad/x",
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
        assert_eq!(classify("=RU.YouTube.COM:8443.").unwrap(), parsed);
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
            "=*.youtube.com",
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
        // Тот же домен в другой записи и с портом — дубль; себя пропускаем.
        assert_eq!(
            find_duplicate_rule(&rules, None, &bare, None, None),
            Some(0)
        );
        assert_eq!(
            find_duplicate_rule(&rules, Some(0), &bare, None, None),
            None
        );
        let with_port = classify("YOUTUBE.COM:8443").unwrap();
        assert_eq!(
            find_duplicate_rule(&rules, None, &with_port, None, None),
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
    fn source_exe_defaults_none_in_old_json_and_roundtrips() {
        // Прежние правила без поля читаются как «любое приложение».
        let old: Rule = serde_json::from_str(
            r#"{"pattern":"example.com","target":"c:\\x\\a.exe","enabled":true}"#,
        )
        .unwrap();
        assert_eq!(old.source_exe, None);
        assert!(best_rule("example.com", &[]).is_none());
        // None не пишется в JSON — прежний формат не меняется.
        assert!(
            !serde_json::to_string(&rule("example.com"))
                .unwrap()
                .contains("source_exe")
        );
        // Заданное условие пишется и читается обратно.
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
    fn source_specific_beats_generic_at_equal_pattern() {
        // Общее правило раньше в списке, источниковое позже с тем же шаблоном:
        // совпавшее условие сильнее только как тай-брейк равного шаблона.
        let mut generic = rule("youtube.com");
        generic.target = "generic".to_string();
        let mut specific = rule_from("youtube.com", Some("mail.exe"));
        specific.target = "specific".to_string();
        let rules = [generic.clone(), specific.clone()];
        let hit =
            best_rule_for_source("www.youtube.com", &rules, Some(r"c:\tools\mail.exe")).unwrap();
        assert_eq!(hit.rule.target, "specific");
        // И наоборот: правило источника раньше — оно же и побеждает.
        let rules = [specific, generic];
        let hit =
            best_rule_for_source("www.youtube.com", &rules, Some(r"c:\tools\mail.exe")).unwrap();
        assert_eq!(hit.rule.target, "specific");
    }

    #[test]
    fn source_mismatch_and_unknown_fall_back_to_generic() {
        let mut specific = rule_from("youtube.com", Some(r"c:\tools\mail.exe"));
        specific.target = "specific".to_string();
        let mut generic = rule("youtube.com");
        generic.target = "generic".to_string();
        let rules = [specific, generic];
        // Чужой источник — источниковое правило пропущено, общее работает.
        let hit = best_rule_for_source("youtube.com", &rules, Some(r"c:\tools\chat.exe")).unwrap();
        assert_eq!(hit.rule.target, "generic");
        // Неизвестный источник — то же (`best_rule` без источника).
        let hit = best_rule("youtube.com", &rules).unwrap();
        assert_eq!(hit.rule.target, "generic");
        // Только источниковое правило при неизвестном источнике — нет совпадения.
        let only = [rule_from("youtube.com", Some("mail.exe"))];
        assert!(best_rule("youtube.com", &only).is_none());
        assert_eq!(
            best_rule_for_source("youtube.com", &only, Some(r"d:\x\other.exe"))
                .map(|m| m.rule.pattern.as_str()),
            None
        );
    }

    #[test]
    fn source_is_only_tiebreak_after_pattern_specificity() {
        // Общий домен (2 метки) сильнее зонального правила источника (1 метка):
        // условие не перебивает класс/метки шаблона.
        let mut zone = rule_from("*.com", Some("mail.exe"));
        zone.target = "zone".to_string();
        let mut domain = rule("youtube.com");
        domain.target = "domain".to_string();
        let rules = [zone, domain];
        let hit =
            best_rule_for_source("www.youtube.com", &rules, Some(r"c:\tools\mail.exe")).unwrap();
        assert_eq!(hit.rule.target, "domain");
    }

    #[test]
    fn duplicate_rule_source_is_part_of_identity() {
        let rules = [
            rule("youtube.com"),
            rule_from("youtube.com", Some(r"c:\tools\mail.exe")),
        ];
        let pattern = classify("youtube.com").unwrap();
        // Без условия дубль — только общее правило.
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, None, None),
            Some(0)
        );
        // То же условие (нормализовано: регистр/слэши) — дубль источникового.
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, None, Some("C:/Tools/MAIL.EXE")),
            Some(1)
        );
        // Другое условие дублем не является: правила сосуществуют.
        assert_eq!(
            find_duplicate_rule(&rules, None, &pattern, None, Some(r"c:\tools\chat.exe")),
            None
        );
    }
}
