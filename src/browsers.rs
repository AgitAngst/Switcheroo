//! Ядро без окна: разбор данных реестра и запуск выбранного браузера.
//!
//! Всё здесь — чистые функции поверх строк из реестра: живой реестр читает
//! только `registry.rs`, а разбор команд, сборка списка и подстановка ссылки
//! проверяются обычными тестами на выдуманных данных.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::process::{Child, Command};

/// Одна запись `Clients\StartMenuInternet` как её прочитал реестр: имя ключа,
/// кандидаты отображаемого имени и две команды запуска на выбор.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    /// Имя подключа записи (последний сегмент пути ключа).
    pub key_name: String,
    /// Значение (Default) самой записи, если есть.
    pub default_name: Option<String>,
    /// `Capabilities\ApplicationName`, если есть.
    pub app_name: Option<String>,
    /// `shell\open\command` записи: обычно голый exe без ссылки.
    pub smi_command: Option<String>,
    /// `HKCR\<ProgId>\shell\open\command`: с браузерными флагами и `%1`.
    pub progid_command: Option<String>,
}

/// Браузер после разбора: что показать и чем запускать.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Browser {
    pub name: String,
    /// Путь к exe (переменные окружения раскрыты).
    pub exe: String,
    /// Аргументы шаблона (переменные раскрыты, `%1` ещё на месте).
    pub arg_template: Vec<String>,
    /// Совпадает с браузером по умолчанию из `UserChoice`.
    pub is_default: bool,
    /// Файл exe существует на диске.
    pub exists: bool,
}

/// Разобранная команда запуска из реестра.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    pub exe: String,
    pub args: Vec<String>,
}

/// Программы выбора браузера, а не сами браузеры: по имени exe (без `.exe`,
/// в нижнем регистре). Сюда входит и сам Switcheroo.
const CHOOSER_STEMS: [&str; 3] = ["switcheroo", "browserchooser", "browserpicker"];

/// Нормализация пути exe для сравнений: без кавычек и пробелов по краям,
/// разделители одинаковые, регистр нижний (пути Windows нечувствительны).
pub fn normalize_exe(exe: &str) -> String {
    exe.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .to_lowercase()
}

/// Имя файла exe без расширения и каталога, в нижнем регистре.
fn exe_stem(exe: &str) -> String {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    match file.rsplit_once('.') {
        Some((stem, _ext)) if !stem.is_empty() => stem.to_lowercase(),
        _ => file.to_lowercase(),
    }
}

/// Токены командной строки с учётом двойных кавычек: кавычки снимаются,
/// `\"` внутри кавычек — литеральная кавычка.
fn tokenize(rest: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut in_quotes = false;
    let mut started = false;
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            '\\' if in_quotes && chars.peek() == Some(&'"') => {
                token.push(chars.next().unwrap_or('"'));
            }
            c if c.is_whitespace() && !in_quotes => {
                if started {
                    tokens.push(std::mem::take(&mut token));
                    started = false;
                }
            }
            c => {
                token.push(c);
                started = true;
            }
        }
    }
    if started {
        tokens.push(token);
    }
    tokens
}

/// Разобрать команду запуска из реестра в exe и аргументы.
///
/// Exe в кавычках (путь с пробелами) берётся до закрывающей кавычки; exe без
/// кавычек — до конца `.exe` в пути (путь тоже может быть с пробелами);
/// иначе первый токен.
pub fn parse_command(command: &str) -> Option<ParsedCommand> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(quoted) = trimmed.strip_prefix('"') {
        let end = quoted.find('"')?;
        let exe = &quoted[..end];
        if exe.is_empty() {
            return None;
        }
        let args = tokenize(&quoted[end + 1..]);
        return Some(ParsedCommand {
            exe: exe.to_owned(),
            args,
        });
    }
    let lower = trimmed.to_lowercase();
    if let Some(pos) = lower.find(".exe") {
        let exe_end = pos + ".exe".len();
        let exe = &trimmed[..exe_end];
        let args = tokenize(&trimmed[exe_end..]);
        return Some(ParsedCommand {
            exe: exe.to_owned(),
            args,
        });
    }
    let mut tokens = tokenize(trimmed).into_iter();
    let exe = tokens.next()?;
    if exe.is_empty() {
        return None;
    }
    Some(ParsedCommand {
        exe,
        args: tokens.collect(),
    })
}

