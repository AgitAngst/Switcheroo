//! Собственный ярлык с горячей клавишей для `--clipboard` (без постоянного
//! процесса): Windows сама держит сочетание ярлыка из меню «Пуск» (или с
//! рабочего стола) и запускает цель по нажатию — Switcheroo в фоне не
//! живёт и буфер не читает, пока пользователь не нажал сочетание.
//!
//! Ярлык создаётся и удаляется только явно, кнопками окна настроек, и
//! только по своему пути: `%APPDATA%\Microsoft\Windows\Start Menu\
//! Programs\Switcheroo\Switcheroo.lnk`. Чужие файлы по этому пути не
//! трогаются: создать поверх или удалить можно лишь файл, который сам
//! читается как наш ярлык (цель — текущий exe программы или exe с тем же
//! именем файла после переезда, аргументы ровно `--clipboard`). Всё
//! остальное — `Foreign`/`Unreadable`: отказ с причиной, файл цел.
//!
//! Создание/чтение — `IShellLinkW` + `IPersistFile` на отдельном COM-
//! потоке (STA на время операции). Раскладка vtable задана здесь же:
//! у `windows-sys` интерфейса IShellLink нет (только сам крейт без
//! интерфейсных фич), а тащить крейт `windows` зависимостью нельзя.
//! Тесты пишут ярлыки только во временные каталоги.
//!
//! Жизненный цикл ярлыка (цель — абсолютный путь exe на момент создания):
//! - пересборка/обновление exe по тому же пути: ярлык подхватывает новую
//!   версию сам, версия в ярлыке не хранится;
//! - переезд exe в другой каталог с тем же именем файла: ярлык признаётся
//!   своим (имя + `--clipboard`), кнопка «Обновить ярлык» переуказывает
//!   его на текущий exe; с другим именем файла — уже чужой (`Foreign`),
//!   программа его не трогает и не запускает;
//! - портативный перенос: `settings.json` переносит только выбранное
//!   сочетание; сам `.lnk` с абсолютной целью на новом месте либо
//!   отсутствует (`Missing` — создать кнопкой), либо после переезда
//!   чинится кнопкой обновления. Отдельного «переноса ярлыка» нет;
//! - ярлыка нет / пользователь удалил `Switcheroo.lnk` вручную: статус
//!   `Missing` при следующем чтении (открытие настроек, фокус, действие),
//!   кнопки живы — создание пересоздаёт папку и файл;
//! - другой файл по нашему пути: `Foreign`/`Unreadable`, кнопки недоступны;
//! - exe переименован или удалён: ярлык по старому абсолютному пути ничего
//!   не запускает (нет файла — ошибка цели Windows); чужой файл с другим
//!   именем горячая клавиша не запустит никогда — цель ярлыка ровно один
//!   записанный путь, сверка после записи это подтверждает.

use crate::browsers::normalize_exe;
use std::path::{Path, PathBuf};

/// Аргумент ярлыка: ровно он, ничего больше. Читает/пишет только
/// Windows-путь ярлыка (и тесты) — вне Windows не используется.
#[allow(dead_code)]
pub const CLIPBOARD_ARG: &str = "--clipboard";
/// Имя собственной папки в меню «Пуск» (программы пользователя).
pub const SHORTCUT_DIR_NAME: &str = "Switcheroo";
/// Имя файла собственного ярлыка внутри своей папки.
pub const SHORTCUT_FILE_NAME: &str = "Switcheroo.lnk";
/// Описание ярлыка (видит поиск меню «Пуск»); фиксированный текст —
/// язык интерфейса ярлык не переписывает. Используется только записью
/// ярлыка под Windows — на прочих платформах константа не нужна.
#[allow(dead_code)]
pub const SHORTCUT_DESCRIPTION: &str = "Switcheroo: open the clipboard link in a browser";

/// Биты модификаторов слова горячей клавиши ярлыка (HOTKEYF_* из
/// ShlObj.h): старший байт слова, младший — виртуальный код клавиши.
pub const MOD_SHIFT: u8 = 0x01;
pub const MOD_CONTROL: u8 = 0x02;
pub const MOD_ALT: u8 = 0x04;
/// Бит расширенных клавиш в слове ярлыка: значениями не поддерживаем
/// (клавиши набора HOTKEYF_EXT не требуют), константа — для полноты таблицы.
#[allow(dead_code)]
pub const MOD_EXT: u8 = 0x08;

