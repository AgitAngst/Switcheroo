//! Профили браузеров: обнаружение, выборы picker, аргументы запуска.
//!
//! Чистые парсеры (Local State, Preferences, profiles.ini, containers.json)
//! отделены от чтения диска: `discover` только собирает файлы и зовёт их.
//! Семантика сверена с mortenn/BrowserPicker (см. отчёт §14): Chromium —
//! `Local State` info_cache + profiles_order, фолбэк Preferences, Guest/System
//! исключены, ≤1 профиля не показываем; Firefox — profiles.ini, нативный
//! default из Install-секции; контейнеры запускаются трансформом
//! `ext+container:name={Escape(name)}&url={Escape(url)}` (нужно расширение).

use crate::browsers::{Browser, exe_stem, normalize_exe};
use crate::config::{BrowserProfiles, Settings};
use crate::rules::ProfileRef;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Chromium,
    Firefox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredProfile {
    /// Идентичность: папка Chromium (`Profile 1`) или нормализованный абсолютный путь Firefox.
    pub id: String,
    pub name: String,
    /// Значение для запуска: папка Chromium или абсолютный путь Firefox (исходный регистр).
    pub path: String,
    pub native_default: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiscoveredContainer {
    /// userContextId из containers.json; без него — имя.
    pub id: String,
    pub name: String,
    /// Значение `iconColor` из containers.json (имя цвета Firefox), если задано.
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Discovered {
    pub family: Option<Family>,
    /// Профили-строки (Chromium/Firefox только когда их больше одного).
    pub profiles: Vec<DiscoveredProfile>,
    /// Единственный профиль Firefox, когда строк профилей нет (для контейнеров).
    pub single_profile: Option<String>,
    /// Контейнеры по профилю: (идентичность профиля, контейнеры).
    pub containers: Vec<(String, Vec<DiscoveredContainer>)>,
}

impl Discovered {
    pub fn containers_of(&self, profile_id: &str) -> &[DiscoveredContainer] {
        self.containers
            .iter()
            .find(|(id, _)| id == profile_id)
            .map(|(_, list)| list.as_slice())
            .unwrap_or(&[])
    }

    pub fn profile_by_id(&self, id: &str) -> Option<&DiscoveredProfile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn container_by_id(
        &self,
        profile_id: &str,
        container_id: &str,
    ) -> Option<&DiscoveredContainer> {
        self.containers_of(profile_id)
            .iter()
            .find(|c| c.id == container_id)
    }
}

fn normalize_path(s: &str) -> String {
    s.trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Корень семейства по имени exe; возвращает семейство и относительный путь корней.
fn family_root(exe: &str) -> Option<(Family, String, bool)> {
    // (family, относительный путь от LocalAppData/AppData, is_local)
    let lower = normalize_exe(exe);
    let stem = exe_stem(exe);
    if lower.contains("brave-browser-beta") {
        return Some((
            Family::Chromium,
            r"BraveSoftware\Brave-Browser-Beta\User Data".into(),
            true,
        ));
    }
    if lower.contains("brave-browser-nightly") {
        return Some((
            Family::Chromium,
            r"BraveSoftware\Brave-Browser-Nightly\User Data".into(),
            true,
        ));
    }
    match stem.as_str() {
        "chrome" => Some((Family::Chromium, r"Google\Chrome\User Data".into(), true)),
        "msedge" => Some((Family::Chromium, r"Microsoft\Edge\User Data".into(), true)),
        "brave" => Some((
            Family::Chromium,
            r"BraveSoftware\Brave-Browser\User Data".into(),
            true,
        )),
        "vivaldi" => Some((Family::Chromium, r"Vivaldi\User Data".into(), true)),
        "chromium" => Some((Family::Chromium, r"Chromium\User Data".into(), true)),
        "firefox" => Some((Family::Firefox, r"Mozilla\Firefox".into(), false)),
        "waterfox" => Some((Family::Firefox, r"Waterfox\Waterfox".into(), false)),
        "zen" => Some((Family::Firefox, "zen".into(), false)),
        _ => None,
    }
}

/// Страница менеджера профилей браузера (для кнопки «Профили в браузере…»):
/// Chromium-семейству — его страница управления профилями, Firefox-семейству —
/// `about:profiles`. Неизвестный exe — `None` (кнопка не показывается).
pub fn profile_manager_url(exe: &str) -> Option<&'static str> {
    match exe_stem(exe).as_str() {
        "chrome" | "chromium" | "brave" | "vivaldi" => Some("chrome://settings/manageProfile"),
        "msedge" => Some("edge://settings/profiles"),
        "firefox" | "waterfox" | "zen" => Some("about:profiles"),
        _ => None,
    }
}

/// Обнаружить профили и контейнеры одного браузера; всё толерантно к отсутствию.
pub fn discover(browser: &Browser) -> Discovered {
    let Some((family, rel, is_local)) = family_root(&browser.exe) else {
        return Discovered::default();
    };
    let env_name = if is_local { "LOCALAPPDATA" } else { "APPDATA" };
    let Ok(base) = std::env::var(env_name) else {
        return Discovered {
            family: Some(family),
            ..Discovered::default()
        };
    };
    let root = PathBuf::from(base).join(rel);
    match family {
        Family::Chromium => discover_chromium(&root),
        Family::Firefox => {
            let exe_dir = Path::new(&browser.exe)
                .parent()
                .map(|p| normalize_path(&p.display().to_string()))
                .unwrap_or_default();
            discover_firefox(&root, &exe_dir)
        }
    }
}

fn read_capped(path: &Path, cap: u64) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > cap {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Имя из записи Local State: локальное имя, кроме автоматических «Person N» —
/// тогда имя аккаунта (gaia), иначе имя папки.
fn resolve_display_name(entry: &serde_json::Value, dir: &str) -> String {
    let local = entry.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let gaia = entry
        .get("gaia_given_name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            entry
                .get("gaia_name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        });
    if local.is_empty() {
        gaia.map(str::to_string).unwrap_or_else(|| dir.to_string())
    } else if local.starts_with("Person ") {
        gaia.map(str::to_string)
            .unwrap_or_else(|| local.to_string())
    } else {
        local.to_string()
    }
}

/// Чистый разбор Local State: (папка, отображаемое имя) в порядке profiles_order.
pub fn parse_local_state(text: &str, existing_dirs: &HashSet<String>) -> Vec<(String, String)> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(profile) = root.get("profile") else {
        return Vec::new();
    };
    let Some(info_cache) = profile.get("info_cache").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    let excluded = |dir: &str| dir == "Guest Profile" || dir == "System Profile";
    let mut out: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let push = |out: &mut Vec<(String, String)>, seen: &mut HashSet<String>, dir: &str| {
        if excluded(dir) || !existing_dirs.contains(dir) || !seen.insert(dir.to_string()) {
            return;
        }
        let name = resolve_display_name(&info_cache[dir], dir);
        out.push((dir.to_string(), name));
    };
    if let Some(order) = profile.get("profiles_order").and_then(|v| v.as_array()) {
        for item in order.iter().filter_map(|v| v.as_str()) {
            if info_cache.contains_key(item) {
                push(&mut out, &mut seen, item);
            }
        }
    }
    for dir in info_cache.keys() {
        push(&mut out, &mut seen, dir);
    }
    out
}

/// Имя профиля из файла Preferences.
pub fn parse_preferences_name(text: &str) -> Option<String> {
    let root: serde_json::Value = serde_json::from_str(text).ok()?;
    root.get("profile")?
        .get("name")?
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

/// Имя файла фото аккаунта из записи Local State профиля
/// (`info_cache[dir].gaia_picture_file_name`): Chrome пишет туда
/// `Google Profile Picture.png` в папке профиля, Edge —
/// `Edge Profile Picture.png`. Встроенные аватары (`avatar_icon` =
/// `IDR_PROFILE_AVATAR_<index>`, индекс тот же, что `avatar_index` в
/// Preferences) файлов не имеют — они в ресурсах браузера, пути нет.
pub fn gaia_picture_name(local_state_text: &str, dir: &str) -> Option<String> {
    let root: serde_json::Value = serde_json::from_str(local_state_text).ok()?;
    root.get("profile")?
        .get("info_cache")?
        .get(dir)?
        .get("gaia_picture_file_name")?
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

/// Разрешено ли показывать GAIA-фото этого профиля: явный
/// `use_gaia_picture=false` в записи Local State подавляет файл даже при
/// его наличии на диске; отсутствие ключа (большинство записей) — не запрет.
pub fn gaia_avatar_allowed(local_state_text: &str, dir: &str) -> bool {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(local_state_text) else {
        return true;
    };
    let Some(entry) = root
        .get("profile")
        .and_then(|p| p.get("info_cache"))
        .and_then(|c| c.get(dir))
    else {
        return true;
    };
    entry.get("use_gaia_picture").and_then(|v| v.as_bool()) != Some(false)
}

fn fixed_picture_name(root: &Path) -> Option<&'static str> {
    let s = root.to_string_lossy().replace('\\', "/");
    if s.contains("Google/Chrome") {
        Some("Google Profile Picture.png")
    } else if s.contains("Microsoft/Edge") {
        Some("Edge Profile Picture.png")
    } else if s.contains("BraveSoftware/Brave-Browser") {
        Some("Brave Profile Picture.png")
    } else {
        None
    }
}

/// Кандидаты в путь картинки аватара (чистая часть: без чтения диска).
/// Порядок: имя из Local State, затем стандартное имя бренда по корню.
pub fn avatar_candidates(root: &Path, dir: &str, gaia_name: Option<&str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(name) = gaia_name.filter(|s| !s.trim().is_empty()) {
        out.push(root.join(dir).join(name));
    }
    if let Some(fixed) = fixed_picture_name(root) {
        let p = root.join(dir).join(fixed);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Путь к картинке аватара Chromium-профиля, если файл реально лежит на
/// диске. Firefox (нет стандартной картинки профиля) и неизвестные
/// семейства — `None`. Вызывается на промахе кэша, не на каждый кадр.
pub fn avatar_path_for(exe: &str, profile_id: &str) -> Option<PathBuf> {
    let (family, rel, is_local) = family_root(exe)?;
    if family != Family::Chromium {
        return None;
    }
    let base = std::env::var(if is_local { "LOCALAPPDATA" } else { "APPDATA" }).ok()?;
    let root = PathBuf::from(base).join(rel);
    let ls_text = read_capped(&root.join("Local State"), 32 * 1024 * 1024);
    if ls_text
        .as_deref()
        .is_some_and(|t| !gaia_avatar_allowed(t, profile_id))
    {
        return None;
    }
    let gaia = ls_text
        .as_deref()
        .and_then(|t| gaia_picture_name(t, profile_id));
    avatar_candidates(&root, profile_id, gaia.as_deref())
        .into_iter()
        .find(|p| p.is_file())
}

fn discover_chromium(root: &Path) -> Discovered {
    let mut discovered = Discovered {
        family: Some(Family::Chromium),
        ..Discovered::default()
    };
    if !root.is_dir() {
        return discovered;
    }
    let subdirs: Vec<String> = std::fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    let existing: HashSet<String> = subdirs.iter().cloned().collect();
    let mut named: Vec<(String, String)> = Vec::new();
    if let Some(local_state) = read_capped(&root.join("Local State"), 32 * 1024 * 1024) {
        named = parse_local_state(&local_state, &existing);
    }
    if named.is_empty() {
        // Фолбэк: скан Preferences в подкаталогах.
        let mut dirs: Vec<String> = subdirs
            .iter()
            .filter(|d| *d != "Guest Profile" && *d != "System Profile")
            .cloned()
            .collect();
        dirs.sort_by(|a, b| {
            let rank = |d: &str| {
                if d == "Default" {
                    0
                } else if d.starts_with("Profile ") {
                    1
                } else {
                    2
                }
            };
            rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
        });
        for dir in dirs {
            if let Some(text) = read_capped(&root.join(&dir).join("Preferences"), 32 * 1024 * 1024)
                && let Some(name) = parse_preferences_name(&text)
            {
                named.push((dir, name));
            }
        }
    }
    // Picker покажет подстроки только при >1 (build_choices), но список храним всегда:
    // окно настроек показывает и одиночный профиль.
    discovered.profiles = named
        .into_iter()
        .map(|(dir, name)| DiscoveredProfile {
            native_default: dir == "Default",
            id: dir.clone(),
            path: dir,
            name,
        })
        .collect();
    discovered
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawFirefoxProfile {
    pub name: String,
    /// Абсолютный путь с исходным регистром (для запуска).
    pub path: String,
    /// Нормализованная идентичность (путь в нижнем регистре со слэшами).
    pub id: String,
    pub default_flag: bool,
    /// `StoreID` из `profiles.ini` (менеджер Profile Groups), если был.
    pub store_id: Option<String>,
}

/// Разбор profiles.ini: профили и сырой Default установки (относительный путь как в файле).
pub fn parse_profiles_ini(
    text: &str,
    ini_dir: &Path,
) -> (Vec<RawFirefoxProfile>, Option<String>, usize) {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            sections.push((line[1..line.len() - 1].trim().to_string(), Vec::new()));
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && let Some((_, keys)) = sections.last_mut()
        {
            keys.push((key.trim().to_lowercase(), value.trim().to_string()));
        }
    }
    let mut profiles = Vec::new();
    let mut install_default: Option<String> = None;
    let mut install_count = 0usize;
    for (section, keys) in &sections {
        let get = |k: &str| {
            keys.iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.clone())
        };
        let lower = section.to_lowercase();
        if lower.starts_with("install") {
            install_count += 1;
            if install_default.is_none() {
                install_default = get("default");
            }
            continue;
        }
        if !lower.starts_with("profile") {
            continue;
        }
        let Some(raw_path) = get("path") else {
            continue;
        };
        let is_relative = get("isrelative").as_deref() == Some("1");
        let abs = if is_relative || !Path::new(&raw_path).is_absolute() {
            ini_dir.join(&raw_path)
        } else {
            PathBuf::from(&raw_path)
        };
        let path = abs.display().to_string();
        profiles.push(RawFirefoxProfile {
            name: get("name").unwrap_or_default(),
            id: normalize_path(&path),
            path,
            default_flag: get("default").as_deref() == Some("1"),
            store_id: get("storeid").filter(|s| !s.trim().is_empty()),
        });
    }
    (profiles, install_default, install_count)
}

fn parse_containers_json(text: &str) -> Vec<DiscoveredContainer> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(identities) = root.get("identities").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out: Vec<DiscoveredContainer> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for identity in identities {
        if identity.get("public").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        let mut name = identity
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty()
            && let Some(l10n) = identity.get("l10nId").and_then(|v| v.as_str())
        {
            // Как mortenn (FirefoxProfileDiscovery.ResolveL10NName): текущий формат
            // «user-context-shopping» → «Shopping» (первая буква в верхний регистр),
            // legacy «userContextBanking.label» → середина как есть.
            if let Some(rest) = l10n.strip_prefix("user-context-")
                && !rest.is_empty()
            {
                let mut chars = rest.chars();
                if let Some(first) = chars.next() {
                    name = first.to_uppercase().collect::<String>() + chars.as_str();
                }
            } else if let Some(mid) = l10n
                .strip_prefix("userContext")
                .and_then(|s| s.strip_suffix(".label"))
                && !mid.is_empty()
            {
                name = mid.to_string();
            }
        }
        if name.trim().is_empty() {
            continue;
        }
        let id = match identity.get("userContextId") {
            Some(v) if v.as_u64().is_some() => v.as_u64().unwrap().to_string(),
            Some(v) if v.as_str().is_some_and(|s| !s.trim().is_empty()) => {
                v.as_str().unwrap().to_string()
            }
            _ => name.clone(),
        };
        let color = identity
            .get("color")
            .or_else(|| identity.get("iconColor"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if seen.insert(id.clone()) {
            out.push(DiscoveredContainer { id, name, color });
        }
    }
    out
}

/// Цвет контейнера Firefox по имени из поля `color` containers.json
/// (значения — карта mortenn `ContainerColorConverter`); неизвестное
/// имя — `None` (точки нет).
pub fn container_color_hex(name: &str) -> Option<(u8, u8, u8)> {
    match name.trim().to_ascii_lowercase().as_str() {
        "blue" => Some((0x37, 0xAD, 0xFF)),
        "turquoise" => Some((0x00, 0xC7, 0x9A)),
        "green" => Some((0x51, 0xCD, 0x00)),
        "yellow" => Some((0xFF, 0xCB, 0x00)),
        "orange" => Some((0xFF, 0x9F, 0x00)),
        "red" => Some((0xFF, 0x61, 0x3D)),
        "pink" => Some((0xFF, 0x4B, 0xDA)),
        "purple" => Some((0xAF, 0x51, 0xF5)),
        _ => None,
    }
}

/// Одна строка таблицы `Profiles` базы Profile Groups.
#[derive(Debug, Clone, PartialEq)]
pub struct FirefoxDbProfile {
    /// Путь как в базе (у Firefox — относительный от корня).
    pub path: String,
    pub name: String,
}

/// Допустим ли `StoreID` для имени файла базы: непустой, ≤ 64 символов,
/// только ASCII-буквы/цифры/`-`/`_`. Разделители пути, точки и прочее —
/// отказ: такой `StoreID` базу не открывает.
pub fn valid_store_id(store_id: &str) -> bool {
    let s = store_id.trim();
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Путь базы Profile Groups для допустимого `StoreID`; иначе `None`.
pub fn profile_group_db_path(root: &Path, store_id: &str) -> Option<PathBuf> {
    let s = store_id.trim();
    if !valid_store_id(s) {
        return None;
    }
    Some(root.join("Profile Groups").join(format!("{s}.sqlite")))
}

/// Относительный путь строки базы → абсолютный внутри `root`.
/// Абсолютные (диск/UNC/ведущий разделитель), пустые, с `:` в компоненте
/// и выходящие за корень через `..` отклоняются.
pub fn firefox_db_abs_path(root: &Path, raw: &str) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 2048 || raw.contains('\0') {
        return None;
    }
    if raw.starts_with(['\\', '/']) {
        return None;
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        return None;
    }
    let normalized: String = raw
        .chars()
        .map(|c| if c == '/' { '\\' } else { c })
        .collect();
    let mut parts: Vec<&str> = Vec::new();
    for comp in normalized.split('\\') {
        match comp {
            "" | "." => continue,
            ".." => {
                parts.pop()?;
            }
            _ => {
                if comp.contains(':') || comp.contains('\0') {
                    return None;
                }
                parts.push(comp);
            }
        }
    }
    if parts.is_empty() {
        return None;
    }
    let mut abs = root.to_path_buf();
    for part in parts {
        abs.push(part);
    }
    Some(abs)
}

/// Объединить профили `profiles.ini` со строками базы Profile Groups без
/// дублей по нормализованному пути (идентичности). Порядок `profiles.ini`
/// и его `default_flag` сохраняются; непустое имя из базы заменяет имя,
/// новые профили добавляются в конец; небезопасные пути базы пропускаются.
pub fn merge_firefox_profiles(
    ini_profiles: Vec<RawFirefoxProfile>,
    db_rows: &[FirefoxDbProfile],
    root: &Path,
) -> Vec<RawFirefoxProfile> {
    let mut merged: Vec<RawFirefoxProfile> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for profile in ini_profiles {
        if let Some(&i) = index.get(&profile.id) {
            if merged[i].name.trim().is_empty() && !profile.name.trim().is_empty() {
                merged[i].name = profile.name.clone();
            }
            if merged[i].store_id.is_none() {
                merged[i].store_id = profile.store_id.clone();
            }
        } else {
            index.insert(profile.id.clone(), merged.len());
            merged.push(profile);
        }
    }
    let mut db_seen: HashSet<String> = HashSet::new();
    for row in db_rows {
        let Some(abs) = firefox_db_abs_path(root, &row.path) else {
            continue;
        };
        let path = abs.display().to_string();
        let id = normalize_path(&path);
        if !db_seen.insert(id.clone()) {
            continue;
        }
        let db_name = row.name.trim().to_string();
        if let Some(&i) = index.get(&id) {
            if !db_name.is_empty() {
                merged[i].name = db_name;
            }
        } else {
            index.insert(id.clone(), merged.len());
            merged.push(RawFirefoxProfile {
                name: db_name,
                path,
                id,
                default_flag: false,
                store_id: None,
            });
        }
    }
    merged
}

/// Не более стольких баз Profile Groups читается за одно обнаружение
/// (уникальные допустимые StoreID оставшихся профилей).
pub const MAX_PROFILE_GROUP_STORES: usize = 8;
/// Не более стольких попыток открытия баз за одно обнаружение
/// (каждая база — основная попытка и WAL-fallback).
pub const MAX_PROFILE_GROUP_ATTEMPTS: usize = MAX_PROFILE_GROUP_STORES * 2;

/// Строго проверить байты пути из базы: непустые, ≤2048, без NUL,
/// валидный UTF-8. `CStr`-чтение здесь неприменимо — оно обрезало бы
/// путь по встроенному NUL и копировало без проверки длины.
pub fn firefox_db_path_string(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() > 2048 || bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes.to_vec()).ok()
}

/// Уникальные допустимые `StoreID` профилей в порядке списка, с лимитом
/// на число баз за одно обнаружение.
pub fn collect_store_ids(profiles: &[RawFirefoxProfile]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in profiles {
        if out.len() >= MAX_PROFILE_GROUP_STORES {
            break;
        }
        if let Some(sid) = p.store_id.as_deref()
            && valid_store_id(sid)
            && !out.iter().any(|s| s == sid.trim())
        {
            out.push(sid.trim().to_string());
        }
    }
    out
}

/// Строки базы Profile Groups для `store_id` (только чтение). На
/// не-Windows и при недоступности системного SQLite — `None`.
/// `attempts` — бюджет попыток открытия на всё обнаружение.
fn read_profile_group_rows(
    root: &Path,
    store_id: &str,
    attempts: &mut usize,
) -> Option<Vec<FirefoxDbProfile>> {
    let db_path = profile_group_db_path(root, store_id)?;
    read_profile_group_file(&db_path, attempts)
}

#[cfg(windows)]
fn read_profile_group_file(db_path: &Path, attempts: &mut usize) -> Option<Vec<FirefoxDbProfile>> {
    winsqlite3::read_rows(db_path, attempts)
}

#[cfg(not(windows))]
fn read_profile_group_file(
    _db_path: &Path,
    _attempts: &mut usize,
) -> Option<Vec<FirefoxDbProfile>> {
    None
}

/// Чтение базы Profile Groups системным `winsqlite3.dll` из System32.
/// Только чтение (`mode=ro`); недоступность DLL/базы — `None` наверху,
/// обнаружение остаётся на `profiles.ini`.
#[cfg(windows)]
mod winsqlite3 {
    use super::FirefoxDbProfile;
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int, c_void};
    use std::path::Path;

    const SQLITE_OK: c_int = 0;
    const SQLITE_ROW: c_int = 100;
    const SQLITE_DONE: c_int = 101;
    const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
    const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
    const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;
    const SQLITE_OPEN_URI: c_int = 0x0000_0040;
    const SQLITE_TEXT: c_int = 3;
    const SQLITE_NULL: c_int = 5;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
    const MAX_DB_BYTES: u64 = 32 * 1024 * 1024;
    const MAX_ROWS: usize = 128;
    const BUSY_TIMEOUT_MS: c_int = 250;

    enum SqliteDb {}
    enum SqliteStmt {}

    type OpenV2Fn =
        unsafe extern "system" fn(*const c_char, *mut *mut SqliteDb, c_int, *const c_char) -> c_int;
    type CloseFn = unsafe extern "system" fn(*mut SqliteDb) -> c_int;
    type PrepareV2Fn = unsafe extern "system" fn(
        *mut SqliteDb,
        *const c_char,
        c_int,
        *mut *mut SqliteStmt,
        *mut *const c_char,
    ) -> c_int;
    type StepFn = unsafe extern "system" fn(*mut SqliteStmt) -> c_int;
    type FinalizeFn = unsafe extern "system" fn(*mut SqliteStmt) -> c_int;
    type ColumnTextFn = unsafe extern "system" fn(*mut SqliteStmt, c_int) -> *const u8;
    type ColumnBytesFn = unsafe extern "system" fn(*mut SqliteStmt, c_int) -> c_int;
    type ColumnTypeFn = unsafe extern "system" fn(*mut SqliteStmt, c_int) -> c_int;
    type BusyTimeoutFn = unsafe extern "system" fn(*mut SqliteDb, c_int) -> c_int;
    type ExecFn = unsafe extern "system" fn(
        *mut SqliteDb,
        *const c_char,
        Option<
            unsafe extern "system" fn(
                *mut c_void,
                c_int,
                *mut *mut c_char,
                *mut *mut c_char,
            ) -> c_int,
        >,
        *mut c_void,
        *mut *mut c_char,
    ) -> c_int;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, length: u32) -> u32;
        fn LoadLibraryExW(filename: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> c_int;
    }

    struct Api {
        module: *mut c_void,
        open_v2: OpenV2Fn,
        close: CloseFn,
        prepare_v2: PrepareV2Fn,
        step: StepFn,
        finalize: FinalizeFn,
        column_text: ColumnTextFn,
        column_bytes: ColumnBytesFn,
        column_type: ColumnTypeFn,
        busy_timeout: BusyTimeoutFn,
        exec: ExecFn,
    }

    impl Drop for Api {
        fn drop(&mut self) {
            if !self.module.is_null() {
                // SAFETY: module загружен LoadLibraryExW выше в load().
                unsafe {
                    let _ = FreeLibrary(self.module);
                }
            }
        }
    }

    impl Api {
        fn load() -> Option<Api> {
            use std::os::windows::ffi::{OsStrExt, OsStringExt};
            let mut buffer = vec![0u16; 1024];
            // SAFETY: buffer валиден на buffer.len() элементов.
            let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
            if len == 0 || len as usize >= buffer.len() {
                return None;
            }
            buffer.truncate(len as usize);
            let system_dir = std::ffi::OsString::from_wide(&buffer);
            let dll_path = Path::new(&system_dir).join("winsqlite3.dll");
            let mut wide: Vec<u16> = dll_path.as_os_str().encode_wide().collect();
            wide.push(0);
            // SAFETY: wide заканчивается NUL; флаг — только System32.
            let module = unsafe {
                LoadLibraryExW(
                    wide.as_ptr(),
                    std::ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
            };
            if module.is_null() {
                return None;
            }
            let sym = |name: &str| -> Option<*mut c_void> {
                let cname = CString::new(name).ok()?;
                // SAFETY: module валиден, имя — NUL-терминированная строка.
                let addr = unsafe { GetProcAddress(module, cname.as_ptr()) };
                if addr.is_null() { None } else { Some(addr) }
            };
            let build = |sym: Option<*mut c_void>| sym.map(|a| a as usize);
            let (
                Some(open),
                Some(close),
                Some(prepare),
                Some(step),
                Some(finalize),
                Some(col_text),
                Some(col_bytes),
                Some(col_type),
                Some(busy),
                Some(exec),
            ) = (
                build(sym("sqlite3_open_v2")),
                build(sym("sqlite3_close")),
                build(sym("sqlite3_prepare_v2")),
                build(sym("sqlite3_step")),
                build(sym("sqlite3_finalize")),
                build(sym("sqlite3_column_text")),
                build(sym("sqlite3_column_bytes")),
                build(sym("sqlite3_column_type")),
                build(sym("sqlite3_busy_timeout")),
                build(sym("sqlite3_exec")),
            )
            else {
                // SAFETY: module загружен выше.
                unsafe {
                    let _ = FreeLibrary(module);
                }
                return None;
            };
            Some(Api {
                module,
                // SAFETY: адреса проверены на ненулевые и принадлежат module.
                open_v2: unsafe { std::mem::transmute::<usize, OpenV2Fn>(open) },
                close: unsafe { std::mem::transmute::<usize, CloseFn>(close) },
                prepare_v2: unsafe { std::mem::transmute::<usize, PrepareV2Fn>(prepare) },
                step: unsafe { std::mem::transmute::<usize, StepFn>(step) },
                finalize: unsafe { std::mem::transmute::<usize, FinalizeFn>(finalize) },
                column_text: unsafe { std::mem::transmute::<usize, ColumnTextFn>(col_text) },
                column_bytes: unsafe { std::mem::transmute::<usize, ColumnBytesFn>(col_bytes) },
                column_type: unsafe { std::mem::transmute::<usize, ColumnTypeFn>(col_type) },
                busy_timeout: unsafe { std::mem::transmute::<usize, BusyTimeoutFn>(busy) },
                exec: unsafe { std::mem::transmute::<usize, ExecFn>(exec) },
            })
        }
    }

    struct DbGuard<'a> {
        api: &'a Api,
        db: *mut SqliteDb,
    }

    impl Drop for DbGuard<'_> {
        fn drop(&mut self) {
            if !self.db.is_null() {
                // SAFETY: db открыт open_v2, закрывается один раз.
                unsafe {
                    let _ = (self.api.close)(self.db);
                }
            }
        }
    }

    struct StmtGuard<'a> {
        api: &'a Api,
        stmt: *mut SqliteStmt,
    }

    impl Drop for StmtGuard<'_> {
        fn drop(&mut self) {
            if !self.stmt.is_null() {
                // SAFETY: stmt подготовлен prepare_v2, финализуется один раз.
                unsafe {
                    let _ = (self.api.finalize)(self.stmt);
                }
            }
        }
    }

    fn file_uri(db_path: &Path, immutable: bool) -> Option<CString> {
        let display = db_path.display().to_string().replace('\\', "/");
        let mut encoded = String::new();
        for &b in display.as_bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b':' | b'/') {
                encoded.push(b as char);
            } else {
                encoded.push_str(&format!("%{b:02X}"));
            }
        }
        let suffix = if immutable {
            "?mode=ro&immutable=1"
        } else {
            "?mode=ro"
        };
        CString::new(format!("file:{encoded}{suffix}")).ok()
    }

    /// Байты текстовой ячейки с проверкой длины ДО копирования:
    /// `sqlite3_column_bytes` после `sqlite3_column_text` (порядок из
    /// документации SQLite), длина больше `max_len` — `None` без копии.
    fn column_bytes(
        api: &Api,
        stmt: *mut SqliteStmt,
        col: c_int,
        max_len: usize,
    ) -> Option<Vec<u8>> {
        let ty = unsafe { (api.column_type)(stmt, col) };
        if ty != SQLITE_TEXT {
            return None;
        }
        // SAFETY: stmt жив, колонка в пределах SELECT.
        let ptr = unsafe { (api.column_text)(stmt, col) };
        // SAFETY: stmt жив; column_bytes согласован с column_text выше.
        let len = unsafe { (api.column_bytes)(stmt, col) };
        if len < 0 || len as usize > max_len {
            return None;
        }
        let len = len as usize;
        if len == 0 {
            return Some(Vec::new());
        }
        if ptr.is_null() {
            return None;
        }
        // SAFETY: ptr указывает на len байт текстовой ячейки.
        Some(unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec())
    }

    fn sanitize_name(raw: &str) -> String {
        raw.chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect::<String>()
            .trim()
            .to_string()
    }

    fn attempt(api: &Api, db_path: &Path, immutable: bool) -> Option<Vec<FirefoxDbProfile>> {
        let uri = file_uri(db_path, immutable)?;
        let mut db: *mut SqliteDb = std::ptr::null_mut();
        // SAFETY: uri — валидный CString; db запишется open_v2.
        let rc = unsafe {
            (api.open_v2)(
                uri.as_ptr(),
                &mut db,
                SQLITE_OPEN_READONLY | SQLITE_OPEN_URI,
                std::ptr::null(),
            )
        };
        // Guard сразу: sqlite3_open_v2 при ошибке может вернуть ненулевой
        // db, и его тоже надо закрыть (утечка дескриптора/блокировки).
        let db_guard = DbGuard { api, db };
        if rc != SQLITE_OK || db.is_null() {
            return None;
        }
        // SAFETY: db_guard держит db открытой.
        unsafe {
            let _ = (api.busy_timeout)(db, BUSY_TIMEOUT_MS);
        }
        let sql = CString::new("SELECT path, name FROM Profiles").ok()?;
        let mut stmt: *mut SqliteStmt = std::ptr::null_mut();
        // SAFETY: sql валиден; stmt запишется prepare_v2.
        let rc = unsafe { (api.prepare_v2)(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) };
        if rc != SQLITE_OK || stmt.is_null() {
            return None;
        }
        let _stmt_guard = StmtGuard { api, stmt };
        let _ = &db_guard;
        let mut rows: Vec<FirefoxDbProfile> = Vec::new();
        let mut viewed: usize = 0;
        loop {
            // SAFETY: stmt_guard держит stmt подготовленным.
            let rc = unsafe { (api.step)(stmt) };
            match rc {
                SQLITE_ROW => {
                    // Лимит — на просмотренные строки, включая пропущенные
                    // ниже: иначе таблица из одних битых путей читалась бы
                    // без ограничения.
                    viewed += 1;
                    if viewed > MAX_ROWS {
                        return None;
                    }
                    let Some(raw_path) = column_bytes(api, stmt, 0, 2048) else {
                        continue;
                    };
                    let Some(path) = super::firefox_db_path_string(&raw_path) else {
                        continue;
                    };
                    let path = path.trim().to_string();
                    if path.is_empty() {
                        continue;
                    }
                    let name = column_bytes(api, stmt, 1, 4096)
                        .map_or_else(String::new, |b| sanitize_name(&String::from_utf8_lossy(&b)));
                    rows.push(FirefoxDbProfile { path, name });
                }
                SQLITE_DONE => break,
                _ => return None,
            }
        }
        Some(rows)
    }

    pub fn read_rows(db_path: &Path, attempts: &mut usize) -> Option<Vec<FirefoxDbProfile>> {
        let meta = std::fs::metadata(db_path).ok()?;
        if !meta.is_file() || meta.len() > MAX_DB_BYTES {
            return None;
        }
        let api = Api::load()?;
        let first = if *attempts == 0 {
            None
        } else {
            *attempts -= 1;
            attempt(&api, db_path, false)
        };
        first.or_else(|| {
            if *attempts == 0 {
                None
            } else {
                *attempts -= 1;
                attempt(&api, db_path, true)
            }
        })
    }

    /// Тестовый помощник: создать настоящую базу с таблицей `Profiles`.
    #[cfg(test)]
    pub fn create_fixture_db(db_path: &Path, rows: &[(&str, &str)]) -> bool {
        let Some(api) = Api::load() else {
            return false;
        };
        let Some(cpath) = CString::new(db_path.display().to_string()).ok() else {
            return false;
        };
        let mut db: *mut SqliteDb = std::ptr::null_mut();
        // SAFETY: cpath валиден.
        let rc = unsafe {
            (api.open_v2)(
                cpath.as_ptr(),
                &mut db,
                SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE,
                std::ptr::null(),
            )
        };
        // Guard сразу: при ошибке open_v2 db может быть ненулевым —
        // его надо закрыть так же, как в читателе.
        let db_guard = DbGuard { api: &api, db };
        if rc != SQLITE_OK || db.is_null() {
            return false;
        }
        let _ = &db_guard;
        let esc = |s: &str| s.replace('\'', "''");
        let mut sql = String::from("CREATE TABLE Profiles(path TEXT, name TEXT);");
        for (p, n) in rows {
            sql.push_str(&format!(
                "INSERT INTO Profiles(path, name) VALUES('{}', '{}');",
                esc(p),
                esc(n)
            ));
        }
        let Ok(csql) = CString::new(sql) else {
            return false;
        };
        // SAFETY: db открыта, csql валиден.
        let rc = unsafe {
            (api.exec)(
                db,
                csql.as_ptr(),
                None,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        rc == SQLITE_OK
    }
}

fn discover_firefox(root: &Path, exe_dir_normalized: &str) -> Discovered {
    // Waterfox встречается в двух раскладках (Waterfox\Waterfox и просто
    // Waterfox\): profiles.ini ищем в корне, иначе — уровнем выше.
    let effective_root: PathBuf = if root.join("profiles.ini").is_file() {
        root.to_path_buf()
    } else {
        match root.parent() {
            Some(parent) if parent.join("profiles.ini").is_file() => parent.to_path_buf(),
            _ => root.to_path_buf(),
        }
    };
    let root = effective_root.as_path();
    let mut discovered = Discovered {
        family: Some(Family::Firefox),
        ..Discovered::default()
    };
    let Some(text) = read_capped(&root.join("profiles.ini"), 4 * 1024 * 1024) else {
        return discovered;
    };
    let (mut profiles, install_default, install_count) = parse_profiles_ini(&text, root);
    if install_count > 1 {
        // Сверка установки по compatibility.ini; без совпадений не режем список.
        let matched: Vec<RawFirefoxProfile> = profiles
            .iter()
            .filter(|p| {
                read_capped(&Path::new(&p.path).join("compatibility.ini"), 64 * 1024)
                    .and_then(|compat| {
                        compat.lines().find_map(|line| {
                            let (k, v) = line.trim().split_once('=')?;
                            (k.trim().eq_ignore_ascii_case("LastPlatformDir"))
                                .then(|| normalize_path(v.trim()))
                        })
                    })
                    .is_some_and(|dir| dir == exe_dir_normalized)
            })
            .cloned()
            .collect();
        if !matched.is_empty() {
            profiles = matched;
        }
    }
    // Базы Profile Groups читаем только для StoreID оставшихся после
    // отбора установки профилей; объединение — без дублей по пути.
    // Число баз и попыток открытия ограничено на всё обнаружение.
    let store_ids = collect_store_ids(&profiles);
    let mut attempts = MAX_PROFILE_GROUP_ATTEMPTS;
    let mut db_rows: Vec<FirefoxDbProfile> = Vec::new();
    for sid in &store_ids {
        if attempts == 0 {
            break;
        }
        if let Some(rows) = read_profile_group_rows(root, sid, &mut attempts) {
            db_rows.extend(rows);
        }
    }
    let profiles = merge_firefox_profiles(profiles, &db_rows, root);
    let mut profiles = profiles;
    profiles.retain(|p| Path::new(&p.path).is_dir());
    if profiles.len() > 1 {
        let install_id = install_default.as_ref().map(|raw| {
            let abs = if Path::new(raw).is_absolute() {
                PathBuf::from(raw)
            } else {
                root.join(raw)
            };
            normalize_path(&abs.display().to_string())
        });
        let native_idx = profiles
            .iter()
            .position(|p| Some(&p.id) == install_id.as_ref())
            .or_else(|| profiles.iter().position(|p| p.default_flag))
            .unwrap_or(0);
        discovered.profiles = profiles
            .iter()
            .enumerate()
            .map(|(i, p)| DiscoveredProfile {
                id: p.id.clone(),
                name: if p.name.is_empty() {
                    crate::browsers::exe_stem(&p.path)
                } else {
                    p.name.clone()
                },
                path: p.path.clone(),
                native_default: i == native_idx,
            })
            .collect();
        for raw in &profiles {
            let containers = read_capped(
                &Path::new(&raw.path).join("containers.json"),
                4 * 1024 * 1024,
            )
            .map(|t| parse_containers_json(&t))
            .unwrap_or_default();
            if !containers.is_empty() {
                discovered.containers.push((raw.id.clone(), containers));
            }
        }
    } else if let Some(only) = profiles.first() {
        discovered.profiles = vec![DiscoveredProfile {
            id: only.id.clone(),
            name: if only.name.is_empty() {
                crate::browsers::exe_stem(&only.path)
            } else {
                only.name.clone()
            },
            path: only.path.clone(),
            native_default: true,
        }];
        discovered.single_profile = Some(only.id.clone());
        let containers = read_capped(
            &Path::new(&only.path).join("containers.json"),
            4 * 1024 * 1024,
        )
        .map(|t| parse_containers_json(&t))
        .unwrap_or_default();
        if !containers.is_empty() {
            discovered.containers.push((only.id.clone(), containers));
        }
    }
    discovered
}

/// Экранирование как у .NET `Uri.EscapeDataString`: оставляются только
/// unreserved-символы RFC 3986, остальное — `%XX` по байтам UTF-8.
pub fn escape_data_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Трансформ URL контейнера — дословно формат mortenn
/// (`ext+container:name={Escape(name)}&url={Escape(url)}`); работает только
/// когда в браузере установлено расширение контейнеров.
pub fn container_url(url: &str, container_name: &str) -> String {
    format!(
        "ext+container:name={}&url={}",
        escape_data_string(container_name),
        escape_data_string(url)
    )
}

/// Аргументы запуска профиля для argv (без строки аргументов): Chromium —
/// один элемент с пробелами как есть, Firefox — два элемента `--profile <путь>`.
pub fn profile_launch_args(family: Family, profile: &DiscoveredProfile) -> Vec<String> {
    match family {
        Family::Chromium => vec![format!("--profile-directory={}", profile.id)],
        Family::Firefox => vec!["--profile".to_string(), profile.path.clone()],
    }
}

/// Приватный флаг по exe (stem или путь Opera Launcher); таблица сверена с
/// mortenn `WellKnownBrowsers.PrivacyArgs`: Chrome/Dev, Vivaldi и Brave —
/// `--incognito`, Edge — `-inprivate`, Firefox/Dev и Zen — `-private-window`,
/// Opera — `--private`. Голый Chromium из таблицы mortenn отсутствует: его флаг
/// тот же upstream `--incognito`, что у Chrome. Неизвестный stem и свои записи
/// (`is_custom`) флага не дают — приватный запуск такого браузера блокируется
/// гейтом [`privacy_gate`], а не запускается обычным способом молча.
pub fn privacy_launch_arg(exe: &str, is_custom: bool) -> Option<&'static str> {
    if is_custom {
        return None;
    }
    if normalize_exe(exe).contains(r"opera\launcher.exe") {
        return Some("--private");
    }
    match exe_stem(exe).as_str() {
        "chrome" | "chromium" | "brave" | "vivaldi" => Some("--incognito"),
        "msedge" => Some("-inprivate"),
        "firefox" | "zen" => Some("-private-window"),
        "opera" => Some("--private"),
        _ => None,
    }
}

