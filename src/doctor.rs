//! `--doctor` — диагностика одной строкой на факт, без окна.
//!
//! Печатает версию, путь exe, путь settings.json (тот же [`crate::config::settings_path`])
//! и существует ли он, разбирается ли файл (только вид ошибки — без содержимого),
//! статус регистрации (ProgId-команда и совпадение её пути с текущим exe,
//! ProgId из UserChoice для http/https только чтением; «нет» отдельно от
//! «неизвестно»), число найденных браузеров
//! и счётчики правил/своих записей/профилей из настроек. Имена и пути браузеров
//! и содержимое настроек не печатаются. Код выхода 1 — только при ошибке
//! чтения/разбора settings.json; нет файла — нормальный первый запуск, код 0.
//!
//! Сборка отчёта ([`build_report`]) — чистая функция поверх переданных значений:
//! живые окружение и реестр читает только [`run`], тесты реестр не трогают.

use crate::browsers::{expand_env, normalize_exe, parse_command};
use crate::config::Settings;
use std::collections::BTreeMap;
use std::process::ExitCode;

/// Исход чтения settings.json для отчёта: содержимое наружу не уходит.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigStatus {
    /// Файла нет (путь известен, файла не существует).
    Missing,
    /// Файл прочитан и разобран.
    Ok,
    /// Путь определить не удалось (нет ни LOCALAPPDATA, ни текущего exe).
    Unavailable,
    /// Файл есть, но не читается/не разбирается; строка — только вид ошибки.
    Error(String),
}

/// Регистрация текущего exe обработчиком http/https (ProgId-команда).
/// «Не зарегистрирован» отдельно от «неизвестно»: первое — ключа нет,
/// второе — прочитать не удалось или путь текущего exe недоступен.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistrationStatus {
    /// Команда ProgId указывает на текущий exe.
    CurrentExe,
    /// Команда есть, но указывает на другой exe (раскрытый из команды путь;
    /// неразобранную команду кладут как есть).
    OtherExe(String),
    /// Команды нет.
    NotRegistered,
    /// Прочитать не удалось.
    Unknown,
}

/// Выбор браузера по умолчанию для одной схемы (UserChoice, только чтение).
/// «Не назначен» отдельно от «неизвестно» — как у регистрации.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultChoiceStatus {
    /// Назначен Switcheroo.
    Switcheroo,
    /// Назначен другой ProgId (значение как в реестре).
    Other(String),
    /// UserChoice нет: браузер по умолчанию для схемы не назначен.
    NotAssigned,
    /// Прочитать не удалось.
    Unknown,
}

/// Системная диагностика одной картинкой: регистрация текущего exe и выбор
/// http/https раздельно — та же классификация у `--doctor` и под группой
/// «Системные настройки» окна настроек (см. `collect_system_diagnostics`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemDiagnostics {
    pub registration: RegistrationStatus,
    pub http: DefaultChoiceStatus,
    pub https: DefaultChoiceStatus,
}

/// Всё, что нужно отчёту; собирается живым кодом в [`run`], в тестах — вручную.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorInput {
    pub version: String,
    pub exe_path: String,
    pub config_path: Option<String>,
    pub config_exists: bool,
    pub config_status: ConfigStatus,
    /// Системная часть: регистрация exe и выбор http/https.
    pub system: SystemDiagnostics,
    /// Сколько браузеров нашёл реестр (без имён и путей).
    pub browsers_found: usize,
    /// Правил в настройках.
    pub rules_count: usize,
    /// Своих записей браузеров в настройках.
    pub custom_count: usize,
    /// Записей настроек профилей (по браузеру) в настройках.
    pub profiles_count: usize,
    /// Включён ли необязательный журнал решений в настройках.
    pub journal_enabled: bool,
    /// Годных записей в файле журнала (содержимое не печатается).
    pub journal_entries: usize,
    /// Размер файлов журнала в байтах (основной + ротированная копия).
    pub journal_bytes: u64,
}