/// Сочетание ярлыка: модификаторы (HOTKEYF) + виртуальный код клавиши.
/// Допустимые клавиши — буквы A–Z, цифры 0–9 и F1–F12: их коды не зависят
/// от раскладки, а расширенные клавиши (HOTKEYF_EXT) мы не поддерживаем.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u8,
    pub vk: u8,
}

impl Hotkey {
    /// Собрать сочетание с проверкой: нужен хотя бы один из
    /// Ctrl/Alt/Shift, клавиша — буква, цифра или F1–F12, битов EXT и
    /// прочих неизвестных быть не должно.
    pub fn new(modifiers: u8, vk: u8) -> Option<Hotkey> {
        if modifiers & !(MOD_SHIFT | MOD_CONTROL | MOD_ALT) != 0 {
            return None;
        }
        if modifiers & (MOD_SHIFT | MOD_CONTROL | MOD_ALT) == 0 {
            return None;
        }
        if !valid_vk(vk) {
            return None;
        }
        Some(Hotkey { modifiers, vk })
    }

    /// Предлагаемое сочетание по умолчанию (ещё не сохранённое): Ctrl+Alt+B.
    pub fn suggested() -> Hotkey {
        Hotkey {
            modifiers: MOD_CONTROL | MOD_ALT,
            vk: b'B',
        }
    }

    /// Слово для `IShellLinkW::SetHotkey`: модификаторы старшим байтом.
    /// Только Windows-запись ярлыка (и тесты).
    #[allow(dead_code)]
    pub fn to_word(self) -> u16 {
        ((self.modifiers as u16) << 8) | self.vk as u16
    }

    /// Слово ярлыка обратно в сочетание; ноль и недопустимые значения —
    /// `None` (горячей клавиши нет или мы её не поддерживаем).
    /// Только Windows-чтение ярлыка (и тесты).
    #[allow(dead_code)]
    pub fn from_word(word: u16) -> Option<Hotkey> {
        if word == 0 {
            return None;
        }
        Hotkey::new((word >> 8) as u8, (word & 0xFF) as u8)
    }

    /// Канонический вид для показа и settings.json: `Ctrl+Alt+B`.
    pub fn display(self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.modifiers & MOD_CONTROL != 0 {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers & MOD_ALT != 0 {
            parts.push("Alt".to_string());
        }
        if self.modifiers & MOD_SHIFT != 0 {
            parts.push("Shift".to_string());
        }
        parts.push(key_name(self.vk).to_string());
        parts.join("+")
    }

    /// Разобрать сохранённый вид (`Ctrl+Alt+B`, регистр и пробелы не
    /// значимы) обратно; что попало — `None`, вызывающий берёт
    /// предлагаемое сочетание.
    pub fn parse(text: &str) -> Option<Hotkey> {
        let tokens: Vec<&str> = text.split('+').map(str::trim).collect();
        let (key_token, modifier_tokens) = tokens.split_last()?;
        if key_token.is_empty() {
            return None;
        }
        let mut modifiers = 0u8;
        for token in modifier_tokens {
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers |= MOD_CONTROL,
                "alt" => modifiers |= MOD_ALT,
                "shift" => modifiers |= MOD_SHIFT,
                _ => return None,
            }
        }
        let key_lower = key_token.to_ascii_lowercase();
        let vk = if key_lower.len() == 1 {
            let c = key_lower.as_bytes()[0];
            match c {
                b'a'..=b'z' => c.to_ascii_uppercase(),
                b'0'..=b'9' => c,
                _ => return None,
            }
        } else {
            let num_part = key_lower.strip_prefix('f')?;
            let n: u32 = num_part.parse().ok()?;
            if !(1..=12).contains(&n) || num_part.starts_with('0') {
                return None;
            }
            0x70 + (n as u8) - 1
        };
        Hotkey::new(modifiers, vk)
    }
}

fn valid_vk(vk: u8) -> bool {
    vk.is_ascii_digit() || (0x41..=0x5A).contains(&vk) || (0x70..=0x7B).contains(&vk)
}

fn key_name(vk: u8) -> String {
    match vk {
        0x70..=0x7B => format!("F{}", vk - 0x70 + 1),
        _ => (vk as char).to_string(),
    }
}

/// Прочитанный ярлык как есть: цель, аргументы и слово горячей клавиши.
/// Только Windows-чтение ярлыка (и тесты).
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectedLink {
    pub target: String,
    pub arguments: String,
    pub hotkey_word: u16,
}

