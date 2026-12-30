//! Настройки программы: один JSON-файл. Активный путь — `settings.json` рядом
//! с exe, если такой файл есть (портативный режим), иначе
//! `%LOCALAPPDATA%\Switcheroo\settings.json`; без переменной окружения —
//! рядом с exe. Автоматического переноса между путями нет.
//!
//! Загрузка терпимая: нет файла или битый JSON — значения по умолчанию
//! (системные тема и язык, без порядка, скрытых, своих записей и правил).
//! Запись атомарная: временный файл рядом, затем rename поверх.

use crate::browsers::{
    Browser, exe_stem, expanded_command_exe, normalize_exe, normalized_command_exe,
};
use crate::file_link::FileRule;
use crate::rules::Rule;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Тема окна из настроек (выбор пользователя; по умолчанию — системная).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeCfg {
    #[default]
    System,
    Light,
    Dark,
    /// Высокий контраст: палитра из системных цветов Windows (см. accent.rs).
    #[serde(rename = "high-contrast-system")]
    HighContrastSystem,
}

/// Язык интерфейса из настроек (по умолчанию — системный при первой загрузке).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LangCfg {
    Ru,
    En,
}

impl LangCfg {
    /// Системный язык: русский UI Windows (LANGID 0x19) или локаль ru*;
    /// та же семантика, что у `anvil_ui::lang::system_language`, но без
    /// зависимости от UI-набора (модуль общий для egui- и GPUI-бинарников).
    fn system() -> Self {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // SAFETY: функция без аргументов и побочных эффектов, читает язык UI.
            let id = unsafe { GetUserDefaultUILanguage() };
            if id & 0x3FF == 0x19 {
                LangCfg::Ru
            } else {
                LangCfg::En
            }
        }
        #[cfg(not(windows))]
        {
            let vars = ["LC_ALL", "LC_MESSAGES", "LANG"];
            let russian = vars
                .iter()
                .filter_map(|v| std::env::var(v).ok())
                .find(|v| !v.is_empty());
            if russian.is_some_and(|v| v.starts_with("ru")) {
                LangCfg::Ru
            } else {
                LangCfg::En
            }
        }
    }
}

/// Плотность строк окна выбора (высота строк и слот значка; по умолчанию —
/// компактно, как раньше; старый settings.json без поля грузится компактно).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PickerDensity {
    #[default]
    Compact,
    Large,
}

/// Положение окна выбора при открытии (решение владельца 12.12.2026):
/// у курсора — прежнее поведение и значение по умолчанию (старый
/// settings.json без поля читается так же), по центру экрана — центр
/// рабочей области активного монитора у курсора, последнее положение —
/// фактическая внешняя точка после ручного перемещения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PickerPosition {
    #[default]
    AtCursor,
    Centered,
    Last,
}

/// Что делать, когда ни одно правило не совпало (решение владельца,
/// пункт #10): обычный показ окна выбора (прежнее поведение и значение по
/// умолчанию; старый `settings.json` без поля читается так же и в файл
/// значение не пишется), прямой запуск единственного запущенного доступного
/// браузера (видимого в окне выбора, с exe на диске; ноль или несколько —
/// снова окно выбора, без угадывания) или прямой запуск выбранного
/// запасного браузера с его профилем ([`FallbackTarget`]; недоступность
/// цели, профиля или ошибка запуска — окно выбора). Совпавшее правило —
/// в том числе «Не открывать» — всегда старше этой настройки, а удержанный
/// Shift при открытии ссылки старше её: показ окна выбора. Единый алгоритм
/// решения — `no_match::decide` (CLI, IPC и проверка ссылки в настройках).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NoMatchAction {
    #[default]
    Picker,
    OnlyRunningBrowser,
    FallbackBrowser,
}

fn no_match_is_picker(action: &NoMatchAction) -> bool {
    *action == NoMatchAction::Picker
}

/// Запасной браузер (нормализованный exe) и его необязательный
/// профиль/контейнер для [`NoMatchAction::FallbackBrowser`]; без профиля —
/// эффективный профиль по умолчанию браузера, как у правила без профиля.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FallbackTarget {
    pub browser: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<crate::rules::ProfileRef>,
}

/// Своя запись браузера: имя, команда (путь к exe), шаблон аргументов с `%1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEntry {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

impl CustomEntry {
    /// Имя для показа: введённое или имя файла команды.
    pub fn display_name(&self) -> String {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            exe_stem(&self.command)
        } else {
            trimmed.to_owned()
        }
    }
}

/// Настройки профилей одного браузера (по нормализованному exe).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BrowserProfiles {
    pub browser: String,
    /// Профиль по умолчанию из настроек; `None` — нативный default браузера.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default)]
    pub hidden: Vec<String>,
    /// Контейнер по умолчанию на профиль: (профиль, контейнер).
    #[serde(default)]
    pub default_containers: Vec<(String, String)>,
    #[serde(default)]
    pub hidden_containers: Vec<(String, String)>,
}

pub const WINDOW_MIN_HEIGHT: f32 = 300.0;
pub const WINDOW_MAX_HEIGHT: f32 = 720.0;
pub const WINDOW_DEFAULT_HEIGHT: f32 = 420.0;

/// Все сохраняемые настройки в одном файле.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: ThemeCfg,
    #[serde(default = "default_language")]
    pub language: LangCfg,
    /// Порядок браузеров по нормализованному exe; пустой — порядок обнаружения.
    #[serde(default)]
    pub browser_order: Vec<String>,
    /// Скрытые из окна выбора браузеры по нормализованному exe.
    #[serde(default)]
    pub hidden: Vec<String>,
    /// Удалённые найденные браузеры (надгробия) по нормализованному exe:
    /// не показываются ни в настройках, ни в окне выбора до обновления списка.
    #[serde(default)]
    pub removed: Vec<String>,
    /// Последняя высота окна настроек; `None` — ещё не менялась (420).
    #[serde(default)]
    pub window_height: Option<f32>,
    /// Масштаб текста интерфейса, проценты (100/125/150); прочие значения
    /// при загрузке приводятся к 100 геттером `font_scale_pct`.
    #[serde(default)]
    pub font_scale: u8,
    /// Плотность строк окна выбора; отсутствует в старом файле — компактно.
    #[serde(default)]
    pub picker_density: PickerDensity,
    /// Положение окна выбора; отсутствует в старом файле — у курсора.
    #[serde(default)]
    pub picker_position: PickerPosition,
    /// Последняя фактическая внешняя позиция окна выбора, физические px
    /// виртуального экрана (левый верхний угол, отрицательные значения —
    /// левее/выше основного монитора); `None` — ещё не сохранялась.
    /// Записывается только в режиме `PickerPosition::Last` при закрытии
    /// picker (см. `record_picker_last_position`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picker_last_position: Option<[i32; 2]>,
    #[serde(default)]
    pub custom: Vec<CustomEntry>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Настройки профилей по браузеру; отсутствует — профиль по умолчанию браузера.
    #[serde(default)]
    pub profiles: Vec<BrowserProfiles>,
    /// Проверять обновления при открытии окна настроек (не в окне выбора);
    /// по умолчанию — как у `CommonSettings` кита: включено.
    #[serde(default = "default_check_updates")]
    pub check_updates: bool,
    /// Предлагать пред-выпуски; по умолчанию — как у кита: выключено.
    #[serde(default)]
    pub prerelease: bool,
    /// Версия, которую пользователь пропустил («Пропустить» в баннере кита).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_version: Option<String>,
    /// Очищать адреса от трекинг-параметров (`utm_*`, `fbclid`/`gclid` и др.) до
    /// маршрутизации; по умолчанию выключено, старый файл без поля — выключено.
    /// Подписанные ссылки очистка не трогает (см. `url_clean.rs`).
    #[serde(default)]
    pub clean_tracking: bool,
    /// Распаковывать известные обёртки-редиректы (Outlook Safe Links,
    /// Facebook) для показа и правил — локально, без запросов; старый файл
    /// без поля читается включённым (функция по умолчанию работает).
    #[serde(default = "default_unwrap_known_links")]
    pub unwrap_known_links: bool,
    /// Открывать корпоративную ссылку сразу на настоящий адрес, минуя
    /// проверку Safe Links; по умолчанию — через Safe Links (оригинал),
    /// прямой переход — только эта опция или явное переключение в picker.
    #[serde(default)]
    pub open_safelinks_directly: bool,
    /// Что делать при отсутствии совпавшего правила; отсутствует в старом
    /// файле (и не пишется при `Picker`) — обычное окно выбора.
    #[serde(default, skip_serializing_if = "no_match_is_picker")]
    pub no_match: NoMatchAction,
    /// Запасной браузер с профилем для режима `FallbackBrowser`; хранится и
    /// при других режимах (переключение режима цель не стирает), без
    /// выбранной цели запасной режим на маршруте ведёт в окно выбора.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_match_fallback: Option<FallbackTarget>,
    /// Выбранное пользователем сочетание горячей клавиши собственного
    /// ярлыка `--clipboard` (канонический вид `Ctrl+Alt+B`); отсутствие —
    /// программа предложит `Ctrl+Alt+B`, но ярлык сам не создаёт.
    /// Старый файл без поля читается без выбора.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipboard_hotkey: Option<String>,
    /// Спрашивать при равной наивысшей специфичности нескольких правил
    /// (URL и источник) с разными целями: окно выбора показывает только
    /// соперничающие варианты вместо прямого запуска первого по порядку.
    /// Выключено — прежнее поведение: побеждает более раннее правило.
    /// Старый settings.json без поля читается включённым (новый показ —
    /// по умолчанию для 0.7.0); явный `false` сохраняется и отключает.
    #[serde(default = "default_ask_on_rule_tie")]
    pub ask_on_rule_tie: bool,
    /// Вести необязательный журнал решений рядом с этим файлом
    /// (`journal.jsonl`, см. `journal.rs`); по умолчанию выключено, старый
    /// файл без поля читается выключенным, выключенное значение в файл не
    /// пишется (прежний формат у нетронутых настроек не меняется).
    #[serde(default, skip_serializing_if = "journal_is_off")]
    pub journal_enabled: bool,
    /// Распознавать локальные файлы `.html`/`.htm` и адреса `file://` как
    /// отдельный вход окна выбора (см. `file_link.rs`): по умолчанию
    /// выключено, старый файл без поля читается выключенным и в файл
    /// значение не пишется. Регистрацию обработчиком файлов программа не
    /// делает ни при каком значении — вызов только аргументом команды
    /// (или пересылкой уже работающему экземпляру по IPC).
    #[serde(default, skip_serializing_if = "flag_is_false")]
    pub local_files: bool,
    /// Правила «папка → браузер» для локальных файлов (папка действует и на
    /// подпапки, см. `file_link::file_rule_match`); отсутствуют в старом
    /// файле — пустой список, в файл пустой список не пишется.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_rules: Vec<FileRule>,
    /// Папка резервных копий настроек, выбранная пользователем; отсутствует
    /// (или пусто) — папка `backups` рядом с exe программы (решение владельца
    /// 16.12.2026). В старом файле поля нет — значение по умолчанию.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backups_folder: Option<String>,
}

