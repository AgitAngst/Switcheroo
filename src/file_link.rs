//! Локальные файлы `.html`/`.htm` и адреса `file://` — отдельный вход,
//! существующий только когда включена настройка `local_files`
//! (`Settings::local_files`, по умолчанию выключена; старый `settings.json`
//! без поля читается выключенной). Строгий http(s)-вход программы
//! ([`crate::rules::valid_http_url`]) этот модуль не ослабляет: он лишь
//! добавляет вторую, отдельную форму входа со своими запретами.
//!
//! Признаются две формы одного локального файла: адрес `file://` (хост пуст
//! или `localhost`, путь — абсолютный путь диска) и голый путь к файлу
//! (абсолютный, либо относительный — разрешается от текущего каталога
//! вызывающего). Расширение обязано быть `.html`/`.htm` (регистр не важен).
//! Запрос `?…` и фрагмент `#…` адреса `file://` в путь не входят, но в адрес
//! запуска сохраняются побайтно; голый путь запускается собранным адрес
//! `file:///` с процентированным кодированием.
//!
//! Безопасность пути — жёсткая, как у остальных входов:
//! - сетевые пути не признаются никогда: `\\сервер\…`, `//сервер/…` и
//!   `file://сервер/…` отклоняются (открытие по сети через выбор браузера —
//!   не локальный файл, а повод программы отправить пользователя на SMB);
//! - устройства `\\.\…`, путь-относительный к диску `C:файл.html`, сегменты
//!   с `<>\"|?*` или `:` (потоки ADS вида `файл.html:…data`) — отказ;
//! - процентное кодирование адреса `file://` декодируется ровно один раз
//!   строго (битый `%`, не-UTF8, управляющие символы после декодирования —
//!   отказ); буквальные пробелы и обратные слэши в адресе `file://` — отказ,
//!   как у строгого разбора обёрток;
//! - несуществующий файл не признаётся: маршрут проверяет наличие на диске
//!   ([`gate`]), длинные пути — префиксом `\\?\` при проверке;
//! - длина входа сверх [`MAX_FILE_INPUT_CHARS`] — отказ (тот же порядок, что
//!   у IPC-кадра: длинный вход медленнее только отказывается).
//!
//! Правила по папкам ([`FileRule`]) — отдельный список настроек, не доменные
//! правила: нормализованная папка + целевой браузер (+ профиль). Совпадение —
//! папка файла равна папке правила или вложена в неё (подпапки наследуют);
//! побеждает самая длинная (самая глубокая) папка, при равной — первая в
//! списке. Сравнение папок — без учёта регистра (Windows), по границе
//! разделителя: правило `C:\docs` не матчит `C:\docs2\файл.html`.
//!
//! Регистрацию обработчиком файлов модуль не делает и делать не адресовал:
//! вызовы приходят только аргументом команды (в том числе перетаскиванием
//! файла на exe/ярлык) и по уже существующему IPC-каналу. Записей в реестр
//! здесь нет вовсе — тем более никаких записей `UserChoice`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Потолок длины входа файла: длиннее — не файл (тот же порядок, что у
/// IPC-канала, см. `ipc::MAX_FRAME`).
pub const MAX_FILE_INPUT_CHARS: usize = 8192;

/// Порог длины абсолютного пути, с которого проверка наличия добавляет
/// префикс длинного пути `\\?\` (классический `MAX_PATH` без него).
const LONG_PATH_PREFIX_AT: usize = 260;

/// Одно правило «папка → браузер» из настроек: нормализованная папка
/// (сериализуется как сохранена; сравнение всегда через
/// [`normalize_folder`]), целевой браузер по нормализованному exe и
/// необязательный профиль/контейнер цели.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRule {
    pub folder: String,
    pub target: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    /// Выбранный профиль/контейнер целевого браузера; `None` — профиль по
    /// умолчанию браузера, как у доменного правила без профиля.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<crate::rules::ProfileRef>,
}

fn default_enabled() -> bool {
    true
}

/// Разобранный локальный файл: нормализованный абсолютный путь с `\`,
/// адрес запуска (`file://` — вход побайтно у формы-адреса, собранный у
/// голого пути), родительская папка и имя файла для показа.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLink {
    pub path: String,
    pub launch_url: String,
    pub folder: String,
    pub file_name: String,
}