/// Раскрыть `%VAR%` в строке по карте окружения. Неизвестная переменная
/// остаётся как есть (в частности, `%1` этим не трогается).
pub fn expand_env(text: &str, env: &BTreeMap<String, String>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(rel) = chars[i + 1..].iter().position(|&c| c == '%') {
                let name: String = chars[i + 1..=i + rel].iter().collect();
                let value = env
                    .get(&name)
                    .or_else(|| env.get(&name.to_uppercase()))
                    .or_else(|| {
                        env.iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case(&name))
                            .map(|(_, v)| v)
                    });
                if let Some(value) = value {
                    out.push_str(value);
                    i += rel + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Окружение текущего процесса как карта для [`expand_env`].
pub fn current_env() -> BTreeMap<String, String> {
    std::env::vars().collect()
}

/// Подставить ссылку в шаблон аргументов: в первый аргумент с `%1` (или `%s`)
/// вместо плейсхолдера, иначе ссылка последним аргументом.
pub fn launch_args(template: &[String], url: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(template.len() + 1);
    let mut replaced = false;
    for arg in template {
        if !replaced && arg.contains("%1") {
            out.push(arg.replace("%1", url));
            replaced = true;
        } else if !replaced && arg.contains("%s") {
            out.push(arg.replace("%s", url));
            replaced = true;
        } else {
            out.push(arg.clone());
        }
    }
    if !replaced {
        out.push(url.to_owned());
    }
    out
}

/// Собрать список браузеров из сырых записей реестра.
///
/// Правила: шаблон из ProgId предпочтительнее шаблона StartMenuInternet;
/// дубли по нормализованному exe сливаются (шаблон ProgId при этом не
/// теряется); Switcheroo и известные чужие программы выбора исключены;
/// сортировка — браузер по умолчанию первым, дальше по имени без регистра.
pub fn build_browsers(
    raw: Vec<RawEntry>,
    default_exes: &HashSet<String>,
    self_exe: Option<&str>,
    env: &BTreeMap<String, String>,
    exists: &dyn Fn(&str) -> bool,
) -> Vec<Browser> {
    let self_norm = self_exe.map(normalize_exe);
    let mut browsers: Vec<Browser> = Vec::new();
    let mut from_progid: Vec<bool> = Vec::new();
    let mut index_by_exe: HashMap<String, usize> = HashMap::new();

    for entry in raw {
        let (parsed, progid_template) =
            match entry.progid_command.as_deref().and_then(parse_command) {
                Some(parsed) => (parsed, true),
                None => match entry.smi_command.as_deref().and_then(parse_command) {
                    Some(parsed) => (parsed, false),
                    None => continue,
                },
            };
        let exe = expand_env(&parsed.exe, env);
        let norm = normalize_exe(&exe);
        if norm.is_empty() || CHOOSER_STEMS.contains(&exe_stem(&exe).as_str()) {
            continue;
        }
        if self_norm.as_deref() == Some(norm.as_str()) {
            continue;
        }
        let arg_template: Vec<String> = parsed.args.iter().map(|a| expand_env(a, env)).collect();

        if let Some(&idx) = index_by_exe.get(&norm) {
            // Дубликат: голый шаблон StartMenuInternet не должен затирать
            // богатый шаблон ProgId, пришедший позже.
            if progid_template && !from_progid[idx] {
                browsers[idx].arg_template = arg_template;
                from_progid[idx] = true;
            }
            continue;
        }

        let name = [
            entry.default_name.as_deref(),
            entry.app_name.as_deref(),
            Some(entry.key_name.as_str()),
        ]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| exe_stem(&exe));

        index_by_exe.insert(norm.clone(), browsers.len());
        from_progid.push(progid_template);
        browsers.push(Browser {
            is_default: default_exes.contains(&norm),
            exists: exists(&exe),
            name,
            exe,
            arg_template,
        });
    }

    browsers.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| normalize_exe(&a.exe).cmp(&normalize_exe(&b.exe)))
    });
    browsers
}