fn journal_is_off(enabled: &bool) -> bool {
    !*enabled
}

fn flag_is_false(flag: &bool) -> bool {
    !*flag
}
fn default_ask_on_rule_tie() -> bool {
    true
}

fn default_unwrap_known_links() -> bool {
    true
}

/// По умолчанию проверки обновлений включены — значение `CommonSettings::default()` кита.
fn default_check_updates() -> bool {
    true
}

fn default_language() -> LangCfg {
    LangCfg::system()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeCfg::System,
            language: default_language(),
            browser_order: Vec::new(),
            hidden: Vec::new(),
            removed: Vec::new(),
            window_height: None,
            font_scale: 100,
            picker_density: PickerDensity::Compact,
            picker_position: PickerPosition::AtCursor,
            picker_last_position: None,
            custom: Vec::new(),
            rules: Vec::new(),
            profiles: Vec::new(),
            check_updates: default_check_updates(),
            prerelease: false,
            skip_version: None,
            clean_tracking: false,
            unwrap_known_links: true,
            open_safelinks_directly: false,
            no_match: NoMatchAction::Picker,
            no_match_fallback: None,
            clipboard_hotkey: None,
            ask_on_rule_tie: true,
            journal_enabled: false,
            local_files: false,
            file_rules: Vec::new(),
            backups_folder: None,
        }
    }
}

/// Активный путь настроек по каталогу exe и `%LOCALAPPDATA%`: файл рядом с
/// exe выигрывает, если существует (портативный режим); иначе путь в
/// LOCALAPPDATA; без переменной (или пустой) — рядом с exe.
pub fn resolve_settings_path(exe_dir: &Path, local_app_data: Option<PathBuf>) -> PathBuf {
    let beside = exe_dir.join("settings.json");
    if beside.exists() {
        return beside;
    }
    if let Some(local) = local_app_data.filter(|p| !p.as_os_str().is_empty()) {
        return local.join("Switcheroo").join("settings.json");
    }
    beside
}

/// Куда сохранять: активный путь (см. `resolve_settings_path`).
pub fn settings_path() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from);
    match std::env::current_exe() {
        Ok(exe) => exe
            .parent()
            .map(|dir| resolve_settings_path(dir, local.clone())),
        Err(_) => local.map(|l| l.join("Switcheroo").join("settings.json")),
    }
}

/// Единая норма своей записи: exe поля «Команда» с раскрытыми `%VAR%` и
/// снятыми кавычками. Ею помечаются строки, находится редактируемая запись
/// и сверяются правила — та же форма, что у нормализованного exe строки
/// браузера (см. [`effective_browsers`]).
pub fn custom_norm(command: &str) -> String {
    normalized_command_exe(command, &crate::browsers::current_env())
}

/// Файл команды своей записи существует на диске (после раскрытия `%VAR%`
/// и снятия кавычек). Неблокирующая подсказка редактора: отсутствующий путь
/// предупреждает, но запись сохранить можно.
pub fn command_path_exists(command: &str) -> bool {
    let exe = expanded_command_exe(command, &crate::browsers::current_env());
    !exe.is_empty() && Path::new(&exe).is_file()
}

/// Каталог резервных копий: выбранная пользователем папка, иначе `backups`
/// рядом с exe программы (решение владельца 16.12.2026); без каталога exe —
/// рядом с активным файлом настроек. Чистая часть [`backups_dir_with`].
pub fn resolve_backups_dir(
    exe_dir: Option<&Path>,
    active_path: &Path,
    custom: Option<&str>,
) -> PathBuf {
    if let Some(custom) = custom.map(str::trim).filter(|s| !s.is_empty()) {
        return PathBuf::from(custom);
    }
    if let Some(dir) = exe_dir {
        return dir.join("backups");
    }
    match active_path.parent() {
        Some(parent) => parent.join("backups"),
        None => PathBuf::from("backups"),
    }
}

/// Каталог резервных копий с учётом сохранённой пользователем папки
/// (`Settings::backups_folder`): по умолчанию `backups` рядом с exe программы.
pub fn backups_dir_with(active_path: &Path, custom: Option<&str>) -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()));
    resolve_backups_dir(exe_dir.as_deref(), active_path, custom)
}

/// Каталог резервных копий по умолчанию (без пользовательской папки).
pub fn backups_dir(active_path: &Path) -> PathBuf {
    backups_dir_with(active_path, None)
}

/// Читаемый путь папки резервных копий: сохранённая пользователем или
/// `backups` рядом с exe (без создания каталога).
pub fn backups_dir_display(active_path: &Path, custom: Option<&str>) -> String {
    backups_dir_with(active_path, custom).display().to_string()
}

/// Метка времени имени копии `YYYYMMDD-HHMMSS` по секундам от Unix-эпохи (UTC).
pub fn backup_stamp(epoch_secs: u64) -> String {
    let days = (epoch_secs / 86_400) as i64;
    let secs = epoch_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Текущая метка времени имени копии (UTC).
pub fn backup_stamp_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    backup_stamp(secs)
}

/// Дата по дням от 1970-01-01 (алгоритм Говарда Хайннана).
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

/// Свободный путь копии с меткой; занятое имя получает суффикс `-2`, `-3`, …
fn unique_backup_path(dir: &Path, stamp: &str) -> PathBuf {
    let mut candidate = dir.join(format!("settings-{stamp}.json"));
    let mut n = 2u32;
    while candidate.exists() {
        candidate = dir.join(format!("settings-{stamp}-{n}.json"));
        n += 1;
    }
    candidate
}

/// Экспорт: побайтовая копия активного файла в указанную папку копий.
pub fn export_settings_copy_in(
    active_path: &Path,
    dir: &Path,
    stamp: &str,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let target = unique_backup_path(dir, stamp);
    std::fs::copy(active_path, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

/// Экспорт по умолчанию: копия в `backups` рядом с exe (или рядом с
/// активным файлом настроек, если каталог exe неизвестен).
pub fn export_settings_copy(active_path: &Path, stamp: &str) -> Result<PathBuf, String> {
    let dir = backups_dir(active_path);
    export_settings_copy_in(active_path, &dir, stamp)
}

/// Резервные копии из указанной папки, новые — первыми (имена с меткой
/// времени сортируются хронологически); только `.json`.
pub fn list_backups_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    found.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    found
}

/// Резервные копии из папки по умолчанию (`backups` рядом с exe/настройками).
pub fn list_backups(active_path: &Path) -> Vec<PathBuf> {
    list_backups_in(&backups_dir(active_path))
}

/// Строгая проверка файла настроек: разбор полностью, без запасных значений.
pub fn validate_settings_file(path: &Path) -> Result<Settings, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Импорт: строгая проверка выбранной копии, затем атомарная замена активного
/// файла её байтами. При ошибке проверки активный файл не тронут.
pub fn import_settings_file(active_path: &Path, chosen: &Path) -> Result<Settings, String> {
    let parsed = validate_settings_file(chosen)?;
    let bytes = std::fs::read(chosen).map_err(|e| e.to_string())?;
    atomic_write_bytes(active_path, &bytes)?;
    Ok(parsed)
}

/// Сброс: значения по умолчанию в активный файл; возвращает их.
pub fn reset_settings_file(active_path: &Path) -> Result<Settings, String> {
    let defaults = Settings::default();
    defaults.save_to(active_path)?;
    Ok(defaults)
}

/// Атомарная запись байтов: временный файл рядом, затем rename поверх.
/// Общая с MRU-состоянием (`mru.rs`): тот же приём записи рядом с файлом.
pub(crate) fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut tmp = path.to_path_buf();
    tmp.set_extension("json.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(first) => {
            // Windows rename поверх существующего файла может отказать — убираем старый и повторяем.
            let _ = std::fs::remove_file(path);
            std::fs::rename(&tmp, path).map_err(|e| format!("{first}; retry: {e}"))
        }
    }
}

