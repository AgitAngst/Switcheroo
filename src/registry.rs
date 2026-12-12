//! Чтение реестра Windows и регистрация Switcheroo обработчиком http/https.
//!
//! Чтение: `Clients\StartMenuInternet` из HKCU/HKLM (оба вида — обычный и
//! WOW6432Node), команды ProgId из HKCR, браузер по умолчанию из `UserChoice`
//! (только чтение: `UserChoice` программа не пишет никогда).
//!
//! Регистрация (`--register`) пишет только HKCU — админ не нужен:
//! ProgId `SwitcherooURL`, `Software\Switcheroo\Capabilities` с
//! `URLAssociations` для http/https и запись в `RegisteredApplications`.
//! Образец — регистрация Browser Chooser на этой же машине.

use crate::browsers::{Browser, RawEntry};
use std::collections::HashSet;
use std::path::Path;

// Константы регистрации живые только в Windows-части ниже; под Linux их
// используют заглушки-пустышки, поэтому allow — точечно здесь, не на весь крейт.
#[allow(dead_code)]
pub const PROG_ID: &str = "SwitcherooURL";
#[allow(dead_code)]
const APP_NAME: &str = "Switcheroo";
#[allow(dead_code)]
const APP_DESCRIPTION: &str = "Browser chooser: pick which browser opens every link";
#[allow(dead_code)]
const CAPABILITIES_PATH: &str = "Software\\Switcheroo\\Capabilities";

/// Итог чтения одного значения реестра для диагностики: значение есть,
/// его нет (ключа/значения не существует) или прочитать не удалось.
/// «Нет» и «неизвестно» не смешиваются: первое — факт отсутствия,
/// второе — сбой чтения (доступ, битый вид), о нём честно говорим «неизвестно».
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadResult<T> {
    /// Значение прочитано.
    Value(T),
    /// Ключа или значения нет.
    Absent,
    /// Прочитать не удалось (ошибка, отличная от «не найдено»).
    Unknown,
}

/// Найти установленные браузеры: сырые записи реестра в чистую сборку списка.
pub fn discover() -> Vec<Browser> {
    let raw = read_raw_entries();
    let defaults = default_exes();
    let self_exe = std::env::current_exe().ok();
    let self_str;
    let self_ref = match &self_exe {
        Some(path) => {
            self_str = path.to_string_lossy().into_owned();
            Some(self_str.as_str())
        }
        None => None,
    };
    crate::browsers::build_browsers(
        raw,
        &defaults,
        self_ref,
        &crate::browsers::current_env(),
        &|exe| Path::new(exe).is_file(),
    )
}

#[cfg(windows)]
mod imp {
    use super::{APP_DESCRIPTION, APP_NAME, CAPABILITIES_PATH, PROG_ID};
    use crate::browsers::{RawEntry, current_env, expand_env, normalize_exe, parse_command};
    use std::collections::HashSet;
    use std::path::Path;
    use winreg::RegKey;
    use winreg::enums::{
        HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE,
    };

    fn default_value(key: &RegKey) -> Option<String> {
        key.get_value::<String, _>("").ok()
    }

    fn string_value(key: &RegKey, name: &str) -> Option<String> {
        key.get_value::<String, _>(name)
            .ok()
            .filter(|s| !s.trim().is_empty())
    }

