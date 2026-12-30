//! Ядро без окна: разбор данных реестра и запуск выбранного браузера.
//!
//! Всё здесь — чистые функции поверх строк из реестра: живой реестр читает
//! только `registry.rs`, а разбор команд, сборка списка и подстановка ссылки
//! проверяются обычными тестами на выдуманных данных.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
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
pub(crate) fn exe_stem(exe: &str) -> String {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    match file.rsplit_once('.') {
        Some((stem, _ext)) if !stem.is_empty() => stem.to_lowercase(),
        _ => file.to_lowercase(),
    }
}

/// Токены командной строки с учётом двойных кавычек: кавычки снимаются,
/// `\"` внутри кавычек — литеральная кавычка.
pub(crate) fn tokenize(rest: &str) -> Vec<String> {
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
    // Первое `.exe`, за которым конец строки, пробел или кавычка: иначе
    // каталог вида `C:\foo.exe.old\real.exe` обрежется посреди пути.
    let mut exe_end_at: Option<usize> = None;
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find(".exe") {
        let after = search_from + rel + ".exe".len();
        let boundary_ok = trimmed[after..]
            .chars()
            .next()
            .is_none_or(|c| c.is_whitespace() || c == '"');
        if boundary_ok {
            exe_end_at = Some(after);
            break;
        }
        search_from = after;
    }
    let exe_end_at = exe_end_at.or_else(|| lower.find(".exe").map(|pos| pos + ".exe".len()));
    if let Some(exe_end) = exe_end_at {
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
            // Пустая пара `%%` — не переменная: сохраняем как есть целиком.
            if chars.get(i + 1) == Some(&'%') {
                out.push_str("%%");
                i += 2;
                continue;
            }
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

/// Разобрать поле «Команда» своей записи на exe и хвостовые аргументы той же
/// строки: кавычечный exe (путь с пробелами) и exe без кавычек до `.exe`
/// разбирает [`parse_command`]; переменные `%VAR%` остаются как введены
/// (раскрытие — отдельно, см. [`expanded_command_exe`]). Без кавычек и без
/// `.exe` вся строка целиком считается exe: путь с пробелами без расширения
/// не режется по первому пробелу. Пустая строка — пустой exe без аргументов.
pub fn split_custom_command(command: &str) -> (String, Vec<String>) {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return (String::new(), Vec::new());
    }
    if let Some(parsed) = parse_command(trimmed) {
        let quoted = trimmed.starts_with('"');
        if quoted || parsed.exe.to_lowercase().ends_with(".exe") {
            return (parsed.exe, parsed.args);
        }
    }
    (trimmed.trim_matches('"').to_string(), Vec::new())
}

/// Exe из поля «Команда» своей записи (кавычки сняты, `%VAR%` как есть).
pub fn command_exe(command: &str) -> String {
    split_custom_command(command).0
}

/// Exe из поля «Команда» с раскрытыми `%VAR%` окружения по карте `env`.
pub fn expanded_command_exe(command: &str, env: &BTreeMap<String, String>) -> String {
    expand_env(&command_exe(command), env)
}

/// Нормализованный exe поля «Команда» (`%VAR%` раскрыты, кавычки сняты) —
/// единая форма для дублей, порядка, скрытости и надгробий своих записей.
pub fn normalized_command_exe(command: &str, env: &BTreeMap<String, String>) -> String {
    normalize_exe(&expanded_command_exe(command, env))
}

/// Нативный диалог выбора exe («Обзор…», GetOpenFileNameW): начальный
/// каталог — папка текущего exe команды, если она задана. `Some(путь)` —
/// выбор подтвержден; `None` — отмена или диалог недоступен, вызывающий
/// сохраняет исходные поля. Не-Windows — всегда `None`.
pub fn pick_executable(title: &str, current_command: &str) -> Option<String> {
    #[cfg(windows)]
    {
        pick_executable_windows(title, current_command)
    }
    #[cfg(not(windows))]
    {
        let _ = (title, current_command);
        None
    }
}

#[cfg(windows)]
fn pick_executable_windows(title: &str, current_command: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
        OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let expanded = expanded_command_exe(current_command, &current_env());
    let initial_dir = if expanded.is_empty() {
        None
    } else {
        Path::new(&expanded)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| wide(&p.to_string_lossy()))
    };
    let filter_text = "Executable files (*.exe)\u{0}*.exe\u{0}All files (*.*)\u{0}*.*\u{0}\u{0}";
    let filter = wide(filter_text);
    let title_wide = wide(title);
    let def_ext = wide("exe");
    let mut buffer = vec![0u16; 32768];
    // Владелец диалога — окно настроек по заголовку; нет окна — без владельца.
    let owner_title = wide("Switcheroo");
    let owner = unsafe { FindWindowW(std::ptr::null(), owner_title.as_ptr()) };
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buffer.as_mut_ptr();
    ofn.nMaxFile = buffer.len() as u32;
    if let Some(dir) = &initial_dir {
        ofn.lpstrInitialDir = dir.as_ptr();
    }
    ofn.lpstrTitle = title_wide.as_ptr();
    ofn.lpstrDefExt = def_ext.as_ptr();
    ofn.Flags =
        OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
    let picked = unsafe { GetOpenFileNameW(&mut ofn) };
    if picked == 0 {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let chosen = String::from_utf16_lossy(&buffer[..end]);
    (!chosen.is_empty()).then_some(chosen)
}

/// Нативный диалог выбора папки (`SHBrowseForFolderW`): начальная папка —
/// текущая выбранная, если задана. `Some(путь)` — выбор подтверждён; `None` —
/// отмена или диалог недоступен. Не-Windows — всегда `None`.
pub fn pick_folder(title: &str, current: &str) -> Option<String> {
    #[cfg(windows)]
    {
        pick_folder_windows(title, current)
    }
    #[cfg(not(windows))]
    {
        let _ = (title, current);
        None
    }
}

#[cfg(windows)]
fn pick_folder_windows(title: &str, current: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{
        BFFM_INITIALIZED, BFFM_SETSELECTIONW, BIF_EDITBOX, BIF_NEWDIALOGSTYLE,
        BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SendMessageW};

    unsafe extern "system" fn browse_callback(
        hwnd: HWND,
        umsg: u32,
        _lparam: LPARAM,
        lpdata: LPARAM,
    ) -> i32 {
        if umsg == BFFM_INITIALIZED {
            // TRUE (1) — lpdata это указатель на широкую строку выбранной папки.
            unsafe {
                SendMessageW(hwnd, BFFM_SETSELECTIONW, 1, lpdata);
            }
        }
        0
    }

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let title_wide = wide(title);
    let owner_title = wide("Switcheroo");
    let owner = unsafe { FindWindowW(std::ptr::null(), owner_title.as_ptr()) };
    let current_wide = if current.trim().is_empty() {
        Vec::new()
    } else {
        wide(current)
    };
    let mut bi: BROWSEINFOW = unsafe { std::mem::zeroed() };
    bi.hwndOwner = owner;
    bi.pszDisplayName = std::ptr::null_mut();
    bi.lpszTitle = title_wide.as_ptr();
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX;
    if !current_wide.is_empty() {
        bi.lpfn = Some(browse_callback);
        bi.lParam = current_wide.as_ptr() as LPARAM;
    }
    let mut display = [0u16; 260];
    bi.pszDisplayName = display.as_mut_ptr();
    let pidl = unsafe { SHBrowseForFolderW(&bi) };
    if pidl.is_null() {
        return None;
    }
    let mut buffer = [0u16; 32768];
    let ok = unsafe { SHGetPathFromIDListW(pidl, buffer.as_mut_ptr()) };
    unsafe { CoTaskMemFree(pidl as *const std::ffi::c_void) };
    if ok == 0 {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let chosen = String::from_utf16_lossy(&buffer[..end]);
    (!chosen.is_empty()).then_some(chosen)
}

/// Открыть папку в проводнике Windows; ошибка запуска — строкой вызывающему
/// (показать рядом с причиной, а не молча в журнал). Не-Windows — ошибка.
pub fn open_folder(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("explorer is unavailable".to_string())
    }
}

/// Подставить ссылку в шаблон аргументов: вместо каждого `%1`/`%s` во всех
/// аргументах, иначе (плейсхолдера нет) ссылка последним аргументом.
///
/// Пустая ссылка (окно выбора, открытое без адреса) — запуск без ссылки:
/// аргумент-плейсхолдер целиком отбрасывается, пустой аргумент не
/// добавляется, браузер открывается со своей стартовой страницей.
pub fn launch_args(template: &[String], url: &str) -> Vec<String> {
    if url.is_empty() {
        return template
            .iter()
            .filter(|a| a.as_str() != "%1" && a.as_str() != "%s")
            .map(|a| a.replace("%1", "").replace("%s", ""))
            .collect();
    }
    let replaced = template
        .iter()
        .any(|a| a.contains("%1") || a.contains("%s"));
    let mut out: Vec<String> = template
        .iter()
        .map(|a| a.replace("%1", url).replace("%s", url))
        .collect();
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
        let progid_parsed = entry.progid_command.as_deref().and_then(parse_command);
        let smi_parsed = entry.smi_command.as_deref().and_then(parse_command);
        // ProgId-шаблон выигрывает, только если его exe — тот же файл, что у
        // StartMenuInternet, или существует на диске: устаревший ProgId на
        // чужой путь не должен прятать рабочий exe записи.
        let (parsed, progid_template) = match (progid_parsed, smi_parsed) {
            (Some(p), Some(s)) => {
                let p_exe = expand_env(&p.exe, env);
                if normalize_exe(&p_exe) == normalize_exe(&s.exe) || exists(&p_exe) {
                    (p, true)
                } else {
                    (s, false)
                }
            }
            (Some(p), None) => (p, true),
            (None, Some(s)) => (s, false),
            (None, None) => continue,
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

/// Переключатель шаблона, берущий URL следующим отдельным аргументом:
/// `--single-argument %1` у Chromium-семейства и `-url %1` у Firefox.
/// Дополнительные аргументы нельзя ставить между таким переключателем и URL —
/// браузер возьмёт их за адрес (флаг профиля Chromium открывает как поиск).
fn is_url_value_switch(arg: &str) -> bool {
    arg.eq_ignore_ascii_case("--single-argument") || arg.eq_ignore_ascii_case("-url")
}

/// Индекс вставки дополнительных аргументов в уже развёрнутый [`launch_args`]:
/// перед аргументом с плейсхолдером URL (`%1`/`%s`, в т.ч. внутри большего
/// аргумента), а если перед ним стоит URL-переключатель (`--single-argument`,
/// `-url`) — перед ним же. Без плейсхолдера URL дописан последним аргументом,
/// вставка — перед ним.
pub(crate) fn extra_args_insert_index(template: &[String], args_len: usize) -> usize {
    match template
        .iter()
        .position(|a| a.contains("%1") || a.contains("%s"))
    {
        Some(mut idx) => {
            while idx > 0 && is_url_value_switch(&template[idx - 1]) {
                idx -= 1;
            }
            idx.min(args_len)
        }
        None => args_len.saturating_sub(1),
    }
}

/// Проверять быстрый отказ нужно только у обычного запуска системной записи
/// Firefox. Решение принимается там же, где собирается команда.
pub struct ChoiceCommand {
    command: Command,
    check_firefox_exit: bool,
}

impl ChoiceCommand {
    pub fn spawn(self) -> std::io::Result<Child> {
        self.spawn_for_picker().map(|(child, _)| child)
    }

    /// Окну выбора GPUI вместе с процессом нужен признак проверки раннего выхода.
    pub fn spawn_for_picker(mut self) -> std::io::Result<(Child, bool)> {
        let child = self.command.spawn()?;
        Ok((child, self.check_firefox_exit))
    }
}

/// Запуск обнаруженного браузера. Для собственных команд используйте
/// [`prepare_choice`] с признаком `is_custom`, чтобы сохранить их шаблон.
#[allow(dead_code)]
pub fn launch_choice(
    browser: &Browser,
    url: &str,
    extra_args: &[String],
    transformed_url: Option<&str>,
    env: &BTreeMap<String, String>,
) -> std::io::Result<Child> {
    prepare_choice(browser, url, extra_args, transformed_url, false, env).spawn()
}

/// Дополнительные аргументы профиля идут перед итоговым адресом.
/// `transformed_url` — адрес для контейнера, иначе подставляется исходный.
pub fn prepare_choice(
    browser: &Browser,
    url: &str,
    extra_args: &[String],
    transformed_url: Option<&str>,
    is_custom: bool,
    env: &BTreeMap<String, String>,
) -> ChoiceCommand {
    let exe = expand_env(&browser.exe, env);
    let template: Vec<String> = browser
        .arg_template
        .iter()
        .map(|a| expand_env(a, env))
        .collect();
    let effective = transformed_url.unwrap_or(url);
    let firefox_template = matches!(template.as_slice(), [osint, switch, placeholder]
        if osint.eq_ignore_ascii_case("-osint")
            && switch.eq_ignore_ascii_case("-url")
            && matches!(placeholder.as_str(), "%1" | "%s"));
    // -osint включает проверку системной команды. Без профиля переходим на
    // прямой вызов только для проверенных веб-ссылок и старта без адреса.
    let check_firefox_exit = firefox_template
        && !is_custom
        && extra_args.is_empty()
        && transformed_url.is_none()
        && exe
            .rsplit(['\\', '/'])
            .next()
            .is_some_and(|file| file.eq_ignore_ascii_case("firefox.exe"))
        && (url.is_empty()
            || (crate::rules::valid_http_url(url)
                && !url.contains(['"', '\\'])
                // После отделения userinfo хост тоже должен остаться непустым.
                && !crate::rules::target_of(url).host.is_empty()));
    // Для профиля и приватного режима сохраняем прежнюю проверку имени без расширения.
    let firefox_with_args =
        firefox_template && !extra_args.is_empty() && exe_stem(&exe) == "firefox";
    let mut command = Command::new(exe);
    if check_firefox_exit || firefox_with_args {
        // Firefox отвергает -osint с --profile и -private-window, а также
        // -url без значения. В приватном режиме адрес принимает сам флаг.
        command.args(extra_args);
        if !effective.is_empty() {
            if !extra_args
                .last()
                .is_some_and(|arg| arg == "-private-window")
            {
                command.arg("-url");
            }
            command.arg(effective);
        }
    } else {
        let mut args = launch_args(&template, effective);
        if !extra_args.is_empty() {
            let at = extra_args_insert_index(&template, args.len());
            args.splice(at..at, extra_args.iter().cloned());
        }
        command.args(args);
    }
    ChoiceCommand {
        command,
        check_firefox_exit,
    }
}

/// Аргументы запуска отдельным окном приложения Chromium (`--app=URL`):
/// шаблон браузера без URL-составляющих и с дополнительными аргументами
/// (профиль, приватный флаг — вызывающий уже пропустил их через гейты)
/// перед единственным итоговым `--app=URL`. URL-токены шаблона
/// (`%1`/`%s`, в том числе внутри большего аргумента) отбрасываются вместе
/// с предшествующим им URL-переключателем (`--single-argument`, `-url`),
/// иначе адрес оказался бы в аргументах дважды или переключатель взял бы
/// следующий аргумент за адрес. URL вставляется ровно один раз — значением
/// `--app=`, без отдельного голого аргумента.
pub fn app_launch_args(template: &[String], extra_args: &[String], url: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for token in template {
        if token.contains("%1") || token.contains("%s") {
            if out.last().is_some_and(|last| is_url_value_switch(last)) {
                out.pop();
            }
            continue;
        }
        out.push(token.clone());
    }
    out.extend(extra_args.iter().cloned());
    out.push(format!("--app={url}"));
    out
}

/// Запуск отдельным окном приложения: как [`prepare_choice`], но адрес уходит
/// единственным аргументом `--app=URL` (см. [`app_launch_args`]); трансформы
/// URL (контейнеры) здесь не поддерживаются — вызывающий пропускает запуск
/// через гейт окна приложения до вызова.
pub fn launch_app_choice(
    browser: &Browser,
    url: &str,
    extra_args: &[String],
    env: &BTreeMap<String, String>,
) -> std::io::Result<Child> {
    let exe = expand_env(&browser.exe, env);
    let template: Vec<String> = browser
        .arg_template
        .iter()
        .map(|a| expand_env(a, env))
        .collect();
    let args = app_launch_args(&template, extra_args, url);
    Command::new(exe).args(args).spawn()
}

/// Аргументы explorer для папки браузера: существующий exe выделяется в своей
/// папке (`/select,<exe>`), отсутствующий — открывается родительский каталог.
#[cfg(any(windows, test))]
pub fn explorer_folder_args(exe: &str, exists: bool) -> Vec<String> {
    if exists {
        return vec![format!("/select,{exe}")];
    }
    match exe.rfind(['\\', '/']) {
        Some(idx) if idx > 0 => vec![exe[..idx].to_string()],
        _ => vec![".".to_string()],
    }
}

/// Открыть папку браузера в проводнике (правый щелчок по значку строки).
/// Ошибки запуска только в журнал: действие вспомогательное, исходную
/// операцию оно не должно ломать. Не-Windows — тихий no-op.
pub fn open_browser_folder(exe: &str, exists: bool) {
    #[cfg(windows)]
    {
        if let Err(err) = Command::new("explorer.exe")
            .args(explorer_folder_args(exe, exists))
            .spawn()
        {
            eprintln!("switcheroo: open browser folder failed: {err}");
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (exe, exists);
    }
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

    fn firefox() -> Browser {
        Browser {
            name: "Firefox".into(),
            exe: r"C:\Example Apps\Firefox.EXE".into(),
            arg_template: vec!["-osint".into(), "-url".into(), "%1".into()],
            is_default: false,
            exists: true,
        }
    }

    fn argv(launch: &ChoiceCommand) -> Vec<&str> {
        launch
            .command
            .get_args()
            .map(|a| a.to_str().unwrap())
            .collect()
    }

    #[test]
    fn firefox_default_uses_one_web_address_or_no_arguments() {
        let mut browser = firefox();
        for placeholder in ["%1", "%s"] {
            browser.arg_template = vec!["-OSINT".into(), "-Url".into(), placeholder.into()];
            for url in [
                "https://example.org/a%20b?x=1&y=2#part",
                "HTTP://localhost:8080/%10/%s?x=1#test",
                "https://example.org/путь",
                "",
            ] {
                let launch = prepare_choice(&browser, url, &[], None, false, &env(&[]));
                assert!(launch.check_firefox_exit);
                assert_eq!(launch.command.get_program(), browser.exe.as_str());
                if url.is_empty() {
                    assert!(argv(&launch).is_empty());
                } else {
                    assert_eq!(argv(&launch), ["-url", url]);
                }
            }
        }
    }

    #[test]
    fn firefox_default_does_not_bypass_handler_checks_for_other_inputs() {
        let browser = firefox();
        for input in [
            "about:profiles",
            "file:///C:/Example/page.html",
            "example.org",
            "-private-window",
            "https:///missing-host",
            "https://user@/missing-host",
            "http://user@:80/",
            "https://example.org/a b",
            "https://example.org/a\nb",
            "https://example.org/\"-flag",
            r"https://example.org/a\b",
        ] {
            let launch = prepare_choice(&browser, input, &[], None, false, &env(&[]));
            assert!(!launch.check_firefox_exit);
            assert_eq!(argv(&launch), ["-osint", "-url", input]);
        }
        let url = "https://example.org/";
        let custom_blank = prepare_choice(&browser, "", &[], None, true, &env(&[]));
        assert!(!custom_blank.check_firefox_exit);
        assert_eq!(argv(&custom_blank), ["-osint", "-url"]);
        let container = crate::profiles::container_url(url, "Work");
        for (custom, transformed) in [(true, None), (false, Some(container.as_str()))] {
            let launch = prepare_choice(&browser, url, &[], transformed, custom, &env(&[]));
            assert!(!launch.check_firefox_exit);
            assert_eq!(
                argv(&launch),
                ["-osint", "-url", transformed.unwrap_or(url)]
            );
        }
    }

    #[test]
    fn firefox_default_requires_the_exact_executable_and_template() {
        let url = "https://example.org/";
        let mut browser = firefox();
        for exe in [
            "firefox",
            "firefox.cmd",
            "myfirefox.exe",
            "waterfox.exe",
            "other.exe",
        ] {
            browser.exe = exe.into();
            let launch = prepare_choice(&browser, url, &[], None, false, &env(&[]));
            assert!(!launch.check_firefox_exit);
            assert_eq!(argv(&launch), ["-osint", "-url", url]);
        }
        let mut browser = firefox();
        for template in [
            vec!["-osint", "-url", "%1", "-other"],
            vec!["-osint", "-url", "prefix=%s"],
            vec!["-osint", "-new-tab", "%1"],
            vec!["-url", "%1"],
            vec![],
        ] {
            browser.arg_template = template.into_iter().map(String::from).collect();
            let launch = prepare_choice(&browser, url, &[], None, false, &env(&[]));
            assert!(!launch.check_firefox_exit);
            assert_eq!(argv(&launch), launch_args(&browser.arg_template, url));
        }
    }

    #[test]
    fn firefox_profile_launch_uses_direct_command() {
        let mut browser = firefox();
        let path = r"C:\Example\Test Profile";
        let url = "https://example.org/?x=1&y=2";
        let mut extra = vec!["--profile".into(), path.into()];
        let launch = prepare_choice(&browser, url, &extra, None, false, &env(&[]));
        assert!(!launch.check_firefox_exit);
        assert_eq!(argv(&launch), ["--profile", path, "-url", url]);
        let empty = prepare_choice(&browser, "", &extra, None, false, &env(&[]));
        assert_eq!(argv(&empty), extra);
        let container = crate::profiles::container_url(url, "Work");
        let launch = prepare_choice(&browser, url, &extra, Some(&container), false, &env(&[]));
        assert_eq!(argv(&launch), ["--profile", path, "-url", &container]);
        extra.push("-private-window".into());
        let private = prepare_choice(&browser, url, &extra, None, false, &env(&[]));
        assert!(!private.check_firefox_exit);
        assert_eq!(argv(&private), ["--profile", path, "-private-window", url]);
        let private = prepare_choice(&browser, url, &extra[2..], None, false, &env(&[]));
        assert!(!private.check_firefox_exit);
        assert_eq!(argv(&private), ["-private-window", url]);
        browser.exe = "firefox".into();
        let by_name = prepare_choice(&browser, url, &extra[..2], None, false, &env(&[]));
        assert_eq!(argv(&by_name), ["--profile", path, "-url", url]);
        browser.exe = "other.exe".into();
        let other = prepare_choice(&browser, url, &extra[..2], None, false, &env(&[]));
        assert_eq!(argv(&other), ["-osint", "--profile", path, "-url", url]);
    }

    #[test]
    fn firefox_discovery_alone_does_not_select_a_profile() {
        use crate::profiles::{self, Discovered, DiscoveredProfile, Family};
        let browser = firefox();
        let norm = normalize_exe(&browser.exe);
        let settings = crate::config::Settings::default();
        for count in 0..=2 {
            let disc = Discovered {
                family: Some(Family::Firefox),
                profiles: (0..count)
                    .filter(|_| count > 1)
                    .map(|i| DiscoveredProfile {
                        id: format!("profile{i}"),
                        name: format!("Profile {i}"),
                        path: format!(r"C:\Example\Profile {i}"),
                        native_default: i == 0,
                    })
                    .collect(),
                single_profile: (count == 1).then(|| "profile0".into()),
                ..Default::default()
            };
            let map = HashMap::from([(norm.clone(), disc)]);
            let choices = profiles::build_choices(
                std::slice::from_ref(&browser),
                &map,
                &settings,
                &HashSet::new(),
                &HashSet::new(),
            );
            assert_eq!(choices[0].profile.is_some(), count != 0);
            let resolved = profiles::resolve_choice_privacy(
                &choices[0],
                &map[&norm],
                &browser.exe,
                false,
                false,
            );
            let url = "https://example.org/";
            let launch = prepare_choice(&browser, url, &resolved.args, None, false, &env(&[]));
            assert!(launch.check_firefox_exit);
            assert_eq!(argv(&launch), ["-url", url]);
        }
    }

    #[test]
    fn empty_url_launches_without_link_argument() {
        // Окно выбора без адреса: плейсхолдер-аргумент отбрасывается, пустой
        // аргумент не добавляется, `--url=%1` становится `--url=`.
        assert_eq!(
            launch_args(&["--single-argument".to_string(), "%1".to_string()], ""),
            ["--single-argument"]
        );
        assert_eq!(launch_args(&["--url=%1".to_string()], ""), ["--url="]);
        assert_eq!(launch_args(&[], ""), Vec::<String>::new());
    }

    #[test]
    fn no_placeholder_appends_url_last() {
        let args = launch_args(&["--single-argument".to_string()], "https://example.com/");
        assert_eq!(args, ["--single-argument", "https://example.com/"]);
    }

    #[test]
    fn every_placeholder_argument_is_replaced() {
        let args = launch_args(
            &["%s".to_string(), "--url=%1".to_string()],
            "https://example.com/",
        );
        assert_eq!(args, ["https://example.com/", "--url=https://example.com/"]);
    }

    #[test]
    fn double_percent_stays_literal() {
        let env = env(&[("VAR", "значение")]);
        assert_eq!(expand_env("%%VAR%%", &env), "%%VAR%%");
        assert_eq!(expand_env("%VAR%", &env), "значение");
    }

    #[test]
    fn exe_in_directory_with_exe_in_name_is_not_cut_short() {
        let parsed = parse_command(r"C:\foo.exe.old\real.exe --flag").unwrap();
        assert_eq!(parsed.exe, r"C:\foo.exe.old\real.exe");
        assert_eq!(parsed.args, ["--flag"]);
    }

    #[test]
    fn split_custom_command_quoted_spaces_with_tail_args() {
        let (exe, tail) =
            split_custom_command(r#""C:\Program Files\Example\example.exe" --flag %1"#);
        assert_eq!(exe, r"C:\Program Files\Example\example.exe");
        assert_eq!(tail, ["--flag", "%1"]);
    }

    #[test]
    fn split_custom_command_unquoted_spaces_and_env_stay_intact() {
        let (exe, tail) = split_custom_command(r"C:\Program Files\Example IE\iexplore.exe --flag");
        assert_eq!(exe, r"C:\Program Files\Example IE\iexplore.exe");
        assert_eq!(tail, ["--flag"]);
        let (exe, tail) = split_custom_command(r"%ProgramFiles%\Example\ex.exe");
        assert_eq!(exe, r"%ProgramFiles%\Example\ex.exe");
        assert!(tail.is_empty());
    }

    #[test]
    fn split_custom_command_no_extension_keeps_whole_line() {
        // Путь с пробелами без .exe не режется по первому пробелу.
        let (exe, tail) = split_custom_command(r"C:\My Tools\browser");
        assert_eq!(exe, r"C:\My Tools\browser");
        assert!(tail.is_empty());
        assert_eq!(split_custom_command(""), (String::new(), Vec::new()));
        assert_eq!(split_custom_command("\"\"").0, "");
    }

    #[test]
    fn expanded_and_normalized_command_exe_handle_quotes_and_vars() {
        let env = env(&[("ProgramFiles", r"C:\PF")]);
        assert_eq!(
            expanded_command_exe(r#""C:\Program Files\Example\example.exe""#, &env),
            r"C:\Program Files\Example\example.exe"
        );
        assert_eq!(
            expanded_command_exe(r"%ProgramFiles%\Example\ex.exe", &env),
            r"C:\PF\Example\ex.exe"
        );
        // Одна и та же запись в кавычках и без — один нормализованный exe.
        assert_eq!(
            normalized_command_exe(r#""C:\Program Files\Example\example.exe""#, &env),
            normalized_command_exe(r"C:\Program Files\Example\example.exe", &env)
        );
        assert_eq!(
            normalized_command_exe(r"%ProgramFiles%\Example\ex.exe", &env),
            r"c:\pf\example\ex.exe"
        );
    }

    #[test]
    fn stale_progid_on_missing_exe_falls_back_to_smi() {
        let browsers = build_browsers(
            vec![raw(
                "Example",
                Some(r#""C:\Here\here.exe" --smi %1"#),
                Some(r#""C:\Gone\gone.exe" --progid %1"#),
            )],
            &HashSet::new(),
            None,
            &BTreeMap::new(),
            &|exe| exe.contains("here"),
        );
        assert_eq!(browsers.len(), 1);
        assert_eq!(browsers[0].exe, r"C:\Here\here.exe");
        assert_eq!(browsers[0].arg_template, ["--smi", "%1"]);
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

    #[test]
    fn extra_args_insert_before_url_bearing_arg() {
        // Голый плейсхолдер последним: перед ним (прежнее поведение).
        assert_eq!(extra_args_insert_index(&["%1".into()], 1), 0);
        // --single-argument %1 (Chromium): перед переключателем, иначе флаг
        // профиля встанет на место URL, который переключатель берёт следующим.
        assert_eq!(
            extra_args_insert_index(&["--single-argument".into(), "%1".into()], 2),
            0
        );
        assert_eq!(
            extra_args_insert_index(&["--single-argument".into(), "%s".into()], 2),
            0
        );
        // -osint -url %1 (Firefox): перед -url, после -osint.
        assert_eq!(
            extra_args_insert_index(&["-osint".into(), "-url".into(), "%1".into()], 3),
            1
        );
        // Плейсхолдер внутри большего аргумента: перед этим аргументом.
        assert_eq!(extra_args_insert_index(&["--url=%1".into()], 1), 0);
        assert_eq!(
            extra_args_insert_index(&["--flag".into(), "--url=%1".into()], 2),
            1
        );
        // Хвостовой флаг после плейсхолдера: вставка всё равно перед URL-аргументом.
        assert_eq!(
            extra_args_insert_index(&["%1".into(), "--flag".into()], 2),
            0
        );
        // Без плейсхолдера: URL дописан последним — вставка перед ним.
        assert_eq!(extra_args_insert_index(&[], 1), 0);
        assert_eq!(extra_args_insert_index(&["--flag".into()], 2), 1);
    }

    #[test]
    fn explorer_folder_args_select_existing_or_parent() {
        assert_eq!(
            explorer_folder_args(r"C:\Program Files\Example\example.exe", true),
            [r"/select,C:\Program Files\Example\example.exe"]
        );
        assert_eq!(
            explorer_folder_args(r"C:\Program Files\Example\example.exe", false),
            [r"C:\Program Files\Example"]
        );
        assert_eq!(
            explorer_folder_args("C:/Program Files/Example/example.exe", false),
            ["C:/Program Files/Example"]
        );
        assert_eq!(explorer_folder_args("example.exe", false), ["."]);
    }

    #[test]
    fn app_launch_args_url_exactly_once_as_app_value() {
        // Шаблон Chromium `--single-argument %1`: переключатель и плейсхолдер
        // убраны, профиль и приватный флаг — перед единственным --app=URL.
        let args = app_launch_args(
            &["--single-argument".into(), "%1".into()],
            &[
                "--profile-directory=Profile 2".to_string(),
                "--incognito".to_string(),
            ],
            "https://example.com/a?x=1&y=2",
        );
        assert_eq!(
            args,
            [
                "--profile-directory=Profile 2",
                "--incognito",
                "--app=https://example.com/a?x=1&y=2"
            ]
        );
        assert_eq!(
            args.iter().filter(|a| a.contains("example.com")).count(),
            1,
            "URL ровно один раз: {args:?}"
        );
        // Без плейсхолдера и без переключателя: шаблонные флаги сохранены,
        // голый URL последним аргументом не добавляется.
        assert_eq!(
            app_launch_args(&["--flag".into()], &[], "https://example.com/"),
            ["--flag", "--app=https://example.com/"]
        );
        assert_eq!(
            app_launch_args(&[], &[], "https://example.com/"),
            ["--app=https://example.com/"]
        );
        // Плейсхолдер внутри большего аргумента: токен отброшен целиком.
        assert_eq!(
            app_launch_args(
                &["--url=%1".into(), "--flag".into()],
                &[],
                "https://example.com/"
            ),
            ["--flag", "--app=https://example.com/"]
        );
        // -url %s: переключатель снят вместе с плейсхолдером (как --single-argument).
        assert_eq!(
            app_launch_args(
                &["-osint".into(), "-url".into(), "%s".into()],
                &[],
                "https://example.com/"
            ),
            ["-osint", "--app=https://example.com/"]
        );
    }

    #[test]
    fn launch_args_place_extra_before_single_argument_switch() {
        // Составная проверка порядка profile -> privacy -> URL на Chromium-шаблоне:
        // launch_args + вставка по extra_args_insert_index дают ровно этот порядок.
        let template = vec!["--single-argument".to_string(), "%1".to_string()];
        let mut args = launch_args(&template, "https://example.com/");
        let extra = [
            "--profile-directory=Profile 2".to_string(),
            "--incognito".to_string(),
        ];
        let at = extra_args_insert_index(&template, args.len());
        for (i, e) in extra.iter().enumerate() {
            args.insert(at + i, e.clone());
        }
        assert_eq!(
            args,
            [
                "--profile-directory=Profile 2",
                "--incognito",
                "--single-argument",
                "https://example.com/"
            ]
        );
    }
}