impl Settings {
    /// Загрузить с обычного пути; любая проблема — настройки по умолчанию.
    pub fn load() -> Self {
        match settings_path() {
            Some(path) => Self::load_from(&path),
            None => Self::default(),
        }
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// Сохранить на обычный путь; ошибка молча не теряется вызывающим (лог в main).
    pub fn save(&self) -> Result<(), String> {
        match settings_path() {
            Some(path) => self.save_to(&path),
            None => Err("settings path is unavailable".to_string()),
        }
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        atomic_write_bytes(path, text.as_bytes())
    }

    /// Записать последнюю позицию окна выбора на обычный путь — см.
    /// [`record_picker_last_position_to`]: файл перечитывается, поэтому
    /// прочие изменения на диске не затираются копией из открытого окна.
    pub fn record_picker_last_position(position: [i32; 2]) -> Result<(), String> {
        match settings_path() {
            Some(path) => record_picker_last_position_to(&path, position),
            None => Err("settings path is unavailable".to_string()),
        }
    }

    pub fn is_custom(&self, normalized_exe: &str) -> bool {
        self.custom
            .iter()
            .any(|entry| custom_norm(&entry.command) == normalized_exe)
    }

    pub fn is_hidden(&self, normalized_exe: &str) -> bool {
        self.hidden.iter().any(|h| h == normalized_exe)
    }

    pub fn set_hidden(&mut self, normalized_exe: &str, hidden: bool) {
        if hidden {
            if !self.is_hidden(normalized_exe) {
                self.hidden.push(normalized_exe.to_string());
            }
        } else {
            self.hidden.retain(|h| h != normalized_exe);
        }
    }

    /// Высота окна настроек для показа: сохранённая в границах 300..720, иначе 420.
    pub fn settings_window_height(&self) -> f32 {
        self.window_height
            .map(|h| h.clamp(WINDOW_MIN_HEIGHT, WINDOW_MAX_HEIGHT))
            .unwrap_or(WINDOW_DEFAULT_HEIGHT)
    }

    pub fn set_window_height(&mut self, height: f32) {
        self.window_height = Some(height.clamp(WINDOW_MIN_HEIGHT, WINDOW_MAX_HEIGHT));
    }

    /// Масштаб текста для показа: только 100/125/150, остальное — 100.
    pub fn font_scale_pct(&self) -> u8 {
        match self.font_scale {
            125 => 125,
            150 => 150,
            _ => 100,
        }
    }

    pub fn is_removed(&self, normalized_exe: &str) -> bool {
        self.removed.iter().any(|r| r == normalized_exe)
    }

    pub fn profiles_for(&self, normalized_exe: &str) -> Option<&BrowserProfiles> {
        self.profiles.iter().find(|p| p.browser == normalized_exe)
    }

    pub fn profiles_for_mut(&mut self, normalized_exe: &str) -> &mut BrowserProfiles {
        if let Some(pos) = self
            .profiles
            .iter()
            .position(|p| p.browser == normalized_exe)
        {
            return &mut self.profiles[pos];
        }
        self.profiles.push(BrowserProfiles {
            browser: normalized_exe.to_string(),
            ..BrowserProfiles::default()
        });
        self.profiles.last_mut().expect("just pushed")
    }

    /// Текущий порядок по нормализованным exe видимых строк окна настроек и picker.
    pub fn record_order(&mut self, browsers: &[Browser]) {
        self.browser_order = browsers.iter().map(|b| normalize_exe(&b.exe)).collect();
    }
}

/// Сохранить последнюю позицию окна выбора в файл `path`: активный файл
/// перечитывается с диска, меняется только `picker_last_position`
/// (та же позиция — без записи), прочие поля с диска сохраняются как есть —
/// закрытие picker не перезаписывает изменения, сделанные после его загрузки.
pub fn record_picker_last_position_to(path: &Path, position: [i32; 2]) -> Result<(), String> {
    let mut fresh = Settings::load_from(path);
    if fresh.picker_last_position == Some(position) {
        return Ok(());
    }
    fresh.picker_last_position = Some(position);
    fresh.save_to(path)
}

/// Запомнить выбор для сайта: общее правило (без условия по источнику) с тем
/// же нормализованным шаблоном и профилем заменяется (цель и включённость) и
/// двигается в начало списка — ничья при равном шаблоне выигрывает более
/// раннее правило. Правило с условием по источнику — другая идентичность
/// (как в [`crate::rules::find_duplicate_rule`]) и запоминанием не трогается:
/// запомненное из окна выбора всегда общее. Новое правило тоже в начало.
pub fn upsert_rule(
    settings: &mut Settings,
    pattern: &str,
    target_exe: &str,
    profile: Option<crate::rules::ProfileRef>,
) {
    let pat = crate::rules::normalize_pattern_text(pattern);
    let target = normalize_exe(target_exe);
    settings.rules.retain(|r| {
        !(crate::rules::normalize_pattern_text(&r.pattern) == pat
            && r.profile == profile
            && crate::rules::rule_source(r).is_none())
    });
    settings.rules.insert(
        0,
        Rule {
            pattern: pat,
            target,
            enabled: true,
            profile,
            action: crate::rules::RuleAction::Open,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        },
    );
}

/// Запомнить выбор для папки локального файла: правило с той же
/// нормализованной папкой и тем же профилем заменяется (цель и включённость)
/// и двигается в начало списка — зеркало [`upsert_rule`] для доменов.
/// Ненормализуемая папка (сетевая, относительная, с масками) — тихий отказ:
/// запоминание вызывается только для уже признанного файла, так что отказ
/// здесь означал бы битую папку в самом вызове, а не ввод пользователя.
pub fn upsert_file_rule(
    settings: &mut Settings,
    folder: &str,
    target_exe: &str,
    profile: Option<crate::rules::ProfileRef>,
) {
    let Some(folder) = crate::file_link::normalize_folder(folder) else {
        return;
    };
    let target = normalize_exe(target_exe);
    settings.file_rules.retain(|r| {
        // Идентичность папки на Windows не различает регистр и вид слэшей —
        // та же нормализация, что у совпадения правил.
        !(crate::file_link::normalize_folder(&r.folder)
            .is_some_and(|existing| existing.eq_ignore_ascii_case(&folder))
            && r.profile == profile)
    });
    settings.file_rules.insert(
        0,
        FileRule {
            folder,
            target,
            enabled: true,
            profile,
        },
    );
}

/// Конкурирующее правило, которое реально победит запомненное: точная
/// симуляция запоминания ([`upsert_rule`] на копии списка) и единый
/// резолвер (`rules::best_rule_for_target_source`) для полного адреса
/// ссылки и источника показа. `Some(rule)` — победитель не новое правило:
/// существующее правило сильнее по специфичности URL (класс/порт/путь/метки,
/// например включённый `=host` или `host:3000`) или по совпадению источника
/// при равном шаблоне, и запомненное применится только после его правки;
/// прежние правила при этом не двигаются и не удаляются — `upsert` снимает
/// лишь то же общее правило (тот же нормализованный шаблон и профиль),
/// которое новое заменяет. `None` — новое правило победит (включая случаи,
/// когда конкурирующее выключено: резолвер его пропускает). Запоминаемое
/// правило по-прежнему голый хост ссылки без источника. В спрашивающем
/// режиме (`ask_on_rule_tie`) ничья запомненного (оно ставится первым)
/// с другой целью тоже предупреждение: само оно не откроется, окно
/// покажет соперничающие варианты.
fn remember_competitor_for_target_source(
    settings: &Settings,
    target: &crate::rules::Target,
    target_exe: &str,
    profile: Option<crate::rules::ProfileRef>,
    source_exe: Option<&str>,
) -> Option<Rule> {
    let mut simulated = settings.clone();
    upsert_rule(&mut simulated, &target.host, target_exe, profile.clone());
    let is_new = |rule: &Rule| {
        rule.pattern == crate::rules::normalize_pattern_text(&target.host)
            && rule.target == normalize_exe(target_exe)
            && rule.profile == profile
            && rule.action == crate::rules::RuleAction::Open
            && crate::rules::rule_source(rule).is_none()
    };
    if !settings.ask_on_rule_tie {
        // Прежнее поведение: ничья решается порядком, новое правило первое.
        let winner =
            crate::rules::best_rule_for_target_source(target, &simulated.rules, source_exe)?;
        return if is_new(winner.rule) {
            None
        } else {
            Some(winner.rule.clone())
        };
    }
    // Спрашивающий режим: ничья с другой целью не даст запомненному
    // открыться само — окно покажет соперничающие варианты, поэтому
    // первое встречное правило ничьи — честное предупреждение превью.
    match crate::rules::best_resolution_for_target_source(target, &simulated.rules, source_exe) {
        crate::rules::RuleResolution::None => None,
        crate::rules::RuleResolution::Winner(winner) => {
            if is_new(winner.rule) {
                None
            } else {
                Some(winner.rule.clone())
            }
        }
        crate::rules::RuleResolution::Tie(reps) => reps
            .iter()
            .find(|rep| !is_new(rep.rule))
            .map(|rep| rep.rule.clone()),
    }
}

/// Конкурент запоминания для голого хоста без источника (прежняя точка входа).
#[allow(dead_code)]
pub fn remember_competitor(
    settings: &Settings,
    host: &str,
    target_exe: &str,
    profile: Option<crate::rules::ProfileRef>,
) -> Option<Rule> {
    remember_competitor_for_source(settings, host, target_exe, profile, None)
}

/// Конкурент запоминания для голого хоста при известном источнике показа.
pub fn remember_competitor_for_source(
    settings: &Settings,
    host: &str,
    target_exe: &str,
    profile: Option<crate::rules::ProfileRef>,
    source_exe: Option<&str>,
) -> Option<Rule> {
    let mut host = host.trim().to_lowercase();
    while host.ends_with('.') {
        host.pop();
    }
    remember_competitor_for_target_source(
        settings,
        &crate::rules::Target {
            host,
            port: None,
            path: "/".to_string(),
        },
        target_exe,
        profile,
        source_exe,
    )
}

/// Конкурент запоминания для текста ссылки без источника: порт- и
/// путь-шаблоны, совпавшие именно с этой ссылкой, честно предупреждают.
#[allow(dead_code)]
pub fn remember_competitor_for_url(
    settings: &Settings,
    url: &str,
    target_exe: &str,
    profile: Option<crate::rules::ProfileRef>,
) -> Option<Rule> {
    remember_competitor_for_url_source(settings, url, target_exe, profile, None)
}

/// Конкурент запоминания для текста ссылки при известном источнике —
/// точка превью карточки запоминания в picker.
pub fn remember_competitor_for_url_source(
    settings: &Settings,
    url: &str,
    target_exe: &str,
    profile: Option<crate::rules::ProfileRef>,
    source_exe: Option<&str>,
) -> Option<Rule> {
    let target = crate::rules::target_of(url);
    remember_competitor_for_target_source(settings, &target, target_exe, profile, source_exe)
}

/// Поднять правило на одну позицию (порядок списка правил — ничья при
/// равном совпадении выигрывает более раннее). Граница и выход за конец —
/// без изменений; правило со своим профилем двигается целиком.
pub fn move_rule_up(rules: &mut [Rule], index: usize) -> bool {
    if index == 0 || index >= rules.len() {
        return false;
    }
    rules.swap(index - 1, index);
    true
}

/// Опустить правило на одну позицию; см. [`move_rule_up`].
pub fn move_rule_down(rules: &mut [Rule], index: usize) -> bool {
    if index + 1 >= rules.len() {
        return false;
    }
    rules.swap(index, index + 1);
    true
}

/// Вычистить из настроек профилей ссылки на исчезнувшие профили/контейнеры:
/// записи браузеров, которых нет в обнаружении, убираются целиком.
pub fn prune_profile_prefs(
    settings: &mut Settings,
    discovered: &std::collections::HashMap<String, crate::profiles::Discovered>,
) {
    let mut kept: Vec<BrowserProfiles> = Vec::new();
    for mut prefs in std::mem::take(&mut settings.profiles) {
        let Some(disc) = discovered.get(&prefs.browser) else {
            continue;
        };
        let profile_ids: std::collections::HashSet<&str> = disc
            .profiles
            .iter()
            .map(|p| p.id.as_str())
            .chain(disc.single_profile.iter().map(|s| s.as_str()))
            .collect();
        if prefs
            .default
            .as_deref()
            .is_some_and(|id| !profile_ids.contains(id))
        {
            prefs.default = None;
        }
        prefs.hidden.retain(|id| profile_ids.contains(id.as_str()));
        let container_exists = |(profile_id, container_id): &(String, String)| {
            disc.containers_of(profile_id)
                .iter()
                .any(|c| &c.id == container_id)
        };
        prefs.default_containers.retain(container_exists);
        prefs.hidden_containers.retain(container_exists);
        kept.push(prefs);
    }
    settings.profiles = kept;
}

/// Найденные плюс свои записи без применённого порядка и без отсева
/// скрытых/удалённых: входной порядок обнаружения, свои — в конец.
fn merged_browsers(found: Vec<Browser>, settings: &Settings) -> Vec<Browser> {
    let found_norms: HashSet<String> = found.iter().map(|b| normalize_exe(&b.exe)).collect();
    let env = crate::browsers::current_env();
    let mut merged = found;
    for custom in &settings.custom {
        // Кавычки сняты, %VAR% раскрыты — как у найденных строк, иначе путь
        // с пробелами в кавычках или переменной не сверится ни с дублем,
        // ни с диском.
        let exe = expanded_command_exe(&custom.command, &env);
        let norm = normalize_exe(&exe);
        if norm.is_empty() || found_norms.contains(&norm) {
            continue;
        }
        if merged.iter().any(|b| normalize_exe(&b.exe) == norm) {
            continue;
        }
        let exists = Path::new(&exe).is_file();
        merged.push(Browser {
            name: custom.display_name(),
            exe,
            arg_template: custom.args.clone(),
            is_default: false,
            exists,
        });
    }
    merged
}

/// Причина пустого списка окна выбора, когда доступных браузеров нет:
/// «нет установленных» отдельно от «все скрыты/исключены».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerEmptyReason {
    /// Ни найденных, ни своих браузеров нет.
    NoInstalled,
    /// Браузеры есть, но все скрыты или удалены (надгробия) в настройках.
    AllHiddenOrRemoved,
}