    fn progid_command(progid: &str) -> Option<String> {
        // HKCR видит слитые HKCU+HKLM 64-битного вида; ProgId только
        // 32-битного браузера пробуем ещё явным путём WOW6432Node\Classes.
        let classes = RegKey::predef(HKEY_CLASSES_ROOT);
        if let Ok(key) = classes.open_subkey(format!("{progid}\\shell\\open\\command")) {
            return default_value(&key);
        }
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let root = RegKey::predef(hive);
            if let Ok(key) = root.open_subkey(format!(
                "Software\\WOW6432Node\\Classes\\{progid}\\shell\\open\\command"
            )) {
                return default_value(&key);
            }
        }
        None
    }

    pub(super) fn read_raw_entries() -> Vec<RawEntry> {
        let roots: Vec<(RegKey, &str)> = vec![
            (
                RegKey::predef(HKEY_CURRENT_USER),
                "Software\\Clients\\StartMenuInternet",
            ),
            (
                RegKey::predef(HKEY_LOCAL_MACHINE),
                "Software\\Clients\\StartMenuInternet",
            ),
            (
                RegKey::predef(HKEY_CURRENT_USER),
                "Software\\WOW6432Node\\Clients\\StartMenuInternet",
            ),
            (
                RegKey::predef(HKEY_LOCAL_MACHINE),
                "Software\\WOW6432Node\\Clients\\StartMenuInternet",
            ),
        ];
        let mut entries = Vec::new();
        for (hive, root_path) in &roots {
            let root = match hive.open_subkey(root_path) {
                Ok(key) => key,
                Err(_) => continue,
            };
            for key_name in root.enum_keys().flatten() {
                let Ok(key) = root.open_subkey(&key_name) else {
                    continue;
                };
                let smi_command = key
                    .open_subkey("shell\\open\\command")
                    .ok()
                    .and_then(|k| default_value(&k));
                let capabilities = key.open_subkey("Capabilities").ok();
                let app_name = capabilities
                    .as_ref()
                    .and_then(|c| string_value(c, "ApplicationName"));
                let progid = capabilities
                    .as_ref()
                    .and_then(|c| c.open_subkey("URLAssociations").ok())
                    .and_then(|assoc| {
                        string_value(&assoc, "http").or_else(|| string_value(&assoc, "https"))
                    });
                entries.push(RawEntry {
                    key_name: key_name.clone(),
                    default_name: string_value(&key, ""),
                    app_name,
                    progid_command: progid.as_deref().and_then(progid_command),
                    smi_command,
                });
            }
        }
        entries
    }

    pub(super) fn default_exes() -> HashSet<String> {
        let mut out = HashSet::new();
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for scheme in ["http", "https"] {
            let path = format!(
                "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\{scheme}\\UserChoice"
            );
            let Some(progid) = hkcu
                .open_subkey(&path)
                .ok()
                .and_then(|k| string_value(&k, "ProgId"))
            else {
                continue;
            };
            if let Some(command) = progid_command(&progid)
                && let Some(parsed) = parse_command(&command)
            {
                // Сравниваем с уже раскрытым exe списка: %VAR% в команде
                // ProgId иначе не совпадёт с развёрнутым путём браузера.
                let exe = expand_env(&parsed.exe, &current_env());
                out.insert(normalize_exe(&exe));
            }
        }
        out
    }

    fn set(key: &RegKey, name: &str, value: &str) -> Result<(), String> {
        key.set_value(name, &value).map_err(|e| e.to_string())
    }

    fn create(parent: &RegKey, path: &str) -> Result<RegKey, String> {
        parent
            .create_subkey(path)
            .map(|(key, _disposition)| key)
            .map_err(|e| e.to_string())
    }

    fn is_not_found(err: &std::io::Error) -> bool {
        err.kind() == std::io::ErrorKind::NotFound
    }

    /// Команда ProgId Switcheroo с различением «нет ключа» и «не прочиталось»:
    /// HKCR, затем явный WOW6432Node, как в `progid_command` выше.
    pub(super) fn progid_command_read() -> super::ReadResult<String> {
        use super::ReadResult;
        let mut unknown = false;
        let classes = RegKey::predef(HKEY_CLASSES_ROOT);
        match classes.open_subkey(format!("{PROG_ID}\\shell\\open\\command")) {
            Ok(key) => match key.get_value::<String, _>("") {
                Ok(value) => return ReadResult::Value(value),
                Err(err) => {
                    if !is_not_found(&err) {
                        unknown = true;
                    }
                }
            },
            Err(err) => {
                if !is_not_found(&err) {
                    unknown = true;
                }
            }
        }
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let root = RegKey::predef(hive);
            match root.open_subkey(format!(
                "Software\\WOW6432Node\\Classes\\{PROG_ID}\\shell\\open\\command"
            )) {
                Ok(key) => match key.get_value::<String, _>("") {
                    Ok(value) => return ReadResult::Value(value),
                    Err(err) => {
                        if !is_not_found(&err) {
                            unknown = true;
                        }
                    }
                },
                Err(err) => {
                    if !is_not_found(&err) {
                        unknown = true;
                    }
                }
            }
        }
        if unknown {
            ReadResult::Unknown
        } else {
            ReadResult::Absent
        }
    }

    /// ProgId из `UserChoice` схемы с различением «не назначен» и «неизвестно»;
    /// только чтение, `UserChoice` нигде не пишется.
    pub(super) fn userchoice_read(scheme: &str) -> super::ReadResult<String> {
        use super::ReadResult;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let path = format!(
            "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\{scheme}\\UserChoice"
        );
        let key = match hkcu.open_subkey(&path) {
            Ok(key) => key,
            Err(err) if is_not_found(&err) => return ReadResult::Absent,
            Err(_) => return ReadResult::Unknown,
        };
        match key.get_value::<String, _>("ProgId") {
            Ok(value) if !value.trim().is_empty() => ReadResult::Value(value),
            Ok(_) => ReadResult::Absent,
            Err(err) if is_not_found(&err) => ReadResult::Absent,
            Err(_) => ReadResult::Unknown,
        }
    }

    pub(super) fn register(exe: &Path) -> Result<(), String> {
        let exe_str = exe.to_string_lossy();
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);

        let progid = create(&hkcu, &format!("Software\\Classes\\{PROG_ID}"))?;
        set(&progid, "", APP_NAME)?;
        set(&progid, "FriendlyTypeName", APP_NAME)?;
        set(&progid, "URL Protocol", "")?;
        let icon = create(&progid, "DefaultIcon")?;
        set(&icon, "", &format!("{exe_str},0"))?;
        let command = create(&progid, "shell\\open\\command")?;
        set(&command, "", &format!("\"{exe_str}\" \"%1\""))?;

        let capabilities = create(&hkcu, CAPABILITIES_PATH)?;
        set(&capabilities, "ApplicationName", APP_NAME)?;
        set(&capabilities, "ApplicationDescription", APP_DESCRIPTION)?;
        set(&capabilities, "ApplicationIcon", &format!("{exe_str},0"))?;
        let start_menu = create(&capabilities, "StartMenu")?;
        set(&start_menu, "StartMenuInternet", APP_NAME)?;
        let associations = create(&capabilities, "URLAssociations")?;
        set(&associations, "http", PROG_ID)?;
        set(&associations, "https", PROG_ID)?;

        // Запись StartMenuInternet — как у BrowserPicker/BrowserChooser на этой
        // машине: без неё запись может не попасть в список выбора Параметров.
        // В собственном списке Switcheroo не появляется (исключение по exe).
        let smi = create(&hkcu, "Software\\Clients\\StartMenuInternet\\Switcheroo")?;
        set(&smi, "", APP_NAME)?;
        let smi_icon = create(&smi, "DefaultIcon")?;
        set(&smi_icon, "", &format!("{exe_str},0"))?;
        let install_info = create(&smi, "InstallInfo")?;
        install_info
            .set_value("IconsVisible", &1u32)
            .map_err(|e| e.to_string())?;
        let smi_shell = create(&smi, "shell")?;
        set(&smi_shell, "", "open")?;
        let smi_command = create(&smi_shell, "open\\command")?;
        set(&smi_command, "", &format!("\"{exe_str}\""))?;

        let registered = create(&hkcu, "Software\\RegisteredApplications")?;
        set(&registered, APP_NAME, CAPABILITIES_PATH)
    }

    /// Удалить дерево подключей `name` у открытого с записью родителя
    /// (пишутся только свои ключи; чужие не трогаем — путь задаёт вызывающий).
    /// Нет ключа — успех (снятие идемпотентно).
    fn delete_tree(parent: &RegKey, name: &str) -> Result<(), String> {
        if parent.open_subkey(name).is_err() {
            return Ok(());
        }
        parent.delete_subkey_all(name).map_err(|e| e.to_string())
    }

    fn remove_tree(hkcu: &RegKey, path: &str) -> Result<(), String> {
        let (parent_path, leaf) = path
            .rsplit_once('\\')
            .ok_or_else(|| "bad path".to_string())?;
        let parent = hkcu
            .open_subkey_with_flags(parent_path, KEY_READ | KEY_WRITE)
            .map_err(|e| e.to_string())?;
        delete_tree(&parent, leaf)
    }

    /// Удалить значение, если оно есть: чтение упало (значения нет) — успех,
    /// ошибка удаления — наверх. Чтение/удаление замыканиями, чтобы правило
    /// покрыл юнит-тест без живого реестра.
    fn remove_value_if_present<T>(
        read: impl FnOnce() -> Result<T, ()>,
        delete: impl FnOnce(T) -> Result<(), String>,
    ) -> Result<(), String> {
        match read() {
            Ok(value) => delete(value),
            Err(()) => Ok(()),
        }
    }

    pub(super) fn unregister() -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        remove_tree(&hkcu, &format!("Software\\Classes\\{PROG_ID}"))?;
        remove_tree(&hkcu, "Software\\Switcheroo")?;
        remove_tree(&hkcu, "Software\\Clients\\StartMenuInternet\\Switcheroo")?;
        // KEY_READ обязателен: без него guard-чтение значения на KEY_WRITE-хэндле
        // падает, и удаление молча пропускалось (находка судьи M1).
        if let Ok(registered) =
            hkcu.open_subkey_with_flags("Software\\RegisteredApplications", KEY_READ | KEY_WRITE)
        {
            remove_value_if_present(
                || registered.get_value::<String, _>(APP_NAME).map_err(|_| ()),
                |_| registered.delete_value(APP_NAME).map_err(|e| e.to_string()),
            )?;
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::remove_value_if_present;
        use std::cell::Cell;

        #[test]
        fn present_value_is_deleted() {
            let deleted = Cell::new(false);
            let result = remove_value_if_present(
                || Ok::<_, ()>("Software\\Switcheroo\\Capabilities"),
                |value| {
                    assert_eq!(value, "Software\\Switcheroo\\Capabilities");
                    deleted.set(true);
                    Ok(())
                },
            );
            assert!(result.is_ok());
            assert!(deleted.get());
        }

        #[test]
        fn absent_value_is_ok_and_delete_not_called() {
            let deleted = Cell::new(false);
            let result = remove_value_if_present(
                || Err::<String, _>(()),
                |_| {
                    deleted.set(true);
                    Ok(())
                },
            );
            assert!(result.is_ok());
            assert!(!deleted.get());
        }

        #[test]
        fn delete_error_propagates() {
            let result =
                remove_value_if_present(|| Ok::<_, ()>("x"), |_| Err("access denied".to_string()));
            assert_eq!(result, Err("access denied".to_string()));
        }
    }
}