/// Состояние собственного пути ярлыка относительно текущего exe.
/// Вариант `Foreign` рождается только Windows-классификацией (и тестами).
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutStatus {
    /// Файла нет.
    Missing,
    /// Наш ярлык (цель и аргументы совпали); сочетание — как прочиталось
    /// (`None` — горячая клавиша не задана или не из поддерживаемых).
    Ours { hotkey: Option<Hotkey> },
    /// Файл есть, но это не наш ярлык: не трогать.
    Foreign,
    /// Файл есть, но прочитать его как ярлык не удалось: не трогать.
    Unreadable(String),
}

#[allow(dead_code)] // только `is_own_link` (Windows-классификация и тесты)
fn file_name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Наш ли это ярлык по прочитанным цели и аргументам: аргументы ровно
/// `--clipboard`, а цель — текущий exe целиком ИЛИ exe с тем же именем
/// файла (переезд программы: такой ярлык пересоздаётся на новый путь
/// кнопкой «Обновить», но чужой файл с другим именем не тронем никогда).
/// Только Windows-классификация ярлыка (и тесты).
#[allow(dead_code)]
pub fn is_own_link(target: &str, arguments: &str, current_exe: &Path) -> bool {
    let args: Vec<&str> = arguments.split_whitespace().collect();
    if args != [CLIPBOARD_ARG] {
        return false;
    }
    let current = current_exe.to_string_lossy();
    if normalize_exe(target) == normalize_exe(&current) {
        return true;
    }
    let current_name = file_name_of(&current);
    !current_name.is_empty() && file_name_of(target).eq_ignore_ascii_case(current_name)
}

/// Классифицировать прочитанный ярлык (`None` — файла нет).
/// Только Windows-чтение ярлыка (и тесты).
#[allow(dead_code)]
pub fn classify(link: Option<&InspectedLink>, current_exe: &Path) -> ShortcutStatus {
    match link {
        None => ShortcutStatus::Missing,
        Some(link) if is_own_link(&link.target, &link.arguments, current_exe) => {
            ShortcutStatus::Ours {
                hotkey: Hotkey::from_word(link.hotkey_word),
            }
        }
        Some(_) => ShortcutStatus::Foreign,
    }
}

/// Полный путь собственного ярлыка от каталога программ меню «Пуск».
pub fn shortcut_path_in(programs_dir: &Path) -> PathBuf {
    programs_dir
        .join(SHORTCUT_DIR_NAME)
        .join(SHORTCUT_FILE_NAME)
}

/// Каталог программ меню «Пуск» текущего пользователя (%APPDATA%\...\Programs).
pub fn start_menu_programs_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").filter(|v| !v.is_empty())?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs"),
    )
}

/// Путь собственного ярлыка в меню «Пуск» текущего пользователя.
pub fn current_shortcut_path() -> Option<PathBuf> {
    start_menu_programs_dir().map(|dir| shortcut_path_in(&dir))
}

/// Состояние ярлыка по пути `path` для exe `exe` (Windows читает ярлык
/// COM-объектом; прочие цели файла не бывает — честный Unreadable).
pub fn status_at(path: &Path, exe: &Path) -> ShortcutStatus {
    if !path.exists() {
        return ShortcutStatus::Missing;
    }
    #[cfg(windows)]
    {
        match inspect_at(path) {
            Ok(link) => classify(Some(&link), exe),
            Err(err) => ShortcutStatus::Unreadable(err),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        ShortcutStatus::Unreadable("shortcuts are only supported on Windows".to_string())
    }
}

/// Состояние собственного ярлыка текущего exe в меню «Пуск».
pub fn status_current() -> ShortcutStatus {
    let Some(path) = current_shortcut_path() else {
        return ShortcutStatus::Unreadable(
            "the Start Menu folder is unavailable (%APPDATA% is not set)".to_string(),
        );
    };
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(err) => {
            return ShortcutStatus::Unreadable(format!("the current exe is unavailable: {err}"));
        }
    };
    status_at(&path, &exe)
}