/// Итог гейта локального файла для одного входа: не файл вовсе (обычный
/// маршрут), файл при выключенной настройке, вход похож на файл, но негоден
/// (не существует, сетевой путь, битый адрес) либо готовый файл.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileGate {
    NotFile,
    Disabled,
    Rejected,
    Ready(FileLink),
}

/// Гейт входа: файловая форма распознаётся только при включённой настройке
/// и существующем файле; форма-адрес без `cwd` относительный голый путь не
/// разрешает (IPC-вход всегда абсолютен, см. `ipc::valid_url`).
pub fn gate(raw: &str, enabled: bool, cwd: Option<&Path>) -> FileGate {
    match parse_file_input(raw, cwd) {
        Some(_) if !enabled => FileGate::Disabled,
        Some(link) if existing_file(&link.path) => FileGate::Ready(link),
        Some(_) => FileGate::Rejected,
        None if is_file_shaped(raw) => {
            if enabled {
                FileGate::Rejected
            } else {
                FileGate::Disabled
            }
        }
        // Существующая папка без `.html` — не вход вовсе, но и не обычный
        // показ: маршрут отклоняет её с сообщением (см. `existing_directory_input`),
        // а не запускает путь папки в браузере молча.
        None if enabled && existing_directory_input(raw, cwd) => FileGate::Rejected,
        None => FileGate::NotFile,
    }
}

/// Абсолютный адрес запуска признанного файла для пересылки работающему
/// экземпляру: относительный голый путь отправителя кадр не везёт (у
/// получателя чужой текущий каталог, см. `ipc::valid_url`), поэтому второй
/// запуск разрешает его от своего каталога в `file://`-форму до отправки.
/// Не-файл — `None`, сообщение не трогается.
pub fn absolute_launch_url(raw: &str, cwd: Option<&Path>) -> Option<String> {
    parse_file_input(raw, cwd).map(|link| link.launch_url)
}

/// Похож ли вход на файл по форме (схема `file:` или расширение
/// `.html`/`.htm` в конце пути) — достаточно, чтобы маршрут с выключенной
/// настройкой или с негодным путём не уводил такой вход в обычный показ.
pub fn is_file_shaped(raw: &str) -> bool {
    let trimmed = raw.trim();
    if has_file_scheme(trimmed) {
        return true;
    }
    // Обычный http(s) адрес с .html в конце пути — ссылка, а не файл.
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return false;
    }
    let path_part = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let last = path_part.rsplit(['\\', '/']).next().unwrap_or(path_part);
    has_html_extension(last)
}

fn has_file_scheme(text: &str) -> bool {
    text.get(..5)
        .is_some_and(|head| head.eq_ignore_ascii_case("file:"))
}

fn has_html_extension(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    // Скрытое имя ровно `.html` — не файл с расширением, а имя без основания.
    (lower.len() > 5 && lower.ends_with(".html")) || (lower.len() > 4 && lower.ends_with(".htm"))
}

/// Синтаксический разбор входа в локальный файл (без проверки наличия):
/// форма `file://…` или голый путь; относительный путь — только с `cwd`.
pub fn parse_file_input(raw: &str, cwd: Option<&Path>) -> Option<FileLink> {
    if raw.chars().count() > MAX_FILE_INPUT_CHARS {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    if has_file_scheme(trimmed) {
        parse_file_url(trimmed)
    } else {
        parse_bare_path(trimmed, cwd)
    }
}

/// Разобрать адрес `file://`: хост пуст/`localhost`, путь — только с
/// процентированным кодированием без буквальных пробелов и обратных слэшей.
fn parse_file_url(text: &str) -> Option<FileLink> {
    let normalized = normalize_file_url_path(text)?;
    finish_link(normalized, text.to_string())
}

/// Нормализованный путь адреса `file://` без требования расширения
/// (общий корень разбора адреса и проверки «это папка»).
fn normalize_file_url_path(text: &str) -> Option<String> {
    if text.chars().any(|c| c.is_whitespace() || c == '\\') {
        return None;
    }
    let after_scheme = text.get(5..)?;
    let after_authority = after_scheme.strip_prefix("//")?;
    let slash = after_authority.find('/')?;
    let authority = &after_authority[..slash];
    if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
        return None;
    }
    let path_and_tail = &after_authority[slash..];
    let path_end = path_and_tail
        .find(['?', '#'])
        .unwrap_or(path_and_tail.len());
    let decoded = percent_decode_once(&path_and_tail[..path_end])?;
    if decoded.chars().any(|c| c.is_control()) {
        return None;
    }
    // Форма `/C:/…`: завершающий слэш перед диском у `file:///` — не часть пути.
    let decoded = match decoded.strip_prefix('/') {
        Some(rest)
            if rest.len() >= 2
                && rest.as_bytes()[0].is_ascii_alphabetic()
                && rest.as_bytes()[1] == b':' =>
        {
            rest
        }
        _ => decoded.as_str(),
    };
    normalize_absolute(decoded)
}