/// Итог проверки приватного запуска одного выбора перед любым запуском.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyGate {
    /// Приватный запуск разрешён: известный флаг можно передать.
    Allowed,
    /// Выбор несёт контейнер: приватное окно контейнеры не поддерживает.
    BlockedByContainer,
    /// Для этого браузера нет достоверно известного приватного флага
    /// (неизвестный stem, своя запись или пустой exe): приватного запуска
    /// не обещаем и обычный вместо него не подставляем.
    BlockedUnknownFlag,
}

/// Гейт приватного запуска: вызывающий при любом `Blocked*` сообщает
/// ограничение и ничего не запускает — ни URL, ни MRU, ни правило; обычный
/// запуск того же выбора остаётся отдельным явным действием вызывающего.
/// Контейнер проверяется раньше флага: его сообщение точнее, когда применимы
/// оба запрета. Без приватности гейт всегда пропускает выбор.
pub fn privacy_gate(
    choice: &Choice,
    disc: &Discovered,
    exe: &str,
    is_custom: bool,
    privacy: bool,
) -> PrivacyGate {
    if !privacy {
        return PrivacyGate::Allowed;
    }
    if resolve_choice(choice, disc).container_name.is_some() {
        return PrivacyGate::BlockedByContainer;
    }
    if privacy_launch_arg(exe, is_custom).is_none() {
        return PrivacyGate::BlockedUnknownFlag;
    }
    PrivacyGate::Allowed
}