/// Причина пустого picker по найденным и настройкам: `None` — видимый выбор
/// есть. Скрытие профиля браузер не убирает, поэтому смотрим только строки.
pub fn picker_empty_reason(found: &[Browser], settings: &Settings) -> Option<PickerEmptyReason> {
    let merged = merged_browsers(found.to_vec(), settings);
    let any_visible = merged.iter().any(|browser| {
        let norm = normalize_exe(&browser.exe);
        !settings.is_removed(&norm) && !settings.is_hidden(&norm)
    });
    if any_visible {
        None
    } else if merged.is_empty() {
        Some(PickerEmptyReason::NoInstalled)
    } else {
        Some(PickerEmptyReason::AllHiddenOrRemoved)
    }
}

/// Эффективный список браузеров: найденные + свои, с применённым порядком.
/// `include_hidden` — для окна настроек и правил (полный список); picker зовёт с `false`.
/// Пустой сохранённый порядок сохраняет входной порядок как есть.
pub fn effective_browsers(
    found: Vec<Browser>,
    settings: &Settings,
    include_hidden: bool,
) -> Vec<Browser> {
    let mut merged = merged_browsers(found, settings);
    if !settings.browser_order.is_empty() {
        let rank: std::collections::HashMap<&str, usize> = settings
            .browser_order
            .iter()
            .enumerate()
            .map(|(i, exe)| (exe.as_str(), i))
            .collect();
        let mut indexed: Vec<(usize, Browser)> = merged.into_iter().enumerate().collect();
        indexed.sort_by_key(|(_, b)| {
            let norm = normalize_exe(&b.exe);
            rank.get(norm.as_str()).copied().unwrap_or(usize::MAX)
        });
        // sort_by_key стабилен: неизвестные (MAX) сохраняют входной относительный порядок.
        merged = indexed.into_iter().map(|(_, b)| b).collect();
    }
    merged.retain(|b| !settings.is_removed(&normalize_exe(&b.exe)));
    if !include_hidden {
        merged.retain(|b| !settings.is_hidden(&normalize_exe(&b.exe)));
    }
    merged
}