/// Имена наших бинарников: один и тот же код собран под двумя именами
/// (`switcheroo` и алиас `switcheroo-gpui`), поэтому регистрация на соседний
/// файл из того же каталога — это тот же exe, а не «другой».
const OWN_BIN_NAMES: [&str; 2] = ["switcheroo.exe", "switcheroo-gpui.exe"];

/// Совпадает ли exe из команды ProgId с путём текущего exe (с раскрытием `%VAR%`).
pub fn progid_matches_exe(command: &str, exe: &str, env: &BTreeMap<String, String>) -> bool {
    let Some(parsed) = parse_command(command) else {
        return false;
    };
    let registered = normalize_exe(&expand_env(&parsed.exe, env));
    let current = normalize_exe(exe);
    if registered == current {
        return true;
    }
    // Тот же каталог и оба имени — наши бинарники одной сборки.
    let path = std::path::Path::new(&registered);
    let current_path = std::path::Path::new(&current);
    let name = |p: &std::path::Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.to_ascii_lowercase())
    };
    path.parent() == current_path.parent()
        && name(path).is_some_and(|n| OWN_BIN_NAMES.contains(&n.as_str()))
        && name(current_path).is_some_and(|n| OWN_BIN_NAMES.contains(&n.as_str()))
}

/// Классификация регистрации текущего exe по прочитанной команде ProgId.
/// Пустой exe (текущий путь недоступен) и сбой чтения — [`RegistrationStatus::Unknown`];
/// пустая команда — как отсутствие.
pub fn classify_registration(
    read: &crate::registry::ReadResult<String>,
    exe: &str,
    env: &BTreeMap<String, String>,
) -> RegistrationStatus {
    use crate::registry::ReadResult;
    if exe.is_empty() {
        return RegistrationStatus::Unknown;
    }
    match read {
        ReadResult::Unknown => RegistrationStatus::Unknown,
        ReadResult::Absent => RegistrationStatus::NotRegistered,
        ReadResult::Value(command) => {
            let command = command.trim();
            if command.is_empty() {
                return RegistrationStatus::NotRegistered;
            }
            if progid_matches_exe(command, exe, env) {
                RegistrationStatus::CurrentExe
            } else {
                match parse_command(command) {
                    Some(parsed) => RegistrationStatus::OtherExe(expand_env(&parsed.exe, env)),
                    None => RegistrationStatus::OtherExe(command.to_string()),
                }
            }
        }
    }
}

/// Классификация выбора по умолчанию одной схемы по прочитанному ProgId.
/// Сравнение со Switcheroo — без учёта регистра (ProgId регистр не хранит).
pub fn classify_choice(read: &crate::registry::ReadResult<String>) -> DefaultChoiceStatus {
    use crate::registry::ReadResult;
    match read {
        ReadResult::Unknown => DefaultChoiceStatus::Unknown,
        ReadResult::Absent => DefaultChoiceStatus::NotAssigned,
        ReadResult::Value(progid) => {
            if progid.eq_ignore_ascii_case(crate::registry::PROG_ID) {
                DefaultChoiceStatus::Switcheroo
            } else {
                DefaultChoiceStatus::Other(progid.clone())
            }
        }
    }
}

/// Собрать системную диагностику из уже прочитанных значений реестра
/// (чистая функция поверх входных; живой сбор — [`collect_system_diagnostics`]).
pub fn diagnose_system(
    exe: &str,
    env: &BTreeMap<String, String>,
    progid_command: &crate::registry::ReadResult<String>,
    http: &crate::registry::ReadResult<String>,
    https: &crate::registry::ReadResult<String>,
) -> SystemDiagnostics {
    SystemDiagnostics {
        registration: classify_registration(progid_command, exe, env),
        http: classify_choice(http),
        https: classify_choice(https),
    }
}