/// Известный Chromium-браузер, поддерживающий запуск отдельным окном
/// приложения (`--app=URL`, без панелей): Chrome, Chromium, Brave (включая
/// Beta/Nightly по пути), Vivaldi и Edge. Свои записи (`is_custom`) не
/// поддерживаются даже при известном имени exe — как приватный флаг, режим
/// окна приложения им не обещаем. Opera и Firefox семейства сюда не входят.
pub fn app_window_supported(exe: &str, is_custom: bool) -> bool {
    if is_custom {
        return false;
    }
    let lower = normalize_exe(exe);
    if lower.contains("brave-browser-beta") || lower.contains("brave-browser-nightly") {
        return true;
    }
    matches!(
        exe_stem(exe).as_str(),
        "chrome" | "chromium" | "brave" | "vivaldi" | "msedge"
    )
}

/// Итог проверки запуска отдельным окном приложения перед любым запуском.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppGate {
    /// Запуск окном приложения разрешён: `--app=URL` можно передать.
    Allowed,
    /// Выбор несёт контейнер: окно приложения Chromium контейнеров не знает.
    BlockedByContainer,
    /// Браузер не входит в известные поддерживаемые (неизвестный stem, своя
    /// запись или не-Chromium семейство): режим не обещаем и обычный запуск
    /// вместо него молча не подставляем.
    BlockedUnknownBrowser,
}