/// Разобрать голый путь: кавычки по краям снимаются, сетевые пути и
/// устройства отклоняются, относительный путь разрешается от `cwd` только
/// лексически (каталог обязан быть абсолютным путём диска, как пришедший).
fn parse_bare_path(text: &str, cwd: Option<&Path>) -> Option<FileLink> {
    let normalized = normalize_bare_input(text, cwd)?;
    let launch_url = file_url_from_path(&normalized);
    finish_link(normalized, launch_url)
}

/// Нормализованный абсолютный путь голого входа без требования расширения
/// (общий корень разбора пути и проверки «это папка»): кавычки по краям
/// снимаются, сетевые пути и устройства отклоняются, относительный путь
/// разрешается от `cwd` только лексически.
fn normalize_bare_input(text: &str, cwd: Option<&Path>) -> Option<String> {
    let inner = if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        &text[1..text.len() - 1]
    } else if text.contains('"') {
        return None;
    } else {
        text
    };
    if inner.is_empty() {
        return None;
    }
    // Единый вид разделителей для проверок префиксов ниже.
    let unified: String = inner
        .chars()
        .map(|c| if c == '/' { '\\' } else { c })
        .collect();
    if unified.starts_with(r"\\.\") {
        return None;
    }
    if unified.starts_with(r"\\?\") || is_drive_absolute(&unified) {
        normalize_absolute(&unified)
    } else if unified.starts_with(r"\\") {
        None
    } else {
        let cwd = cwd?;
        let cwd_text = cwd.to_string_lossy();
        let joined = format!("{}\\{}", cwd_text.trim_end_matches(['\\', '/']), unified);
        normalize_absolute(&joined)
    }
}

