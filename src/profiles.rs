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