/// Живая системная диагностика: текущий exe, окружение и реестр только
/// чтением. Зовут `--doctor` и окно настроек; `UserChoice` не пишется никогда.
pub fn collect_system_diagnostics() -> SystemDiagnostics {
    let exe = std::env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    diagnose_system(
        &exe,
        &crate::browsers::current_env(),
        &crate::registry::progid_command_read(),
        &crate::registry::userchoice_read("http"),
        &crate::registry::userchoice_read("https"),
    )
}

/// Отчёт `--doctor`: одна строка на факт, без хвостового перевода строки.
pub fn build_report(input: &DoctorInput) -> String {
    let mut lines: Vec<String> = vec![
        format!("switcheroo {}", input.version),
        format!("exe: {}", input.exe_path),
    ];
    match &input.config_path {
        Some(path) => lines.push(format!(
            "config: {path} ({})",
            if input.config_exists {
                "exists"
            } else {
                "missing"
            }
        )),
        None => lines.push("config: (unavailable)".to_string()),
    }
    lines.push(match &input.config_status {
        ConfigStatus::Missing => "config-status: missing".to_string(),
        ConfigStatus::Ok => "config-status: ok".to_string(),
        ConfigStatus::Unavailable => "config-status: unavailable".to_string(),
        ConfigStatus::Error(kind) => format!("config-status: error ({kind})"),
    });
    lines.push(match &input.system.registration {
        RegistrationStatus::CurrentExe => {
            "registration: progid-command present, matches exe: yes".to_string()
        }
        RegistrationStatus::OtherExe(_) => {
            "registration: progid-command present, matches exe: no".to_string()
        }
        RegistrationStatus::NotRegistered => "registration: progid-command (missing)".to_string(),
        RegistrationStatus::Unknown => "registration: unknown (could not read)".to_string(),
    });
    let choice_line = |scheme: &str, choice: &DefaultChoiceStatus| match choice {
        DefaultChoiceStatus::Switcheroo => {
            format!("userchoice-{scheme}: {}", crate::registry::PROG_ID)
        }
        DefaultChoiceStatus::Other(progid) => format!("userchoice-{scheme}: {progid}"),
        DefaultChoiceStatus::NotAssigned => format!("userchoice-{scheme}: (none)"),
        DefaultChoiceStatus::Unknown => format!("userchoice-{scheme}: (unknown)"),
    };
    lines.push(choice_line("http", &input.system.http));
    lines.push(choice_line("https", &input.system.https));
    lines.push(format!("browsers-found: {}", input.browsers_found));
    lines.push(format!("rules: {}", input.rules_count));
    lines.push(format!("custom: {}", input.custom_count));
    lines.push(format!("profiles: {}", input.profiles_count));
    // Журнал — только счётчики: ни хостов, ни правил из записей наружу нет.
    lines.push(format!(
        "journal: {}",
        if input.journal_enabled { "on" } else { "off" }
    ));
    lines.push(format!("journal-entries: {}", input.journal_entries));
    lines.push(format!("journal-bytes: {}", input.journal_bytes));
    lines.join("\n")
}