/// Гейт окна приложения для разрешённого выбора picker: вызывающий при любом
/// `Blocked*` сообщает ограничение и ничего не запускает — ни URL, ни MRU,
/// ни правило. Без флага окна приложения гейт всегда пропускает выбор.
/// Контейнер проверяется раньше браузера: его сообщение точнее.
pub fn app_gate(
    choice: &Choice,
    disc: &Discovered,
    exe: &str,
    is_custom: bool,
    app: bool,
) -> AppGate {
    if !app {
        return AppGate::Allowed;
    }
    if resolve_choice(choice, disc).container_name.is_some() {
        return AppGate::BlockedByContainer;
    }
    if disc.family != Some(Family::Chromium) || !app_window_supported(exe, is_custom) {
        return AppGate::BlockedUnknownBrowser;
    }
    AppGate::Allowed
}

/// Тот же гейт для уже разрешённого правилом запуска: контейнер виден по
/// [`ResolvedLaunch`], семейство и поддержка — по обнаружению и exe.
pub fn app_gate_resolved(
    resolved: &ResolvedLaunch,
    disc: &Discovered,
    exe: &str,
    is_custom: bool,
    app: bool,
) -> AppGate {
    if !app {
        return AppGate::Allowed;
    }
    if resolved.container_name.is_some() {
        return AppGate::BlockedByContainer;
    }
    if disc.family != Some(Family::Chromium) || !app_window_supported(exe, is_custom) {
        return AppGate::BlockedUnknownBrowser;
    }
    AppGate::Allowed
}

/// Как [`resolve_choice`], но при приватном запуске приватный флаг идёт после
/// аргументов профиля и перед URL (порядок mortenn `LaunchArguments.Build`).
/// Только часть после гейта [`privacy_gate`]: без известного флага добавляет
/// ничего, и вызывающий полагается на гейт, а не на этот резолв.
pub fn resolve_choice_privacy(
    choice: &Choice,
    disc: &Discovered,
    exe: &str,
    is_custom: bool,
    privacy: bool,
) -> ResolvedLaunch {
    let mut resolved = resolve_choice(choice, disc);
    if privacy && let Some(arg) = privacy_launch_arg(exe, is_custom) {
        resolved.args.push(arg.to_string());
    }
    resolved
}

/// Эффективный профиль по умолчанию: конфиг-default бьёт нативный, нативный — первый.
pub fn effective_default_profile<'a>(
    disc: &'a Discovered,
    prefs: Option<&BrowserProfiles>,
) -> Option<&'a DiscoveredProfile> {
    if let Some(wanted) = prefs.and_then(|p| p.default.as_deref())
        && let Some(found) = disc.profile_by_id(wanted)
    {
        return Some(found);
    }
    disc.profiles
        .iter()
        .find(|p| p.native_default)
        .or_else(|| disc.profiles.first())
}

/// Эффективный контейнер профиля: конфиг-default контейнера этого профиля.
pub fn effective_default_container<'a>(
    disc: &'a Discovered,
    prefs: Option<&BrowserProfiles>,
    profile_id: &str,
) -> Option<&'a DiscoveredContainer> {
    let wanted = prefs?
        .default_containers
        .iter()
        .find(|(p, _)| p == profile_id)?;
    disc.container_by_id(profile_id, &wanted.1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceKind {
    Browser,
    Profile,
    Container,
}

/// Один видимый выбор окна выбора: строка браузера, профиль или контейнер.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub browser: usize,
    pub kind: ChoiceKind,
    pub profile: Option<String>,
    pub container: Option<String>,
    /// Передавать явный аргумент профиля при запуске (подстрока/контейнер или конфиг-default).
    pub explicit: bool,
}

fn visible_containers<'a>(
    disc: &'a Discovered,
    prefs: Option<&BrowserProfiles>,
    profile_id: &str,
) -> Vec<&'a DiscoveredContainer> {
    disc.containers_of(profile_id)
        .iter()
        .filter(|c| {
            !prefs.is_some_and(|p| {
                p.hidden_containers
                    .iter()
                    .any(|(prof, cont)| prof == profile_id && cont == &c.id)
            })
        })
        .collect()
}