/// Запустить браузер с подставленной ссылкой. Возвращает ребёнка процесса;
/// ронять его не нужно — браузер живёт своей жизнью.
pub fn launch(
    browser: &Browser,
    url: &str,
    env: &BTreeMap<String, String>,
) -> std::io::Result<Child> {
    let exe = expand_env(&browser.exe, env);
    let template: Vec<String> = browser
        .arg_template
        .iter()
        .map(|a| expand_env(a, env))
        .collect();
    Command::new(exe).args(launch_args(&template, url)).spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn raw(key: &str, smi: Option<&str>, progid: Option<&str>) -> RawEntry {
        RawEntry {
            key_name: key.to_string(),
            default_name: None,
            app_name: None,
            smi_command: smi.map(ToOwned::to_owned),
            progid_command: progid.map(ToOwned::to_owned),
        }
    }

    #[test]
    fn quoted_exe_with_spaces_and_placeholder() {
        let parsed =
            parse_command(r#""C:\Program Files\Example\example.exe" --single-argument %1"#)
                .unwrap();
        assert_eq!(parsed.exe, r"C:\Program Files\Example\example.exe");
        assert_eq!(parsed.args, ["--single-argument", "%1"]);
    }

    #[test]
    fn unquoted_exe_with_spaces_but_no_args() {
        let parsed = parse_command(r"C:\Program Files\Example IE\iexplore.exe").unwrap();
        assert_eq!(parsed.exe, r"C:\Program Files\Example IE\iexplore.exe");
        assert!(parsed.args.is_empty());
    }

    #[test]
    fn unquoted_exe_with_flags_and_quoted_placeholder() {
        let parsed = parse_command(r#"C:\Tools\ex.exe -osint -url "%1""#).unwrap();
        assert_eq!(parsed.exe, r"C:\Tools\ex.exe");
        assert_eq!(parsed.args, ["-osint", "-url", "%1"]);
    }

    #[test]
    fn empty_command_is_none() {
        assert_eq!(parse_command(""), None);
        assert_eq!(parse_command("   "), None);
        assert_eq!(parse_command("\"\""), None);
    }

    #[test]
    fn env_vars_expand_and_unknown_stay() {
        let env = env(&[("ProgramFiles", r"C:\PF")]);
        assert_eq!(
            expand_env(r"%ProgramFiles%\Example\ex.exe", &env),
            r"C:\PF\Example\ex.exe"
        );
        assert_eq!(expand_env("%1 %UNKNOWN%", &env), "%1 %UNKNOWN%");
    }

    #[test]
    fn placeholder_inside_token_is_replaced() {
        let args = launch_args(&["--url=%1".to_string()], "https://example.com/");
        assert_eq!(args, ["--url=https://example.com/"]);
    }

    #[test]
    fn no_placeholder_appends_url_last() {
        let args = launch_args(&["--single-argument".to_string()], "https://example.com/");
        assert_eq!(args, ["--single-argument", "https://example.com/"]);
    }

    #[test]
    fn only_first_placeholder_argument_is_replaced() {
        let args = launch_args(
            &["%s".to_string(), "%s".to_string()],
            "https://example.com/",
        );
        assert_eq!(args, ["https://example.com/", "%s"]);
    }

    #[test]
    fn build_prefers_progid_template() {
        let browsers = build_browsers(
            vec![raw(
                "Example",
                Some(r#""C:\Example\ex.exe""#),
                Some(r#""C:\Example\ex.exe" --single-argument %1"#),
            )],
            &HashSet::new(),
            None,
            &BTreeMap::new(),
            &|_| true,
        );
        assert_eq!(browsers.len(), 1);
        assert_eq!(browsers[0].arg_template, ["--single-argument", "%1"]);
    }

    #[test]
    fn build_deduplicates_same_exe_and_keeps_progid_template() {
        let browsers = build_browsers(
            vec![
                raw("ExampleHKCU", Some(r#""C:\Example\ex.exe""#), None),
                raw(
                    "ExampleHKLM",
                    Some(r#""c:\example\EX.EXE""#),
                    Some(r#""C:\Example\ex.exe" --flag %1"#),
                ),
            ],
            &HashSet::new(),
            None,
            &BTreeMap::new(),
            &|_| true,
        );
        assert_eq!(browsers.len(), 1);
        assert_eq!(browsers[0].arg_template, ["--flag", "%1"]);
    }

    #[test]
    fn build_excludes_self_and_known_choosers() {
        let browsers = build_browsers(
            vec![
                raw("Mine", Some(r#""C:\Tools\switcheroo.exe" %1"#), None),
                raw("Other", Some(r#""C:\Tools\BrowserPicker.exe" "%1""#), None),
                raw("Chooser", Some(r#""C:\Tools\browserchooser.exe""#), None),
                raw("Real", Some(r#""C:\Tools\real.exe""#), None),
                raw("SelfPath", Some(r#""C:\Elsewhere\othername.exe""#), None),
            ],
            &HashSet::new(),
            Some(r"C:\Elsewhere\othername.exe"),
            &BTreeMap::new(),
            &|_| true,
        );
        let names: Vec<&str> = browsers.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Real"]);
    }

    #[test]
    fn build_sorts_default_first_then_by_name() {
        let mut entries = vec![
            raw("Bravo", Some(r#""C:\X\bravo.exe""#), None),
            raw("Alpha", Some(r#""C:\X\alpha.exe""#), None),
            raw("Charlie", Some(r#""C:\X\charlie.exe""#), None),
        ];
        entries[2].default_name = Some("Charlie".to_string());
        let defaults: HashSet<String> = [normalize_exe(r"C:\X\charlie.exe")].into_iter().collect();
        let browsers = build_browsers(entries, &defaults, None, &BTreeMap::new(), &|_| true);
        let names: Vec<&str> = browsers.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Charlie", "Alpha", "Bravo"]);
        assert!(browsers[0].is_default);
    }

    #[test]
    fn build_name_fallback_chain() {
        let mut with_app = raw("KeyName", Some(r#""C:\X\one.exe""#), None);
        with_app.app_name = Some("App Name".to_string());
        let plain = raw("KeyOnly", Some(r#""C:\X\two.exe""#), None);
        let browsers = build_browsers(
            vec![with_app, plain],
            &HashSet::new(),
            None,
            &BTreeMap::new(),
            &|_| true,
        );
        let names: Vec<&str> = browsers.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["App Name", "KeyOnly"]);
    }

    #[test]
    fn build_skips_unparseable_and_marks_missing() {
        let browsers = build_browsers(
            vec![
                raw("Broken", None, None),
                raw("Missing", Some(r#""C:\X\gone.exe""#), None),
                raw("Present", Some(r#""C:\X\here.exe""#), None),
            ],
            &HashSet::new(),
            None,
            &BTreeMap::new(),
            &|exe| exe.contains("here"),
        );
        assert_eq!(browsers.len(), 2);
        let missing = browsers.iter().find(|b| b.name == "Missing").unwrap();
        assert!(!missing.exists);
    }

    #[test]
    fn build_expands_env_in_exe_and_args() {
        let browsers = build_browsers(
            vec![raw(
                "Example",
                None,
                Some(r#""%ProgramFiles%\Example\ex.exe" --home=%LOCALAPPDATA% %1"#),
            )],
            &HashSet::new(),
            None,
            &env(&[
                ("ProgramFiles", r"C:\PF"),
                ("LOCALAPPDATA", r"C:\Users\X\AppData\Local"),
            ]),
            &|_| true,
        );
        assert_eq!(browsers[0].exe, r"C:\PF\Example\ex.exe");
        assert_eq!(
            browsers[0].arg_template[0],
            r"--home=C:\Users\X\AppData\Local"
        );
    }
}