/// Вход обозначает существующую папку (обе формы, относительная — от
/// `cwd`), а не файл: маршрут отклоняет такую папку сообщением, а не
/// обычным показом. HTTP-адреса сюда не попадают (сегмент с `:` негоден).
pub fn existing_directory_input(raw: &str, cwd: Option<&Path>) -> bool {
    if raw.chars().count() > MAX_FILE_INPUT_CHARS {
        return false;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    let normalized = if has_file_scheme(trimmed) {
        normalize_file_url_path(trimmed)
    } else {
        normalize_bare_input(trimmed, cwd)
    };
    normalized.is_some_and(|path| path_is_dir(&path))
}

fn path_is_dir(path: &str) -> bool {
    if PathBuf::from(path).is_dir() {
        return true;
    }
    if path.chars().count() > LONG_PATH_PREFIX_AT && !path.starts_with(r"\\?\") {
        return PathBuf::from(format!(r"\\?\{path}")).is_dir();
    }
    false
}

fn is_drive_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// Собрать [`FileLink`] из нормализованного пути и адреса запуска: имя —
/// последний сегмент с обязательным расширением, папка — всё перед ним.
fn finish_link(path: String, launch_url: String) -> Option<FileLink> {
    let (folder, file_name) = split_parent(&path)?;
    if !has_html_extension(&file_name) {
        return None;
    }
    Some(FileLink {
        path,
        launch_url,
        folder,
        file_name,
    })
}

/// Родительская папка и имя файла нормализованного пути (`C:\x.html` →
/// папка `C:\`, имя `x.html`).
fn split_parent(path: &str) -> Option<(String, String)> {
    let at = path.rfind('\\')?;
    let name = &path[at + 1..];
    if name.is_empty() {
        return None;
    }
    let folder = if at <= 2 {
        // Корень диска: `C:` + разделитель.
        path[..3].to_string()
    } else {
        path[..at].to_string()
    };
    Some((folder, name.to_string()))
}

/// Нормализовать абсолютный путь диска к каноническому виду: буква диска
/// в верхнем регистре, разделители `\`, сегменты `.`/`..` разрешены
/// лексически (выше корня `..` не выходит), пустые сегменты схлопнуты,
/// префикс длинного пути `\\?\` снят. Отказ — всему, что не `X:\…`:
/// сетевые пути, относительные, диск-относительные (`C:…`), сегменты с
/// запретными символами Windows или с `:` (потоки ADS).
pub fn normalize_absolute(raw: &str) -> Option<String> {
    let unified: String = raw
        .chars()
        .map(|c| if c == '/' { '\\' } else { c })
        .collect();
    let unified = unified.strip_prefix(r"\\?\").unwrap_or(unified.as_str());
    if unified.starts_with(r"\\") {
        return None;
    }
    let bytes = unified.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return None;
    }
    let drive = (bytes[0] as char).to_ascii_uppercase();
    let mut segments: Vec<&str> = Vec::new();
    for segment in unified[3..].split('\\') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            segments.pop();
            continue;
        }
        if !valid_segment(segment) {
            return None;
        }
        segments.push(segment);
    }
    if segments.is_empty() {
        Some(format!("{drive}:\\"))
    } else {
        Some(format!("{drive}:\\{}", segments.join("\\")))
    }
}

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | ':'))
}

/// Нормализованная папка правила: тот же [`normalize_absolute`], но путь
/// обязан быть папкой (расширение не требуется), кавычки по краям
/// снимаются. Маски (`*`/`?`) нормализация отклоняет — папки буквальные.
pub fn normalize_folder(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let inner = if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    if inner.is_empty() || inner.chars().any(|c| c.is_control()) {
        return None;
    }
    normalize_absolute(inner)
}

/// Совпавшее правило папки для нормализованного пути файла: включённое
/// правило, чья папка равна папке файла или является её предком; побеждает
/// самая длинная папка, при равной длине — первое в списке. Правила с
/// ненормализуемой папкой не участвуют.
pub fn file_rule_match<'a>(rules: &'a [FileRule], file_path: &str) -> Option<&'a FileRule> {
    let file_folder = split_parent(file_path).map(|(folder, _)| folder)?;
    let mut best: Option<(&FileRule, String)> = None;
    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let Some(folder) = normalize_folder(&rule.folder) else {
            continue;
        };
        if !folder_contains(&folder, &file_folder) {
            continue;
        }
        let longer = match &best {
            None => true,
            Some((_, best_folder)) => folder.chars().count() > best_folder.chars().count(),
        };
        if longer {
            best = Some((rule, folder));
        }
    }
    best.map(|(rule, _)| rule)
}

/// Содержит ли папка `ancestor` папку `folder` (обе нормализованы): равенство
/// или строгий префикс по границе разделителя; корень диска содержит всё на
/// своём диске. Сравнение без учёта регистра — Windows.
fn folder_contains(ancestor: &str, folder: &str) -> bool {
    if ancestor.eq_ignore_ascii_case(folder) {
        return true;
    }
    // Префикс сверяется по символам, не по байтам: папки с кириллицей короче
    // правила в символах, но длиннее в байтах резать по `len` опасно.
    let ancestor_chars: Vec<char> = ancestor.chars().collect();
    let mut folder_chars = folder.chars();
    for want in &ancestor_chars {
        match folder_chars.next() {
            Some(got) if got.eq_ignore_ascii_case(want) => {}
            _ => return false,
        }
    }
    if ancestor.ends_with('\\') {
        // Корень `C:\`: граница разделителя уже в самой строке предка.
        return true;
    }
    folder_chars.next() == Some('\\')
}