/// Плоский список видимых выборов для picker из браузеров, обнаружения и настроек.
pub fn build_choices(
    browsers: &[Browser],
    discovered: &HashMap<String, Discovered>,
    settings: &Settings,
    expanded_browsers: &HashSet<String>,
    expanded_profiles: &HashSet<String>,
) -> Vec<Choice> {
    let empty = Discovered::default();
    let custom_norms: HashSet<String> = settings
        .custom
        .iter()
        .map(|c| crate::config::custom_norm(&c.command))
        .collect();
    let mut choices = Vec::new();
    for (idx, browser) in browsers.iter().enumerate() {
        let norm = normalize_exe(&browser.exe);
        // Свои записи профилей не имеют (P5): даже при известном имени exe.
        let disc = if custom_norms.contains(&norm) {
            &empty
        } else {
            discovered.get(&norm).unwrap_or(&empty)
        };
        let prefs = settings.profiles_for(&norm);
        let eff_profile = effective_default_profile(disc, prefs);
        let eff_profile_id = eff_profile.map(|p| p.id.clone()).or_else(|| {
            if disc.profiles.is_empty() {
                disc.single_profile.clone()
            } else {
                None
            }
        });
        let eff_container = eff_profile_id
            .as_deref()
            .and_then(|pid| effective_default_container(disc, prefs, pid).map(|c| c.id.clone()));
        let browser_has_profile_rows = disc.profiles.len() > 1;
        let single_containers = match &disc.single_profile {
            Some(single) if disc.profiles.len() <= 1 => visible_containers(disc, prefs, single),
            _ => Vec::new(),
        };
        choices.push(Choice {
            browser: idx,
            kind: ChoiceKind::Browser,
            profile: eff_profile_id.clone(),
            container: eff_container,
            explicit: prefs.and_then(|p| p.default.as_deref()).is_some(),
        });
        let expanded = expanded_browsers.contains(&norm);
        if browser_has_profile_rows && expanded {
            let visible: Vec<&DiscoveredProfile> = disc
                .profiles
                .iter()
                .filter(|p| !prefs.is_some_and(|pr| pr.hidden.contains(&p.id)))
                .collect();
            if visible.len() > 1 || !visible.is_empty() {
                for profile in visible {
                    let p_container =
                        effective_default_container(disc, prefs, &profile.id).map(|c| c.id.clone());
                    choices.push(Choice {
                        browser: idx,
                        kind: ChoiceKind::Profile,
                        profile: Some(profile.id.clone()),
                        container: p_container,
                        explicit: true,
                    });
                    // Контейнеры — только по сессионному развёрнутию профиля (без prefs-сокращения):
                    // шеврон в picker читает тот же набор, иначе для браузеров без сохранённых
                    // настроек контейнеры были бы развёрнуты навсегда при свёрнутом шевроне.
                    let profile_expanded =
                        expanded_profiles.contains(&format!("{norm}|{}", profile.id));
                    if profile_expanded {
                        for cont in visible_containers(disc, prefs, &profile.id) {
                            choices.push(Choice {
                                browser: idx,
                                kind: ChoiceKind::Container,
                                profile: Some(profile.id.clone()),
                                container: Some(cont.id.clone()),
                                explicit: true,
                            });
                        }
                    }
                }
            }
        } else if !single_containers.is_empty() && expanded {
            let single = disc.single_profile.clone().unwrap_or_default();
            for cont in single_containers {
                choices.push(Choice {
                    browser: idx,
                    kind: ChoiceKind::Container,
                    profile: Some(single.clone()),
                    container: Some(cont.id.clone()),
                    explicit: false,
                });
            }
        }
    }
    choices
}

/// Итог резолва запуска для одного выбора.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResolvedLaunch {
    pub args: Vec<String>,
    pub container_name: Option<String>,
}

