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

pub const PROG_ID: &str = "SwitcherooURL";
const APP_NAME: &str = "Switcheroo";
const APP_DESCRIPTION: &str = "Browser chooser: pick which browser opens every link";
const CAPABILITIES_PATH: &str = "Software\\Switcheroo\\Capabilities";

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
    use crate::browsers::{RawEntry, normalize_exe, parse_command};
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
        let classes = RegKey::predef(HKEY_CLASSES_ROOT);
        let key = classes
            .open_subkey(format!("{progid}\\shell\\open\\command"))
            .ok()?;
        default_value(&key)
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
                out.insert(normalize_exe(&parsed.exe));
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
        let associations = create(&capabilities, "URLAssociations")?;
        set(&associations, "http", PROG_ID)?;
        set(&associations, "https", PROG_ID)?;

        let registered = create(&hkcu, "Software\\RegisteredApplications")?;
        set(&registered, APP_NAME, CAPABILITIES_PATH)
    }

    /// Рекурсивно удалить подключ `name` у открытого родителя (пишутся только
    /// свои ключи; чужие не трогаем — путь задаёт вызывающий).
    fn delete_tree(parent: &RegKey, name: &str) -> Result<(), String> {
        let children: Vec<String> = match parent.open_subkey_with_flags(name, KEY_READ) {
            Ok(child) => child.enum_keys().flatten().collect(),
            Err(_) => return Ok(()),
        };
        let mut first_err: Option<String> = None;
        for child_name in &children {
            let child_parent = parent
                .open_subkey_with_flags(name, KEY_READ)
                .map_err(|e| e.to_string())?;
            if let Err(e) = delete_tree(&child_parent, child_name)
                && first_err.is_none()
            {
                first_err = Some(e);
            }
        }
        match parent.delete_subkey(name) {
            Ok(()) => first_err.map_or(Ok(()), Err),
            Err(e) if first_err.is_some() => Err(first_err.unwrap_or_else(|| e.to_string())),
            Err(e) => Err(e.to_string()),
        }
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

    pub(super) fn unregister() -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        remove_tree(&hkcu, &format!("Software\\Classes\\{PROG_ID}"))?;
        remove_tree(&hkcu, "Software\\Switcheroo")?;
        if let Ok(registered) =
            hkcu.open_subkey_with_flags("Software\\RegisteredApplications", KEY_WRITE)
        {
            // Нет записи — ничего страшного, снятие идемпотентно.
            let _ = registered.delete_value(APP_NAME);
        }
        Ok(())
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