/// Пересканирование реестра: восстанавливает удалённые найденные записи,
/// ложно присутствующие в новом обнаружении, и возвращает полный список
/// для окна настроек. Восстановленные теряют надгробие, скрытость и место
/// в сохранённом порядке (встают в конец в порядке обнаружения); слияние
/// строго по нормализованному exe — повторов против своих записей не возникает.
/// Повторный вызов без изменений даёт тот же список и то же состояние.
pub fn rescan(found: Vec<Browser>, settings: &mut Settings) -> Vec<Browser> {
    let found_norms: HashSet<String> = found.iter().map(|b| normalize_exe(&b.exe)).collect();
    let restored: Vec<String> = settings
        .removed
        .iter()
        .filter(|r| found_norms.contains(*r))
        .cloned()
        .collect();
    if !restored.is_empty() {
        settings.removed.retain(|r| !restored.contains(r));
        settings.hidden.retain(|h| !restored.contains(h));
        settings.browser_order.retain(|o| !restored.contains(o));
    }
    let rows = effective_browsers(found, settings, true);
    settings.record_order(&rows);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser(name: &str, exe: &str, default: bool) -> Browser {
        Browser {
            name: name.to_string(),
            exe: exe.to_string(),
            arg_template: vec!["%1".to_string()],
            is_default: default,
            exists: true,
        }
    }

    #[test]
    fn roundtrip_through_file() {
        let dir =
            std::env::temp_dir().join(format!("switcheroo-config-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut settings = Settings {
            theme: ThemeCfg::Dark,
            language: LangCfg::En,
            custom: vec![CustomEntry {
                name: "Mine".to_string(),
                command: r"C:\Tools\mine.exe".to_string(),
                args: vec!["--flag".to_string(), "%1".to_string()],
            }],
            rules: vec![Rule {
                pattern: "ru.youtube.com".to_string(),
                target: normalize_exe(r"C:\Tools\mine.exe"),
                enabled: true,
                profile: Some(crate::rules::ProfileRef {
                    profile: "Profile 1".to_string(),
                    container: Some("2".to_string()),
                }),
                action: crate::rules::RuleAction::ShowPicker,
                source_exe: None,
                app_window: false,
                rewrite: None,
                protocol: None,
            }],
            profiles: vec![BrowserProfiles {
                browser: normalize_exe(r"C:\Tools\mine.exe"),
                default: Some("Profile 1".to_string()),
                hidden: vec!["Profile 9".to_string()],

                default_containers: vec![("Profile 1".to_string(), "2".to_string())],
                hidden_containers: vec![("Profile 1".to_string(), "3".to_string())],
            }],
            ..Settings::default()
        };
        settings.browser_order = vec![normalize_exe(r"C:\Tools\mine.exe")];
        settings.set_hidden(&normalize_exe(r"C:\X\b.exe"), true);
        settings.save_to(&path).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded, settings);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clean_tracking_defaults_off_and_roundtrips() {
        // Старый файл без поля — очистка выключена, как при свежем старте.
        let old: Settings = serde_json::from_str(r#"{"theme":"dark","language":"en"}"#).unwrap();
        assert!(!old.clean_tracking);
        assert!(!Settings::default().clean_tracking);
        // Включённое значение сохраняется и читается обратно.
        let on = Settings {
            clean_tracking: true,
            ..Default::default()
        };
        let text = serde_json::to_string(&on).unwrap();
        assert!(text.contains("\"clean_tracking\":true"));
        let loaded: Settings = serde_json::from_str(&text).unwrap();
        assert!(loaded.clean_tracking);
        assert_eq!(loaded, on);
    }

    #[test]
    fn no_match_defaults_to_picker_and_only_non_default_is_written() {
        // Старый файл без поля — обычное окно выбора, запасной цели нет.
        let old: Settings = serde_json::from_str(r#"{"theme":"dark","language":"en"}"#).unwrap();
        assert_eq!(old.no_match, NoMatchAction::Picker);
        assert_eq!(old.no_match_fallback, None);
        assert_eq!(Settings::default().no_match, NoMatchAction::Picker);
        // Picker в файл не пишется (как `Open` у правила): прежний формат
        // у тех, кто настройку не трогал, не меняется.
        let picker_text = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!picker_text.contains("no_match"));
        // Недефолтные режимы пишутся camelCase и читаются обратно с целью.
        let target = FallbackTarget {
            browser: normalize_exe(r"C:\Tools\mine.exe"),
            profile: Some(crate::rules::ProfileRef {
                profile: "Profile 1".to_string(),
                container: Some("2".to_string()),
            }),
        };
        let settings = Settings {
            no_match: NoMatchAction::FallbackBrowser,
            no_match_fallback: Some(target.clone()),
            ..Settings::default()
        };
        let text = serde_json::to_string(&settings).unwrap();
        assert!(text.contains("\"no_match\":\"fallbackBrowser\""));
        assert!(text.contains("\"no_match_fallback\""));
        let loaded: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(loaded, settings);
        let running: Settings =
            serde_json::from_str(r#"{"no_match":"onlyRunningBrowser"}"#).unwrap();
        assert_eq!(running.no_match, NoMatchAction::OnlyRunningBrowser);
    }

    #[test]
    fn clipboard_hotkey_defaults_none_and_roundtrips() {
        // Старый файл без поля — выбора нет (ярлык никто не создавал).
        let old: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(old.clipboard_hotkey, None);
        let chosen = Settings {
            clipboard_hotkey: Some("Ctrl+Alt+B".to_string()),
            ..Settings::default()
        };
        let text = serde_json::to_string(&chosen).unwrap();
        assert!(text.contains("\"clipboard_hotkey\":\"Ctrl+Alt+B\""));
        let loaded: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(loaded.clipboard_hotkey.as_deref(), Some("Ctrl+Alt+B"));
        // Без выбора поле в файл не пишется (прежний вид файла не меняется).
        let plain = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!plain.contains("clipboard_hotkey"));
    }

    #[test]
    fn journal_enabled_defaults_off_and_roundtrips() {
        // Старый файл без поля — журнал выключен, как при свежем старте:
        // необязательный журнал не включается сам.
        let old: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert!(!old.journal_enabled);
        assert!(!Settings::default().journal_enabled);
        let on = Settings {
            journal_enabled: true,
            ..Settings::default()
        };
        let text = serde_json::to_string(&on).unwrap();
        assert!(text.contains("\"journal_enabled\":true"));
        let loaded: Settings = serde_json::from_str(&text).unwrap();
        assert!(loaded.journal_enabled);
        assert_eq!(loaded, on);
        // Выключенное значение в файл не пишется (прежний вид не меняется).
        let plain = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!plain.contains("journal_enabled"));
    }

    #[test]
    fn ask_on_rule_tie_defaults_on_old_json_and_roundtrips_off() {
        // Старый файл без поля — спрашивать (новое поведение по умолчанию);
        // явное выключение — прежний порядок и сохраняется как есть.
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.ask_on_rule_tie);
        assert!(Settings::default().ask_on_rule_tie);
        let off = Settings {
            ask_on_rule_tie: false,
            ..Default::default()
        };
        let text = serde_json::to_string(&off).unwrap();
        assert!(text.contains("\"ask_on_rule_tie\":false"), "{text}");
        let loaded: Settings = serde_json::from_str(&text).unwrap();
        assert!(!loaded.ask_on_rule_tie);
        assert_eq!(loaded, off);
    }

    #[test]
    fn remember_competitor_warns_on_tie_only_when_asking() {
        // Существующее правило другой записью того же домена (равный ранг)
        // с другой целью: при спрашивании запомненное не откроется само.
        let mut settings = Settings {
            rules: vec![Rule {
                pattern: "*.example.com".to_string(),
                target: normalize_exe(r"C:\X\bravo.exe"),
                enabled: true,
                profile: None,
                action: crate::rules::RuleAction::Open,
                source_exe: None,
                app_window: false,
                rewrite: None,
                protocol: None,
            }],
            ..Default::default()
        };
        let competitor = remember_competitor_for_url_source(
            &settings,
            "https://example.com/page",
            r"C:\X\alpha.exe",
            None,
            None,
        );
        assert_eq!(
            competitor.as_ref().map(|rule| rule.pattern.as_str()),
            Some("*.example.com")
        );
        // Старый порядок: запомненное ставится первым и ничью выигрывает.
        settings.ask_on_rule_tie = false;
        assert!(
            remember_competitor_for_url_source(
                &settings,
                "https://example.com/page",
                r"C:\X\alpha.exe",
                None,
                None,
            )
            .is_none()
        );
    }

    #[test]
    fn corrupt_and_missing_files_yield_defaults() {
        assert_eq!(
            Settings::load_from(Path::new("Z:\\no-such-dir\\settings.json")),
            Settings::default()
        );
        let dir =
            std::env::temp_dir().join(format!("switcheroo-config-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{not json").unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.theme, ThemeCfg::System);
        assert!(loaded.rules.is_empty() && loaded.custom.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_json_without_link_fields_defaults_unwrap_on_and_safelinks_via_wrapper() {
        // Старый settings.json полей обёрток не знает: распознавание
        // включено, корпоративная ссылка идёт через Safe Links.
        let loaded: Settings = serde_json::from_str("{}").unwrap();
        assert!(loaded.unwrap_known_links);
        assert!(!loaded.open_safelinks_directly);
        let explicit: Settings =
            serde_json::from_str(r#"{"unwrapKnownLinks":false}"#).unwrap_or_default();
        // Поля пишутся в snake_case вместе с остальными настройками —
        // camelCase-вариант не читается и не должен молча менять смысл.
        assert!(explicit.unwrap_known_links);
        let off: Settings =
            serde_json::from_str(r#"{"unwrap_known_links":false,"open_safelinks_directly":true}"#)
                .unwrap();
        assert!(!off.unwrap_known_links);
        assert!(off.open_safelinks_directly);
    }

    #[test]
    fn fresh_config_preserves_found_order() {
        let found = vec![
            browser("Bravo", r"C:\X\bravo.exe", true),
            browser("Alpha", r"C:\X\alpha.exe", false),
        ];
        let out = effective_browsers(found, &Settings::default(), false);
        let names: Vec<&str> = out.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Bravo", "Alpha"]);
    }

    #[test]
    fn saved_order_applied_unknowns_appended() {
        let found = vec![
            browser("Bravo", r"C:\X\bravo.exe", true),
            browser("Alpha", r"C:\X\alpha.exe", false),
            browser("Charlie", r"C:\X\charlie.exe", false),
        ];
        let settings = Settings {
            browser_order: vec![normalize_exe(r"C:\X\alpha.exe")],
            ..Settings::default()
        };
        let out = effective_browsers(found, &settings, true);
        let names: Vec<&str> = out.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Bravo", "Charlie"]);
    }

    #[test]
    fn hidden_filtered_only_for_picker() {
        let found = vec![
            browser("Alpha", r"C:\X\alpha.exe", false),
            browser("Bravo", r"C:\X\bravo.exe", false),
        ];
        let mut settings = Settings::default();
        settings.set_hidden(&normalize_exe(r"C:\X\alpha.exe"), true);
        let picked: Vec<String> = effective_browsers(found.clone(), &settings, false)
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(picked, ["Bravo"]);
        let full: Vec<String> = effective_browsers(found, &settings, true)
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(full, ["Alpha", "Bravo"]);
    }

    #[test]
    fn custom_merged_and_deduped_against_found() {
        let found = vec![browser("Alpha", r"C:\X\alpha.exe", false)];
        let settings = Settings {
            custom: vec![
                CustomEntry {
                    name: "Mine".to_string(),
                    command: r"C:\Tools\mine.exe".to_string(),
                    args: vec!["%1".to_string()],
                },
                CustomEntry {
                    name: "Duplicate".to_string(),
                    command: r"c:\x\ALPHA.exe".to_string(),
                    args: vec![],
                },
                CustomEntry {
                    name: String::new(),
                    command: r"C:\Tools\unnamed.exe".to_string(),
                    args: vec![],
                },
            ],
            ..Settings::default()
        };
        let out = effective_browsers(found, &settings, true);
        let names: Vec<&str> = out.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Mine", "unnamed"]);
        assert!(!out[1].exists); // выдуманный путь на тестовой машине не существует
        assert!(!out[1].is_default);
    }

    fn two_found() -> Vec<Browser> {
        vec![
            browser("Alpha", r"C:\X\alpha.exe", false),
            browser("Bravo", r"C:\X\bravo.exe", false),
        ]
    }

    #[test]
    fn removed_excluded_everywhere_hidden_only_from_picker() {
        let mut settings = Settings {
            removed: vec![normalize_exe(r"C:\X\alpha.exe")],
            ..Settings::default()
        };
        settings.set_hidden(&normalize_exe(r"C:\X\bravo.exe"), true);
        let full: Vec<String> = effective_browsers(two_found(), &settings, true)
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(full, ["Bravo"]); // удалённый не виден даже в настройках
        let picked: Vec<String> = effective_browsers(two_found(), &settings, false)
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert!(picked.is_empty()); // скрытый не попадает в picker
    }

    #[test]
    fn picker_empty_reason_separates_none_hidden_removed_and_visible() {
        // Нет установленных: ни найденных, ни своих.
        assert_eq!(
            picker_empty_reason(&[], &Settings::default()),
            Some(PickerEmptyReason::NoInstalled)
        );
        // Все скрыты/исключены: установленные есть, видимых нет.
        let mut all_hidden = Settings::default();
        all_hidden.set_hidden(&normalize_exe(r"C:\X\alpha.exe"), true);
        all_hidden.removed = vec![normalize_exe(r"C:\X\bravo.exe")];
        assert_eq!(
            picker_empty_reason(&two_found(), &all_hidden),
            Some(PickerEmptyReason::AllHiddenOrRemoved)
        );
        // Хотя бы один видимый — причины нет; своя запись тоже видима.
        assert_eq!(
            picker_empty_reason(&two_found(), &Settings::default()),
            None
        );
        let with_custom = Settings {
            custom: vec![CustomEntry {
                name: "Mine".to_string(),
                command: r"C:\Tools\mine.exe".to_string(),
                args: vec!["%1".to_string()],
            }],
            ..Settings::default()
        };
        assert_eq!(picker_empty_reason(&[], &with_custom), None);
        // Своя запись скрыта, найденных нет — всё равно «все исключены», не «нет установленных».
        let mut custom_hidden = with_custom;
        custom_hidden.set_hidden(&normalize_exe(r"C:\Tools\mine.exe"), true);
        assert_eq!(
            picker_empty_reason(&[], &custom_hidden),
            Some(PickerEmptyReason::AllHiddenOrRemoved)
        );
    }

    #[test]
    fn rescan_restores_deleted_visible_at_end() {
        let mut settings = Settings {
            browser_order: vec![
                normalize_exe(r"C:\X\alpha.exe"),
                normalize_exe(r"C:\X\bravo.exe"),
            ],
            removed: vec![normalize_exe(r"C:\X\alpha.exe")],
            ..Settings::default()
        };
        settings.set_hidden(&normalize_exe(r"C:\X\alpha.exe"), true);
        let rows = rescan(two_found(), &mut settings);
        let names: Vec<&str> = rows.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Bravo", "Alpha"]); // восстановленный — в конец
        assert!(settings.removed.is_empty());
        assert!(settings.hidden.is_empty()); // восстановленный снова виден
        assert_eq!(
            settings.browser_order,
            vec![
                normalize_exe(r"C:\X\bravo.exe"),
                normalize_exe(r"C:\X\alpha.exe")
            ]
        );
    }

    #[test]
    fn rescan_dedupes_against_custom_with_same_exe() {
        let mut settings = Settings {
            custom: vec![CustomEntry {
                name: "Mine".to_string(),
                command: r"C:\X\alpha.exe".to_string(),
                args: vec![],
            }],
            ..Settings::default()
        };
        let rows = rescan(two_found(), &mut settings);
        let alphas = rows
            .iter()
            .filter(|b| normalize_exe(&b.exe) == normalize_exe(r"C:\X\alpha.exe"))
            .count();
        assert_eq!(alphas, 1);
    }

    #[test]
    fn double_rescan_is_idempotent() {
        let mut settings = Settings {
            removed: vec![normalize_exe(r"C:\X\alpha.exe")],
            ..Settings::default()
        };
        let first_rows = rescan(two_found(), &mut settings);
        let first_settings = settings.clone();
        let second_rows = rescan(two_found(), &mut settings);
        let names = |rows: &[Browser]| rows.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&first_rows), names(&second_rows));
        assert_eq!(settings, first_settings);
    }

    #[test]
    fn rescan_preserves_order_of_untouched_entries() {
        let mut settings = Settings {
            browser_order: vec![
                normalize_exe(r"C:\X\bravo.exe"),
                normalize_exe(r"C:\X\alpha.exe"),
            ],
            ..Settings::default()
        };
        let rows = rescan(two_found(), &mut settings);
        let names: Vec<&str> = rows.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Bravo", "Alpha"]);
        assert_eq!(settings.browser_order.len(), 2);
    }

    fn rule(pattern: &str, target: &str, enabled: bool) -> Rule {
        Rule {
            pattern: pattern.to_string(),
            target: normalize_exe(target),
            enabled,
            profile: None,
            action: crate::rules::RuleAction::Open,
            source_exe: None,
            app_window: false,
            rewrite: None,
            protocol: None,
        }
    }

    #[test]
    fn upsert_new_rule_goes_to_front() {
        let mut settings = Settings {
            rules: vec![rule("example.com", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        upsert_rule(&mut settings, "ru.youtube.com", r"C:\X\b.exe", None);
        assert_eq!(settings.rules.len(), 2);
        assert_eq!(settings.rules[0].pattern, "ru.youtube.com");
        assert_eq!(settings.rules[0].target, normalize_exe(r"C:\X\b.exe"));
        assert!(settings.rules[0].enabled);
        assert_eq!(settings.rules[1].pattern, "example.com");
    }

    #[test]
    fn upsert_same_pattern_replaces_target_enables_and_moves_front() {
        let mut settings = Settings {
            rules: vec![
                rule("other.com", r"C:\X\a.exe", true),
                rule("RU.YouTube.com.", r"C:\X\old.exe", false),
            ],
            ..Settings::default()
        };
        upsert_rule(&mut settings, "ru.youtube.com", r"C:\X\new.exe", None);
        assert_eq!(settings.rules.len(), 2);
        assert_eq!(settings.rules[0].pattern, "ru.youtube.com");
        assert_eq!(settings.rules[0].target, normalize_exe(r"C:\X\new.exe"));
        assert!(settings.rules[0].enabled);
        assert_eq!(settings.rules[1].pattern, "other.com");
    }

    #[test]
    fn upsert_with_profile_is_distinct_from_browser_only() {
        let mut settings = Settings {
            rules: vec![rule("ru.youtube.com", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        upsert_rule(
            &mut settings,
            "ru.youtube.com",
            r"C:\X\b.exe",
            Some(crate::rules::ProfileRef {
                profile: "Profile 1".to_string(),
                container: None,
            }),
        );
        assert_eq!(settings.rules.len(), 2);
        assert_eq!(
            settings.rules[0].profile.as_ref().unwrap().profile,
            "Profile 1"
        );
        assert_eq!(settings.rules[1].profile, None);
    }

    #[test]
    fn upsert_remember_leaves_source_conditioned_rule_untouched() {
        // Источниковое правило того же шаблона — другая идентичность:
        // запоминание общего правила его не заменяет и не двигает.
        let mut sourced = rule("ru.youtube.com", r"C:\X\sourced.exe", true);
        sourced.source_exe = Some(r"c:\tools\mail.exe".to_string());
        let mut settings = Settings {
            rules: vec![sourced],
            ..Settings::default()
        };
        upsert_rule(&mut settings, "ru.youtube.com", r"C:\X\b.exe", None);
        assert_eq!(settings.rules.len(), 2);
        assert_eq!(settings.rules[0].target, normalize_exe(r"C:\X\b.exe"));
        assert_eq!(settings.rules[0].source_exe, None);
        assert_eq!(settings.rules[1].target, normalize_exe(r"C:\X\sourced.exe"));
        assert_eq!(
            settings.rules[1].source_exe.as_deref(),
            Some(r"c:\tools\mail.exe")
        );
        // Повторное запоминание заменяет только своё общее правило.
        upsert_rule(&mut settings, "ru.youtube.com", r"C:\X\c.exe", None);
        assert_eq!(settings.rules.len(), 2);
        assert_eq!(settings.rules[0].target, normalize_exe(r"C:\X\c.exe"));
        assert_eq!(settings.rules[1].target, normalize_exe(r"C:\X\sourced.exe"));
        // Конкурент: совпавшее источниковое правило реально побеждает общее.
        let winner = remember_competitor_for_source(
            &settings,
            "ru.youtube.com",
            r"C:\X\d.exe",
            None,
            Some(r"c:\tools\mail.exe"),
        )
        .unwrap();
        assert_eq!(winner.target, normalize_exe(r"C:\X\sourced.exe"));
        // При другом источнике конкурентов нет — побеждает запомненное общее.
        assert!(
            remember_competitor_for_source(
                &settings,
                "ru.youtube.com",
                r"C:\X\d.exe",
                None,
                Some(r"c:\tools\chat.exe"),
            )
            .is_none()
        );
    }

    #[test]
    fn remember_competitor_for_url_port_and_path_rules_win() {
        // Порт-шаблон реально сильнее запомненного голого хоста — только
        // на своём порте; на другом порте запомненное побеждает.
        let settings = Settings {
            rules: vec![rule("example.org:3000", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        let winner = remember_competitor_for_url(
            &settings,
            "http://example.org:3000/x",
            r"C:\X\b.exe",
            None,
        )
        .unwrap();
        assert_eq!(winner.pattern, "example.org:3000");
        assert!(
            remember_competitor_for_url(
                &settings,
                "http://example.org:4000/x",
                r"C:\X\b.exe",
                None
            )
            .is_none()
        );
        // Путь-шаблон — только на своём пути.
        let settings = Settings {
            rules: vec![rule("example.org/docs/*", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        let winner = remember_competitor_for_url(
            &settings,
            "https://example.org/docs/a",
            r"C:\X\b.exe",
            None,
        )
        .unwrap();
        assert_eq!(winner.pattern, "example.org/docs/*");
        assert!(
            remember_competitor_for_url(
                &settings,
                "https://example.org/other",
                r"C:\X\b.exe",
                None
            )
            .is_none()
        );
        assert_eq!(settings.rules.len(), 1);
    }

    #[test]
    fn remember_competitor_url_source_port_rule_wins_only_for_its_source() {
        // Совместно: источниковый порт-шаблон конкурирует с запоминаемым
        // общим только на своём порте и при своём источнике.
        let mut sourced = rule("example.org:3000", r"C:\X\a.exe", true);
        sourced.source_exe = Some(r"c:\tools\mail.exe".to_string());
        let settings = Settings {
            rules: vec![sourced],
            ..Settings::default()
        };
        let winner = remember_competitor_for_url_source(
            &settings,
            "http://example.org:3000/x",
            r"C:\X\b.exe",
            None,
            Some(r"c:\tools\mail.exe"),
        )
        .unwrap();
        assert_eq!(winner.pattern, "example.org:3000");
        assert!(
            remember_competitor_for_url_source(
                &settings,
                "http://example.org:3000/x",
                r"C:\X\b.exe",
                None,
                Some(r"c:\tools\chat.exe"),
            )
            .is_none()
        );
        assert!(
            remember_competitor_for_url_source(
                &settings,
                "http://example.org:4000/x",
                r"C:\X\b.exe",
                None,
                Some(r"c:\tools\mail.exe"),
            )
            .is_none()
        );
    }

    #[test]
    fn remember_competitor_exact_enabled_rule_really_wins() {
        let mut settings = Settings {
            rules: vec![rule("=ru.youtube.com", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        let winner = remember_competitor(&settings, "ru.youtube.com", r"C:\X\b.exe", None).unwrap();
        assert_eq!(winner.pattern, "=ru.youtube.com");
        assert_eq!(winner.target, normalize_exe(r"C:\X\a.exe"));
        // Симуляция не тронула исходные правила: порядок и состав прежние.
        assert_eq!(settings.rules.len(), 1);
        assert_eq!(settings.rules[0].pattern, "=ru.youtube.com");
        // То же правило с выключенным точным хостом новое побеждает.
        settings.rules[0].enabled = false;
        assert!(remember_competitor(&settings, "ru.youtube.com", r"C:\X\b.exe", None).is_none());
    }

    #[test]
    fn remember_competitor_none_when_new_rule_wins() {
        // Зона слабее нового домена; тот же шаблон с тем же профилем upsert
        // заменяет — новое правило в голове побеждает ничью.
        let settings = Settings {
            rules: vec![
                rule("*.com", r"C:\X\a.exe", true),
                rule("RU.YouTube.com.", r"C:\X\old.exe", true),
            ],
            ..Settings::default()
        };
        assert!(remember_competitor(&settings, "ru.youtube.com", r"C:\X\b.exe", None).is_none());
        // Тот же шаблон, но другой профиль: обе записи остаются. При
        // спрашивающей ничьей (по умолчанию) запомненное само не откроется —
        // оно в ничьей с прежним правилом, и предупреждение честно; при
        // выключенной настройке новое правило в голове ничью выигрывает.
        let profile = Some(crate::rules::ProfileRef {
            profile: "Profile 1".to_string(),
            container: None,
        });
        let competitor =
            remember_competitor(&settings, "ru.youtube.com", r"C:\X\b.exe", profile.clone())
                .expect("ничья спрашивающего режима предупреждает");
        assert_eq!(competitor.target, normalize_exe(r"C:\X\old.exe"));
        let mut order_only = settings.clone();
        order_only.ask_on_rule_tie = false;
        assert!(
            remember_competitor(&order_only, "ru.youtube.com", r"C:\X\b.exe", profile).is_none()
        );
        // Точный хост с чужим профилем всё равно сильнее классом.
        let mut exact_profiled = rule("=ru.youtube.com", r"C:\X\a.exe", true);
        exact_profiled.profile = Some(crate::rules::ProfileRef {
            profile: "Profile 9".to_string(),
            container: None,
        });
        let settings = Settings {
            rules: vec![exact_profiled],
            ..Settings::default()
        };
        let winner = remember_competitor(&settings, "ru.youtube.com", r"C:\X\b.exe", None).unwrap();
        assert_eq!(winner.pattern, "=ru.youtube.com");
    }

    #[test]
    fn remembered_rule_save_failure_then_retry_save_only() {
        // Фактический сбой записи временным файлом: целевой путь — каталог,
        // временный файл рядом с ним каталогом и является; запись отказывает.
        let dir =
            std::env::temp_dir().join(format!("switcheroo-cfg-savefail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bad_dir = dir.join("blocked");
        std::fs::create_dir_all(bad_dir.join("settings.json.tmp")).unwrap();
        let bad_path = bad_dir.join("settings.json");
        let mut settings = Settings {
            rules: vec![rule("other.com", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        upsert_rule(&mut settings, "ru.youtube.com", r"C:\X\b.exe", None);
        assert!(settings.save_to(&bad_path).is_err());
        assert!(!bad_path.exists());
        // Повтор только сохранения (без повторного upsert) записывает то же
        // состояние один раз: правило одно и в голове списка.
        let good_path = dir.join("good").join("settings.json");
        settings.save_to(&good_path).unwrap();
        let loaded = Settings::load_from(&good_path);
        assert_eq!(loaded.rules.len(), 2);
        assert_eq!(loaded.rules[0].pattern, "ru.youtube.com");
        assert_eq!(loaded.rules[0].target, normalize_exe(r"C:\X\b.exe"));
        assert_eq!(
            loaded
                .rules
                .iter()
                .filter(|r| r.pattern == "ru.youtube.com")
                .count(),
            1
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_rule_swaps_and_boundaries_are_noops() {
        let mut rules = vec![
            rule("a.com", r"C:\X\a.exe", true),
            rule("b.com", r"C:\X\b.exe", true),
            rule("c.com", r"C:\X\c.exe", true),
        ];
        assert!(!move_rule_up(&mut rules, 0));
        assert!(!move_rule_down(&mut rules, 2));
        assert!(!move_rule_up(&mut rules, 3));
        assert!(!move_rule_down(&mut rules, 99));
        assert_eq!(rules[0].pattern, "a.com");
        assert!(move_rule_up(&mut rules, 1));
        assert_eq!(rules[0].pattern, "b.com");
        assert_eq!(rules[1].pattern, "a.com");
        assert!(move_rule_down(&mut rules, 0));
        assert_eq!(rules[0].pattern, "a.com");
        assert_eq!(rules[1].pattern, "b.com");
        assert!(move_rule_down(&mut rules, 1));
        assert_eq!(rules[2].pattern, "b.com");
        assert_eq!(rules[1].pattern, "c.com");
        assert!(!move_rule_down(&mut rules, 2));
    }

    #[test]
    fn move_rule_carries_profile_whole() {
        let mut with_profile = rule("b.com", r"C:\X\b.exe", true);
        with_profile.profile = Some(crate::rules::ProfileRef {
            profile: "Profile 1".to_string(),
            container: Some("2".to_string()),
        });
        with_profile.action = crate::rules::RuleAction::DoNothing;
        let mut rules = vec![rule("a.com", r"C:\X\a.exe", true), with_profile];
        assert!(move_rule_up(&mut rules, 1));
        assert_eq!(rules[0].pattern, "b.com");
        assert_eq!(
            rules[0].profile.as_ref().unwrap().container.as_deref(),
            Some("2")
        );
        assert_eq!(rules[0].action, crate::rules::RuleAction::DoNothing);
    }

    #[test]
    fn upsert_bare_host_does_not_replace_exact_rule_and_writes_bare() {
        let mut exact = rule("=ru.youtube.com", r"C:\X\a.exe", true);
        exact.action = crate::rules::RuleAction::ShowPicker;
        let mut settings = Settings {
            rules: vec![exact],
            ..Settings::default()
        };
        upsert_rule(&mut settings, "ru.youtube.com", r"C:\X\b.exe", None);
        assert_eq!(settings.rules.len(), 2);
        // Запоминание по-прежнему пишет голый хост (без `=`), в начало списка.
        assert_eq!(settings.rules[0].pattern, "ru.youtube.com");
        assert_eq!(settings.rules[0].action, crate::rules::RuleAction::Open);
        assert_eq!(settings.rules[1].pattern, "=ru.youtube.com");
    }

    #[test]
    fn exact_and_action_json_fixture_loads() {
        let text = r#"{"theme":"system","language":"ru","rules":[{"pattern":"=ru.youtube.com","target":"c:\\x\\a.exe","enabled":true},{"pattern":"example.com","target":"c:\\x\\b.exe","enabled":false,"action":"doNothing"}]}"#;
        let loaded: Settings = serde_json::from_str(text).unwrap();
        assert_eq!(loaded.rules[0].pattern, "=ru.youtube.com");
        assert_eq!(loaded.rules[0].action, crate::rules::RuleAction::Open);
        assert_eq!(loaded.rules[1].action, crate::rules::RuleAction::DoNothing);
        assert!(!loaded.rules[1].enabled);
    }

    #[test]
    fn pre_profiles_json_loads_unchanged() {
        let text = r#"{"theme":"dark","language":"en","browser_order":[],"hidden":[],"removed":[],"custom":[],"rules":[{"pattern":"example.com","target":"c:\\x\\a.exe","enabled":true}]}"#;
        let loaded: Settings = serde_json::from_str(text).unwrap();
        assert_eq!(loaded.rules[0].profile, None);
        assert!(loaded.profiles.is_empty());
    }

    #[test]
    fn legacy_expanded_keys_load_and_are_ignored() {
        let text = r#"{"theme":"system","language":"ru","profiles":[{"browser":"c:\\x\\chrome.exe","default":"Profile 1","hidden":[],"expanded":true,"expanded_profiles":["Profile 1"],"default_containers":[],"hidden_containers":[]}]}"#;
        let loaded: Settings = serde_json::from_str(text).unwrap();
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].default.as_deref(), Some("Profile 1"));
    }

    #[test]
    fn pre_updates_json_loads_with_kit_defaults() {
        // JSON без полей обновлений (старый файл): проверка включена, пред-выпуски
        // выключены, пропущенной версии нет — как у `CommonSettings::default()` кита.
        let text = r#"{"theme":"dark","language":"en","browser_order":[],"hidden":[],"removed":[],"custom":[],"rules":[]}"#;
        let loaded: Settings = serde_json::from_str(text).unwrap();
        assert!(loaded.check_updates);
        assert!(!loaded.prerelease);
        assert_eq!(loaded.skip_version, None);
        let defaults = Settings::default();
        assert!(defaults.check_updates && !defaults.prerelease && defaults.skip_version.is_none());
    }

    #[test]
    fn update_toggles_roundtrip_through_file() {
        let dir =
            std::env::temp_dir().join(format!("switcheroo-config-upd-{}", std::process::id()));
        let path = dir.join("settings.json");
        let settings = Settings {
            check_updates: false,
            prerelease: true,
            skip_version: Some("0.4.0".to_string()),
            ..Settings::default()
        };
        settings.save_to(&path).unwrap();
        let loaded = Settings::load_from(&path);
        assert!(!loaded.check_updates);
        assert!(loaded.prerelease);
        assert_eq!(loaded.skip_version.as_deref(), Some("0.4.0"));
        assert_eq!(loaded, settings);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn window_height_clamped_and_defaulted() {
        assert_eq!(
            Settings::default().settings_window_height(),
            WINDOW_DEFAULT_HEIGHT
        );
        let mut settings = Settings::default();
        settings.set_window_height(9000.0);
        assert_eq!(settings.settings_window_height(), WINDOW_MAX_HEIGHT);
        settings.set_window_height(10.0);
        assert_eq!(settings.settings_window_height(), WINDOW_MIN_HEIGHT);
    }

    fn data_test_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("switcheroo-cfg-data-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn path_resolution_beside_file_wins_over_appdata() {
        let exe_dir = data_test_dir("beside-wins");
        std::fs::write(exe_dir.join("settings.json"), "{}").unwrap();
        let local = exe_dir.join("local");
        // Портативный файл рядом с exe важнее LOCALAPPDATA.
        assert_eq!(
            resolve_settings_path(&exe_dir, Some(local.clone())),
            exe_dir.join("settings.json")
        );
        let _ = std::fs::remove_dir_all(&exe_dir);
    }

    #[test]
    fn path_resolution_appdata_when_no_beside_file() {
        let exe_dir = data_test_dir("appdata");
        let local = exe_dir.join("local");
        assert_eq!(
            resolve_settings_path(&exe_dir, Some(local.clone())),
            local.join("Switcheroo").join("settings.json")
        );
        let _ = std::fs::remove_dir_all(&exe_dir);
    }

    #[test]
    fn path_resolution_beside_fallback_without_appdata() {
        let exe_dir = data_test_dir("no-appdata");
        // Переменной нет (или пуста) — прежний запасной путь рядом с exe.
        assert_eq!(
            resolve_settings_path(&exe_dir, None),
            exe_dir.join("settings.json")
        );
        assert_eq!(
            resolve_settings_path(&exe_dir, Some(PathBuf::new())),
            exe_dir.join("settings.json")
        );
        let _ = std::fs::remove_dir_all(&exe_dir);
    }

    #[test]
    fn backups_folder_defaults_none_and_roundtrips() {
        let old: Settings = serde_json::from_str(r#"{"theme":"dark","language":"en"}"#).unwrap();
        assert_eq!(old.backups_folder, None);
        assert_eq!(Settings::default().backups_folder, None);
        assert!(
            !serde_json::to_string(&Settings::default())
                .unwrap()
                .contains("backups_folder")
        );
        let set = Settings {
            backups_folder: Some(r"D:\MyBackups".to_string()),
            ..Settings::default()
        };
        let text = serde_json::to_string(&set).unwrap();
        assert!(text.contains(r#""backups_folder":"D:\\MyBackups""#));
        let loaded: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(loaded.backups_folder.as_deref(), Some(r"D:\MyBackups"));
    }

    #[test]
    fn backups_dir_defaults_next_to_exe_and_uses_chosen_folder() {
        let active = Path::new(r"C:\Users\Example\AppData\Local\Switcheroo\settings.json");
        // По умолчанию backups рядом с exe (независимо от места settings.json).
        assert_eq!(
            resolve_backups_dir(Some(Path::new(r"E:\Portable")), active, None),
            PathBuf::from(r"E:\Portable\backups")
        );
        assert_eq!(
            resolve_backups_dir(
                Some(Path::new(r"C:\Program Files\Switcheroo")),
                active,
                None
            ),
            PathBuf::from(r"C:\Program Files\Switcheroo\backups")
        );
        // Без каталога exe — рядом с активным файлом настроек.
        assert_eq!(
            resolve_backups_dir(None, active, None),
            PathBuf::from(r"C:\Users\Example\AppData\Local\Switcheroo\backups")
        );
        // Выбранная пользователем папка сильнее значения по умолчанию.
        assert_eq!(
            resolve_backups_dir(
                Some(Path::new(r"E:\Portable")),
                active,
                Some(r"D:\MyBackups")
            ),
            PathBuf::from(r"D:\MyBackups")
        );
        // Пустая/пробельная строка — как отсутствие выбора.
        assert_eq!(
            resolve_backups_dir(Some(Path::new(r"E:\Portable")), active, Some("  ")),
            PathBuf::from(r"E:\Portable\backups")
        );
    }

    #[test]
    fn custom_quoted_command_deduped_and_stripped_in_rows() {
        let found = vec![browser("Alpha", r"C:\X\alpha.exe", false)];
        let settings = Settings {
            custom: vec![
                CustomEntry {
                    name: "Quoted dup".to_string(),
                    command: r#""C:\X\alpha.exe""#.to_string(),
                    args: vec![],
                },
                CustomEntry {
                    name: "Quoted spaced".to_string(),
                    command: r#""C:\Program Files\Example\example.exe""#.to_string(),
                    args: vec!["%1".to_string()],
                },
            ],
            ..Settings::default()
        };
        let out = effective_browsers(found, &settings, true);
        let names: Vec<&str> = out.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Quoted spaced"]);
        // Кавычки сняты; выдуманный путь на тестовой машине не существует.
        assert_eq!(out[1].exe, r"C:\Program Files\Example\example.exe");
        assert!(!out[1].exists);
        // Норма своей записи совпадает с нормой строки браузера.
        assert_eq!(
            custom_norm(&settings.custom[1].command),
            normalize_exe(&out[1].exe)
        );
    }

    #[test]
    fn custom_env_command_expands_in_rows() {
        let settings = Settings {
            custom: vec![CustomEntry {
                name: "Env".to_string(),
                command: r"%ProgramFiles%\Example\ex.exe".to_string(),
                args: vec![],
            }],
            ..Settings::default()
        };
        let out = effective_browsers(Vec::new(), &settings, true);
        assert_eq!(out.len(), 1);
        let expected =
            expanded_command_exe(&settings.custom[0].command, &crate::browsers::current_env());
        assert_eq!(out[0].exe, expected);
        assert!(!out[0].exe.contains('"'));
        assert_eq!(
            custom_norm(&settings.custom[0].command),
            normalize_exe(&expected)
        );
    }

    #[test]
    fn export_writes_timestamped_copy_with_collision_suffixes() {
        let dir = data_test_dir("export");
        let active = dir.join("settings.json");
        let backups = dir.join("backups");
        std::fs::write(&active, b"{\"theme\":\"dark\"}").unwrap();
        let first = export_settings_copy_in(&active, &backups, "20260101-120000").unwrap();
        assert_eq!(
            first.file_name().unwrap().to_str().unwrap(),
            "settings-20260101-120000.json"
        );
        assert_eq!(std::fs::read(&first).unwrap(), b"{\"theme\":\"dark\"}");
        let second = export_settings_copy_in(&active, &backups, "20260101-120000").unwrap();
        assert_eq!(
            second.file_name().unwrap().to_str().unwrap(),
            "settings-20260101-120000-2.json"
        );
        let third = export_settings_copy_in(&active, &backups, "20260101-120000").unwrap();
        assert_eq!(
            third.file_name().unwrap().to_str().unwrap(),
            "settings-20260101-120000-3.json"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_missing_source_is_error_without_copy() {
        let dir = data_test_dir("export-missing");
        let active = dir.join("settings.json");
        let backups = dir.join("backups");
        assert!(export_settings_copy_in(&active, &backups, "20260101-120000").is_err());
        assert!(
            !dir.join("backups")
                .join("settings-20260101-120000.json")
                .exists()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backups_listed_newest_first_json_files_only() {
        let dir = data_test_dir("list");
        let active = dir.join("settings.json");
        let backups = dir.join("backups");
        std::fs::write(&active, "{}").unwrap();
        export_settings_copy_in(&active, &backups, "20260101-120000").unwrap();
        export_settings_copy_in(&active, &backups, "20260102-120000").unwrap();
        std::fs::write(backups.join("notes.txt"), "x").unwrap();
        let found = list_backups_in(&backups);
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "settings-20260102-120000.json",
                "settings-20260101-120000.json"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_rejects_bad_json_and_leaves_active_file_untouched() {
        let dir = data_test_dir("import-bad");
        let active = dir.join("settings.json");
        std::fs::write(&active, b"ORIGINAL").unwrap();
        let chosen = dir.join("settings-20260101-120000.json");
        std::fs::write(&chosen, "{not json").unwrap();
        assert!(validate_settings_file(&chosen).is_err());
        assert!(import_settings_file(&active, &chosen).is_err());
        assert_eq!(std::fs::read(&active).unwrap(), b"ORIGINAL");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_valid_copy_replaces_active_file() {
        let dir = data_test_dir("import-ok");
        let active = dir.join("settings.json");
        std::fs::write(&active, b"ORIGINAL").unwrap();
        let chosen = dir.join("settings-20260101-120000.json");
        let good: &[u8] = br#"{"theme":"dark","language":"en","custom":[{"name":"Mine","command":"C:\\Tools\\mine.exe"}]}"#;
        std::fs::write(&chosen, good).unwrap();
        let parsed = import_settings_file(&active, &chosen).unwrap();
        assert_eq!(parsed.theme, ThemeCfg::Dark);
        assert_eq!(parsed.custom.len(), 1);
        assert_eq!(std::fs::read(&active).unwrap(), good);
        assert_eq!(Settings::load_from(&active), parsed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_missing_chosen_errors_and_keeps_active_file() {
        let dir = data_test_dir("import-missing");
        let active = dir.join("settings.json");
        std::fs::write(&active, b"ORIGINAL").unwrap();
        assert!(import_settings_file(&active, &dir.join("nope.json")).is_err());
        assert_eq!(std::fs::read(&active).unwrap(), b"ORIGINAL");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_writes_and_returns_defaults() {
        let dir = data_test_dir("reset");
        let active = dir.join("settings.json");
        let mut settings = Settings {
            theme: ThemeCfg::Dark,
            language: LangCfg::En,
            custom: vec![CustomEntry {
                name: "Mine".to_string(),
                command: r"C:\Tools\mine.exe".to_string(),
                args: vec![],
            }],
            ..Settings::default()
        };
        settings.set_hidden(r"c:\x\a.exe", true);
        settings.save_to(&active).unwrap();
        let reset = reset_settings_file(&active).unwrap();
        assert_eq!(reset.theme, ThemeCfg::System);
        assert!(
            reset.browser_order.is_empty()
                && reset.hidden.is_empty()
                && reset.removed.is_empty()
                && reset.custom.is_empty()
                && reset.rules.is_empty()
                && reset.profiles.is_empty()
                && reset.window_height.is_none()
        );
        assert_eq!(Settings::load_from(&active), reset);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_stamp_formats_known_epochs() {
        assert_eq!(backup_stamp(0), "19700101-000000");
        assert_eq!(backup_stamp(1_735_689_600), "20250101-000000");
        assert_eq!(backup_stamp(1_735_689_600 + 3661), "20250101-010101");
    }

    #[test]
    fn font_scale_clamped_to_offered_values() {
        let mut settings = Settings::default();
        assert_eq!(settings.font_scale_pct(), 100);
        settings.font_scale = 125;
        assert_eq!(settings.font_scale_pct(), 125);
        settings.font_scale = 150;
        assert_eq!(settings.font_scale_pct(), 150);
        settings.font_scale = 133;
        assert_eq!(settings.font_scale_pct(), 100);
    }

    #[test]
    fn old_json_without_new_fields_loads_defaults() {
        // Старый файл: только theme/language эпохи до HC и масштаба.
        let loaded: Settings =
            serde_json::from_str(r#"{"theme":"system","language":"ru"}"#).expect("old json");
        assert_eq!(loaded.theme, ThemeCfg::System);
        assert_eq!(loaded.font_scale_pct(), 100);
        assert_eq!(loaded.picker_density, PickerDensity::Compact);
        let large: Settings =
            serde_json::from_str(r#"{"picker_density":"large"}"#).expect("large json");
        assert_eq!(large.picker_density, PickerDensity::Large);
        let hc: Settings =
            serde_json::from_str(r#"{"theme":"high-contrast-system"}"#).expect("hc json");
        assert_eq!(hc.theme, ThemeCfg::HighContrastSystem);
        // База HC в обоих UI-наборах — системная тема; сама конверсия живёт в
        // kit_compat (egui) и kit_settings (GPUI), ядро от наборов не зависит.
    }

    #[test]
    fn picker_position_defaults_to_at_cursor_and_roundtrips() {
        // Старый файл без полей положения: у курсора, сохранения нет.
        let loaded: Settings =
            serde_json::from_str(r#"{"theme":"system","language":"ru"}"#).expect("old json");
        assert_eq!(loaded.picker_position, PickerPosition::AtCursor);
        assert_eq!(loaded.picker_last_position, None);
        // Все три режима и отрицательные координаты — круговой проход через файл.
        let dir = data_test_dir("picker-position");
        let path = dir.join("settings.json");
        for (mode, json) in [
            (PickerPosition::AtCursor, "\"at_cursor\""),
            (PickerPosition::Centered, "\"centered\""),
            (PickerPosition::Last, "\"last\""),
        ] {
            let settings = Settings {
                picker_position: mode,
                picker_last_position: Some([-1920, 120]),
                ..Settings::default()
            };
            settings.save_to(&path).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                text.contains(json),
                "режим {mode:?} не записан как {json}: {text}"
            );
            let loaded = Settings::load_from(&path);
            assert_eq!(loaded.picker_position, mode);
            assert_eq!(loaded.picker_last_position, Some([-1920, 120]));
            assert_eq!(loaded, settings);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn record_picker_position_preserves_other_disk_changes() {
        let dir = data_test_dir("picker-record");
        let path = dir.join("settings.json");
        // На диске уже лежат чужие изменения (тема и правило) после загрузки окна.
        let on_disk = Settings {
            theme: ThemeCfg::Dark,
            picker_position: PickerPosition::Last,
            rules: vec![rule("example.com", r"C:\X\a.exe", true)],
            ..Settings::default()
        };
        on_disk.save_to(&path).unwrap();
        record_picker_last_position_to(&path, [300, -40]).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded.picker_last_position, Some([300, -40]));
        assert_eq!(loaded.theme, ThemeCfg::Dark);
        assert_eq!(loaded.picker_position, PickerPosition::Last);
        assert_eq!(loaded.rules.len(), 1);
        assert_eq!(loaded.rules[0].pattern, "example.com");
        // Та же позиция повторно файл не переписывает (mtime тот же байтовый состав).
        let before = std::fs::read(&path).unwrap();
        record_picker_last_position_to(&path, [300, -40]).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_files_default_off_omitted_and_roundtrip() {
        // Старый settings.json без новых полей: файлы выключены, правил нет.
        let loaded: Settings =
            serde_json::from_str(r#"{"theme":"system","language":"ru"}"#).expect("old json");
        assert!(!loaded.local_files);
        assert!(loaded.file_rules.is_empty());
        // Значения по умолчанию в файл не пишутся (прежние файлы не меняются).
        let text = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!text.contains("local_files"), "{text}");
        assert!(!text.contains("file_rules"), "{text}");
        // Включённое распознавание и правило папки переживают сохранение.
        let dir = data_test_dir("local-files");
        let path = dir.join("settings.json");
        let settings = Settings {
            local_files: true,
            file_rules: vec![crate::file_link::FileRule {
                folder: r"C:\docs".to_string(),
                target: normalize_exe(r"C:\X\chrome.exe"),
                enabled: false,
                profile: Some(crate::rules::ProfileRef {
                    profile: "Profile 1".to_string(),
                    container: None,
                }),
            }],
            ..Settings::default()
        };
        settings.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"local_files\": true"), "{text}");
        assert!(text.contains("\"file_rules\""), "{text}");
        assert_eq!(Settings::load_from(&path), settings);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upsert_file_rule_replaces_same_folder_and_profile() {
        let mut settings = Settings::default();
        upsert_file_rule(&mut settings, r"C:\docs", r"C:\X\a.exe", None);
        assert_eq!(settings.file_rules.len(), 1);
        assert_eq!(settings.file_rules[0].folder, r"C:\docs");
        assert_eq!(settings.file_rules[0].target, normalize_exe(r"C:\X\a.exe"));
        // Та же папка и профиль — замена цели, а не вторая запись; новую
        // запись upsert ставит первой (как доменные правила).
        upsert_file_rule(&mut settings, "C:/DOCS/", r"C:\X\b.exe", None);
        assert_eq!(settings.file_rules.len(), 1);
        assert_eq!(settings.file_rules[0].target, normalize_exe(r"C:\X\b.exe"));
        // Другой профиль — другая идентичность, обе записи живут.
        upsert_file_rule(
            &mut settings,
            r"C:\docs",
            r"C:\X\c.exe",
            Some(crate::rules::ProfileRef {
                profile: "Profile 2".to_string(),
                container: None,
            }),
        );
        assert_eq!(settings.file_rules.len(), 2);
        assert!(settings.file_rules[0].enabled);
        // Сетевая папка запоминанием не пишется вовсе.
        upsert_file_rule(&mut settings, r"\\server\share", r"C:\X\d.exe", None);
        assert_eq!(settings.file_rules.len(), 2);
    }
}