/// Аргументы и трансформ URL для выбора picker. Неизвестный профиль — пустой результат.
pub fn resolve_choice(choice: &Choice, disc: &Discovered) -> ResolvedLaunch {
    let mut args = Vec::new();
    if choice.explicit
        && let Some(pid) = &choice.profile
        && let Some(profile) = disc.profile_by_id(pid)
        && let Some(family) = disc.family
    {
        args = profile_launch_args(family, profile);
    }
    let container_name = choice.container.as_ref().and_then(|cid| {
        let pid = choice.profile.as_deref().unwrap_or("");
        disc.container_by_id(pid, cid).map(|c| c.name.clone())
    });
    ResolvedLaunch {
        args,
        container_name,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleResolve {
    Launch,
    MissingProfile,
}

/// Запуск по правилу: профиль из правила обязан существовать в обнаружении
/// (иначе вызывающий уходит в picker); без профиля — эффективный default.
pub fn resolve_rule(
    rule: &crate::rules::Rule,
    disc: &Discovered,
    prefs: Option<&BrowserProfiles>,
) -> (RuleResolve, ResolvedLaunch) {
    match &rule.profile {
        Some(pr) => {
            let profile = disc.profile_by_id(&pr.profile);
            let is_single = disc.single_profile.as_deref() == Some(pr.profile.as_str());
            if profile.is_none() && !is_single {
                return (RuleResolve::MissingProfile, ResolvedLaunch::default());
            }
            let mut container_name = None;
            if let Some(cid) = &pr.container {
                match disc.container_by_id(&pr.profile, cid) {
                    Some(cont) => container_name = Some(cont.name.clone()),
                    None => {
                        return (RuleResolve::MissingProfile, ResolvedLaunch::default());
                    }
                }
            }
            let args = match (profile, disc.family) {
                (Some(p), Some(family)) => profile_launch_args(family, p),
                _ => Vec::new(),
            };
            (
                RuleResolve::Launch,
                ResolvedLaunch {
                    args,
                    container_name,
                },
            )
        }
        None => {
            let eff = effective_default_profile(disc, prefs);
            let args = if prefs.and_then(|p| p.default.as_deref()).is_some() {
                match (eff, disc.family) {
                    (Some(p), Some(family)) => profile_launch_args(family, p),
                    _ => Vec::new(),
                }
            } else {
                Vec::new()
            };
            let eff_id = eff
                .map(|p| p.id.clone())
                .or_else(|| disc.single_profile.clone());
            let container_name = eff_id.as_deref().and_then(|pid| {
                effective_default_container(disc, prefs, pid).map(|c| c.name.clone())
            });
            (
                RuleResolve::Launch,
                ResolvedLaunch {
                    args,
                    container_name,
                },
            )
        }
    }
}

/// Выбор picker, который правило хочет предвыбрать (действие «Показать
/// выбор»): точный профиль/контейнер правила, только если он виден в picker
/// целиком — обнаружен, не скрыт настройками; иначе `None` (вызывающий
/// предвыбирает строку браузера). Правило без профиля — тоже `None`.
pub fn rule_target_choice(
    browser_idx: usize,
    rule: &crate::rules::Rule,
    disc: &Discovered,
    prefs: Option<&BrowserProfiles>,
) -> Option<Choice> {
    let pr = rule.profile.as_ref()?;
    let profile_visible = (disc.profile_by_id(&pr.profile).is_some()
        || disc.single_profile.as_deref() == Some(pr.profile.as_str()))
        && !prefs.is_some_and(|p| p.hidden.iter().any(|id| id == &pr.profile));
    if !profile_visible {
        return None;
    }
    if let Some(cid) = &pr.container {
        let container_visible = disc.container_by_id(&pr.profile, cid).is_some()
            && !prefs.is_some_and(|p| {
                p.hidden_containers
                    .iter()
                    .any(|(prof, cont)| prof == &pr.profile && cont == cid)
            });
        if !container_visible {
            return None;
        }
        return Some(Choice {
            browser: browser_idx,
            kind: ChoiceKind::Container,
            profile: Some(pr.profile.clone()),
            container: Some(cid.clone()),
            explicit: true,
        });
    }
    Some(Choice {
        browser: browser_idx,
        kind: ChoiceKind::Profile,
        profile: Some(pr.profile.clone()),
        container: None,
        explicit: true,
    })
}

/// Какой профиль запомнить в правило из выбора picker: явная подстрока/контейнер —
/// выбранное; строка браузера — только если задан конфиг-default профиля или контейнера.
pub fn stored_profile_ref(
    choice: &Choice,
    disc: &Discovered,
    prefs: Option<&BrowserProfiles>,
) -> Option<ProfileRef> {
    match choice.kind {
        ChoiceKind::Profile | ChoiceKind::Container => Some(ProfileRef {
            profile: choice.profile.clone()?,
            container: choice.container.clone(),
        }),
        ChoiceKind::Browser => {
            let eff = effective_default_profile(disc, prefs)?;
            let container = effective_default_container(disc, prefs, &eff.id)
                .map(|c| c.id.clone())
                .or_else(|| choice.container.clone());
            if prefs.and_then(|p| p.default.as_deref()).is_some() || container.is_some() {
                Some(ProfileRef {
                    profile: eff.id.clone(),
                    container,
                })
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn dirs(names: &[&str]) -> HashSet<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn profile_manager_url_by_browser_family() {
        let chrome = profile_manager_url(r"C:\Program Files\Google\Chrome\Application\chrome.exe");
        assert_eq!(chrome, Some("chrome://settings/manageProfile"));
        assert_eq!(
            profile_manager_url(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            Some("edge://settings/profiles")
        );
        assert_eq!(
            profile_manager_url(r"C:\Program Files\Mozilla Firefox\firefox.exe"),
            Some("about:profiles")
        );
        assert_eq!(profile_manager_url(r"C:\X\zen.exe"), Some("about:profiles"));
        assert_eq!(
            profile_manager_url(r"C:\Users\X\AppData\Local\Programs\YandexMusic\yandexmusic.exe"),
            None,
            "неизвестный exe — без страницы профилей"
        );
    }

    #[test]
    fn local_state_order_names_and_exclusions() {
        let text = r#"{"profile":{"profiles_order":["Profile 2","Default","Profile 1","Guest Profile"],"info_cache":{
            "Default":{"name":"Person 1","gaia_given_name":"Ada"},
            "Profile 1":{"name":"Work"},
            "Profile 2":{"name":"Personal"},
            "Guest Profile":{"name":"Guest"},
            "Profile 9":{"name":"Gone"}
        }}}"#;
        let out = parse_local_state(
            text,
            &dirs(&["Default", "Profile 1", "Profile 2", "Guest Profile"]),
        );
        assert_eq!(
            out,
            vec![
                ("Profile 2".to_string(), "Personal".to_string()),
                ("Default".to_string(), "Ada".to_string()),
                ("Profile 1".to_string(), "Work".to_string()),
            ]
        );
    }

    #[test]
    fn preferences_name_parsed_and_missing_skipped() {
        assert_eq!(
            parse_preferences_name(r#"{"profile":{"name":"Work"}}"#).as_deref(),
            Some("Work")
        );
        assert_eq!(parse_preferences_name(r#"{"profile":{}}"#), None);
        assert_eq!(parse_preferences_name("not json"), None);
    }

    #[test]
    fn profiles_ini_relative_install_and_default_flag() {
        let text = "[Profile0]\nName=Main\nIsRelative=1\nPath=Profiles/abc.default\nDefault=1\n\n[Profile1]\nName=Alt\nIsRelative=0\nPath=D:\\FF\\alt\n\n[Install1]\nDefault=Profiles/xyz.default\n";
        let (profiles, install_default, installs) = parse_profiles_ini(text, Path::new(r"C:\FF"));
        assert_eq!(profiles.len(), 2);
        assert_eq!(
            profiles[0].path.replace('/', "\\"),
            r"C:\FF\Profiles\abc.default"
        );
        assert_eq!(install_default.as_deref(), Some("Profiles/xyz.default"));
        assert_eq!(installs, 1);
        assert!(profiles[0].default_flag);
    }

    #[test]
    fn profiles_ini_parses_storeid() {
        let text =
            "[Profile0]\nName=Main\nIsRelative=1\nPath=Profiles/a.default\nStoreID=ABC12345\n";
        let (profiles, _, _) = parse_profiles_ini(text, Path::new(r"C:\FF"));
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].store_id.as_deref(), Some("ABC12345"));
    }

    #[test]
    fn store_id_validation_and_db_path() {
        assert!(valid_store_id("ABC12345"));
        assert!(valid_store_id("a-b_c-1"));
        assert!(!valid_store_id(""));
        assert!(!valid_store_id("  "));
        assert!(!valid_store_id("../evil"));
        assert!(!valid_store_id(r"a\b"));
        assert!(!valid_store_id("a/b"));
        assert!(!valid_store_id("a.sqlite"));
        assert!(!valid_store_id("a:b"));
        assert!(!valid_store_id(&"x".repeat(65)));
        let root = Path::new(r"C:\FF");
        assert_eq!(
            profile_group_db_path(root, "ABC12345"),
            Some(root.join("Profile Groups").join("ABC12345.sqlite"))
        );
        assert_eq!(profile_group_db_path(root, "../evil"), None);
    }

    #[test]
    fn merge_firefox_profiles_dedupes_and_takes_db_name() {
        let root = Path::new(r"C:\FF");
        let ini = vec![
            RawFirefoxProfile {
                name: "Ini One".into(),
                path: r"C:\FF\Profiles\one.default".into(),
                id: normalize_path(r"C:\FF\Profiles\one.default"),
                default_flag: true,
                store_id: Some("ABC12345".into()),
            },
            RawFirefoxProfile {
                name: String::new(),
                path: r"C:\FF\Profiles\two.default".into(),
                id: normalize_path(r"C:\FF\Profiles\two.default"),
                default_flag: false,
                store_id: None,
            },
        ];
        let db_rows = vec![
            FirefoxDbProfile {
                path: "Profiles/one.default".into(),
                name: "Db One".into(),
            },
            FirefoxDbProfile {
                path: "Profiles/three.default".into(),
                name: "Db Three".into(),
            },
            FirefoxDbProfile {
                path: "Profiles/three.default".into(),
                name: "Db Three Again".into(),
            },
        ];
        let merged = merge_firefox_profiles(ini, &db_rows, root);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].name, "Db One");
        assert!(merged[0].default_flag);
        assert_eq!(merged[0].store_id.as_deref(), Some("ABC12345"));
        assert_eq!(merged[1].name, "");
        assert_eq!(merged[2].name, "Db Three");
        assert!(
            merged[2]
                .path
                .replace('/', "\\")
                .ends_with(r"Profiles\three.default")
        );
        assert!(!merged[2].default_flag);
    }

    #[test]
    fn firefox_db_abs_path_rejects_unsafe_paths() {
        let root = Path::new(r"C:\FF");
        assert_eq!(
            firefox_db_abs_path(root, "Profiles/a.default"),
            Some(root.join("Profiles").join("a.default"))
        );
        assert_eq!(
            firefox_db_abs_path(root, "Profiles/sub/../a.default"),
            Some(root.join("Profiles").join("a.default"))
        );
        assert_eq!(firefox_db_abs_path(root, "../evil"), None);
        assert_eq!(firefox_db_abs_path(root, "Profiles/../../evil"), None);
        assert_eq!(firefox_db_abs_path(root, ""), None);
        assert_eq!(firefox_db_abs_path(root, "   "), None);
        assert_eq!(firefox_db_abs_path(root, r"C:\evil"), None);
        assert_eq!(firefox_db_abs_path(root, r"\evil"), None);
        assert_eq!(firefox_db_abs_path(root, r"\\server\share\x"), None);
        assert_eq!(firefox_db_abs_path(root, "."), None);
        assert_eq!(firefox_db_abs_path(root, ".."), None);
        assert_eq!(firefox_db_abs_path(root, "Profiles/a:b"), None);
    }

    #[test]
    fn firefox_db_path_string_rejects_nul_and_invalid_utf8() {
        assert_eq!(
            firefox_db_path_string(b"Profiles/a.default").as_deref(),
            Some("Profiles/a.default")
        );
        // Встроенный NUL и невалидный UTF-8 — отказ, а не обрезка по NUL.
        assert_eq!(firefox_db_path_string(b"Profiles/a\0evil"), None);
        assert_eq!(firefox_db_path_string(&[0xff, 0xfe]), None);
        assert_eq!(firefox_db_path_string(b""), None);
        assert_eq!(firefox_db_path_string(&vec![b'a'; 2049]), None);
    }

    #[test]
    fn collect_store_ids_caps_number_of_databases() {
        let mk = |sid: &str| RawFirefoxProfile {
            name: String::new(),
            path: format!(r"C:\FF\Profiles\{sid}"),
            id: normalize_path(&format!(r"C:\FF\Profiles\{sid}")),
            default_flag: false,
            store_id: Some(sid.to_string()),
        };
        let profiles: Vec<RawFirefoxProfile> =
            (0..12).map(|i| mk(&format!("STORE{i:02}"))).collect();
        let got = collect_store_ids(&profiles);
        assert_eq!(got.len(), MAX_PROFILE_GROUP_STORES);
        assert_eq!(got[0], "STORE00");
        // Дубликат StoreID не занимает второе место в бюджете.
        let mut with_dup = vec![mk("DUP1"), mk("DUP1")];
        with_dup.push(mk("DUP2"));
        assert_eq!(collect_store_ids(&with_dup), vec!["DUP1", "DUP2"]);
    }

    #[cfg(windows)]
    fn temp_firefox_root(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "switcheroo-fftest-{}-{tag}-{nonce}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp root");
        dir
    }

    #[cfg(windows)]
    #[test]
    fn discover_firefox_merges_real_sqlite_profile_groups() {
        let root = temp_firefox_root("merge");
        let profiles_dir = root.join("Profiles");
        let one = profiles_dir.join("one.default");
        let two = profiles_dir.join("two.default");
        std::fs::create_dir_all(&one).expect("one dir");
        std::fs::create_dir_all(&two).expect("two dir");
        std::fs::write(
            two.join("containers.json"),
            r#"{"identities":[{"userContextId":7,"name":"DbOnlyBox","public":true}]}"#,
        )
        .expect("containers");
        let ini = "[Profile0]\nName=Ini One\nIsRelative=1\nPath=Profiles/one.default\nStoreID=ABC12345\n\n[Install1]\nDefault=Profiles/one.default\n";
        std::fs::write(root.join("profiles.ini"), ini).expect("ini");
        let groups = root.join("Profile Groups");
        std::fs::create_dir_all(&groups).expect("groups dir");
        let db_path = groups.join("ABC12345.sqlite");
        let created = winsqlite3::create_fixture_db(
            &db_path,
            &[
                ("Profiles/one.default", "Db One"),
                ("Profiles/two.default", "Db Only"),
                ("../evil.default", "Evil"),
            ],
        );
        assert!(created, "fixture sqlite db created by winsqlite3");
        let disc = discover_firefox(&root, "");
        assert!(!Path::new(&db_path.with_extension("sqlite-wal")).exists() || db_path.is_file());
        assert_eq!(disc.profiles.len(), 2, "{disc:?}");
        assert_eq!(disc.profiles[0].name, "Db One");
        assert!(disc.profiles[0].native_default);
        assert_eq!(disc.profiles[1].name, "Db Only");
        assert_eq!(disc.containers_of(&disc.profiles[1].id).len(), 1);
        let args = profile_launch_args(Family::Firefox, &disc.profiles[1]);
        assert_eq!(args.len(), 2);
        assert_eq!(args[0], "--profile");
        assert!(Path::new(&args[1]).is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn discover_firefox_falls_back_when_sqlite_missing_or_corrupt() {
        // Отсутствующая база: файл не создаётся, остаётся ini.
        let root = temp_firefox_root("missing");
        let one = root.join("Profiles").join("one.default");
        std::fs::create_dir_all(&one).expect("one dir");
        std::fs::write(
            root.join("profiles.ini"),
            "[Profile0]\nName=Solo\nIsRelative=1\nPath=Profiles/one.default\nStoreID=ABC12345\n",
        )
        .expect("ini");
        let disc = discover_firefox(&root, "");
        assert_eq!(disc.profiles.len(), 1);
        assert!(disc.single_profile.is_some());
        assert!(!root.join("Profile Groups").join("ABC12345.sqlite").exists());
        let _ = std::fs::remove_dir_all(&root);

        // Битая база: прежний список из ini + general ini случай.
        let root = temp_firefox_root("corrupt");
        let one = root.join("Profiles").join("one.default");
        std::fs::create_dir_all(&one).expect("one dir");
        std::fs::write(
            root.join("profiles.ini"),
            "[Profile0]\nName=Solo\nIsRelative=1\nPath=Profiles/one.default\nStoreID=ABC12345\n",
        )
        .expect("ini");
        let groups = root.join("Profile Groups");
        std::fs::create_dir_all(&groups).expect("groups");
        std::fs::write(
            groups.join("ABC12345.sqlite"),
            b"not a sqlite database at all, garbage garbage",
        )
        .expect("garbage db");
        let disc = discover_firefox(&root, "");
        assert_eq!(disc.profiles.len(), 1);
        assert_eq!(disc.profiles[0].name, "Solo");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Живой вызов на машине владельца: число профилей без имён/путей.
    #[test]
    #[ignore = "live: needs this PC Firefox profile data"]
    fn live_firefox_discovery_on_this_pc() {
        let browser = Browser {
            name: "Firefox".into(),
            exe: r"C:\Program Files\Mozilla Firefox\firefox.exe".into(),
            arg_template: vec![],
            is_default: false,
            exists: true,
        };
        let disc = discover(&browser);
        println!("firefox profiles discovered: {}", disc.profiles.len());
        assert_eq!(disc.profiles.len(), 3);
        for profile in &disc.profiles {
            let args = profile_launch_args(Family::Firefox, profile);
            assert_eq!(args.len(), 2);
            assert_eq!(args[0], "--profile");
            assert!(Path::new(&args[1]).is_dir());
            println!(
                "profile args ok: flag={} value_chars={}",
                args[0],
                args[1].len()
            );
        }
    }

    /// Лимит просмотренных строк базы включает пропущенные: база из
    /// одних небезопасных путей сверх лимита отбрасывается целиком.
    #[cfg(windows)]
    #[test]
    fn discover_firefox_discards_db_over_viewed_row_limit() {
        let root = temp_firefox_root("viewedlimit");
        let one = root.join("Profiles").join("one.default");
        std::fs::create_dir_all(&one).expect("one dir");
        std::fs::write(
            root.join("profiles.ini"),
            "[Profile0]\nName=Solo\nIsRelative=1\nPath=Profiles/one.default\nStoreID=ABC12345\n",
        )
        .expect("ini");
        let groups = root.join("Profile Groups");
        std::fs::create_dir_all(&groups).expect("groups");
        let owned: Vec<(String, String)> = (0..200)
            .map(|i| (format!("../evil{i}.default"), "Bad".to_string()))
            .collect();
        let refs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(p, n)| (p.as_str(), n.as_str()))
            .collect();
        assert!(winsqlite3::create_fixture_db(
            &groups.join("ABC12345.sqlite"),
            &refs
        ));
        let disc = discover_firefox(&root, "");
        assert_eq!(disc.profiles.len(), 1);
        assert_eq!(disc.profiles[0].name, "Solo");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn containers_parse_skips_private_and_dedupes() {
        let text = r#"{"identities":[
            {"userContextId":1,"name":"Finance","public":true},
            {"userContextId":2,"name":"Secret","public":false},
            {"userContextId":1,"name":"Finance again","public":true},
            {"l10nId":"user-context-shopping","public":true},
            {"userContextId":3,"l10nId":"userContextBanking.label","public":true}
        ]}"#;
        let out = parse_containers_json(text);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].id, "1");
        assert_eq!(out[0].name, "Finance");
        // mortenn ResolveL10NName: первая буква в верхний регистр.
        assert_eq!(out[1].name, "Shopping");
        assert_eq!(out[1].id, "Shopping");
        // Legacy-формат userContext<X>.label обнаруживается, середина — как есть.
        assert_eq!(out[2].id, "3");
        assert_eq!(out[2].name, "Banking");
    }

    #[test]
    fn escape_and_container_url_match_mortenn_format() {
        assert_eq!(escape_data_string("R&D x/y"), "R%26D%20x%2Fy");
        assert_eq!(
            container_url("https://example.com/a?b=1&c=2", "R&D"),
            "ext+container:name=R%26D&url=https%3A%2F%2Fexample.com%2Fa%3Fb%3D1%26c%3D2"
        );
    }

    fn disc_chromium() -> Discovered {
        Discovered {
            family: Some(Family::Chromium),
            profiles: vec![
                DiscoveredProfile {
                    id: "Default".into(),
                    name: "Main".into(),
                    path: "Default".into(),
                    native_default: true,
                },
                DiscoveredProfile {
                    id: "Profile 1".into(),
                    name: "Work".into(),
                    path: "Profile 1".into(),
                    native_default: false,
                },
            ],
            single_profile: None,
            containers: Vec::new(),
        }
    }

    #[test]
    fn choices_collapsed_single_and_expanded_hidden_filtered() {
        let browsers = vec![Browser {
            name: "Chrome".into(),
            exe: r"C:\X\chrome.exe".into(),
            arg_template: vec![],
            is_default: false,
            exists: true,
        }];
        let disc = disc_chromium();
        let mut map = HashMap::new();
        map.insert(normalize_exe(&browsers[0].exe), disc);
        let settings = Settings::default();
        let none: HashSet<String> = HashSet::new();
        let collapsed = build_choices(&browsers, &map, &settings, &none, &none);
        assert_eq!(collapsed.len(), 1);
        assert_eq!(collapsed[0].kind, ChoiceKind::Browser);

        let mut expanded_settings = Settings::default();
        expanded_settings
            .profiles_for_mut(&normalize_exe(&browsers[0].exe))
            .hidden = vec!["Profile 1".to_string()];
        let expanded_browsers: HashSet<String> =
            [normalize_exe(&browsers[0].exe)].into_iter().collect();
        let expanded = build_choices(
            &browsers,
            &map,
            &expanded_settings,
            &expanded_browsers,
            &none,
        );
        // Профиль 1 скрыт: только браузер + Default-подстрока.
        assert_eq!(expanded.len(), 2);
        assert_eq!(expanded[1].kind, ChoiceKind::Profile);
    }

    #[test]
    fn resolve_rule_missing_profile_and_container_transform() {
        let disc = disc_chromium();
        let prefs = BrowserProfiles {
            browser: "x".into(),
            ..BrowserProfiles::default()
        };
        let missing = crate::rules::Rule {
            pattern: "a.com".into(),
            target: "x".into(),
            enabled: true,
            profile: Some(crate::rules::ProfileRef {
                profile: "Profile 9".into(),
                container: None,
            }),
            action: crate::rules::RuleAction::Open,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        };
        assert_eq!(
            resolve_rule(&missing, &disc, Some(&prefs)).0,
            RuleResolve::MissingProfile
        );

        let ok = crate::rules::Rule {
            pattern: "a.com".into(),
            target: "x".into(),
            enabled: true,
            profile: Some(crate::rules::ProfileRef {
                profile: "Profile 1".into(),
                container: None,
            }),
            action: crate::rules::RuleAction::Open,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        };
        let (status, resolved) = resolve_rule(&ok, &disc, Some(&prefs));
        assert_eq!(status, RuleResolve::Launch);
        assert_eq!(resolved.args, vec!["--profile-directory=Profile 1"]);
    }

    #[test]
    fn custom_entry_with_known_stem_gets_no_profiles() {
        let browsers = vec![Browser {
            name: "Chrome".into(),
            exe: r"C:\X\chrome.exe".into(),
            arg_template: vec![],
            is_default: false,
            exists: true,
        }];
        let mut map = HashMap::new();
        map.insert(normalize_exe(&browsers[0].exe), disc_chromium());
        // Тот же exe как найденный — профили есть (развёрнут сессионным набором).
        let settings = Settings::default();
        let none: HashSet<String> = HashSet::new();
        let expanded_browsers: HashSet<String> =
            [normalize_exe(&browsers[0].exe)].into_iter().collect();
        let found_choices = build_choices(&browsers, &map, &settings, &expanded_browsers, &none);
        assert_eq!(found_choices.len(), 3, "{found_choices:?}");
        let with_custom = Settings {
            custom: vec![crate::config::CustomEntry {
                name: "My Chrome".into(),
                command: r"C:\X\chrome.exe".into(),
                args: vec![],
            }],
            ..Settings::default()
        };
        let custom_choices =
            build_choices(&browsers, &map, &with_custom, &expanded_browsers, &none);
        assert_eq!(custom_choices.len(), 1);
        assert_eq!(custom_choices[0].kind, ChoiceKind::Browser);
        assert_eq!(custom_choices[0].profile, None);
    }

    #[test]
    fn containers_follow_profile_session_expansion_without_prefs() {
        let browsers = vec![Browser {
            name: "Firefox".into(),
            exe: r"C:\X\firefox.exe".into(),
            arg_template: vec![],
            is_default: false,
            exists: true,
        }];
        let norm = normalize_exe(&browsers[0].exe);
        let mut disc = disc_chromium();
        disc.containers = vec![(
            "Default".to_string(),
            vec![
                DiscoveredContainer {
                    id: "1".into(),
                    name: "Finance".into(),
                    color: None,
                },
                DiscoveredContainer {
                    id: "2".into(),
                    name: "Craft".into(),
                    color: None,
                },
            ],
        )];
        let mut map = HashMap::new();
        map.insert(norm.clone(), disc);
        let settings = Settings::default(); // без сохранённых prefs профиля
        let expanded_browsers: HashSet<String> = [norm.clone()].into_iter().collect();
        let none: HashSet<String> = HashSet::new();

        // Браузер развёрнут, профиль — нет: подстроки профилей есть, контейнеров нет.
        let collapsed_profile =
            build_choices(&browsers, &map, &settings, &expanded_browsers, &none);
        assert_eq!(collapsed_profile.len(), 3);
        assert!(
            collapsed_profile
                .iter()
                .all(|c| c.kind != ChoiceKind::Container)
        );

        // Профиль развёрнут сессионно: контейнеры появляются.
        let expanded_profiles: HashSet<String> = [format!("{norm}|Default")].into_iter().collect();
        let expanded = build_choices(
            &browsers,
            &map,
            &settings,
            &expanded_browsers,
            &expanded_profiles,
        );
        assert_eq!(expanded.len(), 5);
        assert_eq!(expanded[2].kind, ChoiceKind::Container);

        // Профиль снова свёрнут: контейнеры исчезают.
        let collapsed_again = build_choices(&browsers, &map, &settings, &expanded_browsers, &none);
        assert_eq!(collapsed_again.len(), 3);
    }

    #[test]
    fn stored_ref_only_when_explicit_or_configured() {
        let disc = disc_chromium();
        let prefs = BrowserProfiles::default();
        let browser_choice = Choice {
            browser: 0,
            kind: ChoiceKind::Browser,
            profile: Some("Default".to_string()),
            container: None,
            explicit: false,
        };
        assert_eq!(
            stored_profile_ref(&browser_choice, &disc, Some(&prefs)),
            None
        );
        let profile_choice = Choice {
            browser: 0,
            kind: ChoiceKind::Profile,
            profile: Some("Profile 1".to_string()),
            container: None,
            explicit: true,
        };
        assert_eq!(
            stored_profile_ref(&profile_choice, &disc, Some(&prefs))
                .unwrap()
                .profile,
            "Profile 1"
        );
    }

    #[test]
    fn privacy_args_table_per_family_and_fallbacks() {
        // Таблица mortenn WellKnownBrowsers (PrivacyArgs), по stem exe.
        for exe in [
            r"C:\X\chrome.exe",
            r"C:\X\CHROME.EXE",
            r"C:\X\chromium.exe",
            r"C:\X\brave.exe",
            r"C:\BraveSoftware\Brave-Browser-Beta\Application\brave.exe",
            r"C:\X\vivaldi.exe",
        ] {
            assert_eq!(privacy_launch_arg(exe, false), Some("--incognito"), "{exe}");
        }
        assert_eq!(
            privacy_launch_arg(r"C:\X\msedge.exe", false),
            Some("-inprivate")
        );
        for exe in [r"C:\X\firefox.exe", r"C:\X\zen.exe"] {
            assert_eq!(
                privacy_launch_arg(exe, false),
                Some("-private-window"),
                "{exe}"
            );
        }
        assert_eq!(
            privacy_launch_arg(r"C:\X\opera.exe", false),
            Some("--private")
        );
        assert_eq!(
            privacy_launch_arg(r"C:\Users\X\AppData\Local\Opera\opera\Launcher.exe", false),
            Some("--private")
        );
        // Неизвестные и свои записи: приватного флага нет; приватный запуск
        // их гейт блокирует (см. privacy_gate_*), флаг не додумываем.
        assert_eq!(privacy_launch_arg(r"C:\X\arc.exe", false), None);
        assert_eq!(privacy_launch_arg(r"C:\X\chrome.exe", true), None);
        assert_eq!(privacy_launch_arg("", false), None);
    }

    #[test]
    fn privacy_composes_after_profile_args() {
        let mut disc = disc_chromium();
        disc.family = Some(Family::Chromium);
        let choice = Choice {
            browser: 0,
            kind: ChoiceKind::Profile,
            profile: Some("Profile 1".to_string()),
            container: None,
            explicit: true,
        };
        let resolved = resolve_choice_privacy(&choice, &disc, r"C:\X\chrome.exe", false, true);
        assert_eq!(
            resolved.args,
            ["--profile-directory=Profile 1", "--incognito"]
        );
        // Без приватности и у своих записей — только профильный аргумент.
        // Своя запись сюда доходит только обычным запуском: приватный путь
        // picker на ней останавливает гейт до резолва (privacy_gate_*).
        let plain = resolve_choice_privacy(&choice, &disc, r"C:\X\chrome.exe", false, false);
        assert_eq!(plain.args, ["--profile-directory=Profile 1"]);
        let custom = resolve_choice_privacy(&choice, &disc, r"C:\X\chrome.exe", true, true);
        assert_eq!(custom.args, ["--profile-directory=Profile 1"]);
    }

    #[test]
    fn app_window_supported_only_known_chromium_not_custom() {
        for exe in [
            r"C:\X\chrome.exe",
            r"C:\X\CHROME.EXE",
            r"C:\X\chromium.exe",
            r"C:\X\brave.exe",
            r"C:\BraveSoftware\Brave-Browser-Beta\Application\brave.exe",
            r"C:\BraveSoftware\Brave-Browser-Nightly\Application\brave.exe",
            r"C:\X\vivaldi.exe",
            r"C:\X\msedge.exe",
        ] {
            assert!(app_window_supported(exe, false), "{exe}");
            assert!(!app_window_supported(exe, true), "своя запись: {exe}");
        }
        for exe in [
            r"C:\X\firefox.exe",
            r"C:\X\zen.exe",
            r"C:\X\opera.exe",
            r"C:\X\arc.exe",
            "",
        ] {
            assert!(!app_window_supported(exe, false), "{exe}");
        }
    }

    #[test]
    fn app_gate_allows_chromium_profile_and_blocks_unsupported() {
        let mut disc = disc_chromium();
        disc.family = Some(Family::Chromium);
        let profile = Choice {
            browser: 0,
            kind: ChoiceKind::Profile,
            profile: Some("Profile 1".to_string()),
            container: None,
            explicit: true,
        };
        assert_eq!(
            app_gate(&profile, &disc, r"C:\X\chrome.exe", false, true),
            AppGate::Allowed
        );
        // Без флага окна приложения гейт пропускает любой выбор.
        assert_eq!(
            app_gate(&profile, &disc, r"C:\X\firefox.exe", false, false),
            AppGate::Allowed
        );
        // Не-Chromium семейство, неизвестный stem, своя запись и пустой exe.
        let firefox_disc = Discovered {
            family: Some(Family::Firefox),
            ..Discovered::default()
        };
        assert_eq!(
            app_gate(&profile, &firefox_disc, r"C:\X\firefox.exe", false, true),
            AppGate::BlockedUnknownBrowser
        );
        assert_eq!(
            app_gate(&profile, &disc, r"C:\X\arc.exe", false, true),
            AppGate::BlockedUnknownBrowser
        );
        assert_eq!(
            app_gate(&profile, &disc, r"C:\X\chrome.exe", true, true),
            AppGate::BlockedUnknownBrowser
        );
        assert_eq!(
            app_gate(&profile, &disc, "", false, true),
            AppGate::BlockedUnknownBrowser
        );
        // Контейнер блокирует раньше браузера — даже у неизвестного stem.
        let mut with_container = disc.clone();
        with_container.containers = vec![(
            "Profile 1".to_string(),
            vec![DiscoveredContainer {
                id: "2".into(),
                name: "Finance".into(),
                color: None,
            }],
        )];
        let container_choice = Choice {
            container: Some("2".to_string()),
            ..profile.clone()
        };
        assert_eq!(
            app_gate(
                &container_choice,
                &with_container,
                r"C:\X\chrome.exe",
                false,
                true
            ),
            AppGate::BlockedByContainer
        );
        assert_eq!(
            app_gate(
                &container_choice,
                &with_container,
                r"C:\X\arc.exe",
                false,
                true
            ),
            AppGate::BlockedByContainer
        );
        // Разрешённый правилом запуск: тот же гейт по разрешённому результату.
        let resolved = resolve_choice(&profile, &disc);
        assert_eq!(
            app_gate_resolved(&resolved, &disc, r"C:\X\msedge.exe", false, true),
            AppGate::Allowed
        );
        let mut container_resolved = resolved.clone();
        container_resolved.container_name = Some("Finance".to_string());
        assert_eq!(
            app_gate_resolved(&container_resolved, &disc, r"C:\X\chrome.exe", false, true),
            AppGate::BlockedByContainer
        );
    }

    #[test]
    fn privacy_gate_allows_supported_and_plain_choices() {
        let disc = disc_chromium();
        let browser = Choice {
            browser: 0,
            kind: ChoiceKind::Browser,
            profile: None,
            container: None,
            explicit: false,
        };
        let profile = Choice {
            browser: 0,
            kind: ChoiceKind::Profile,
            profile: Some("Profile 1".to_string()),
            container: None,
            explicit: true,
        };
        // Все поддерживаемые stem из таблицы: строка браузера и профиль.
        for exe in [
            r"C:\X\chrome.exe",
            r"C:\X\chromium.exe",
            r"C:\X\brave.exe",
            r"C:\X\vivaldi.exe",
            r"C:\X\msedge.exe",
            r"C:\X\firefox.exe",
            r"C:\X\zen.exe",
            r"C:\X\opera.exe",
            r"C:\Users\X\AppData\Local\Opera\opera\Launcher.exe",
        ] {
            assert_eq!(
                privacy_gate(&browser, &disc, exe, false, true),
                PrivacyGate::Allowed,
                "{exe}"
            );
            assert_eq!(
                privacy_gate(&profile, &disc, exe, false, true),
                PrivacyGate::Allowed,
                "{exe}"
            );
        }
        // Обычный запуск гейт не трогает — даже у неизвестного браузера.
        assert_eq!(
            privacy_gate(&browser, &disc, r"C:\X\arc.exe", false, false),
            PrivacyGate::Allowed
        );
    }

    #[test]
    fn privacy_gate_blocks_unknown_and_custom_without_flag() {
        let disc = disc_chromium();
        let browser = Choice {
            browser: 0,
            kind: ChoiceKind::Browser,
            profile: None,
            container: None,
            explicit: false,
        };
        let profile = Choice {
            browser: 0,
            kind: ChoiceKind::Profile,
            profile: Some("Profile 1".to_string()),
            container: None,
            explicit: true,
        };
        for (exe, custom) in [
            (r"C:\X\arc.exe", false),
            (r"C:\X\waterfox.exe", false),
            (r"C:\X\example.exe", false),
            (r"C:\X\chrome.exe", true),
            ("", false),
        ] {
            assert_eq!(
                privacy_gate(&browser, &disc, exe, custom, true),
                PrivacyGate::BlockedUnknownFlag,
                "{exe} custom={custom}"
            );
            assert_eq!(
                privacy_gate(&profile, &disc, exe, custom, true),
                PrivacyGate::BlockedUnknownFlag,
                "{exe} custom={custom}"
            );
            // Тот же выбор обычным путём проходит.
            assert_eq!(
                privacy_gate(&profile, &disc, exe, custom, false),
                PrivacyGate::Allowed,
                "{exe} custom={custom}"
            );
        }
    }

    #[test]
    fn privacy_blocked_only_for_container_choices() {
        let mut disc = disc_chromium();
        disc.family = Some(Family::Firefox);
        disc.containers = vec![(
            "Profile 1".into(),
            vec![DiscoveredContainer {
                id: "2".into(),
                name: "Finance".into(),
                color: None,
            }],
        )];
        let profile_only = Choice {
            browser: 0,
            kind: ChoiceKind::Profile,
            profile: Some("Profile 1".to_string()),
            container: None,
            explicit: true,
        };
        let profile_with_container = Choice {
            container: Some("2".to_string()),
            ..profile_only.clone()
        };
        let container = Choice {
            kind: ChoiceKind::Container,
            ..profile_with_container.clone()
        };
        // Приватный запуск профиля без контейнера не блокируется.
        assert_eq!(
            privacy_gate(&profile_only, &disc, r"C:\X\firefox.exe", false, true),
            PrivacyGate::Allowed
        );
        // Контейнер (строка контейнера или профиль с контейнером по умолчанию)
        // блокирует только приватный запуск; обычный проходит как раньше.
        assert_eq!(
            privacy_gate(
                &profile_with_container,
                &disc,
                r"C:\X\firefox.exe",
                false,
                true
            ),
            PrivacyGate::BlockedByContainer
        );
        assert_eq!(
            privacy_gate(&container, &disc, r"C:\X\firefox.exe", false, true),
            PrivacyGate::BlockedByContainer
        );
        assert_eq!(
            privacy_gate(&container, &disc, r"C:\X\firefox.exe", false, false),
            PrivacyGate::Allowed
        );
        // Контейнер важнее флага: даже без известного флага сообщение —
        // про контейнер, а запуск заблокирован в любом случае.
        assert_eq!(
            privacy_gate(&container, &disc, r"C:\X\arc.exe", false, true),
            PrivacyGate::BlockedByContainer
        );
    }

    #[test]
    fn rule_target_choice_visible_profile_container_or_none() {
        let mut disc = disc_chromium();
        disc.containers = vec![(
            "Profile 1".into(),
            vec![DiscoveredContainer {
                id: "2".into(),
                name: "Finance".into(),
                color: None,
            }],
        )];
        let rule = |profile: &str, container: Option<&str>| crate::rules::Rule {
            pattern: "a.com".into(),
            target: "x".into(),
            enabled: true,
            profile: Some(crate::rules::ProfileRef {
                profile: profile.into(),
                container: container.map(str::to_string),
            }),
            action: crate::rules::RuleAction::ShowPicker,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        };
        let hit = rule_target_choice(3, &rule("Profile 1", None), &disc, None).unwrap();
        assert_eq!(hit.browser, 3);
        assert_eq!(hit.kind, ChoiceKind::Profile);
        let hit = rule_target_choice(0, &rule("Profile 1", Some("2")), &disc, None).unwrap();
        assert_eq!(hit.kind, ChoiceKind::Container);
        // Нет профиля в правиле / профиль отсутствует / скрыт — строки браузера.
        let bare = crate::rules::Rule {
            profile: None,
            ..rule("Profile 1", None)
        };
        assert_eq!(rule_target_choice(0, &bare, &disc, None), None);
        assert_eq!(
            rule_target_choice(0, &rule("Profile 9", None), &disc, None),
            None
        );
        let prefs = BrowserProfiles {
            hidden: vec!["Profile 1".to_string()],
            ..BrowserProfiles::default()
        };
        assert_eq!(
            rule_target_choice(0, &rule("Profile 1", None), &disc, Some(&prefs)),
            None
        );
        // Контейнер отсутствует или скрыт — тоже строка браузера целиком.
        assert_eq!(
            rule_target_choice(0, &rule("Profile 1", Some("9")), &disc, None),
            None
        );
        let prefs = BrowserProfiles {
            hidden_containers: vec![("Profile 1".into(), "2".into())],
            ..BrowserProfiles::default()
        };
        assert_eq!(
            rule_target_choice(0, &rule("Profile 1", Some("2")), &disc, Some(&prefs)),
            None
        );
    }

    #[test]
    fn launch_args_per_family() {
        let chromium = DiscoveredProfile {
            id: "Profile 1".into(),
            name: "Work".into(),
            path: "Profile 1".into(),
            native_default: false,
        };
        assert_eq!(
            profile_launch_args(Family::Chromium, &chromium),
            vec!["--profile-directory=Profile 1".to_string()]
        );
        let firefox = DiscoveredProfile {
            id: r"c:\ff\p1".into(),
            name: "Main".into(),
            path: r"C:\FF\P1".into(),
            native_default: true,
        };
        assert_eq!(
            profile_launch_args(Family::Firefox, &firefox),
            vec!["--profile".to_string(), r"C:\FF\P1".to_string()]
        );
    }

    #[test]
    fn gaia_picture_name_fixture_and_opt_out_gate() {
        let ls = r#"{"profile":{"info_cache":{
            "Profile 2":{"gaia_picture_file_name":"Google Profile Picture.png","avatar_icon":"IDR_PROFILE_AVATAR_26"},
            "Profile 4":{"avatar_icon":"IDR_PROFILE_AVATAR_48","use_gaia_picture":false},
            "Profile 5":{"gaia_picture_file_name":"Google Profile Picture.png","use_gaia_picture":false}
        }}}"#;
        assert_eq!(
            gaia_picture_name(ls, "Profile 2").as_deref(),
            Some("Google Profile Picture.png")
        );
        // Встроенный аватар без файла фото: имени нет.
        assert_eq!(gaia_picture_name(ls, "Profile 4"), None);
        assert_eq!(gaia_picture_name(ls, "Nope"), None);
        // Нет ключа use_gaia_picture — разрешено; явный false подавляет.
        assert!(gaia_avatar_allowed(ls, "Profile 2"));
        assert!(!gaia_avatar_allowed(ls, "Profile 5"));
        assert!(gaia_avatar_allowed(ls, "Nope"));
        assert!(gaia_avatar_allowed("broken", "Profile 2"));
    }

    #[test]
    fn avatar_candidates_gaia_first_then_brand_fixed_name() {
        let chrome = Path::new(r"C:\U\Google\Chrome\User Data");
        let got = avatar_candidates(chrome, "Profile 2", Some("Google Profile Picture.png"));
        // Имя из Local State совпало с брендовым — дубля нет.
        assert_eq!(
            got,
            vec![chrome.join("Profile 2").join("Google Profile Picture.png")]
        );
        let got = avatar_candidates(chrome, "Profile 4", None);
        assert_eq!(
            got,
            vec![chrome.join("Profile 4").join("Google Profile Picture.png")]
        );
        let edge = Path::new(r"C:\U\Microsoft\Edge\User Data");
        let got = avatar_candidates(edge, "Default", Some("Edge Profile Picture.png"));
        assert_eq!(
            got,
            vec![edge.join("Default").join("Edge Profile Picture.png")]
        );
        // Неизвестный корень и нет GAIA-имени — кандидатов нет.
        assert!(
            avatar_candidates(Path::new(r"C:\U\Chromium\User Data"), "Default", None).is_empty()
        );
    }

    #[test]
    fn container_icon_color_parsed_and_mapped() {
        let text = r#"{"identities":[
            {"userContextId":1,"name":"Finance","color":"blue","public":true},
            {"userContextId":2,"name":"Craft","color":"purple","public":true},
            {"userContextId":3,"name":"Plain","public":true}
        ]}"#;
        let out = parse_containers_json(text);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].color.as_deref(), Some("blue"));
        assert_eq!(out[1].color.as_deref(), Some("purple"));
        assert_eq!(out[2].color, None);
        assert_eq!(container_color_hex("blue"), Some((0x37, 0xAD, 0xFF)));
        assert_eq!(container_color_hex(" Turquoise "), Some((0x00, 0xC7, 0x9A)));
        assert_eq!(container_color_hex("green"), Some((0x51, 0xCD, 0x00)));
        assert_eq!(container_color_hex("yellow"), Some((0xFF, 0xCB, 0x00)));
        assert_eq!(container_color_hex("orange"), Some((0xFF, 0x9F, 0x00)));
        assert_eq!(container_color_hex("red"), Some((0xFF, 0x61, 0x3D)));
        assert_eq!(container_color_hex("pink"), Some((0xFF, 0x4B, 0xDA)));
        assert_eq!(container_color_hex("purple"), Some((0xAF, 0x51, 0xF5)));
        assert_eq!(container_color_hex("grey"), None);
        assert_eq!(container_color_hex(""), None);
    }

    #[test]
    fn waterfox_stem_maps_to_firefox_family_waterfox_root() {
        let got = family_root(r"C:\Program Files\Waterfox\waterfox.exe");
        assert_eq!(
            got,
            Some((Family::Firefox, r"Waterfox\Waterfox".to_string(), false))
        );
    }
}
