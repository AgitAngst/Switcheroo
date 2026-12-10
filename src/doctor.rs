//! `--doctor` — диагностика одной строкой на факт, без окна.
//!
//! Печатает версию, путь exe, путь settings.json (тот же [`crate::config::settings_path`])
//! и существует ли он, разбирается ли файл (только вид ошибки — без содержимого),
//! статус регистрации (ProgId-команда и совпадение её пути с текущим exe,
//! ProgId из UserChoice для http/https только чтением), число найденных браузеров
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

/// Всё, что нужно отчёту; собирается живым кодом в [`run`], в тестах — вручную.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorInput {
    pub version: String,
    pub exe_path: String,
    pub config_path: Option<String>,
    pub config_exists: bool,
    pub config_status: ConfigStatus,
    /// ProgId `SwitcherooURL\shell\open\command` нашлась в реестре.
    pub progid_command_present: bool,
    /// Её exe после раскрытия переменных совпадает с текущим exe.
    pub progid_matches_exe: bool,
    /// UserChoice ProgId для http (только чтение; свой компьютер пользователя).
    pub userchoice_http: Option<String>,
    /// UserChoice ProgId для https (только чтение).
    pub userchoice_https: Option<String>,
    /// Сколько браузеров нашёл реестр (без имён и путей).
    pub browsers_found: usize,
    /// Правил в настройках.
    pub rules_count: usize,
    /// Своих записей браузеров в настройках.
    pub custom_count: usize,
    /// Записей настроек профилей (по браузеру) в настройках.
    pub profiles_count: usize,
}

/// Совпадает ли exe из команды ProgId с путём текущего exe (с раскрытием `%VAR%`).
pub fn progid_matches_exe(command: &str, exe: &str, env: &BTreeMap<String, String>) -> bool {
    let Some(parsed) = parse_command(command) else {
        return false;
    };
    normalize_exe(&expand_env(&parsed.exe, env)) == normalize_exe(exe)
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
    lines.push(if !input.progid_command_present {
        "registration: progid-command (missing)".to_string()
    } else if input.progid_matches_exe {
        "registration: progid-command present, matches exe: yes".to_string()
    } else {
        "registration: progid-command present, matches exe: no".to_string()
    });
    lines.push(format!(
        "userchoice-http: {}",
        input.userchoice_http.as_deref().unwrap_or("(none)")
    ));
    lines.push(format!(
        "userchoice-https: {}",
        input.userchoice_https.as_deref().unwrap_or("(none)")
    ));
    lines.push(format!("browsers-found: {}", input.browsers_found));
    lines.push(format!("rules: {}", input.rules_count));
    lines.push(format!("custom: {}", input.custom_count));
    lines.push(format!("profiles: {}", input.profiles_count));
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
        None => (None, false, ConfigStatus::Unavailable, (0, 0, 0)),
        Some(path) => {
            let display = path.to_string_lossy().into_owned();
            match std::fs::read_to_string(&path) {
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    (Some(display), false, ConfigStatus::Missing, (0, 0, 0))
                }
                Err(err) => (
                    Some(display),
                    path.is_file(),
                    ConfigStatus::Error(format!("io: {:?}", err.kind())),
                    (0, 0, 0),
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
                        ),
                    ),
                    Err(err) => (
                        Some(display),
                        true,
                        ConfigStatus::Error(json_error_kind(&err)),
                        (0, 0, 0),
                    ),
                },
            }
        }
    };

    let progid_command = crate::registry::progid_open_command();
    let progid_matches = progid_command.as_deref().is_some_and(|command| {
        progid_matches_exe(command, &exe_path, &crate::browsers::current_env())
    });

    let input = DoctorInput {
        version: env!("CARGO_PKG_VERSION").to_string(),
        exe_path,
        config_path,
        config_exists,
        config_status,
        progid_command_present: progid_command.is_some(),
        progid_matches_exe: progid_matches,
        userchoice_http: crate::registry::userchoice_progid("http"),
        userchoice_https: crate::registry::userchoice_progid("https"),
        browsers_found: crate::registry::discover().len(),
        rules_count: counts.0,
        custom_count: counts.1,
        profiles_count: counts.2,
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
            progid_command_present: true,
            progid_matches_exe: true,
            userchoice_http: Some("SwitcherooURL".to_string()),
            userchoice_https: Some("SwitcherooURL".to_string()),
            browsers_found: 3,
            rules_count: 2,
            custom_count: 1,
            profiles_count: 4,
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
            "profiles: 4",
        );
        assert_eq!(build_report(&input), expected);
        assert_eq!(exit_code(&input), ExitCode::SUCCESS);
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
        input.progid_command_present = false;
        input.progid_matches_exe = false;
        assert!(
            build_report(&input).contains("registration: progid-command (missing)"),
            "{}",
            build_report(&input)
        );
        input.progid_command_present = true;
        assert!(
            build_report(&input).contains("registration: progid-command present, matches exe: no"),
            "{}",
            build_report(&input)
        );
    }

    #[test]
    fn userchoice_none_printed_plainly() {
        let mut input = sample_input();
        input.userchoice_http = None;
        input.userchoice_https = None;
        let report = build_report(&input);
        assert!(report.contains("userchoice-http: (none)"), "{report}");
        assert!(report.contains("userchoice-https: (none)"), "{report}");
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