/// Код выхода: 1 только когда settings.json не читается/не разбирается.
pub fn exit_code(input: &DoctorInput) -> ExitCode {
    if matches!(input.config_status, ConfigStatus::Error(_)) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Вид ошибки разбора без содержимого файла: категория и позиция, не текст.
fn json_error_kind(err: &serde_json::Error) -> String {
    let kind = if err.is_io() {
        "io"
    } else if err.is_syntax() {
        "syntax"
    } else if err.is_data() {
        "data"
    } else if err.is_eof() {
        "eof"
    } else {
        "unknown"
    };
    if err.line() > 0 {
        format!("json {kind} at line {} column {}", err.line(), err.column())
    } else {
        format!("json {kind}")
    }
}

/// Собрать вход из живого окружения и реестра и напечатать отчёт.
pub fn run() -> ExitCode {
    let exe_path = match std::env::current_exe() {
        Ok(path) => path.to_string_lossy().into_owned(),
        Err(err) => format!("(unavailable: {err})"),
    };

    let (config_path, config_exists, config_status, counts) = match crate::config::settings_path() {
        None => (None, false, ConfigStatus::Unavailable, (0, 0, 0, false)),
        Some(path) => {
            let display = path.to_string_lossy().into_owned();
            match std::fs::read_to_string(&path) {
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => (
                    Some(display),
                    false,
                    ConfigStatus::Missing,
                    (0, 0, 0, false),
                ),
                Err(err) => (
                    Some(display),
                    path.is_file(),
                    ConfigStatus::Error(format!("io: {:?}", err.kind())),
                    (0, 0, 0, false),
                ),
                Ok(text) => match serde_json::from_str::<Settings>(&text) {
                    Ok(settings) => (
                        Some(display),
                        true,
                        ConfigStatus::Ok,
                        (
                            settings.rules.len(),
                            settings.custom.len(),
                            settings.profiles.len(),
                            settings.journal_enabled,
                        ),
                    ),
                    Err(err) => (
                        Some(display),
                        true,
                        ConfigStatus::Error(json_error_kind(&err)),
                        (0, 0, 0, false),
                    ),
                },
            }
        }
    };

    let exe_for_diagnosis = if std::env::current_exe().is_ok() {
        exe_path.clone()
    } else {
        String::new()
    };
    let system = diagnose_system(
        &exe_for_diagnosis,
        &crate::browsers::current_env(),
        &crate::registry::progid_command_read(),
        &crate::registry::userchoice_read("http"),
        &crate::registry::userchoice_read("https"),
    );

    let input = DoctorInput {
        version: env!("CARGO_PKG_VERSION").to_string(),
        exe_path,
        config_path,
        config_exists,
        config_status,
        system,
        browsers_found: crate::registry::discover().len(),
        rules_count: counts.0,
        custom_count: counts.1,
        profiles_count: counts.2,
        journal_enabled: counts.3,
        journal_entries: crate::journal::stats().0,
        journal_bytes: crate::journal::stats().1,
    };
    println!("{}", build_report(&input));
    exit_code(&input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sample_input() -> DoctorInput {
        DoctorInput {
            version: "0.3.8".to_string(),
            exe_path: r"C:\Tools\switcheroo.exe".to_string(),
            config_path: Some(r"C:\Users\user\AppData\Local\Switcheroo\settings.json".to_string()),
            config_exists: true,
            config_status: ConfigStatus::Ok,
            system: SystemDiagnostics {
                registration: RegistrationStatus::CurrentExe,
                http: DefaultChoiceStatus::Switcheroo,
                https: DefaultChoiceStatus::Switcheroo,
            },
            browsers_found: 3,
            rules_count: 2,
            custom_count: 1,
            profiles_count: 4,
            journal_enabled: true,
            journal_entries: 7,
            journal_bytes: 1536,
        }
    }

    #[test]
    fn ok_report_shape_and_exit_zero() {
        let input = sample_input();
        let expected = concat!(
            "switcheroo 0.3.8\n",
            "exe: C:\\Tools\\switcheroo.exe\n",
            "config: C:\\Users\\user\\AppData\\Local\\Switcheroo\\settings.json (exists)\n",
            "config-status: ok\n",
            "registration: progid-command present, matches exe: yes\n",
            "userchoice-http: SwitcherooURL\n",
            "userchoice-https: SwitcherooURL\n",
            "browsers-found: 3\n",
            "rules: 2\n",
            "custom: 1\n",
            "profiles: 4\n",
            "journal: on\n",
            "journal-entries: 7\n",
            "journal-bytes: 1536",
        );
        assert_eq!(build_report(&input), expected);
        assert_eq!(exit_code(&input), ExitCode::SUCCESS);
    }

    #[test]
    fn journal_off_counts_printed_without_contents() {
        let mut input = sample_input();
        input.journal_enabled = false;
        input.journal_entries = 0;
        input.journal_bytes = 0;
        let report = build_report(&input);
        assert!(report.contains("journal: off"), "{report}");
        assert!(report.contains("journal-entries: 0"), "{report}");
        assert!(report.contains("journal-bytes: 0"), "{report}");
        // Счётчики — числа: содержимое записей (хосты/правила) не печатается.
        for banned in ["example.com", "youtube", "\"rule\""] {
            assert!(!report.contains(banned), "{report}");
        }
    }

    #[test]
    fn missing_config_exits_zero() {
        let mut input = sample_input();
        input.config_exists = false;
        input.config_status = ConfigStatus::Missing;
        input.rules_count = 0;
        let report = build_report(&input);
        assert!(report.contains("(missing)"), "{report}");
        assert!(report.contains("config-status: missing"), "{report}");
        assert_eq!(exit_code(&input), ExitCode::SUCCESS);
    }

    #[test]
    fn parse_error_exits_one_with_plain_kind_line() {
        let mut input = sample_input();
        input.config_status = ConfigStatus::Error("json syntax at line 1 column 2".to_string());
        let report = build_report(&input);
        assert!(
            report.contains("config-status: error (json syntax at line 1 column 2)"),
            "{report}"
        );
        assert_eq!(exit_code(&input), ExitCode::from(1));
    }

    #[test]
    fn report_has_no_settings_contents_shape() {
        // Вход чистыми числами и статусами: отчёт не может содержать ни текста
        // настроек, ни имён браузеров — этих полей у входа просто нет.
        let report = build_report(&sample_input());
        for banned in ["browser_order", "\"theme\"", "hidden\""] {
            assert!(!report.contains(banned), "{report}");
        }
    }

    #[test]
    fn progid_missing_and_mismatch_lines() {
        let mut input = sample_input();
        input.system.registration = RegistrationStatus::NotRegistered;
        assert!(
            build_report(&input).contains("registration: progid-command (missing)"),
            "{}",
            build_report(&input)
        );
        input.system.registration =
            RegistrationStatus::OtherExe(r"C:\Other\switcheroo.exe".to_string());
        assert!(
            build_report(&input).contains("registration: progid-command present, matches exe: no"),
            "{}",
            build_report(&input)
        );
        input.system.registration = RegistrationStatus::Unknown;
        assert!(
            build_report(&input).contains("registration: unknown (could not read)"),
            "{}",
            build_report(&input)
        );
    }

    #[test]
    fn userchoice_none_and_unknown_printed_plainly() {
        let mut input = sample_input();
        input.system.http = DefaultChoiceStatus::NotAssigned;
        input.system.https = DefaultChoiceStatus::Unknown;
        let report = build_report(&input);
        assert!(report.contains("userchoice-http: (none)"), "{report}");
        assert!(report.contains("userchoice-https: (unknown)"), "{report}");
    }

    #[test]
    fn classify_registration_separates_current_other_missing_unknown() {
        use crate::registry::ReadResult;
        let env = BTreeMap::new();
        let exe = r"C:\Tools\switcheroo.exe";
        assert_eq!(
            classify_registration(
                &ReadResult::Value(r#""C:\Tools\switcheroo.exe" "%1""#.to_string()),
                exe,
                &env,
            ),
            RegistrationStatus::CurrentExe
        );
        assert_eq!(
            classify_registration(
                &ReadResult::Value(r#""C:\Other\switcheroo.exe" "%1""#.to_string()),
                exe,
                &env,
            ),
            RegistrationStatus::OtherExe(r"C:\Other\switcheroo.exe".to_string())
        );
        assert_eq!(
            classify_registration(&ReadResult::Absent, exe, &env),
            RegistrationStatus::NotRegistered
        );
        assert_eq!(
            classify_registration(&ReadResult::Unknown, exe, &env),
            RegistrationStatus::Unknown
        );
        // Неразобранная команда — другой обработчик как есть; пустой текуший exe —
        // неизвестно (сравнить не с чем), пустая команда — как отсутствие.
        assert_eq!(
            classify_registration(&ReadResult::Value("garbage".to_string()), exe, &env),
            RegistrationStatus::OtherExe("garbage".to_string())
        );
        assert_eq!(
            classify_registration(
                &ReadResult::Value(r#""C:\Tools\switcheroo.exe""#.to_string()),
                "",
                &env,
            ),
            RegistrationStatus::Unknown
        );
        assert_eq!(
            classify_registration(&ReadResult::Value("  ".to_string()), exe, &env),
            RegistrationStatus::NotRegistered
        );
    }

    #[test]
    fn classify_choice_separates_switcheroo_other_unassigned_unknown() {
        use crate::registry::ReadResult;
        assert_eq!(
            classify_choice(&ReadResult::Value("SwitcherooURL".to_string())),
            DefaultChoiceStatus::Switcheroo
        );
        assert_eq!(
            classify_choice(&ReadResult::Value("switcheroourl".to_string())),
            DefaultChoiceStatus::Switcheroo
        );
        assert_eq!(
            classify_choice(&ReadResult::Value("ExampleHTML".to_string())),
            DefaultChoiceStatus::Other("ExampleHTML".to_string())
        );
        assert_eq!(
            classify_choice(&ReadResult::Absent),
            DefaultChoiceStatus::NotAssigned
        );
        assert_eq!(
            classify_choice(&ReadResult::Unknown),
            DefaultChoiceStatus::Unknown
        );
    }

    #[test]
    fn progid_matches_quoted_command_case_insensitive() {
        let env = BTreeMap::new();
        assert!(progid_matches_exe(
            r#""C:\Tools\switcheroo.exe" "%1""#,
            r"c:\tools\Switcheroo.EXE",
            &env,
        ));
        assert!(!progid_matches_exe(
            r#""C:\Other\switcheroo.exe" "%1""#,
            r"C:\Tools\switcheroo.exe",
            &env,
        ));
        assert!(!progid_matches_exe("", r"C:\Tools\switcheroo.exe", &env));
    }

    #[test]
    fn progid_matches_sibling_alias_binary() {
        // Алиас switcheroo-gpui.exe из того же каталога — та же сборка.
        let env = BTreeMap::new();
        assert!(progid_matches_exe(
            r#""C:\Tools\Switcheroo\switcheroo-gpui.exe" "%1""#,
            r"C:\Tools\Switcheroo\switcheroo.exe",
            &env,
        ));
        assert!(progid_matches_exe(
            r#""C:\Tools\Switcheroo\switcheroo.exe" "%1""#,
            r"C:\Tools\Switcheroo\switcheroo-gpui.EXE",
            &env,
        ));
        // Другой каталог или чужое имя — всё равно «другой exe».
        assert!(!progid_matches_exe(
            r#""C:\Elsewhere\switcheroo-gpui.exe" "%1""#,
            r"C:\Tools\Switcheroo\switcheroo.exe",
            &env,
        ));
        assert!(!progid_matches_exe(
            r#""C:\Tools\Switcheroo\other.exe" "%1""#,
            r"C:\Tools\Switcheroo\switcheroo.exe",
            &env,
        ));
    }

    #[test]
    fn progid_matches_expands_env_vars() {
        let mut env = BTreeMap::new();
        env.insert("MYDIR".to_string(), r"C:\Tools".to_string());
        assert!(progid_matches_exe(
            r#""%MYDIR%\switcheroo.exe" "%1""#,
            r"C:\Tools\switcheroo.exe",
            &env,
        ));
        assert!(!progid_matches_exe(
            r#""%MYDIR%\switcheroo.exe" "%1""#,
            r"C:\Elsewhere\switcheroo.exe",
            &env,
        ));
    }
}