/// Есть ли файл на диске (только файл, не папка): длинные пути без префикса
/// пробуются повторно с `\\?\` — `CreateFile` путь длиннее `MAX_PATH` иначе
/// не откроет.
fn existing_file(path: &str) -> bool {
    if PathBuf::from(path).is_file() {
        return true;
    }
    if path.chars().count() > LONG_PATH_PREFIX_AT && !path.starts_with(r"\\?\") {
        return PathBuf::from(format!(r"\\?\{path}")).is_file();
    }
    false
}

/// Собрать адрес `file:///` из нормализованного пути: сегменты
/// процентируются (UTF-8 байты; литералами остаются несомненные и
/// под-разделители пути), буква диска — как есть с двоеточием.
pub fn file_url_from_path(path: &str) -> String {
    let mut out = String::from("file:///");
    for (index, segment) in path.split('\\').enumerate() {
        if index > 0 {
            out.push('/');
        }
        if index == 0 {
            out.push_str(segment);
            continue;
        }
        for byte in segment.bytes() {
            if byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'-' | b'.'
                        | b'_'
                        | b'~'
                        | b'!'
                        | b'$'
                        | b'&'
                        | b'\''
                        | b'('
                        | b')'
                        | b'*'
                        | b'+'
                        | b','
                        | b';'
                        | b'='
                        | b'@'
                )
            {
                out.push(byte as char);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

/// Декодирование процента ровно один раз: `%XX` — байт, `+` литерален (путь,
/// не форма). Битый `%` и не-UTF8 результат — отказ.
fn percent_decode_once(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            out.push((hex(*bytes.get(i + 1)?)? << 4) | hex(*bytes.get(i + 2)?)?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cwd_drive() -> PathBuf {
        PathBuf::from(r"C:\base")
    }

    #[test]
    fn file_url_basic_and_localhost() {
        let link = parse_file_input("file:///C:/docs/a.html", None).unwrap();
        assert_eq!(link.path, r"C:\docs\a.html");
        assert_eq!(link.folder, r"C:\docs");
        assert_eq!(link.file_name, "a.html");
        assert_eq!(link.launch_url, "file:///C:/docs/a.html");
        let local = parse_file_input("file://localhost/C:/docs/a.htm", None).unwrap();
        assert_eq!(local.path, r"C:\docs\a.htm");
    }

    #[test]
    fn file_url_network_host_and_relative_scheme_rejected() {
        // Сетевой хост — не локальный файл, никогда.
        assert!(parse_file_input("file://server/share/a.html", None).is_none());
        assert!(parse_file_input("file://files.corp/docs/a.html", None).is_none());
        // Без `//` и с относительным путём — не наша строгая форма.
        assert!(parse_file_input("file:relative.html", None).is_none());
        assert!(parse_file_input("file:/C:/docs/a.html", None).is_none());
        // Буквальные пробел и обратный слэш в адресе — отказ.
        assert!(parse_file_input("file:///C:/my docs/a.html", None).is_none());
        assert!(parse_file_input(r"file:///C:\docs\a.html", None).is_none());
    }

    #[test]
    fn file_url_percent_decoded_once_strictly() {
        let link = parse_file_input("file:///C:/%D0%B4%D0%BE%D0%BA/my%20file.HTML", None).unwrap();
        assert_eq!(link.path, "C:\\док\\my file.HTML");
        assert_eq!(link.folder, "C:\\док");
        assert_eq!(
            link.launch_url,
            "file:///C:/%D0%B4%D0%BE%D0%BA/my%20file.HTML"
        );
        // Битый процент и двойное кодирование: `%2520` декодируется один раз
        // в литеральный `%20` в имени, а не в пробел.
        assert!(parse_file_input("file:///C:/docs/%zz.html", None).is_none());
        assert!(parse_file_input("file:///C:/docs/%2", None).is_none());
        let twice = parse_file_input("file:///C:/docs/a%2520b.html", None).unwrap();
        assert_eq!(twice.file_name, "a%20b.html");
    }

    #[test]
    fn file_url_query_and_fragment_kept_out_of_path() {
        let link = parse_file_input("file:///C:/docs/a.html?x=1#top", None).unwrap();
        assert_eq!(link.path, r"C:\docs\a.html");
        assert_eq!(link.launch_url, "file:///C:/docs/a.html?x=1#top");
    }

    #[test]
    fn wrong_extension_rejected() {
        assert!(parse_file_input("file:///C:/docs/a.txt", None).is_none());
        assert!(parse_file_input(r"C:\docs\a.html.txt", None).is_none());
        assert!(parse_file_input(r"C:\docs\a.htm", None).is_some());
        assert!(parse_file_input(r"C:\docs\a.HTM", None).is_some());
        assert!(parse_file_input(r"C:\docs\.html", None).is_none());
    }

    #[test]
    fn bare_absolute_path_with_spaces_and_quotes() {
        let link = parse_file_input(r"C:\My Docs\my file.html", None).unwrap();
        assert_eq!(link.folder, r"C:\My Docs");
        assert_eq!(link.launch_url, "file:///C:/My%20Docs/my%20file.html");
        let quoted = parse_file_input(r#""C:\docs\a.html""#, None).unwrap();
        assert_eq!(quoted.path, r"C:\docs\a.html");
    }

    #[test]
    fn bare_relative_needs_cwd_and_resolves_lexically() {
        assert!(parse_file_input("a.html", None).is_none());
        let link = parse_file_input("sub\\a.html", Some(&cwd_drive())).unwrap();
        assert_eq!(link.path, r"C:\base\sub\a.html");
        let up = parse_file_input(r"..\a.html", Some(&cwd_drive())).unwrap();
        assert_eq!(up.path, r"C:\a.html");
        // Выше корня диска `..` не выходит (кламп, как в Windows).
        let clamp = parse_file_input(r"..\..\a.html", Some(&cwd_drive())).unwrap();
        assert_eq!(clamp.path, r"C:\a.html");
    }

    #[test]
    fn bare_network_device_and_drive_relative_rejected() {
        assert!(parse_file_input(r"\\server\share\a.html", None).is_none());
        assert!(parse_file_input("//server/share/a.html", None).is_none());
        assert!(parse_file_input(r"\\.\C:\docs\a.html", None).is_none());
        assert!(parse_file_input("C:a.html", Some(&cwd_drive())).is_none());
        // Префикс длинного пути снимается и путь остаётся абсолютным диском.
        let long = parse_file_input(r"\\?\C:\docs\a.html", None).unwrap();
        assert_eq!(long.path, r"C:\docs\a.html");
        let long_url = parse_file_input("//?/C:/docs/a.html", None).unwrap();
        assert_eq!(long_url.path, r"C:\docs\a.html");
    }

    #[test]
    fn bare_forbidden_segments_rejected() {
        // Поток ADS и запретные символы Windows в сегменте — не файл.
        assert!(parse_file_input(r"C:\docs\a.html:hidden", None).is_none());
        assert!(parse_file_input(r"C:\docs\a*.html", None).is_none());
        assert!(parse_file_input(r"C:\docs\a?.html", None).is_none());
        assert!(parse_file_input("C:\\docs\\a<b.html", None).is_none());
    }

    #[test]
    fn shaped_recognizes_intent_without_recognizing() {
        assert!(is_file_shaped("file://server/share/a.html"));
        assert!(is_file_shaped(r"\\server\share\a.html"));
        assert!(is_file_shaped("rel/page.htm?x=1"));
        assert!(!is_file_shaped("https://example.com/a.html"));
        assert!(!is_file_shaped(r"C:\docs\a.txt"));
    }

    #[test]
    fn gate_matrix_without_filesystem() {
        // Выключено: любая файловая форма — Disabled, http — NotFile.
        assert_eq!(
            gate("file:///C:/docs/a.html", false, None),
            FileGate::Disabled
        );
        assert_eq!(gate(r"C:\docs\a.html", false, None), FileGate::Disabled);
        assert_eq!(gate("https://example.com/", false, None), FileGate::NotFile);
        assert_eq!(gate("https://example.com/", true, None), FileGate::NotFile);
        assert_eq!(
            gate("https://example.com/page.html", true, None),
            FileGate::NotFile,
            "http-адрес с .html остаётся ссылкой"
        );
        // Включено, но файла нет / путь сетевой — Rejected (не NotFile).
        assert_eq!(
            gate("file:///C:/no-such-dir-xyz/a.html", true, None),
            FileGate::Rejected
        );
        assert_eq!(
            gate("file://server/share/a.html", true, None),
            FileGate::Rejected
        );
        assert_eq!(
            gate(r"\\server\share\a.html", true, None),
            FileGate::Rejected
        );
    }

    #[test]
    fn absolute_launch_url_canonicalizes_relative_for_forwarding() {
        assert_eq!(
            absolute_launch_url(r"docs\a.html", Some(&cwd_drive())).as_deref(),
            Some("file:///C:/base/docs/a.html")
        );
        assert_eq!(
            absolute_launch_url("file:///C:/docs/a.html", None).as_deref(),
            Some("file:///C:/docs/a.html")
        );
        assert_eq!(
            absolute_launch_url("https://example.com/a.html", None),
            None
        );
        assert_eq!(absolute_launch_url(r"\\server\share\a.html", None), None);
        assert_eq!(absolute_launch_url("docs\\a.html", None), None);
    }

    #[cfg(windows)]
    #[test]
    fn gate_ready_for_existing_temp_file() {
        let dir =
            std::env::temp_dir().join(format!("switcheroo-filelink-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("page.html");
        std::fs::write(&file, "<html></html>").unwrap();
        let path_text = file.to_string_lossy().replace('/', "\\");
        match gate(&path_text, true, None) {
            FileGate::Ready(link) => {
                assert!(link.path.ends_with("page.html"), "{}", link.path);
                assert!(
                    link.launch_url.starts_with("file:///"),
                    "{}",
                    link.launch_url
                );
            }
            other => panic!("ожидался Ready, получено {other:?}"),
        }
        // Существующая папка с тем же именем расширению — не файл.
        let dir_html = dir.join("folder.html");
        std::fs::create_dir_all(&dir_html).unwrap();
        assert_eq!(
            gate(&dir_html.to_string_lossy(), true, None),
            FileGate::Rejected
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn gate_rejects_existing_folder_without_html() {
        // Судья W3-15: папка без `.html` (и папка с именем `*.html`) при
        // включённой настройке отклоняется сообщением маршрута, а не
        // обычным показом с запуском пути папки в браузере.
        let dir =
            std::env::temp_dir().join(format!("switcheroo-filelink-dir-{}", std::process::id()));
        let plain = dir.join("plainfolder");
        let html_named = dir.join("folder.html");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::create_dir_all(&html_named).unwrap();
        for candidate in [&plain, &html_named] {
            let text = candidate.to_string_lossy().replace('/', "\\");
            assert!(existing_directory_input(&text, None), "{text}");
            assert_eq!(
                gate(&text, true, None),
                FileGate::Rejected,
                "папка отклоняется при включённой настройке: {text}"
            );
        }
        // При выключенной настройке прежний маршрут не тронут: папка без
        // расширения файлом не считается (NotFile — прежний показ), а папка
        // с именем `*.html` — файловая форма (Disabled, как любой файл).
        let plain_text = plain.to_string_lossy().replace('/', "\\");
        let html_text = html_named.to_string_lossy().replace('/', "\\");
        assert_eq!(gate(&plain_text, false, None), FileGate::NotFile);
        assert_eq!(gate(&html_text, false, None), FileGate::Disabled);
        // Относительная папка от cwd и file://-форма папки — та же папка.
        let cwd = dir.clone();
        assert!(existing_directory_input("plainfolder", Some(&cwd)));
        let url = format!("file:///{}", plain.to_string_lossy().replace('\\', "/"));
        assert!(existing_directory_input(&url, None), "{url}");
        // Несуществующий путь папкой не является; http-адрес — никогда.
        assert!(!existing_directory_input(
            r"C:\no-such-dir-xyz\plainfolder",
            None
        ));
        assert!(!existing_directory_input("https://example.com/docs", None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalize_folder_forms() {
        assert_eq!(normalize_folder(r"C:\docs"), Some(r"C:\docs".to_string()));
        assert_eq!(normalize_folder("C:/docs/"), Some(r"C:\docs".to_string()));
        assert_eq!(normalize_folder(r"c:\DOCS"), Some(r"C:\DOCS".to_string()));
        assert_eq!(normalize_folder(r"C:\"), Some(r"C:\".to_string()));
        assert_eq!(
            normalize_folder(r#""C:\docs""#),
            Some(r"C:\docs".to_string())
        );
        assert_eq!(normalize_folder(r"\\server\share"), None);
        assert_eq!(normalize_folder(r"C:\docs\*"), None);
        assert_eq!(normalize_folder("docs"), None);
        assert_eq!(normalize_folder(""), None);
    }

    fn rule(folder: &str, target: &str, enabled: bool) -> FileRule {
        FileRule {
            folder: folder.to_string(),
            target: target.to_string(),
            enabled,
            profile: None,
        }
    }

    #[test]
    fn folder_rule_matches_subfolders_not_siblings() {
        let rules = [rule(r"C:\docs", "a.exe", true)];
        let hit = file_rule_match(&rules, r"C:\docs\sub\deep\a.html").unwrap();
        assert_eq!(hit.target, "a.exe");
        // Тот же файл в самой папке правилу тоже принадлежит.
        assert!(file_rule_match(&rules, r"C:\docs\a.html").is_some());
        // Префикс строки без границы разделителя — не совпадение.
        assert!(file_rule_match(&rules, r"C:\docs2\a.html").is_none());
        assert!(file_rule_match(&rules, r"D:\docs\a.html").is_none());
        // Регистр папок не различается (Windows).
        assert!(file_rule_match(&rules, r"c:\DOCS\a.html").is_some());
    }

    #[test]
    fn folder_rule_deepest_wins_disabled_skipped_root_catches() {
        let rules = [
            rule(r"C:\", "root.exe", true),
            rule(r"C:\docs", "docs.exe", true),
            rule(r"C:\docs\sub", "sub.exe", false),
        ];
        assert_eq!(
            file_rule_match(&rules, r"C:\docs\sub\a.html")
                .unwrap()
                .target,
            "docs.exe",
            "выключенная глубокая папка пропускается, средняя побеждает корень"
        );
        assert_eq!(
            file_rule_match(&rules, r"C:\other\a.html").unwrap().target,
            "root.exe"
        );
        assert!(file_rule_match(&rules, r"D:\docs\a.html").is_none());
    }

    #[test]
    fn folder_rule_cyrillic_sibling_does_not_panic_or_match() {
        // Регрессия среза по байтам: `C:\a` против папки `C:\аб` — соседняя
        // папка, не подпапка; проверка префикса по символам не паникует.
        let rules = [rule(r"C:\a", "a.exe", true)];
        assert!(file_rule_match(&rules, "C:\\аб\\a.html").is_none());
        let rules = [rule("C:\\аб", "ab.exe", true)];
        assert!(file_rule_match(&rules, "C:\\аб\\a.html").is_some());
        assert!(file_rule_match(&rules, "C:\\абв\\a.html").is_none());
    }

    #[test]
    fn folder_rule_tie_first_and_invalid_folder_never_matches() {
        let rules = [
            rule(r"\\server\share", "net.exe", true),
            rule(r"C:\docs", "first.exe", true),
            rule(r"C:/DOCS/", "second.exe", true),
        ];
        assert_eq!(
            file_rule_match(&rules, r"C:\docs\a.html").unwrap().target,
            "first.exe"
        );
    }

    #[test]
    fn file_url_encoding_escapes_spaces_cyrillic_and_separators() {
        let url = file_url_from_path("C:\\док\\a #b.html");
        assert_eq!(url, "file:///C:/%D0%B4%D0%BE%D0%BA/a%20%23b.html");
        // Собраный адрес обратно разбирается тем же модулем.
        let back = parse_file_input(&url, None).unwrap();
        assert_eq!(back.path, "C:\\док\\a #b.html");
    }

    #[test]
    fn input_length_cap() {
        let long = format!("file:///C:/{}.html", "a".repeat(MAX_FILE_INPUT_CHARS));
        assert!(parse_file_input(&long, None).is_none());
        assert!(
            is_file_shaped(&long),
            "гейт обязан отклонить, а не пропустить в показ"
        );
    }
}