/// Создать/сменить горячую клавишу собственного ярлыка. Существующий
/// чужой или непрочитанный файл — отказ без записи; после записи ярлык
/// перечитывается и сверяется (цель, аргументы, сочетание).
pub fn create_or_update_at(
    path: &Path,
    exe: &Path,
    hotkey: Hotkey,
) -> Result<ShortcutStatus, String> {
    match status_at(path, exe) {
        ShortcutStatus::Missing | ShortcutStatus::Ours { .. } => {}
        ShortcutStatus::Foreign => {
            return Err(
                "a file exists at the shortcut path but it is not a Switcheroo shortcut; \
                 it was left unchanged"
                    .to_string(),
            );
        }
        ShortcutStatus::Unreadable(detail) => {
            return Err(format!(
                "the existing file at the shortcut path could not be read as a shortcut \
                 ({detail}); it was left unchanged"
            ));
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    #[cfg(windows)]
    {
        create_link_windows(path, exe, hotkey)?;
        let status = status_at(path, exe);
        match &status {
            ShortcutStatus::Ours { hotkey: read_back } if *read_back == Some(hotkey) => Ok(status),
            _ => Err(format!(
                "the shortcut was written but reading it back did not confirm it: {status:?}"
            )),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (path, exe, hotkey);
        Err("shortcuts are only supported on Windows".to_string())
    }
}

/// Удалить собственный ярлык (только если он наш по классификации);
/// пустая собственная папка убирается следом, чужие файлы в ней остаются.
pub fn remove_at(path: &Path, exe: &Path) -> Result<(), String> {
    match status_at(path, exe) {
        ShortcutStatus::Missing => Ok(()),
        ShortcutStatus::Ours { .. } => {
            std::fs::remove_file(path).map_err(|e| e.to_string())?;
            if let Some(parent) = path.parent() {
                // `remove_dir` откажет на непустой папке — это и нужно:
                // чужие файлы рядом не трогаем.
                let _ = std::fs::remove_dir(parent);
            }
            Ok(())
        }
        ShortcutStatus::Foreign => Err(
            "a file exists at the shortcut path but it is not a Switcheroo shortcut; \
             it was left unchanged"
                .to_string(),
        ),
        ShortcutStatus::Unreadable(detail) => Err(format!(
            "the existing file at the shortcut path could not be read as a shortcut \
             ({detail}); it was left unchanged"
        )),
    }
}

/// Создать/обновить собственный ярлык текущего exe в меню «Пуск».
pub fn create_or_update_current(hotkey: Hotkey) -> Result<ShortcutStatus, String> {
    let path = current_shortcut_path()
        .ok_or_else(|| "the Start Menu folder is unavailable (%APPDATA% is not set)".to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    create_or_update_at(&path, &exe, hotkey)
}

/// Удалить собственный ярлык текущего exe из меню «Пуск».
pub fn remove_current() -> Result<(), String> {
    let path = current_shortcut_path()
        .ok_or_else(|| "the Start Menu folder is unavailable (%APPDATA% is not set)".to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    remove_at(&path, &exe)
}

// ---------------------------------------------------------------------------
// Windows: IShellLinkW/IPersistFile через собственные vtable-обёртки.
// Раскладка методов — по shobjidl_core.h (IUnknown: QI/AddRef/Release,
// дальше методы интерфейса по порядку объявления).
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod com {
    use super::{Hotkey, InspectedLink, SHORTCUT_DESCRIPTION};
    use std::ffi::c_void;
    use std::path::Path;
    use windows_sys::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows_sys::core::GUID;

    type HResult = i32;
    type QueryInterfaceFn =
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HResult;
    type AddRefFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

    #[repr(C)]
    struct IUnknownVtbl {
        query_interface: QueryInterfaceFn,
        add_ref: AddRefFn,
        release: ReleaseFn,
    }

    type GetPathFn =
        unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> HResult;
    type GetIdListFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HResult;
    type SetIdListFn = unsafe extern "system" fn(*mut c_void, *const c_void) -> HResult;
    type GetTextFn = unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> HResult;
    type SetTextFn = unsafe extern "system" fn(*mut c_void, *const u16) -> HResult;
    type GetHotkeyFn = unsafe extern "system" fn(*mut c_void, *mut u16) -> HResult;
    type SetHotkeyFn = unsafe extern "system" fn(*mut c_void, u16) -> HResult;
    type GetShowCmdFn = unsafe extern "system" fn(*mut c_void, *mut i32) -> HResult;
    type SetShowCmdFn = unsafe extern "system" fn(*mut c_void, i32) -> HResult;
    type GetIconLocationFn =
        unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut i32) -> HResult;
    type SetIconLocationFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HResult;
    type SetRelativePathFn = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HResult;
    type ResolveFn = unsafe extern "system" fn(*mut c_void, *mut c_void, u32) -> HResult;
    type SetPathFn = unsafe extern "system" fn(*mut c_void, *const u16) -> HResult;

    // Поля не все вызываются из этого модуля — раскладка обязана быть полной.
    #[allow(dead_code)]
    #[repr(C)]
    struct IShellLinkWVtbl {
        unknown: IUnknownVtbl,
        get_path: GetPathFn,
        get_id_list: GetIdListFn,
        set_id_list: SetIdListFn,
        get_description: GetTextFn,
        set_description: SetTextFn,
        get_working_directory: GetTextFn,
        set_working_directory: SetTextFn,
        get_arguments: GetTextFn,
        set_arguments: SetTextFn,
        get_hotkey: GetHotkeyFn,
        set_hotkey: SetHotkeyFn,
        get_show_cmd: GetShowCmdFn,
        set_show_cmd: SetShowCmdFn,
        get_icon_location: GetIconLocationFn,
        set_icon_location: SetIconLocationFn,
        set_relative_path: SetRelativePathFn,
        resolve: ResolveFn,
        set_path: SetPathFn,
    }

    type GetClassIdFn = unsafe extern "system" fn(*mut c_void, *mut GUID) -> HResult;
    type IsDirtyFn = unsafe extern "system" fn(*mut c_void) -> HResult;
    type LoadFn = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HResult;
    type SaveFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HResult;
    type SaveCompletedFn = unsafe extern "system" fn(*mut c_void, *const u16) -> HResult;
    type GetCurFileFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HResult;

    /// IPersist наследует IUnknown только с GetClassID: vtable = IUnknown + её.
    #[repr(C)]
    struct IPersistFileVtbl {
        unknown: IUnknownVtbl,
        get_class_id: GetClassIdFn,
        is_dirty: IsDirtyFn,
        load: LoadFn,
        save: SaveFn,
        save_completed: SaveCompletedFn,
        get_cur_file: GetCurFileFn,
    }

    const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> GUID {
        GUID {
            data1,
            data2,
            data3,
            data4,
        }
    }

    // CLSID_ShellLink и IID из ShlObj.h/ShObjIdl_core.h.
    const CLSID_SHELL_LINK: GUID =
        guid(0x0002_1401, 0x0000, 0x0000, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const IID_ISHELL_LINK_W: GUID =
        guid(0x0002_14F9, 0x0000, 0x0000, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const IID_IPERSIST_FILE: GUID =
        guid(0x0000_010B, 0x0000, 0x0000, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn wide_path(path: &Path) -> Vec<u16> {
        path.to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    }

    fn from_wide(units: &[u16]) -> String {
        let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    }

    fn check(hr: HResult, what: &str) -> Result<(), String> {
        if hr < 0 {
            Err(format!("{what} failed (0x{:08X})", hr as u32))
        } else {
            Ok(())
        }
    }

    /// Объект ShellLink с освобождением в Drop (Release по vtable IUnknown —
    /// у IShellLinkW и IPersistFile база одна и та же).
    struct ComLink {
        ptr: *mut c_void,
    }

    impl Drop for ComLink {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                let vtbl = unsafe { &*self.ptr.cast::<*const IUnknownVtbl>().read() };
                unsafe { (vtbl.release)(self.ptr) };
            }
        }
    }

    impl ComLink {
        fn create() -> Result<ComLink, String> {
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_SHELL_LINK,
                    std::ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_ISHELL_LINK_W,
                    &mut ptr,
                )
            };
            check(hr, "creating the shell link object")?;
            if ptr.is_null() {
                return Err("creating the shell link object failed (null pointer)".to_string());
            }
            Ok(ComLink { ptr })
        }

        fn vtbl(&self) -> &IShellLinkWVtbl {
            unsafe { &*self.ptr.cast::<*const IShellLinkWVtbl>().read() }
        }

        fn persist_file(&self) -> Result<ComLink, String> {
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                let vtbl = &self.vtbl().unknown;
                (vtbl.query_interface)(self.ptr, &IID_IPERSIST_FILE, &mut ptr)
            };
            check(hr, "querying IPersistFile")?;
            Ok(ComLink { ptr })
        }

        fn persist_vtbl(&self) -> &IPersistFileVtbl {
            unsafe { &*self.ptr.cast::<*const IPersistFileVtbl>().read() }
        }
    }

    /// STA-поток на одну операцию: CoInitializeEx/CoUninitialize парой,
    /// чужую квартиру в UI-потоке не трогаем.
    fn with_com<T, F>(work: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, String> + Send + 'static,
    {
        let joined = std::thread::spawn(move || {
            let hr =
                unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED as u32) };
            // S_OK/S_FALSE (>=0) — квартира наша, закрываем сами;
            // RPC_E_CHANGED_MODE (<0) — поток уже в другой модели, не трогаем.
            let initialized = hr >= 0;
            let result = work();
            if initialized {
                unsafe { CoUninitialize() };
            }
            result
        })
        .join();
        match joined {
            Ok(result) => result,
            Err(_) => Err("the shortcut worker thread stopped unexpectedly".to_string()),
        }
    }

    pub(super) fn create_link(path: &Path, exe: &Path, hotkey: Hotkey) -> Result<(), String> {
        let path_buf = path.to_path_buf();
        let exe_buf = exe.to_path_buf();
        with_com(move || {
            let link = ComLink::create()?;
            let vtbl = link.vtbl();
            let exe_wide = wide_path(&exe_buf);
            check(
                unsafe { (vtbl.set_path)(link.ptr, exe_wide.as_ptr()) },
                "setting the shortcut target",
            )?;
            let args = wide(super::CLIPBOARD_ARG);
            check(
                unsafe { (vtbl.set_arguments)(link.ptr, args.as_ptr()) },
                "setting the shortcut arguments",
            )?;
            if let Some(dir) = exe_buf.parent() {
                let dir_wide = wide_path(dir);
                check(
                    unsafe { (vtbl.set_working_directory)(link.ptr, dir_wide.as_ptr()) },
                    "setting the shortcut working directory",
                )?;
            }
            let description = wide(SHORTCUT_DESCRIPTION);
            check(
                unsafe { (vtbl.set_description)(link.ptr, description.as_ptr()) },
                "setting the shortcut description",
            )?;
            check(
                unsafe { (vtbl.set_icon_location)(link.ptr, exe_wide.as_ptr(), 0) },
                "setting the shortcut icon",
            )?;
            check(
                unsafe { (vtbl.set_hotkey)(link.ptr, hotkey.to_word()) },
                "setting the shortcut hotkey",
            )?;
            let persist = link.persist_file()?;
            let path_wide = wide_path(&path_buf);
            check(
                unsafe { (persist.persist_vtbl().save)(persist.ptr, path_wide.as_ptr(), 1) },
                "saving the shortcut",
            )?;
            Ok(())
        })
    }

    pub(super) fn inspect_link(path: &Path) -> Result<InspectedLink, String> {
        let path_buf = path.to_path_buf();
        with_com(move || {
            let link = ComLink::create()?;
            let persist = link.persist_file()?;
            let path_wide = wide_path(&path_buf);
            check(
                unsafe { (persist.persist_vtbl().load)(persist.ptr, path_wide.as_ptr(), 0) },
                "loading the shortcut",
            )?;
            let vtbl = link.vtbl();
            let mut target_units = vec![0u16; 4096];
            check(
                unsafe {
                    (vtbl.get_path)(
                        link.ptr,
                        target_units.as_mut_ptr(),
                        target_units.len() as i32,
                        std::ptr::null_mut(),
                        0,
                    )
                },
                "reading the shortcut target",
            )?;
            let mut arg_units = vec![0u16; 1024];
            check(
                unsafe {
                    (vtbl.get_arguments)(link.ptr, arg_units.as_mut_ptr(), arg_units.len() as i32)
                },
                "reading the shortcut arguments",
            )?;
            let mut word: u16 = 0;
            check(
                unsafe { (vtbl.get_hotkey)(link.ptr, &mut word) },
                "reading the shortcut hotkey",
            )?;
            Ok(InspectedLink {
                target: from_wide(&target_units),
                arguments: from_wide(&arg_units),
                hotkey_word: word,
            })
        })
    }
}

#[cfg(windows)]
fn create_link_windows(path: &Path, exe: &Path, hotkey: Hotkey) -> Result<(), String> {
    com::create_link(path, exe, hotkey)
}

#[cfg(windows)]
fn inspect_at(path: &Path) -> Result<InspectedLink, String> {
    com::inspect_link(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hk(modifiers: u8, vk: u8) -> Hotkey {
        Hotkey::new(modifiers, vk).unwrap()
    }

    #[test]
    fn hotkey_word_roundtrips_and_validates() {
        let combo = hk(MOD_CONTROL | MOD_ALT, b'B');
        assert_eq!(combo.to_word(), 0x0642);
        assert_eq!(Hotkey::from_word(0x0642), Some(combo));
        assert_eq!(Hotkey::from_word(0), None);
        // Без модификатора, с битом EXT и клавиши вне набора — отказ.
        assert_eq!(Hotkey::new(0, b'B'), None);
        assert_eq!(Hotkey::new(MOD_CONTROL | MOD_EXT, b'B'), None);
        assert_eq!(Hotkey::new(MOD_CONTROL, 0x1B), None); // Escape
        assert_eq!(Hotkey::new(MOD_CONTROL, b' '), None);
        assert_eq!(Hotkey::new(MOD_CONTROL, 0x11), None); // VK_CONTROL сама
        assert_eq!(Hotkey::from_word(0x4200), None); // нет клавиши
    }

    #[test]
    fn hotkey_display_and_parse_roundtrip() {
        let combo = hk(MOD_CONTROL | MOD_ALT, b'B');
        assert_eq!(combo.display(), "Ctrl+Alt+B");
        assert_eq!(Hotkey::parse("Ctrl+Alt+B"), Some(combo));
        assert_eq!(Hotkey::parse(" ctrl + alt + b "), Some(combo));
        assert_eq!(Hotkey::parse("control+alt+b"), Some(combo));
        assert_eq!(Hotkey::parse("shift+f5"), Some(hk(MOD_SHIFT, 0x74)));
        assert_eq!(Hotkey::parse("ALT+3"), Some(hk(MOD_ALT, b'3')));
        assert_eq!(Hotkey::parse("Ctrl+Alt+"), None);
        assert_eq!(Hotkey::parse("B"), None); // без модификатора
        assert_eq!(Hotkey::parse("Ctrl+Hyper+B"), None);
        assert_eq!(Hotkey::parse("Ctrl+Alt+F13"), None);
        assert_eq!(Hotkey::parse("Ctrl+Alt+Space"), None);
        assert_eq!(Hotkey::suggested().display(), "Ctrl+Alt+B");
        for combo in [
            hk(MOD_CONTROL, b'A'),
            hk(MOD_SHIFT, 0x70),
            hk(MOD_ALT | MOD_SHIFT, b'9'),
            hk(MOD_CONTROL | MOD_ALT | MOD_SHIFT, 0x7B),
        ] {
            assert_eq!(Hotkey::parse(&combo.display()), Some(combo));
        }
    }

    #[test]
    fn own_link_requires_clipboard_arg_and_our_exe() {
        let exe = Path::new(r"C:\Tools\switcheroo.exe");
        assert!(is_own_link(r"C:\Tools\switcheroo.exe", "--clipboard", exe));
        assert!(is_own_link(
            r"c:/tools/SWITCHEROO.EXE",
            "  --clipboard  ",
            exe
        ));
        // Переезд: то же имя файла в другом месте — всё ещё наш ярлык.
        assert!(is_own_link(r"D:\New\switcheroo.exe", "--clipboard", exe));
        // Чужие аргументы или чужой exe — чужой ярлык.
        assert!(!is_own_link(r"C:\Tools\switcheroo.exe", "", exe));
        assert!(!is_own_link(r"C:\Tools\switcheroo.exe", "--settings", exe));
        assert!(!is_own_link(
            r"C:\Tools\switcheroo.exe",
            "--clipboard extra",
            exe
        ));
        assert!(!is_own_link(r"C:\Tools\other.exe", "--clipboard", exe));
        assert!(!is_own_link("", "--clipboard", exe));
    }

    #[test]
    fn classify_maps_inspected_link_to_status() {
        let exe = Path::new(r"C:\Tools\switcheroo.exe");
        assert_eq!(classify(None, exe), ShortcutStatus::Missing);
        let own = InspectedLink {
            target: r"C:\Tools\switcheroo.exe".to_string(),
            arguments: "--clipboard".to_string(),
            hotkey_word: Hotkey::suggested().to_word(),
        };
        assert_eq!(
            classify(Some(&own), exe),
            ShortcutStatus::Ours {
                hotkey: Some(Hotkey::suggested())
            }
        );
        let own_no_hotkey = InspectedLink {
            hotkey_word: 0,
            ..own.clone()
        };
        assert_eq!(
            classify(Some(&own_no_hotkey), exe),
            ShortcutStatus::Ours { hotkey: None }
        );
        let foreign = InspectedLink {
            target: r"C:\Tools\other.exe".to_string(),
            arguments: "--clipboard".to_string(),
            hotkey_word: own.hotkey_word,
        };
        assert_eq!(classify(Some(&foreign), exe), ShortcutStatus::Foreign);
        // exe переименован (текущий — другое имя файла): прежний ярлык —
        // уже чужой, программа его не тронет и не запустит.
        let renamed = Path::new(r"C:\Tools\renamed.exe");
        assert_eq!(classify(Some(&own), renamed), ShortcutStatus::Foreign);
    }

    #[test]
    fn shortcut_path_stays_inside_own_folder() {
        let path = shortcut_path_in(Path::new(r"C:\Start Menu\Programs"));
        assert_eq!(
            path,
            Path::new(r"C:\Start Menu\Programs\Switcheroo\Switcheroo.lnk")
        );
    }

    #[cfg(windows)]
    fn temp_shortcut(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "switcheroo-hotkey-test-{}-{name}",
            std::process::id()
        ))
    }

    #[cfg(windows)]
    #[test]
    fn creates_inspects_updates_and_removes_own_shortcut_in_temp() {
        let dir = temp_shortcut("create");
        let _ = std::fs::remove_dir_all(&dir);
        let path = shortcut_path_in(&dir);
        let exe = std::env::current_exe().unwrap();
        let first = Hotkey::suggested();
        assert_eq!(status_at(&path, &exe), ShortcutStatus::Missing);
        let status = create_or_update_at(&path, &exe, first).unwrap();
        assert_eq!(
            status,
            ShortcutStatus::Ours {
                hotkey: Some(first)
            }
        );
        assert!(path.is_file());
        // Смена сочетания — тот же файл, новые модификаторы.
        let second = hk(MOD_CONTROL | MOD_SHIFT, b'C');
        let status = create_or_update_at(&path, &exe, second).unwrap();
        assert_eq!(
            status,
            ShortcutStatus::Ours {
                hotkey: Some(second)
            }
        );
        // Прежнее сочетание не остаётся: в файле ровно одно слово — новое.
        let read_back = inspect_at(&path).unwrap();
        assert_eq!(read_back.hotkey_word, second.to_word());
        assert_ne!(read_back.hotkey_word, first.to_word());
        remove_at(&path, &exe).unwrap();
        assert!(!path.exists());
        assert_eq!(status_at(&path, &exe), ShortcutStatus::Missing);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn foreign_file_is_never_touched() {
        let dir = temp_shortcut("foreign");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Switcheroo.lnk");
        std::fs::write(&path, "not a shortcut at all").unwrap();
        let exe = std::env::current_exe().unwrap();
        assert!(matches!(
            status_at(&path, &exe),
            ShortcutStatus::Unreadable(_)
        ));
        assert!(create_or_update_at(&path, &exe, Hotkey::suggested()).is_err());
        assert!(remove_at(&path, &exe).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "not a shortcut at all"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn manually_deleted_shortcut_reads_as_missing_and_recreates() {
        let dir = temp_shortcut("manual-delete");
        let _ = std::fs::remove_dir_all(&dir);
        let path = shortcut_path_in(&dir);
        let exe = std::env::current_exe().unwrap();
        create_or_update_at(&path, &exe, Hotkey::suggested()).unwrap();
        assert!(path.is_file());
        // Пользователь удалил Switcheroo.lnk вручную (мимо программы):
        // статус честно Missing, кнопки при этом не ломаются — создание
        // пересоздаёт файл, удаление отсутствующего — успешный no-op.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(status_at(&path, &exe), ShortcutStatus::Missing);
        remove_at(&path, &exe).unwrap();
        let status = create_or_update_at(&path, &exe, Hotkey::suggested()).unwrap();
        assert_eq!(
            status,
            ShortcutStatus::Ours {
                hotkey: Some(Hotkey::suggested())
            }
        );
        assert!(path.is_file());
        remove_at(&path, &exe).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn shortcut_to_missing_exe_still_reads_and_never_targets_foreign_file() {
        let dir = temp_shortcut("missing-exe");
        let _ = std::fs::remove_dir_all(&dir);
        let path = shortcut_path_in(&dir);
        // Цель ярлыка — exe, которого на диске нет (удалён/переименован
        // после создания): чтение статуса не ломается, ярлык читается
        // как наш для того же пути и как чужой для другого имени файла.
        let ghost = dir.join("ghost").join("switcheroo.exe");
        let status = create_or_update_at(&path, &ghost, Hotkey::suggested()).unwrap();
        assert_eq!(
            status,
            ShortcutStatus::Ours {
                hotkey: Some(Hotkey::suggested())
            }
        );
        assert!(!ghost.exists());
        let renamed = dir.join("renamed.exe");
        assert_eq!(status_at(&path, &renamed), ShortcutStatus::Foreign);
        assert!(remove_at(&path, &renamed).is_err());
        assert!(path.is_file());
        remove_at(&path, &ghost).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