#[cfg(windows)]
pub fn read_raw_entries() -> Vec<RawEntry> {
    imp::read_raw_entries()
}

#[cfg(not(windows))]
pub fn read_raw_entries() -> Vec<RawEntry> {
    Vec::new()
}

#[cfg(windows)]
pub fn default_exes() -> HashSet<String> {
    imp::default_exes()
}

#[cfg(not(windows))]
pub fn default_exes() -> HashSet<String> {
    HashSet::new()
}

/// Команда ProgId Switcheroo для диагностики: «нет» отдельно от «неизвестно».
#[cfg(windows)]
pub fn progid_command_read() -> ReadResult<String> {
    imp::progid_command_read()
}

#[cfg(not(windows))]
pub fn progid_command_read() -> ReadResult<String> {
    ReadResult::Unknown
}

/// ProgId из `UserChoice` схемы для диагностики: «не назначен» отдельно от
/// «неизвестно»; только чтение.
#[cfg(windows)]
pub fn userchoice_read(scheme: &str) -> ReadResult<String> {
    imp::userchoice_read(scheme)
}

#[cfg(not(windows))]
pub fn userchoice_read(_scheme: &str) -> ReadResult<String> {
    ReadResult::Unknown
}

/// Зарегистрировать Switcheroo обработчиком http/https для этого пользователя.
pub fn register(exe: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::register(exe)
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        Err("registration is only available on Windows".to_string())
    }
}

/// Снять регистрацию: удалить только собственные ключи в HKCU.
pub fn unregister() -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::unregister()
    }
    #[cfg(not(windows))]
    {
        Err("registration is only available on Windows".to_string())
    }
}
