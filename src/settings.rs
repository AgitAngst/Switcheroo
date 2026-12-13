//! Окно настроек: браузеры, правила, программа. Открывается запуском без URL
//! и флагом `--settings`. Диалоги редакторов повторяют кадры и поля макетов
//! `editor-mockup.html`/`settings-mockup.html` из scratch (380 px, поля кита).

use crate::browsers::{Browser, exe_stem, normalize_exe, split_custom_command, tokenize};
use crate::config::{CustomEntry, LangCfg, Settings, effective_browsers};
use crate::picker::Shots;
use crate::rules::{
    Hint, PatternError, Rule, classify, hint as pattern_hint, host_of, normalize_pattern_text,
};
use anvil_ui::{Icon, Lang, Palette, ThemeChoice, Tone, widgets};
use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, FontId, Key, Layout, Margin, Modal, RichText,
    Sense, Stroke, TextEdit, Vec2,
};
use std::path::PathBuf;
use std::process::ExitCode;

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 420.0;
/// Ширина контента диалогов внутри окна 440: кадр 380 с полями кадра 14/14
/// и кромкой 1 px с каждой стороны (тот же отступ содержимого 14, что у групп).
const DIALOG_CONTENT_W: f32 = 350.0;
/// Высота строки вкладок и её текстового столбца: имя первой строкой,
/// статус/путь второй; кнопки рельса — по вертикальному центру этой высоты.
const ROW_H: f32 = 40.0;
/// Рельс действий строки браузера/правила: четыре слота по 30 с зазорами 8
/// (меню, переключатель, «Ниже», «Выше») — колонки закреплены на всех строках.
const RAIL_WIDE_W: f32 = 144.0;
/// Рельс строки профиля/контейнера: переключатель 30, зазор 8, слот радио 28.
const RAIL_PROFILE_W: f32 = 66.0;
const RAIL_GAP: f32 = 8.0;
/// Минимальная ширина моно-пути exe во второй строке строки браузера: остаток
/// текстовой колонки после статуса меньше этого — путь уходит третьей строкой
/// на всю ширину колонки (полный путь остаётся в подсказке по строке).
const MIN_INLINE_PATH_W: f32 = 120.0;
/// Вертикальный разделитель 1 px между статусом второй строки и моно-значением
/// следом (зазоры по бокам): без него «Основной Default» читается одной фразой.
const STATUS_SEPARATOR_W: f32 = 1.0;
const STATUS_SEPARATOR_GAP: f32 = 6.0;
/// Прирост высоты строки браузера при третьей строке пути: зазор 2 и сама
/// строка моно (высота второй строки в ROW_H: 2 + имя + 2 + вторая строка).
const EXTRA_LINE_H: f32 = 20.0;

/// Строки окна настроек: ключ — русская строка, значение — английская.
const STRINGS: &[(&str, &str)] = &[
    ("Браузеры", "Browsers"),
    ("Правила", "Rules"),
    ("Настройки", "Settings"),
    ("Порядок в окне выбора", "Picker order"),
    ("Правила для сайтов", "Site rules"),
    ("Системные настройки", "System settings"),
    ("Проверка ссылки", "Test link"),
    ("Браузеры не найдены", "No browsers found"),
    (
        "Установите браузер и запустите Switcheroo снова.",
        "Install a browser and run Switcheroo again.",
    ),
    ("Правил пока нет", "No rules yet"),
    (
        "Добавьте правило, чтобы сайт открывался сразу в нужном браузере.",
        "Add a rule so the site opens directly in the right browser.",
    ),
    ("Ещё", "More"),
    ("Показать в окне выбора", "Show in the picker window"),
    ("Включено", "Enabled"),
    ("Выключен", "Off"),
    ("Свой", "Custom"),
    ("Выше", "Move up"),
    ("Ниже", "Move down"),
    ("Изменить…", "Edit…"),
    ("Удалить", "Remove"),
    ("Зарегистрировать…", "Register…"),
    (
        "Обработчик ссылок зарегистрирован",
        "Link handler registered",
    ),
    ("Регистрация", "Registration"),
    ("текущий exe", "current exe"),
    ("другой exe", "another exe"),
    ("не зарегистрирован", "not registered"),
    ("неизвестно", "unknown"),
    ("не назначен", "not assigned"),
    ("другой обработчик", "another handler"),
    (
        "Браузер будет скрыт из списка до обновления списка.",
        "The browser will stay out of the list until you refresh it.",
    ),
    ("Открыть", "Open"),
    ("Профиль", "Profile"),
    ("Профили", "Profiles"),
    ("Открыть папку браузера", "Open browser folder"),
    ("Контейнер", "Container"),
    (
        "Для открытия ссылки в контейнере нужно расширение «Open external links in a container» — оно обрабатывает ext+container:; без него Firefox такой адрес не откроет.",
        "Opening a link in a container requires the “Open external links in a container” extension — it handles ext+container:; without it Firefox will not open such an address.",
    ),
    ("Основной", "Default profile"),
    ("Сделать основным", "Make default"),
    ("Введите адрес", "Enter an address"),
    ("Неверный адрес", "Invalid address"),
    ("Добавить браузер…", "Add a browser…"),
    ("Обновить список", "Refresh list"),
    ("Браузер по умолчанию…", "Default browser…"),
    ("Изменить браузер", "Edit browser"),
    ("Имя", "Name"),
    ("Команда", "Command"),
    ("Обзор…", "Browse…"),
    ("Открыть папку", "Open folder"),
    ("Ошибка", "Error"),
    ("Путь настроек недоступен", "Settings path is unavailable"),
    ("Не удалось открыть папку", "Could not open the folder"),
    ("Аргументы", "Arguments"),
    ("Укажите команду", "Specify a command"),
    ("Такая запись уже есть", "This entry already exists"),
    ("Не удалось сохранить настройки", "Could not save settings"),
    ("Повторить сохранение", "Retry saving"),
    (
        "%1 подставит ссылку; без него ссылка добавится последним аргументом.",
        "%1 inserts the link; without it the link is appended as the last argument.",
    ),
    ("Добавить", "Add"),
    ("Сохранить", "Save"),
    ("Добавить правило…", "Add a rule…"),
    ("Изменить правило", "Edit rule"),
    ("Шаблон", "Pattern"),
    ("Браузер", "Browser"),
    ("Укажите шаблон", "Specify a pattern"),
    ("Некорректный шаблон", "Invalid pattern"),
    ("Укажите браузер", "Specify a browser"),
    ("Домен и все поддомены", "Domain and all subdomains"),
    ("Любой хост в зоне .{}", "Any host in the .{} zone"),
    ("Только этот хост", "This host only"),
    ("Маска хоста", "Host mask"),
    ("порт {}", "port {}"),
    ("путь {}", "path {}"),
    ("Действие", "Action"),
    ("Приложение-источник", "Source app"),
    ("Любое приложение", "Any app"),
    ("Только из приложения {}", "Only from {}"),
    ("из приложения {}", "from {}"),
    ("Источник: любой (неизвестный)", "Source: any (unknown)"),
    ("Источник: {}", "Source: {}"),
    ("Открыть сразу", "Open directly"),
    ("Показать выбор", "Show the picker"),
    ("Не открывать", "Do not open"),
    (
        "Открывать отдельным окном приложения",
        "Open in a separate app window",
    ),
    (
        "Без панелей браузера (--app=ссылка); профиль сохраняется. Только для Chrome, Chromium, Brave, Vivaldi и Edge.",
        "Without browser panels (--app=link); the profile is kept. Chrome, Chromium, Brave, Vivaldi and Edge only.",
    ),
    ("окно приложения", "app window"),
    ("Цель", "Target"),
    ("Приложение по протоколу", "App by protocol"),
    ("Свой протокол…", "Custom protocol…"),
    ("Некорректный протокол", "Invalid protocol"),
    ("Некорректная замена", "Invalid rewrite"),
    (
        "Замена адреса после правила",
        "Address rewrite after the rule",
    ),
    ("Найти", "Find"),
    ("На что заменить", "Replace with"),
    ("Проверка замены", "Rewrite test"),
    ("Пример адреса", "Example address"),
    (
        "Буквальная замена по всему адресу после выбора правила; регулярные выражения недоступны: нет разрешённой зависимости.",
        "Literal replacement over the whole address after the rule is chosen; regular expressions are unavailable: no approved dependency.",
    ),
    ("Результат: {}", "Result: {}"),
    ("Замена не сработала: {}", "Rewrite did not apply: {}"),
    (
        "«{}» не найдено в адресе",
        "\"{}\" not found in the address",
    ),
    (
        "Откроется: приложение {} — правило {}",
        "Will open: the {} app — rule {}",
    ),
    (
        "Откроется: окно выбора — правило {}, замена адреса не сработала",
        "Will open: the picker window — rule {}, the address rewrite did not apply",
    ),
    (
        "Замена по правилу «{}» → «{}»: {}",
        "Rewrite by rule \"{}\" → \"{}\": {}",
    ),
    (
        "Замена по правилу: «{}» не найдено",
        "Rule rewrite: \"{}\" not found",
    ),
    ("Приложение по протоколу: {}", "App by protocol: {}"),
    (
        "Откроется: окно выбора — правило {}, приложение по протоколу недоступно",
        "Will open: the picker window — rule {}, the protocol app is unavailable",
    ),
    (
        "Приложение по протоколу недоступно: обработчик не зарегистрирован.",
        "The protocol app is unavailable: no handler is registered.",
    ),
    (
        "Замена по правилу при ничьей не применяется: сначала выбор варианта.",
        "The rule rewrite is not applied on a tie: choose an option first.",
    ),
    (
        "Замена не применяется: правило «Не открывать».",
        "The rewrite is not applied: the rule is “Do not open”.",
    ),
    (" (после правила)", " (after the rule)"),
    ("Найти пусто", "Find is empty"),
    (
        "Недопустимые символы в замене",
        "Invalid characters in the rewrite",
    ),
    (
        "Слишком длинный адрес после замены",
        "Address too long after the rewrite",
    ),
    (
        "Результат не является http-адресом",
        "The result is not an http address",
    ),
    (
        "Результат не начинается с протокола приложения",
        "The result does not start with the app protocol",
    ),
    (
        "Адрес приложения не строится",
        "The app address cannot be built",
    ),
    ("Проверка", "Test"),
    ("Откроется: окно выбора", "Will open: the picker window"),
    ("Откроется: {} — правило {}", "Will open: {} — rule {}"),
    (
        "Откроется: окно выбора — правило {}, браузер недоступен",
        "Will open: the picker window — rule {}, browser unavailable",
    ),
    (
        "Откроется: окно выбора — правило {}, предвыбран {}",
        "Will open: the picker window — rule {}, preselected {}",
    ),
    (
        "Откроется: {} — правило {}, отдельным окном приложения",
        "Will open: {} — rule {}, in a separate app window",
    ),
    (
        "Откроется: окно выбора — правило {}, предвыбран {}, затем отдельным окном приложения",
        "Will open: the picker window — rule {}, preselected {}, then in a separate app window",
    ),
    ("Не откроется — правило {}", "Will not open — rule {}"),
    ("Подробнее", "Details"),
    ("Скрыть подробности", "Hide details"),
    ("Цепочка адреса", "Address chain"),
    ("Введено: {}", "Entered: {}"),
    ("Исходный адрес: {}", "Original address: {}"),
    ("Распаковка ({}): {}", "Unwrapping ({}): {}"),
    (
        "Распаковка: выключена в настройках",
        "Unwrapping: off in settings",
    ),
    (
        "Распаковка: обёртка не распознана",
        "Unwrapping: no known wrapper",
    ),
    (
        "Очистка: выключена в настройках",
        "Cleaning: off in settings",
    ),
    (
        "Очистка: пропущена — распознана подпись",
        "Cleaning: skipped — a signature was recognized",
    ),
    ("Очистка: удалены {}", "Cleaning: removed {}"),
    ("Очистка: удалять нечего", "Cleaning: nothing to remove"),
    ("Адрес запуска: {}", "Launch address: {}"),
    (" (исходная обёртка)", " (original wrapper)"),
    (" (настоящий адрес)", " (the real address)"),
    ("Почему выбран этот результат", "Why this result was chosen"),
    (
        "Совпавших правил нет — откроется окно выбора.",
        "No rules matched — the picker window will open.",
    ),
    ("Выбрано правило {} → {}", "Chosen rule {} → {}"),
    ("Действие правила: {}", "Rule action: {}"),
    (
        "Браузер правила недоступен — откроется окно выбора.",
        "The rule's browser is unavailable — the picker will open.",
    ),
    ("Ничья равной силы: {}", "Equal-strength tie: {}"),
    (
        "Спрашивать при совпадении нескольких правил: включено — откроется окно выбора только с вариантами ничьи; «Показать все» вернёт полный список.",
        "Ask on matching rules: on — the picker opens with only the tied options; “Show all” restores the full list.",
    ),
    (
        "Спрашивать при совпадении нескольких правил: выключено — побеждает первое правило в списке: {}",
        "Ask on matching rules: off — the first rule in the list wins: {}",
    ),
    ("Приоритет: {}", "Priority: {}"),
    ("класс: {}", "class: {}"),
    ("Точный хост", "Exact host"),
    ("Домен", "Domain"),
    ("Зона", "Zone"),
    ("порт: {}", "port: {}"),
    ("порт: любой", "port: any"),
    ("путь: {}", "path: {}"),
    ("путь: любой", "path: any"),
    ("меток: {}", "labels: {}"),
    ("точный хост: да", "exact host: yes"),
    ("точный хост: нет", "exact host: no"),
    ("источник: любой", "source: any"),
    ("источник: из {}", "source: from {}"),
    ("совпало — выбрано", "matched — chosen"),
    (
        "совпало, но слабее выбранного ({})",
        "matched, but weaker than the chosen one ({})",
    ),
    (
        "совпало равноценно — та же цель раньше в списке",
        "matched equally — the same target earlier in the list",
    ),
    (
        "ничья равной силы — вариант в окне выбора",
        "equal-strength tie — an option in the picker",
    ),
    (
        "ничья равной силы — решает порядок списка",
        "equal-strength tie — list order decides",
    ),
    ("выключено", "off"),
    ("источник не совпал", "source did not match"),
    ("источник проверки не задан", "no test source given"),
    ("шаблон не разбирается", "pattern does not parse"),
    ("хост не совпал", "host did not match"),
    ("порт не совпал", "port did not match"),
    ("путь не совпал", "path did not match"),
    ("класс шаблона", "pattern class"),
    ("порт", "port"),
    ("путь", "path"),
    ("метки", "labels"),
    ("точный хост", "exact host"),
    ("буквальность хоста", "host literalness"),
    ("условие источника", "source condition"),
    ("порядок в списке", "list order"),
    ("Удалить браузер «{}»?", "Delete the browser \"{}\"?"),
    (
        "Запись будет удалена из списка. Найденные браузеры не затрагиваются.",
        "The entry will be removed from the list. Found browsers are not affected.",
    ),
    ("Удалить правило «{}»?", "Delete the rule \"{}\"?"),
    (
        "Правило перестанет открывать сайт сразу в браузере.",
        "The rule will stop opening the site directly in its browser.",
    ),
    (
        "Выбор браузера для Windows: какой браузер откроет ссылку",
        "Browser chooser for Windows: pick which browser opens a link",
    ),
    ("Доступен", "Available"),
    ("Путь не найден", "Path not found"),
    ("По умолчанию", "Default"),
    ("Выберите браузер", "Choose a browser"),
    ("Данные", "Data"),
    ("Экспорт настроек", "Export settings"),
    ("Сохранено: {}", "Saved: {}"),
    ("Сохранено:", "Saved:"),
    ("Импорт", "Import"),
    ("Импорт настроек?", "Import settings?"),
    (
        "Текущие настройки будут заменены резервной копией {}",
        "Current settings will be replaced by the backup {}",
    ),
    ("Сбросить настройки", "Reset settings"),
    ("Сбросить настройки?", "Reset settings?"),
    (
        "Все настройки будут заменены значениями по умолчанию.",
        "All settings will be replaced with the defaults.",
    ),
    ("Настройки импортированы", "Settings imported"),
    ("Настройки сброшены", "Settings reset"),
    ("Резервных копий нет", "No backups"),
    ("Высокий контраст", "High contrast"),
    ("Размер текста", "Font size"),
    ("Плотность строк", "Row density"),
    ("Компактно", "Compact"),
    ("Крупно", "Large"),
    ("Положение окна выбора", "Picker position"),
    ("У курсора", "At cursor"),
    ("По центру экрана", "Centered on screen"),
    ("Последнее положение", "Last position"),
    ("Ссылки", "Links"),
    (
        "Очищать параметры отслеживания",
        "Remove tracking parameters",
    ),
    (
        "Удаляет utm_*, fbclid, gclid и другие рекламные метки до открытия; ссылки с распознанной подписью не трогает. Исходная ссылка доступна в окне выбора.",
        "Removes utm_*, fbclid, gclid and other advertising markers before opening; links with a recognized signature are left untouched. The original link is available in the picker window.",
    ),
    (
        "Распаковывать известные редиректы",
        "Unwrap known redirects",
    ),
    (
        "Открывать Outlook Safe Links напрямую",
        "Open Outlook Safe Links directly",
    ),
    (
        "Outlook Safe Links и Facebook распознаются локально: в окне выбора и правилах — настоящий адрес. Корпоративную ссылку по умолчанию открываем через Safe Links; напрямую — только этой опцией или переключением в окне выбора. Facebook открывается сразу на настоящий адрес.",
        "Outlook Safe Links and Facebook are recognised locally: the picker and rules use the real address. Corporate links open via Safe Links by default; directly only with this option or the picker toggle. Facebook opens the real address right away.",
    ),
    (
        "Очистка применяется к настоящему адресу внутри оболочки; пока открывается исходная оболочка, очищенная ссылка не обещается и не запускается.",
        "Cleaning applies to the real address inside the wrapper; while the original wrapper opens, the cleaned link is neither promised nor launched.",
    ),
    ("Если нет совпадений", "When nothing matches"),
    ("Окно выбора", "Picker window"),
    ("Единственный запущенный", "Only running"),
    ("Выбранный браузер", "Chosen browser"),
    ("Запасной браузер", "Fallback browser"),
    ("Не выбран", "Not selected"),
    (
        "Если ни одно правило не совпало, а запустить нельзя однозначно, открывается окно выбора: несколько запущенных браузеров, недоступный запасной браузер или ошибка запуска. Удержанный Shift всегда показывает окно выбора.",
        "When no rule matches and nothing can be launched unambiguously, the picker window opens: several running browsers, an unavailable fallback browser or a launch error. Holding Shift always shows the picker window.",
    ),
    (
        "Откроется: {} — единственный запущенный браузер",
        "Will open: {} — the only running browser",
    ),
    (
        "Откроется: {} — запасной браузер",
        "Will open: {} — fallback browser",
    ),
    (
        "Откроется: окно выбора — запасной браузер недоступен",
        "Will open: the picker window — fallback browser unavailable",
    ),
    (
        "Откроется: окно выбора — запасной браузер не выбран",
        "Will open: the picker window — fallback browser not selected",
    ),
    (
        "Откроется: окно выбора — запущено несколько браузеров",
        "Will open: the picker window — several browsers are running",
    ),
    (
        "Откроется: окно выбора — ни один браузер не запущен",
        "Will open: the picker window — no browser is running",
    ),
    ("Горячая клавиша", "Hotkey"),
    ("Ссылка из буфера обмена", "Link from the clipboard"),
    (
        "Создаёт собственный ярлык в меню «Пуск» (программы → Switcheroo) с горячей клавишей: нажатие запускает Switcheroo с --clipboard, и только тогда читается буфер. Фонового процесса нет, чужие ярлыки не меняются.",
        "Creates its own shortcut in the Start menu (Programs → Switcheroo) with a hotkey: pressing it launches Switcheroo with --clipboard, and the clipboard is read only then. There is no background process and other shortcuts are not touched.",
    ),
    ("Сочетание", "Combination"),
    ("Записать", "Record"),
    (
        "Нажмите сочетание клавиш… Esc — отмена",
        "Press a key combination… Esc cancels",
    ),
    (
        "Нужно сочетание с Ctrl, Alt или Shift и буквой, цифрой или F1–F12",
        "A combination with Ctrl, Alt or Shift and a letter, digit or F1–F12 is required",
    ),
    ("Создать ярлык", "Create shortcut"),
    ("Обновить ярлык", "Update shortcut"),
    ("Удалить ярлык", "Remove shortcut"),
    ("Ярлык не создан", "Shortcut not created"),
    ("Ярлык создан: {}", "Shortcut created: {}"),
    (
        "Ярлык создан, горячая клавиша не задана",
        "Shortcut created, no hotkey set",
    ),
    (
        "Файл по этому пути уже есть, но это не наш ярлык — он не будет изменён.",
        "A file already exists at this path, but it is not our shortcut — it will not be changed.",
    ),
    (
        "Состояние ярлыка неизвестно: {}",
        "Shortcut state is unknown: {}",
    ),
    ("Ярлык создан", "Shortcut created"),
    ("Ярлык удалён", "Shortcut removed"),
    (
        "Если сочетание уже занято другой программой, Windows может не показать ошибку: ярлык создастся, но клавиша не сработает — выберите другое сочетание.",
        "If another program already uses the combination, Windows may show no error: the shortcut is created but the key will not work — choose a different combination.",
    ),
    (
        "Откроется: окно выбора — несколько правил совпало ({})",
        "Will open: the picker window — several rules tie ({})",
    ),
    (
        "Спрашивать при совпадении нескольких правил",
        "Ask when several rules tie",
    ),
    (
        "Если несколько правил совпали одинаково точно, но ведут в разные браузеры или профили, окно выбора покажет только их варианты; выключено — побеждает первое правило в списке, как раньше.",
        "When several rules match with equal specificity but lead to different browsers or profiles, the picker shows only their options; when off, the first rule in the list wins, as before.",
    ),
    (
        "Ярлык указывает на текущий exe: пересборка по тому же пути подхватится сама, после переезда exe нажмите «Обновить ярлык»; удалённый exe ярлык не запустит.",
        "The shortcut points at the current exe: a rebuild in the same place is picked up automatically; after moving the exe, press “Update shortcut”; a deleted exe will not be launched by the shortcut.",
    ),
    ("Журнал открытий", "Opening log"),
    ("Вести журнал решений", "Keep a decision journal"),
    (
        "Записывает время, источник, схему и хост адреса до и после подготовки, решившее правило или режим, цель (имя файла браузера) и итог запуска — локально, в journal.jsonl рядом с настройками (до 1 МиБ, со сдвинутой копией — до 2 МиБ). Путь, параметры и фрагмент адреса не пишутся; приватные и оконные запуски не записываются вовсе. Ошибка записи журнал молча пропускает и запуск не мешает.",
        "Records the time, source, scheme and host of the address before and after preparation, the deciding rule or mode, the target (browser exe file name) and the launch result — locally, in journal.jsonl next to the settings (up to 1 MiB, plus a rotated copy). Path, parameters and fragment are not written; private and app-window launches are not recorded at all. A write error is skipped silently and never blocks a launch.",
    ),
    ("Очистить журнал", "Clear journal"),
    ("Очистить журнал?", "Clear the journal?"),
    (
        "Записи будут удалены из файла журнала; сами браузеры и запуски это не меняет.",
        "Entries will be deleted from the journal file; browsers and launches themselves are not affected.",
    ),
    ("Журнал очищен", "Journal cleared"),
    ("Не удалось очистить журнал", "Could not clear the journal"),
    ("Поиск по журналу", "Search the journal"),
    ("Журнал пуст", "The journal is empty"),
    ("Ничего не найдено", "Nothing found"),
    ("{} записей, {} байт", "{} entries, {} bytes"),
    ("Показано {} из {} записей", "Showing {} of {} entries"),
    ("Правило", "Rule"),
    ("Ничья правил", "Rule tie"),
    ("Выбор пользователя", "User choice"),
    ("Запущено", "Launched"),
    ("Не удалось", "Failed"),
    ("Подавлено", "Suppressed"),
    ("Из командной строки", "From the command line"),
    ("Из другого экземпляра", "From another instance"),
    ("Из буфера обмена", "From the clipboard"),
    ("Из проверки в настройках", "From a settings test"),
    (
        "Журнал выключен: включите переключатель выше, и решения начнут записываться.",
        "The journal is off: turn the switch above on and decisions will be recorded.",
    ),
    (
        "Локальные файлы (.html/.htm и file://)",
        "Local files (.html/.htm and file://)",
    ),
    (
        "По умолчанию выключено. Когда включено, локальный .html/.htm файл или адрес file:// открывает окно выбора, а правило папки действует и на подпапки. Программа не регистрирует себя обработчиком файлов; сетевые (UNC) пути и несуществующие файлы не принимаются.",
        "Off by default. When on, a local .html/.htm file or file:// address opens the picker, and a folder rule also covers subfolders. The program never registers itself as a file handler; network (UNC) paths and missing files are rejected.",
    ),
    ("Правила для папок", "Folder rules"),
    ("и подпапки", "and subfolders"),
    ("Правил для папок пока нет", "No folder rules yet"),
    (
        "Правило для папки создаётся из окна выбора: при открытии файла отметьте «Запоминать для этой папки».",
        "A folder rule is created from the picker: when opening a file, check “Remember this folder”.",
    ),
    (
        "Правило перестанет открывать файлы из этой папки сразу в браузере.",
        "The rule will stop opening files from this folder directly in the browser.",
    ),
];

fn text(lang: Lang, key: &str) -> &str {
    match lang {
        Lang::Ru => key,
        Lang::En => STRINGS
            .iter()
            .find(|(ru, _)| *ru == key)
            .map_or(key, |(_, en)| en),
    }
}

/// Подставить один аргумент в шаблон перевода (`{}`).
fn fill1(template: &str, arg: &str) -> String {
    template.replacen("{}", arg, 1)
}

/// Подставить два аргумента в шаблон перевода (`{}`, по порядку).
fn fill2(template: &str, first: &str, second: &str) -> String {
    template.replacen("{}", first, 1).replacen("{}", second, 1)
}

/// Подставить три аргумента в шаблон перевода (`{}`, по порядку).
fn fill3(template: &str, first: &str, second: &str, third: &str) -> String {
    fill2(template, first, second).replacen("{}", third, 1)
}

/// Выбранное в настройках сочетание ярлыка буфера; нет поля или оно не
/// разбирается — предлагаемое сочетание (ярлык при этом сам не создаётся).
fn stored_clipboard_hotkey(config: &Settings) -> crate::hotkey_shortcut::Hotkey {
    config
        .clipboard_hotkey
        .as_deref()
        .and_then(crate::hotkey_shortcut::Hotkey::parse)
        .unwrap_or_else(crate::hotkey_shortcut::Hotkey::suggested)
}

/// Сочетание по нажатой клавише записи: модификаторы события + клавиша
/// букв/цифр/F1–F12. Прочие клавиши и отсутствие модификатора — отказ
/// (`None` вызывающий показывает причину и продолжает запись).
fn hotkey_from_key(
    key: Key,
    control: bool,
    alt: bool,
    shift: bool,
) -> Option<crate::hotkey_shortcut::Hotkey> {
    use crate::hotkey_shortcut::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};
    let mut modifiers = 0u8;
    if control {
        modifiers |= MOD_CONTROL;
    }
    if alt {
        modifiers |= MOD_ALT;
    }
    if shift {
        modifiers |= MOD_SHIFT;
    }
    let vk = match key {
        Key::A => b'A',
        Key::B => b'B',
        Key::C => b'C',
        Key::D => b'D',
        Key::E => b'E',
        Key::F => b'F',
        Key::G => b'G',
        Key::H => b'H',
        Key::I => b'I',
        Key::J => b'J',
        Key::K => b'K',
        Key::L => b'L',
        Key::M => b'M',
        Key::N => b'N',
        Key::O => b'O',
        Key::P => b'P',
        Key::Q => b'Q',
        Key::R => b'R',
        Key::S => b'S',
        Key::T => b'T',
        Key::U => b'U',
        Key::V => b'V',
        Key::W => b'W',
        Key::X => b'X',
        Key::Y => b'Y',
        Key::Z => b'Z',
        Key::Num0 => b'0',
        Key::Num1 => b'1',
        Key::Num2 => b'2',
        Key::Num3 => b'3',
        Key::Num4 => b'4',
        Key::Num5 => b'5',
        Key::Num6 => b'6',
        Key::Num7 => b'7',
        Key::Num8 => b'8',
        Key::Num9 => b'9',
        Key::F1 => 0x70,
        Key::F2 => 0x71,
        Key::F3 => 0x72,
        Key::F4 => 0x73,
        Key::F5 => 0x74,
        Key::F6 => 0x75,
        Key::F7 => 0x76,
        Key::F8 => 0x77,
        Key::F9 => 0x78,
        Key::F10 => 0x79,
        Key::F11 => 0x7A,
        Key::F12 => 0x7B,
        _ => return None,
    };
    crate::hotkey_shortcut::Hotkey::new(modifiers, vk)
}

/// Исход одного нажатия во время записи сочетания. Недопустимое сочетание
/// (`Invalid`) принципиально не несёт значения: сохранять в настройки и в
/// ярлык нечего — вызывающий показывает причину и продолжает запись,
/// прежнее выбранное сочетание не трогает. Занятость сочетания другой
/// программой запись не определяет: Windows о конфликте при создании
/// ярлыка не сообщает (предупреждение в карточке), а записанное слово
/// ярлыка всегда ровно одно — обновление заменяет его целиком.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureDecision {
    Recorded(crate::hotkey_shortcut::Hotkey),
    Invalid,
    Cancelled,
}

/// Решение по нажатой клавише записи: Esc — отмена, сочетание по
/// `hotkey_from_key` — записано, остальное — недопустимо (без значения).
fn capture_decision(key: Key, control: bool, alt: bool, shift: bool) -> CaptureDecision {
    if key == Key::Escape {
        return CaptureDecision::Cancelled;
    }
    match hotkey_from_key(key, control, alt, shift) {
        Some(hotkey) => CaptureDecision::Recorded(hotkey),
        None => CaptureDecision::Invalid,
    }
}

/// Обрезать строку по измеренной ширине колонки многоточием: средняя колонка
/// строки браузера не залезает под правый кластер (бейдж и кнопки).
/// Строки профилей браузера показаны, когда его группа развёрнута сессионно
/// или профиль одиночный (тогда строка видна всегда, без шеврона).
fn profile_rows_visible(
    expanded_browsers: &std::collections::HashSet<String>,
    norm: &str,
    disc: &crate::profiles::Discovered,
) -> bool {
    expanded_browsers.contains(norm) || disc.profiles.len() <= 1
}

pub(crate) fn fit_to_width(ui: &egui::Ui, s: &str, font: FontId, max_w: f32) -> String {
    let fits = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_string(), font.clone(), egui::Color32::PLACEHOLDER)
            .size()
            .x
            <= max_w
    };
    if fits(s) || max_w < 20.0 {
        return s.to_string();
    }
    let mut cut: String = s
        .chars()
        .take(s.chars().count().saturating_sub(1))
        .collect();
    while !cut.is_empty() && !fits(&format!("{cut}…")) {
        cut.pop();
    }
    format!("{cut}…")
}

/// Видимая строка цели правила: полная форма с источником показывается только
/// целиком в доступной ширине; не влезает — plain (имя браузера без суффикса),
/// чтобы не оставалось висячего «из …» (полный источник при этом — в подсказке).
pub(crate) fn shown_target_text(full: &str, plain: &str, full_w: f32, max_w: f32) -> String {
    if full_w <= max_w {
        full.to_string()
    } else {
        plain.to_string()
    }
}

/// Строка браузера в окне настроек: запись списка + признак своей (редактируемой).
struct Row {
    browser: Browser,
    custom: bool,
}

enum RowAction {
    MoveUp(usize),
    MoveDown(usize),
    ToggleHidden(usize),
    EditCustom(usize),
    DeleteBrowser(usize),
    AddBrowser,
    Refresh,
    DefaultBrowser,
    Register,
    AddRule,
    EditRule(usize),
    DeleteRule(usize),
    ToggleRule(usize),
    MoveRuleUp(usize),
    MoveRuleDown(usize),
    ToggleFileRule(usize),
    DeleteFileRule(usize),
    ToggleBrowserProfiles(String),
    SetDefaultProfile(String, String),
    ToggleProfileHidden(String, String),
    SetDefaultContainer(String, String, String),
    ToggleContainerHidden(String, String, String),
}

enum DeleteKind {
    Browser {
        norm: String,
        name: String,
        exe: String,
        custom: bool,
    },
    Rule {
        index: usize,
        pattern: String,
    },
    FileRule {
        index: usize,
        folder: String,
    },
}

enum DataConfirm {
    Import { path: PathBuf },
    Reset,
    ClearJournal,
}

struct BrowserEditor {
    name: String,
    command: String,
    args: String,
    /// Нормализованный exe редактируемой записи; `None` — новая.
    editing: Option<String>,
}

struct RuleEditor {
    pattern: String,
    /// Условие по исходному приложению текстом (пусто — любое приложение);
    /// нормализуется при сохранении в `Rule::source_exe`.
    source_exe: String,
    /// Выбор селекта: 0 — пусто, дальше по списку всех браузеров.
    choice: usize,
    /// Выбор профиля: 0 — по умолчанию браузера, дальше профили выбранного.
    profile_choice: usize,
    /// Выбор контейнера: 0 — без контейнера, дальше контейнеры выбранного профиля.
    container_choice: usize,
    /// Действие правила при совпадении (`Open` — прежнее поведение).
    action: crate::rules::RuleAction,
    /// Открывать отдельным окном приложения (`--app=URL`); сохраняется
    /// только для известных поддерживаемых браузеров и не при «Не открывать»
    /// (см. `rule_editor_app_window`).
    app_window: bool,
    /// Цель правила: 0 — браузер (прежний путь), 1..=3 — пресеты протоколов
    /// (`url_rewrite::PROTOCOL_PRESETS`), дальше — свой протокол из поля.
    target_kind: usize,
    /// Префикс протокола текстом (пресет его заполняет; свой вводится здесь).
    protocol_custom: String,
    /// Буквальная замена этапа: найти (пусто — без замены).
    rewrite_find: String,
    /// Буквальная замена этапа: на что заменить (может быть пусто —
    /// удаление вхождения; значимо только при непустом `rewrite_find`).
    rewrite_replace: String,
    /// Пример адреса живого теста замены в редакторе.
    rewrite_test: String,
    /// Прошлое значение `target_kind` (автозаполнение пресета при выборе).
    last_target_kind: usize,
    /// Нормализованный exe прошлого выбранного браузера (сброс выборов при смене).
    last_browser: String,
    editing: Option<usize>,
}

pub struct SettingsApp {
    config: Settings,
    lang: Lang,
    rows: Vec<Row>,
    tab: usize,
    test_url: String,
    /// Источник тестера текстом (пусто — неизвестный источник): правила с
    /// условием по источнику без него в проверке не совпадают.
    test_source_exe: String,
    /// Снимок запущенных браузеров для проверки ссылки («единственный
    /// запущенный»): живой маршрут берёт снимок на вход, здесь он
    /// освежается при возврате фокуса и при правке полей проверки —
    /// не на кадр.
    test_running_names: std::collections::HashSet<String>,
    /// Предыдущие тексты полей проверки: их изменение в `logic`
    /// освежает снимок запущенных выше.
    test_inputs_seen: (String, String),
    /// Раскрыты ли подробности проверки ссылки под строкой результата;
    /// сессионное состояние показа, в настройки не пишется.
    test_details_open: bool,
    browser_editor: Option<BrowserEditor>,
    rule_editor: Option<RuleEditor>,
    delete_confirm: Option<DeleteKind>,
    about_open: bool,
    persist: bool,
    shots: Option<Shots>,
    /// Итог регистрации обработчика: пусто — строка ещё не занималась.
    register_result: Option<Result<(), String>>,
    /// Резервные копии активного файла для селекта секции «Данные».
    backup_files: Vec<PathBuf>,
    backup_choice: usize,
    /// Итог действий «Данные»: пусто — строка ещё не занималась.
    data_result: Option<Result<String, String>>,
    /// Отказ последней записи настроек: виден строкой под вкладками рядом с
    /// причиной и кнопкой повтора только записи (изменение уже в памяти,
    /// повторное применение не нужно и дублей не создаёт).
    save_error: Option<String>,
    /// Точный путь реально созданной экспортом копии; показывается моноширинным
    /// рядом с причиной (секция «Данные»), длинные пути режутся с подсказкой.
    exported_path: Option<PathBuf>,
    data_confirm: Option<DataConfirm>,
    /// Исход окна наружу: сообщение из тест-кнопки «Открыть» или по IPC
    /// (адрес с контекстом: источник тестера/отправителя, `force_picker`).
    outcome: std::sync::Arc<std::sync::Mutex<Option<crate::ipc::Incoming>>>,
    close_after_test: bool,
    /// Последняя виденная высота окна (для сохранения в on_exit).
    last_height: f32,
    icons: crate::exe_icons::IconCache,
    /// Кэш картинок профилей Chromium (аватар по идентичности, один декод за запуск).
    avatars: crate::profile_icons::AvatarCache,
    /// Текстура точной дельты программы для About; внешний `None` — ещё не грузили.
    program_icon: Option<Option<egui::TextureHandle>>,
    discovered: std::collections::HashMap<String, crate::profiles::Discovered>,
    /// Сессионная развёрнутость групп профилей: старт — всё свёрнуто (решение владельца).
    expanded_browsers: std::collections::HashSet<String>,
    /// Проверяльщик обновлений кита; сеть — в его фоновых потоках. Живёт только
    /// в окне настроек: окно выбора обновлений не проверяет никогда.
    updater: anvil_update::Updater,
    /// Старт текущей проверки обновлений (для журнала живого прогона).
    check_started: Option<std::time::Instant>,
    /// Исход текущей проверки уже записан в журнал.
    check_logged: bool,
    /// Базовая высота (точки, до смены масштаба), которую окно должно
    /// вернуть ресайзом после применения нового зума: `set_zoom_factor`
    /// действует со следующего кадра, и команда ресайза в том же кадре
    /// посчиталась бы по старому `pixels_per_point`. Ставит вкладка
    /// «Настройки»/переприменение конфига, исполняет `logic`.
    pending_zoom_height: Option<f32>,
    /// Ожидаемая высота окна (точки) после отправленного ресайза: пока
    /// `inner_rect` не дойдёт до неё, `last_height` не обновляется —
    /// переходный кадр видит высоту, уменьшенную зумом, и сохранение
    /// такого значения испортило бы запомненную высоту.
    awaiting_zoom_height: Option<f32>,
    /// Системная диагностика под группой «Системные настройки» (та же
    /// классификация, что у `--doctor`; снимки держат демо-значение и
    /// реестр вживую не читают).
    system_diag: crate::doctor::SystemDiagnostics,
    /// Видно ли окно сейчас (фокус viewport): на возврате фокуса после
    /// Параметров/регистрации диагностика перечитывается.
    system_focused: bool,
    /// Выбранное сочетание ярлыка буфера (из настроек или предлагаемое)
    /// и идёт ли сейчас запись сочетания с клавиатуры.
    clipboard_hotkey: Option<crate::hotkey_shortcut::Hotkey>,
    clipboard_capture: bool,
    /// Состояние собственного ярлыка в меню «Пуск» на момент открытия и
    /// после последнего действия здесь (снимки держат демо-значение и
    /// меню «Пуск» не читают).
    clipboard_status: crate::hotkey_shortcut::ShortcutStatus,
    /// Итог последнего действия с ярлыком строкой в той же карточке.
    clipboard_result: Option<Result<String, String>>,
    /// Записи журнала решений группы «Журнал открытий» (загружаются один раз при
    /// первом показе вкладки; снимки держат демо-записи и файл не читают).
    journal_entries: Vec<crate::journal::JournalEntry>,
    /// Запрос поиска по журналу (фильтр только показа, в файл не пишется).
    journal_query: String,
    /// Загружены ли записи с диска в этом показе настроек.
    journal_loaded: bool,
    /// Суммарный размер файлов журнала на момент загрузки/очистки.
    journal_bytes: u64,
    /// Итог последней очистки журнала строкой в группе «Журнал открытий».
    journal_result: Option<Result<String, String>>,
    /// Окно нативного запуска (только Windows/d3d): прямые вызовы
    /// `set_inner_size`/`set_limits` вместо команд viewport, которые на
    /// d3d-пути бэкенд игнорирует.
    #[cfg(windows)]
    window: Option<crate::d3d::Window>,
    /// Сохранение на выходе уже выполнено: eframe `on_exit` или `Drop`
    /// на Windows-пути — ровно один раз, какое бы из них ни сработало.
    exited: bool,
}

impl SettingsApp {
    fn new(
        ctx: &egui::Context,
        config: Settings,
        outcome: std::sync::Arc<std::sync::Mutex<Option<crate::ipc::Incoming>>>,
    ) -> SettingsApp {
        let lang = config.language.to_kit();
        let last_height = config.settings_window_height();
        crate::accent::install_with_appearance(ctx, config.theme, config.font_scale_pct());
        anvil_ui::lang::set_language(ctx, lang);
        let rows = Self::build_rows(crate::registry::discover(), &config);
        let discovered: std::collections::HashMap<String, crate::profiles::Discovered> = rows
            .iter()
            .map(|r| {
                (
                    normalize_exe(&r.browser.exe),
                    // Свои записи профилей не имеют (P5), даже с известным именем exe.
                    if r.custom {
                        crate::profiles::Discovered::default()
                    } else {
                        crate::profiles::discover(&r.browser)
                    },
                )
            })
            .collect();
        let check_started = if config.check_updates {
            Some(std::time::Instant::now())
        } else {
            None
        };
        let clipboard_hotkey_chosen = stored_clipboard_hotkey(&config);
        SettingsApp {
            config,
            lang,
            rows,
            tab: 0,
            test_url: "https://ru.youtube.com/watch".to_string(),
            test_source_exe: String::new(),
            test_running_names: crate::running::snapshot_running_names(),
            test_inputs_seen: ("https://ru.youtube.com/watch".to_string(), String::new()),
            test_details_open: false,
            browser_editor: None,
            rule_editor: None,
            delete_confirm: None,
            about_open: false,
            persist: true,
            shots: None,
            register_result: None,
            backup_files: match crate::config::settings_path() {
                Some(path) => crate::config::list_backups(&path),
                None => Vec::new(),
            },
            backup_choice: 0,
            data_result: None,
            save_error: None,
            exported_path: None,
            data_confirm: None,
            outcome,
            close_after_test: false,
            last_height,
            icons: crate::exe_icons::IconCache::default(),
            avatars: crate::profile_icons::AvatarCache::default(),
            program_icon: None,
            discovered,
            expanded_browsers: std::collections::HashSet::new(),
            updater: anvil_update::Updater::new(crate::updates::updater_config(), ctx.clone()),
            check_started,
            check_logged: false,
            pending_zoom_height: None,
            awaiting_zoom_height: None,
            system_diag: crate::doctor::collect_system_diagnostics(),
            system_focused: false,
            clipboard_hotkey: Some(clipboard_hotkey_chosen),
            clipboard_capture: false,
            clipboard_status: crate::hotkey_shortcut::status_current(),
            clipboard_result: None,
            journal_entries: Vec::new(),
            journal_query: String::new(),
            journal_loaded: false,
            journal_bytes: 0,
            journal_result: None,
            #[cfg(windows)]
            window: None,
            exited: false,
        }
    }

    /// Окно для снимков: выдуманные браузеры и правила, тема/язык — из очереди.
    /// Масштаб — `--scale` запуска (размер окна уже умножен в `from_args`).
    fn shots(ctx: &egui::Context, shots: Shots) -> SettingsApp {
        crate::accent::install(ctx, ThemeChoice::Dark);
        ctx.set_zoom_factor(shots.scale);
        anvil_ui::motion::set_reduced(ctx, true);
        let mut config = demo_config();
        config.language = LangCfg::Ru;
        // Демо группы «Журнал открытий»: переключатель включён, записи —
        // выдуманные ниже (`--journal-empty` — пустой журнал).
        config.journal_enabled = true;
        // `--save-error`: выдуманный отказ записи строкой под вкладками.
        let save_error_seed = shots
            .save_error
            .then(|| crate::picker::SHOT_SAVE_ERROR.to_string());
        let journal_empty_shot = shots.journal_empty;
        let rows = Self::build_rows(crate::picker::demo_browsers(), &config);
        SettingsApp {
            config,
            lang: Lang::Ru,
            rows,
            tab: 0,
            test_url: "https://ru.youtube.com/watch".to_string(),
            test_source_exe: String::new(),
            // Снимки процессов не читают: «единственный запущенный» в демо
            // не срабатывает, проверка показывает окно выбора.
            test_running_names: std::collections::HashSet::new(),
            test_inputs_seen: ("https://ru.youtube.com/watch".to_string(), String::new()),
            // Снимок с `--test-details` показывает подробности проверки;
            // без флага подробности свёрнуты, как в живом окне.
            test_details_open: shots.test_details,
            browser_editor: None,
            rule_editor: None,
            delete_confirm: None,
            about_open: false,
            persist: false,
            shots: Some(shots),
            register_result: None,
            // Снимки настоящих резервных копий не показывают и не трогают:
            // пути в сцене выдуманные, длинный путь экспорта обрезан по ширине.
            backup_files: vec![PathBuf::from(
                r"C:\Users\Example\AppData\Local\Switcheroo\backups\settings-20260101-120000.json",
            )],
            backup_choice: 0,
            data_result: None,
            save_error: save_error_seed,
            exported_path: Some(PathBuf::from(
                r"C:\Users\Example\AppData\Local\Switcheroo\backups\archive\2026\settings-20260101-120000.json",
            )),
            data_confirm: None,
            outcome: std::sync::Arc::new(std::sync::Mutex::new(None)),
            close_after_test: false,
            last_height: HEIGHT,
            icons: crate::exe_icons::IconCache::default(),
            avatars: crate::profile_icons::AvatarCache::default(),
            program_icon: None,
            discovered: crate::picker::demo_discovered(),
            // Снимок показывает развёрнутую группу первого браузера (без шеврон-кнопки).
            expanded_browsers: [normalize_exe(&crate::picker::demo_browsers()[0].exe)]
                .into_iter()
                .collect(),
            // Снимки сети не касаются: проверяльщик создан, но проверка не запускается.
            updater: anvil_update::Updater::with_repaint(crate::updates::updater_config(), || {}),
            check_started: None,
            check_logged: false,
            pending_zoom_height: None,
            awaiting_zoom_height: None,
            // Демо-диагностика снимков: регистрация на другой exe (моно-путь
            // виден), http — Switcheroo, https — другой ProgId. Реестр
            // снимковый запуск не читает и машину не меняет.
            system_diag: crate::doctor::SystemDiagnostics {
                registration: crate::doctor::RegistrationStatus::OtherExe(
                    r"C:\Program Files\Example\Other\switcheroo.exe".to_string(),
                ),
                http: crate::doctor::DefaultChoiceStatus::Switcheroo,
                https: crate::doctor::DefaultChoiceStatus::Other("ExampleHTML".to_string()),
            },
            system_focused: false,
            clipboard_hotkey: Some(crate::hotkey_shortcut::Hotkey::suggested()),
            clipboard_capture: false,
            clipboard_status: crate::hotkey_shortcut::ShortcutStatus::Ours {
                hotkey: Some(crate::hotkey_shortcut::Hotkey::suggested()),
            },
            clipboard_result: None,
            // Снимки показывают выдуманные записи и настоящий файл не читают;
            // `--journal-empty` — пустой журнал (заметка вместо списка).
            journal_entries: if journal_empty_shot {
                Vec::new()
            } else {
                crate::journal::demo_entries()
            },
            journal_query: String::new(),
            journal_loaded: true,
            journal_bytes: if journal_empty_shot { 0 } else { 1280 },
            journal_result: None,
            #[cfg(windows)]
            window: None,
            exited: false,
        }
    }

    fn build_rows(found: Vec<Browser>, config: &Settings) -> Vec<Row> {
        Self::rows_from_effective(effective_browsers(found, config, true), config)
    }

    fn rows_from_effective(browsers: Vec<Browser>, config: &Settings) -> Vec<Row> {
        let custom_norms: Vec<String> = config
            .custom
            .iter()
            .map(|c| crate::config::custom_norm(&c.command))
            .collect();
        browsers
            .into_iter()
            .map(|browser| {
                let norm = normalize_exe(&browser.exe);
                Row {
                    custom: custom_norms.contains(&norm),
                    browser,
                }
            })
            .collect()
    }

    /// Записать настройки; отказ виден строкой под вкладками (с повтором
    /// только записи), а не только журналом. Успех ошибку снимает.
    /// Возвращает `false` при отказе (вызывающий у формы может не продолжать).
    fn save(&mut self) -> bool {
        if !self.persist {
            return true;
        }
        match self.config.save() {
            Ok(()) => {
                self.save_error = None;
                true
            }
            Err(err) => {
                eprintln!("switcheroo: could not save settings: {err}");
                self.save_error = Some(err);
                false
            }
        }
    }

    fn rebuild_rows(&mut self) {
        self.rows = Self::build_rows(self.found_now(), &self.config);
    }

    /// Перечитать системную диагностику (регистрация exe, выбор http/https).
    /// Снимки реестр не трогают: там демо-значение конструктора.
    fn refresh_system_diag(&mut self) {
        if self.shots.is_none() {
            self.system_diag = crate::doctor::collect_system_diagnostics();
        }
    }

    /// Свежий снимок запущенных браузеров для проверки ссылки: живой
    /// маршрут берёт такой же на входе; снимки сцен его не читают.
    fn refresh_test_running(&mut self) {
        if self.shots.is_none() {
            self.test_running_names = crate::running::snapshot_running_names();
        }
    }

    /// Перечитать состояние собственного ярлыка (фокус вернулся в окно —
    /// файл могли создать/удалить снаружи). Снимки меню «Пуск» не читают.
    fn refresh_clipboard_status(&mut self) {
        if self.shots.is_none() {
            self.clipboard_status = crate::hotkey_shortcut::status_current();
        }
    }

    /// Запись сочетания: нажатая клавиша события ввода становится
    /// выбранным сочетанием и сохраняется; Esc отменяет, неподходящая
    /// клавиша показывает причину и запись продолжается.
    fn poll_clipboard_capture(&mut self, ui: &egui::Ui) {
        if !self.clipboard_capture {
            return;
        }
        let events: Vec<egui::Event> = ui.input(|i| i.events.clone());
        for event in events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            {
                match capture_decision(key, modifiers.ctrl, modifiers.alt, modifiers.shift) {
                    CaptureDecision::Recorded(hotkey) => {
                        self.clipboard_hotkey = Some(hotkey);
                        self.clipboard_capture = false;
                        self.clipboard_result = None;
                        self.config.clipboard_hotkey = Some(hotkey.display());
                        self.save();
                        return;
                    }
                    CaptureDecision::Invalid => {
                        // Недопустимое сочетание не сохраняется: прежний
                        // выбор и настройки не тронуты, запись продолжается.
                        self.clipboard_result = Some(Err(text(
                            self.lang,
                            "Нужно сочетание с Ctrl, Alt или Shift и буквой, цифрой или F1–F12",
                        )
                        .to_string()));
                    }
                    CaptureDecision::Cancelled => {
                        self.clipboard_capture = false;
                        return;
                    }
                }
            }
        }
    }

    /// Создать/обновить собственный ярлык выбранным сочетанием
    /// (только явной кнопкой; в снимках действий нет).
    fn create_clipboard_shortcut(&mut self) {
        self.clipboard_result = None;
        if !self.persist {
            return;
        }
        let Some(hotkey) = self.clipboard_hotkey else {
            self.clipboard_result = Some(Err(text(
                self.lang,
                "Нужно сочетание с Ctrl, Alt или Shift и буквой, цифрой или F1–F12",
            )
            .to_string()));
            return;
        };
        match crate::hotkey_shortcut::create_or_update_current(hotkey) {
            Ok(status) => {
                self.clipboard_status = status;
                self.config.clipboard_hotkey = Some(hotkey.display());
                self.save();
                self.clipboard_result = Some(Ok(fill1(
                    text(self.lang, "Ярлык создан: {}"),
                    &hotkey.display(),
                )));
            }
            Err(err) => {
                self.refresh_clipboard_status();
                self.clipboard_result = Some(Err(format!("{}: {err}", text(self.lang, "Ошибка"))));
            }
        }
    }

    /// Удалить собственный ярлык (чужие и непрочитанные файлы метод
    /// сам не трогает — отказ с причиной в строке результата).
    fn remove_clipboard_shortcut(&mut self) {
        self.clipboard_result = None;
        if !self.persist {
            return;
        }
        match crate::hotkey_shortcut::remove_current() {
            Ok(()) => {
                self.clipboard_status = crate::hotkey_shortcut::ShortcutStatus::Missing;
                self.clipboard_result = Some(Ok(text(self.lang, "Ярлык удалён").to_string()));
            }
            Err(err) => {
                self.refresh_clipboard_status();
                self.clipboard_result = Some(Err(format!("{}: {err}", text(self.lang, "Ошибка"))));
            }
        }
    }

    fn found_now(&self) -> Vec<Browser> {
        if self.shots.is_some() {
            crate::picker::demo_browsers()
        } else {
            crate::registry::discover()
        }
    }

    fn record_and_save_order(&mut self) {
        let browsers: Vec<Browser> = self.rows.iter().map(|r| r.browser.clone()).collect();
        self.config.record_order(&browsers);
        self.save();
    }

    fn refresh_backups(&mut self) {
        self.backup_files = match crate::config::settings_path() {
            Some(path) => crate::config::list_backups(&path),
            None => Vec::new(),
        };
        if self.backup_choice >= self.backup_files.len() {
            self.backup_choice = 0;
        }
    }

    /// Применить только что импортированные или сброшенные настройки к окну:
    /// внешний вид — тем же путём, что свежий старт (`install_with_appearance`:
    /// MAGENTA, HC-override по теме, масштаб текста), язык — инсталлом,
    /// строки и профили пересобираются; редакторы, ссылающиеся на старую
    /// конфигурацию, закрываются. В снимковом режиме масштаб и override
    /// не трогаем (остаёмся на 1.0), как в стартовом конструкторе снимков.
    fn apply_reloaded_config(&mut self, ctx: &egui::Context, config: Settings) {
        let zoom_before = ctx.zoom_factor();
        self.config = config;
        self.lang = self.config.language.to_kit();
        if self.shots.is_some() {
            crate::accent::install(ctx, self.config.theme.to_kit());
        } else {
            crate::accent::install_with_appearance(
                ctx,
                self.config.theme,
                self.config.font_scale_pct(),
            );
            // Масштаб мог смениться импортом/сбросом: окно перерастится
            // отложенным ресайзом в `logic`, как при живой смене сегмента.
            let zoom_after = crate::accent::zoom_factor(self.config.font_scale_pct());
            if (zoom_after - zoom_before).abs() > 0.001 {
                self.pending_zoom_height = Some(self.last_height);
            }
        }
        anvil_ui::lang::set_language(ctx, self.lang);
        self.browser_editor = None;
        self.rule_editor = None;
        self.delete_confirm = None;
        self.expanded_browsers.clear();
        self.clipboard_hotkey = Some(stored_clipboard_hotkey(&self.config));
        self.clipboard_capture = false;
        self.clipboard_result = None;
        if self.shots.is_some() {
            self.clipboard_status = crate::hotkey_shortcut::ShortcutStatus::Ours {
                hotkey: Some(crate::hotkey_shortcut::Hotkey::suggested()),
            };
        } else {
            self.clipboard_status = crate::hotkey_shortcut::status_current();
        }
        self.rebuild_rows();
        self.discovered = if self.shots.is_some() {
            crate::picker::demo_discovered()
        } else {
            self.rows
                .iter()
                .map(|r| {
                    let norm = normalize_exe(&r.browser.exe);
                    let disc = if r.custom {
                        crate::profiles::Discovered::default()
                    } else {
                        crate::profiles::discover(&r.browser)
                    };
                    (norm, disc)
                })
                .collect()
        };
    }

    /// Локализованный префикс ошибки секции «Данные» рядом с деталью ОС.
    fn data_error(&self, detail: &str) -> String {
        format!("{}: {detail}", text(self.lang, "Ошибка"))
    }

    fn export_settings(&mut self) {
        self.data_result = None;
        self.exported_path = None;
        if !self.persist {
            return;
        }
        // Копия — побайтовая копия файла; перед ней текущее состояние на диске.
        // Отказ записи: не экспортировать устаревший файл молча — ошибка уже
        // видна под вкладками, та же строка — итогом секции «Данные».
        if !self.save() {
            if let Some(err) = self.save_error.clone() {
                self.data_result = Some(Err(err));
            }
            return;
        }
        let Some(active) = crate::config::settings_path() else {
            self.data_result = Some(Err(
                self.data_error(text(self.lang, "Путь настроек недоступен"))
            ));
            return;
        };
        match crate::config::export_settings_copy(&active, &crate::config::backup_stamp_now()) {
            Ok(path) => {
                self.refresh_backups();
                if let Some(pos) = self.backup_files.iter().position(|p| p == &path) {
                    self.backup_choice = pos;
                }
                // Точный путь именно созданной копии — корнем самой копии.
                self.exported_path = Some(path);
            }
            Err(err) => self.data_result = Some(Err(self.data_error(&err))),
        }
    }

    /// Открыть фактическую папку `backups` активного файла (портативный
    /// режим — рядом с exe, обычный — в LOCALAPPDATA). Папка создаётся при
    /// отсутствии, чтобы доступ к импорту был и до первого экспорта.
    /// Explorer сам не открывается: только по действию пользователя.
    fn open_backups_folder(&mut self) {
        if !self.persist {
            return;
        }
        let Some(active) = crate::config::settings_path() else {
            self.data_result = Some(Err(
                self.data_error(text(self.lang, "Путь настроек недоступен"))
            ));
            return;
        };
        let dir = crate::config::backups_dir(&active);
        let opened = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| crate::browsers::open_folder(&dir));
        if let Err(err) = opened {
            self.data_result = Some(Err(format!(
                "{}: {err}",
                text(self.lang, "Не удалось открыть папку")
            )));
        }
    }

    fn request_import(&mut self) {
        self.data_result = None;
        self.exported_path = None;
        if !self.persist {
            return;
        }
        let Some(chosen) = self.backup_files.get(self.backup_choice).cloned() else {
            return;
        };
        match crate::config::validate_settings_file(&chosen) {
            Ok(_) => self.data_confirm = Some(DataConfirm::Import { path: chosen }),
            Err(err) => self.data_result = Some(Err(self.data_error(&err))),
        }
    }

    fn find_row(&self, norm_exe: &str) -> Option<&Browser> {
        self.rows
            .iter()
            .map(|r| &r.browser)
            .find(|b| normalize_exe(&b.exe) == norm_exe)
    }

    fn status(browser: &Browser, lang: Lang) -> (&'static str, Tone) {
        if browser.is_default {
            let tone = if browser.exists {
                Tone::Accent
            } else {
                Tone::Warning
            };
            (text(lang, "По умолчанию"), tone)
        } else if !browser.exists {
            (text(lang, "Путь не найден"), Tone::Warning)
        } else {
            (text(lang, "Доступен"), Tone::Success)
        }
    }

    fn apply_action(&mut self, action: RowAction) {
        match action {
            RowAction::MoveUp(i) => {
                if i > 0 && i < self.rows.len() {
                    self.rows.swap(i - 1, i);
                    self.record_and_save_order();
                }
            }
            RowAction::MoveDown(i) => {
                if i + 1 < self.rows.len() {
                    self.rows.swap(i, i + 1);
                    self.record_and_save_order();
                }
            }
            RowAction::ToggleHidden(i) => {
                if let Some(row) = self.rows.get(i) {
                    let norm = normalize_exe(&row.browser.exe);
                    let now = self.config.is_hidden(&norm);
                    self.config.set_hidden(&norm, !now);
                    self.save();
                }
            }
            RowAction::EditCustom(i) => {
                if let Some(row) = self.rows.get(i) {
                    let norm = normalize_exe(&row.browser.exe);
                    if let Some(entry) = self
                        .config
                        .custom
                        .iter()
                        .find(|c| crate::config::custom_norm(&c.command) == norm)
                    {
                        self.browser_editor = Some(BrowserEditor {
                            name: entry.name.clone(),
                            command: entry.command.clone(),
                            args: join_args(&entry.args),
                            editing: Some(norm),
                        });
                    }
                }
            }
            RowAction::DeleteBrowser(i) => {
                if let Some(row) = self.rows.get(i) {
                    let norm = normalize_exe(&row.browser.exe);
                    self.delete_confirm = Some(DeleteKind::Browser {
                        name: row.browser.name.clone(),
                        exe: row.browser.exe.clone(),
                        custom: row.custom,
                        norm,
                    });
                }
            }
            RowAction::AddBrowser => {
                self.browser_editor = Some(BrowserEditor {
                    name: String::new(),
                    command: String::new(),
                    args: String::new(),
                    editing: None,
                });
            }
            RowAction::Refresh => {
                let browsers = crate::config::rescan(self.found_now(), &mut self.config);
                self.discovered = if self.shots.is_some() {
                    crate::picker::demo_discovered()
                } else {
                    let custom_norms: std::collections::HashSet<String> = self
                        .config
                        .custom
                        .iter()
                        .map(|c| crate::config::custom_norm(&c.command))
                        .collect();
                    browsers
                        .iter()
                        .map(|b| {
                            let norm = normalize_exe(&b.exe);
                            let disc = if custom_norms.contains(&norm) {
                                crate::profiles::Discovered::default()
                            } else {
                                crate::profiles::discover(b)
                            };
                            (norm, disc)
                        })
                        .collect()
                };
                crate::config::prune_profile_prefs(&mut self.config, &self.discovered);
                self.rows = Self::rows_from_effective(browsers, &self.config);
                self.save();
            }
            RowAction::ToggleBrowserProfiles(norm) => {
                if !self.expanded_browsers.remove(&norm) {
                    self.expanded_browsers.insert(norm);
                }
            }
            RowAction::SetDefaultProfile(norm, id) => {
                self.config.profiles_for_mut(&norm).default = Some(id);
                self.save();
            }
            RowAction::ToggleProfileHidden(norm, id) => {
                let prefs = self.config.profiles_for_mut(&norm);
                if prefs.hidden.contains(&id) {
                    prefs.hidden.retain(|x| *x != id);
                } else {
                    prefs.hidden.push(id);
                }
                self.save();
            }
            RowAction::SetDefaultContainer(norm, profile, container) => {
                let prefs = self.config.profiles_for_mut(&norm);
                prefs.default_containers.retain(|(p, _)| p != &profile);
                prefs.default_containers.push((profile, container));
                self.save();
            }
            RowAction::ToggleContainerHidden(norm, profile, container) => {
                let prefs = self.config.profiles_for_mut(&norm);
                let key = (profile, container);
                if prefs.hidden_containers.contains(&key) {
                    prefs.hidden_containers.retain(|x| *x != key);
                } else {
                    prefs.hidden_containers.push(key);
                }
                self.save();
            }
            RowAction::Register => {
                self.register_result = Some(match std::env::current_exe() {
                    Ok(exe) => crate::registry::register(&exe).map_err(|e| e.to_string()),
                    Err(err) => Err(err.to_string()),
                });
                // Статус рядом с действием обновляется сразу, без переоткрытия.
                self.refresh_system_diag();
            }
            RowAction::DefaultBrowser => {
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg("ms-settings:defaultapps")
                        .spawn();
                }
                // Вернётся фокус из Параметров — `logic` перечитает выбор.
                self.refresh_system_diag();
            }
            RowAction::AddRule => {
                self.rule_editor = Some(RuleEditor {
                    pattern: String::new(),
                    source_exe: String::new(),
                    choice: 0,
                    profile_choice: 0,
                    container_choice: 0,
                    action: crate::rules::RuleAction::Open,
                    app_window: false,
                    target_kind: 0,
                    protocol_custom: String::new(),
                    rewrite_find: String::new(),
                    rewrite_replace: String::new(),
                    rewrite_test: "https://example.com/old".to_string(),
                    last_target_kind: 0,
                    last_browser: String::new(),
                    editing: None,
                });
            }
            RowAction::EditRule(i) => {
                if let Some(rule) = self.config.rules.get(i) {
                    let choice = self
                        .rows
                        .iter()
                        .position(|r| normalize_exe(&r.browser.exe) == rule.target)
                        .map_or(0, |pos| pos + 1);
                    let (mut profile_choice, mut container_choice) = (0usize, 0usize);
                    if let (Some(pr), Some(disc)) =
                        (&rule.profile, self.discovered.get(&rule.target))
                    {
                        if let Some(pos) = disc.profiles.iter().position(|p| p.id == pr.profile) {
                            profile_choice = pos + 1;
                        }
                        if let Some(cid) = &pr.container
                            && let Some(cpos) = disc
                                .containers_of(&pr.profile)
                                .iter()
                                .position(|c| &c.id == cid)
                        {
                            container_choice = cpos + 1;
                        }
                    }
                    let target_kind = target_kind_for_protocol(rule.protocol.as_deref());
                    self.rule_editor = Some(RuleEditor {
                        pattern: rule.pattern.clone(),
                        source_exe: rule.source_exe.clone().unwrap_or_default(),
                        choice,
                        profile_choice,
                        container_choice,
                        action: rule.action,
                        app_window: rule.app_window,
                        target_kind,
                        protocol_custom: rule.protocol.clone().unwrap_or_default(),
                        rewrite_find: rule
                            .rewrite
                            .as_ref()
                            .map_or_else(String::new, |rw| rw.find.clone()),
                        rewrite_replace: rule
                            .rewrite
                            .as_ref()
                            .map_or_else(String::new, |rw| rw.replace.clone()),
                        rewrite_test: crate::url_rewrite::PROTOCOL_PRESETS
                            .get(target_kind.wrapping_sub(1))
                            .filter(|_| target_kind > 0)
                            .map_or("https://example.com/old".to_string(), |preset| {
                                preset.example.to_string()
                            }),
                        last_target_kind: target_kind,
                        last_browser: rule.target.clone(),
                        editing: Some(i),
                    });
                }
            }
            RowAction::DeleteRule(i) => {
                if let Some(rule) = self.config.rules.get(i) {
                    self.delete_confirm = Some(DeleteKind::Rule {
                        index: i,
                        pattern: rule.pattern.clone(),
                    });
                }
            }
            RowAction::ToggleRule(i) => {
                if let Some(rule) = self.config.rules.get_mut(i) {
                    rule.enabled = !rule.enabled;
                    self.save();
                }
            }
            RowAction::MoveRuleUp(i) => {
                if crate::config::move_rule_up(&mut self.config.rules, i) {
                    self.save();
                }
            }
            RowAction::MoveRuleDown(i) => {
                if crate::config::move_rule_down(&mut self.config.rules, i) {
                    self.save();
                }
            }
            RowAction::ToggleFileRule(i) => {
                if let Some(rule) = self.config.file_rules.get_mut(i) {
                    rule.enabled = !rule.enabled;
                    self.save();
                }
            }
            RowAction::DeleteFileRule(i) => {
                if let Some(rule) = self.config.file_rules.get(i) {
                    self.delete_confirm = Some(DeleteKind::FileRule {
                        index: i,
                        folder: rule.folder.clone(),
                    });
                }
            }
        }
    }

    fn run_shot_step(&mut self, ctx: &egui::Context) -> bool {
        let Some(shots) = &mut self.shots else {
            return true;
        };
        let saved = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = saved
            && let Some(item) = shots.queue.pop_front()
        {
            let [w, h] = image.size;
            let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(dir) = item.path.parent()
                && !dir.as_os_str().is_empty()
            {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(err) = image::save_buffer(
                &item.path,
                &bytes,
                w as u32,
                h as u32,
                image::ExtendedColorType::Rgba8,
            ) {
                eprintln!("{}: {err}", item.path.display());
                shots
                    .failed
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            shots.frame = 0;
            shots.asked = false;
        }
        let Some(item) = shots.queue.front().cloned() else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return false;
        };
        if shots.frame == 0 {
            self.tab = item.tab;
            match item.dialog {
                1 => {
                    // Сцена редактора: выдуманный путь в кавычках с пробелами —
                    // виден «Обзор…» и неблокирующее «Путь не найден».
                    self.browser_editor = Some(BrowserEditor {
                        name: "Example Tools".to_string(),
                        command: r#""C:\Program Files\Example Tools\example-browser.exe""#
                            .to_string(),
                        args: "--single-argument %1".to_string(),
                        editing: None,
                    });
                }
                2 => {
                    // Демо редактора: порт+путь шаблона и источник заполнены,
                    // чтобы снимок показывал подсказку с портом/путём и
                    // «Только из приложения …» разом.
                    self.rule_editor = Some(RuleEditor {
                        pattern: "example.org:3000/docs/*".to_string(),
                        source_exe: r"C:\Tools\mail.exe".to_string(),
                        choice: 0,
                        profile_choice: 0,
                        container_choice: 0,
                        action: crate::rules::RuleAction::Open,
                        app_window: false,
                        target_kind: 0,
                        protocol_custom: String::new(),
                        rewrite_find: String::new(),
                        rewrite_replace: String::new(),
                        rewrite_test: "https://example.com/old".to_string(),
                        last_target_kind: 0,
                        last_browser: String::new(),
                        editing: None,
                    });
                }
                3 => {
                    self.about_open = true;
                }
                4 => {
                    // Демо этапа по протоколу (#13): цель Spotify, замена
                    // пресета и живой тест с результатом — секции «Цель» и
                    // «Замена адреса после правила» целиком в кадре.
                    let preset = crate::url_rewrite::PROTOCOL_PRESETS[0];
                    self.rule_editor = Some(RuleEditor {
                        pattern: "open.spotify.com".to_string(),
                        source_exe: String::new(),
                        choice: 0,
                        profile_choice: 0,
                        container_choice: 0,
                        action: crate::rules::RuleAction::Open,
                        app_window: false,
                        target_kind: 1,
                        protocol_custom: preset.prefix.to_string(),
                        rewrite_find: preset.find.to_string(),
                        rewrite_replace: preset.replace.to_string(),
                        rewrite_test: preset.example.to_string(),
                        last_target_kind: 1,
                        last_browser: String::new(),
                        editing: None,
                    });
                }
                5 => {
                    // Демо «Не открывать» (#13): этап недоступен и при
                    // сохранении снимается — секция приглушена целиком.
                    let last_browser = self
                        .rows
                        .first()
                        .map(|row| normalize_exe(&row.browser.exe))
                        .unwrap_or_default();
                    self.rule_editor = Some(RuleEditor {
                        pattern: "example.com".to_string(),
                        source_exe: String::new(),
                        choice: 1,
                        profile_choice: 0,
                        container_choice: 0,
                        action: crate::rules::RuleAction::DoNothing,
                        app_window: false,
                        target_kind: 0,
                        protocol_custom: String::new(),
                        rewrite_find: "/old".to_string(),
                        rewrite_replace: "/new".to_string(),
                        rewrite_test: "https://example.com/old".to_string(),
                        last_target_kind: 0,
                        last_browser,
                        editing: None,
                    });
                }
                6 => {
                    // Демо своего протокола с ошибкой (#13): префикс не
                    // проходит валидацию — поле и строка ошибки, сохранение
                    // недоступно.
                    self.rule_editor = Some(RuleEditor {
                        pattern: "example.com".to_string(),
                        source_exe: String::new(),
                        choice: 0,
                        profile_choice: 0,
                        container_choice: 0,
                        action: crate::rules::RuleAction::Open,
                        app_window: false,
                        target_kind: crate::url_rewrite::PROTOCOL_PRESETS.len() + 1,
                        protocol_custom: "1bad protocol".to_string(),
                        rewrite_find: String::new(),
                        rewrite_replace: String::new(),
                        rewrite_test: "https://example.com/old".to_string(),
                        last_target_kind: crate::url_rewrite::PROTOCOL_PRESETS.len() + 1,
                        last_browser: String::new(),
                        editing: None,
                    });
                }
                _ => {}
            }
            self.lang = item.lang;
            self.config.language = LangCfg::from_kit(item.lang);
            self.config.theme = item.theme.theme_cfg();
            // HC — палитра из системных цветов тем же путём, что живое окно.
            crate::accent::apply_theme(ctx, self.config.theme);
            anvil_ui::lang::set_language(ctx, item.lang);
        }
        shots.frame += 1;
        if shots.frame >= 4 && !shots.asked {
            shots.asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint();
        true
    }
}

impl SettingsApp {
    /// Авто-проверка при открытии окна настроек (если включена) и журнал её
    /// исхода. Звать в каждом кадре: кит дёшево отклоняет лишнее — повторная
    /// проверка при открытой программе не чаще раза в сутки (`last_check`),
    /// то есть одно открытие окна настроек даёт не больше одной проверки.
    /// В снимковом запуске проверки нет.
    fn poll_updater(&mut self) {
        if self.shots.is_some() {
            return;
        }
        let common = crate::updates::common_settings(&self.config);
        self.updater.auto(&common);
        if !self.check_logged
            && let Some(started) = self.check_started
        {
            let state = self.updater.state();
            let outcome = match &state {
                anvil_update::State::UpToDate => Some("up-to-date".to_string()),
                anvil_update::State::Available(update) => {
                    Some(format!("update-available v{}", update.version))
                }
                anvil_update::State::Failed { error, .. } => Some(format!("error: {error}")),
                _ => None,
            };
            if let Some(outcome) = outcome {
                eprintln!(
                    "switcheroo: update check finished in {} ms ({outcome})",
                    started.elapsed().as_millis()
                );
                self.check_logged = true;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TestUrlError {
    Empty,
    Invalid,
}

/// Строка подробностей проверки ссылки: заголовок секции или обычная строка.
/// Подробности только объясняют уже посчитанный итог — ничего не запускают.
enum TestDetailLine {
    Header(String),
    Line(String),
}

impl TestDetailLine {
    fn as_str(&self) -> &str {
        match self {
            TestDetailLine::Header(s) | TestDetailLine::Line(s) => s,
        }
    }
}

/// Итог проверки ссылки для показа: одна строка результата (как раньше) и
/// подробности под ней (раскрываются по явному действию).
struct TestExplanation {
    summary: String,
    details: Vec<TestDetailLine>,
}

fn test_kind_label(lang: Lang, kind: crate::rules::PatternKind) -> &'static str {
    use crate::rules::PatternKind;
    match kind {
        PatternKind::Exact => text(lang, "Точный хост"),
        PatternKind::Domain => text(lang, "Домен"),
        PatternKind::Zone => text(lang, "Зона"),
        PatternKind::Mask => text(lang, "Маска хоста"),
    }
}

fn test_axis_label(lang: Lang, axis: crate::rules::PriorityAxis) -> &'static str {
    use crate::rules::PriorityAxis;
    match axis {
        PriorityAxis::Class => text(lang, "класс шаблона"),
        PriorityAxis::Port => text(lang, "порт"),
        PriorityAxis::Path => text(lang, "путь"),
        PriorityAxis::Labels => text(lang, "метки"),
        PriorityAxis::ExactHost => text(lang, "точный хост"),
        PriorityAxis::HostLiteral => text(lang, "буквальность хоста"),
        PriorityAxis::Source => text(lang, "условие источника"),
        PriorityAxis::Order => text(lang, "порядок в списке"),
    }
}

/// Человекочитаемая часть приоритета правила одной строкой для подробностей.
fn test_priority_fragment(lang: Lang, priority: &crate::rules::RulePriority) -> String {
    let mut parts = vec![fill1(
        text(lang, "класс: {}"),
        test_kind_label(lang, priority.kind),
    )];
    parts.push(match &priority.port {
        Some(port) => fill1(text(lang, "порт: {}"), port),
        None => text(lang, "порт: любой").to_string(),
    });
    parts.push(match &priority.path {
        Some(path) => fill1(text(lang, "путь: {}"), path),
        None => text(lang, "путь: любой").to_string(),
    });
    parts.push(fill1(text(lang, "меток: {}"), &priority.labels.to_string()));
    let exact_key = if priority.exact_host {
        "точный хост: да"
    } else {
        "точный хост: нет"
    };
    parts.push(text(lang, exact_key).to_string());
    parts.join("; ")
}

/// Фрагмент условия правила по источнику для подробностей.
fn test_source_fragment(lang: Lang, condition: Option<&str>) -> String {
    match condition {
        None => text(lang, "источник: любой").to_string(),
        Some(source) => {
            let file = source.rsplit('\\').next().unwrap_or(source);
            fill1(text(lang, "источник: из {}"), file)
        }
    }
}

/// Текст вердикта одного правила из общего расчёта.
fn test_verdict_text(
    lang: Lang,
    explanation: &crate::rules::RuleExplanation<'_>,
    test_source_given: bool,
    ask_on_rule_tie: bool,
) -> String {
    use crate::rules::{PriorityAxis, RuleVerdict};
    match explanation.verdict {
        RuleVerdict::Winner => text(lang, "совпало — выбрано").to_string(),
        RuleVerdict::Tied => {
            if ask_on_rule_tie {
                text(lang, "ничья равной силы — вариант в окне выбора").to_string()
            } else {
                text(lang, "ничья равной силы — решает порядок списка").to_string()
            }
        }
        RuleVerdict::Matched => match explanation.lost_by {
            Some(PriorityAxis::Order) => {
                text(lang, "совпало равноценно — та же цель раньше в списке").to_string()
            }
            Some(axis) => fill1(
                text(lang, "совпало, но слабее выбранного ({})"),
                test_axis_label(lang, axis),
            ),
            None => text(lang, "совпало — выбрано").to_string(),
        },
        RuleVerdict::Disabled => text(lang, "выключено").to_string(),
        RuleVerdict::SourceMismatch => {
            if test_source_given {
                text(lang, "источник не совпал").to_string()
            } else {
                text(lang, "источник проверки не задан").to_string()
            }
        }
        RuleVerdict::InvalidPattern => text(lang, "шаблон не разбирается").to_string(),
        RuleVerdict::HostMismatch => text(lang, "хост не совпал").to_string(),
        RuleVerdict::PortMismatch => text(lang, "порт не совпал").to_string(),
        RuleVerdict::PathMismatch => text(lang, "путь не совпал").to_string(),
    }
}

/// Одна строка результата проверки по итогам общего расчёта с ничьей
/// ([`crate::rules::RuleResolution`]): ничья при спрашивающей настройке —
/// прежняя строка #12 со списком шаблонов; иначе прежние тексты по
/// победителю прежнего порядка. Запуска здесь нет.
fn test_summary(
    lang: Lang,
    resolution: &crate::rules::RuleResolution<'_>,
    ask_on_rule_tie: bool,
    browser_available: bool,
    target_label: &str,
) -> String {
    if ask_on_rule_tie && resolution.is_tie() {
        let patterns: Vec<&str> = resolution
            .tied_rules()
            .iter()
            .map(|hit| hit.rule.pattern.as_str())
            .collect();
        return fill1(
            text(
                lang,
                "Откроется: окно выбора — несколько правил совпало ({})",
            ),
            &patterns.join(", "),
        );
    }
    match resolution.winner_rule() {
        None => text(lang, "Откроется: окно выбора").to_string(),
        Some(rule) if rule.action == crate::rules::RuleAction::DoNothing => {
            fill1(text(lang, "Не откроется — правило {}"), &rule.pattern)
        }
        Some(rule) if !browser_available => fill1(
            text(
                lang,
                "Откроется: окно выбора — правило {}, браузер недоступен",
            ),
            &rule.pattern,
        ),
        Some(rule) if rule.action == crate::rules::RuleAction::ShowPicker => fill2(
            text(lang, "Откроется: окно выбора — правило {}, предвыбран {}"),
            &rule.pattern,
            target_label,
        ),
        Some(rule) => fill2(
            text(lang, "Откроется: {} — правило {}"),
            target_label,
            &rule.pattern,
        ),
    }
}

/// Входы подробностей проверки: сырой ввод тестера, подготовленный адрес
/// и общий расчёт правил по нему (плюс задан ли источник проверки).
struct TestDetailInputs<'a, 'r> {
    raw_entered: &'a str,
    prepared: &'a crate::picker::PreparedUrl,
    check: &'a crate::rules::RuleCheck<'r>,
    test_source_given: bool,
}

/// Строки объяснения этапа правила в подробностях проверки: применённая
/// замена результатом, промах вхождения — поиском, отказ — причиной;
/// «Не открывать» этап не несёт (явный запрет виден своей строкой).
fn push_test_stage_lines(
    lines: &mut Vec<TestDetailLine>,
    lang: Lang,
    rule: &Rule,
    outcome: &crate::url_rewrite::StageOutcome,
) {
    if !crate::rules::rule_has_stage(rule) {
        return;
    }
    if rule.action == crate::rules::RuleAction::DoNothing {
        lines.push(TestDetailLine::Line(
            text(lang, "Замена не применяется: правило «Не открывать».").to_string(),
        ));
        return;
    }
    match outcome {
        crate::url_rewrite::StageOutcome::Http { url, occurrences }
        | crate::url_rewrite::StageOutcome::Protocol { url, occurrences } => {
            if let Some(rewrite) = &rule.rewrite {
                if *occurrences > 0 {
                    lines.push(TestDetailLine::Line(fill3(
                        text(lang, "Замена по правилу «{}» → «{}»: {}"),
                        &rewrite.find,
                        &rewrite.replace,
                        url,
                    )));
                } else {
                    lines.push(TestDetailLine::Line(fill1(
                        text(lang, "Замена по правилу: «{}» не найдено"),
                        &rewrite.find,
                    )));
                }
            }
            if matches!(outcome, crate::url_rewrite::StageOutcome::Protocol { .. }) {
                lines.push(TestDetailLine::Line(fill1(
                    text(lang, "Приложение по протоколу: {}"),
                    url,
                )));
                // Обработчик схемой не зарегистрирован: открыть приложение
                // не выйдет — живой маршрут уходит в окно выбора, а не
                // запускает исходный адрес молча в браузере.
                if rule
                    .protocol
                    .as_deref()
                    .is_some_and(|prefix| !crate::url_rewrite::protocol_handler_registered(prefix))
                {
                    lines.push(TestDetailLine::Line(
                        text(
                            lang,
                            "Приложение по протоколу недоступно: обработчик не зарегистрирован.",
                        )
                        .to_string(),
                    ));
                }
            }
        }
        crate::url_rewrite::StageOutcome::Invalid { reason } => {
            lines.push(TestDetailLine::Line(fill1(
                text(lang, "Замена не сработала: {}"),
                &stage_error_label(lang, *reason),
            )));
        }
        crate::url_rewrite::StageOutcome::NoStage => {}
    }
}

/// Подробности проверки ссылки по уже подготовленному адресу и общему
/// расчёту правил: цепочка исходный → распаковка → очистка → адрес запуска,
/// почему выбран этот итог и вердикт каждого правила. Чистый показ: адрес
/// не открывается, настройки не меняются.
fn build_test_details<L, A>(
    lang: Lang,
    config: &Settings,
    inputs: TestDetailInputs<'_, '_>,
    target_label: &L,
    browser_available: &A,
) -> Vec<TestDetailLine>
where
    L: Fn(&Rule) -> String,
    A: Fn(&Rule) -> bool,
{
    let TestDetailInputs {
        raw_entered,
        prepared,
        check,
        test_source_given,
    } = inputs;
    let ask_on_rule_tie = config.ask_on_rule_tie;
    let mut lines = vec![TestDetailLine::Header(
        text(lang, "Цепочка адреса").to_string(),
    )];
    if !raw_entered.is_empty() && raw_entered != prepared.wrapper_raw {
        lines.push(TestDetailLine::Line(fill1(
            text(lang, "Введено: {}"),
            raw_entered,
        )));
    }
    lines.push(TestDetailLine::Line(fill1(
        text(lang, "Исходный адрес: {}"),
        &prepared.wrapper_raw,
    )));
    match &prepared.wrapped {
        Some(wrapped) => {
            let layers: Vec<&str> = wrapped
                .layers
                .iter()
                .map(|layer| match layer {
                    crate::link_unwrap::WrapperKind::OutlookSafeLinks => "Outlook Safe Links",
                    crate::link_unwrap::WrapperKind::Facebook => "Facebook",
                })
                .collect();
            lines.push(TestDetailLine::Line(fill2(
                text(lang, "Распаковка ({}): {}"),
                &layers.join(" → "),
                &wrapped.effective,
            )));
        }
        None => {
            let key = if config.unwrap_known_links {
                "Распаковка: обёртка не распознана"
            } else {
                "Распаковка: выключена в настройках"
            };
            lines.push(TestDetailLine::Line(text(lang, key).to_string()));
        }
    }
    if !config.clean_tracking {
        lines.push(TestDetailLine::Line(
            text(lang, "Очистка: выключена в настройках").to_string(),
        ));
    } else if prepared.cleaned.signed {
        lines.push(TestDetailLine::Line(
            text(lang, "Очистка: пропущена — распознана подпись").to_string(),
        ));
    } else if prepared.cleaned.removed.is_empty() {
        lines.push(TestDetailLine::Line(
            text(lang, "Очистка: удалять нечего").to_string(),
        ));
    } else {
        lines.push(TestDetailLine::Line(format!(
            "{} → {}",
            fill1(
                text(lang, "Очистка: удалены {}"),
                &prepared.cleaned.removed.join(", "),
            ),
            prepared.cleaned.url
        )));
    }
    // Этап правила в тестере — тот же единственный расчёт, что запуск:
    // по очищенному адресу победителя; спрашивающая ничья его пропускает.
    let staged_details =
        if crate::url_rewrite::stage_applies(ask_on_rule_tie, check.resolution.is_tie()) {
            check.resolution.winner_rule().map(|rule| {
                (
                    rule,
                    crate::rules::stage_for_rule(&prepared.cleaned.url, rule),
                )
            })
        } else {
            None
        };
    let (launch_shown, launch_suffix) = match &staged_details {
        Some((_, outcome)) if outcome.direct_url().is_some() => (
            outcome.direct_url().unwrap().to_string(),
            text(lang, " (после правила)").to_string(),
        ),
        _ => (
            prepared.launch_url().to_string(),
            if prepared.open_wrapper && prepared.wrapped.is_some() {
                text(lang, " (исходная обёртка)").to_string()
            } else if prepared.wrapped.is_some() {
                text(lang, " (настоящий адрес)").to_string()
            } else {
                String::new()
            },
        ),
    };
    lines.push(TestDetailLine::Line(format!(
        "{}{}",
        fill1(text(lang, "Адрес запуска: {}"), &launch_shown),
        launch_suffix
    )));

    lines.push(TestDetailLine::Header(
        text(lang, "Почему выбран этот результат").to_string(),
    ));
    match &check.resolution {
        crate::rules::RuleResolution::None => lines.push(TestDetailLine::Line(
            text(lang, "Совпавших правил нет — откроется окно выбора.").to_string(),
        )),
        crate::rules::RuleResolution::Winner(hit) => {
            let rule = hit.rule;
            let explanation = check
                .explanations
                .iter()
                .find(|e| std::ptr::eq(e.rule, rule))
                .expect("победитель есть среди объяснений");
            let action_label = match rule.action {
                crate::rules::RuleAction::Open => text(lang, "Открыть сразу"),
                crate::rules::RuleAction::ShowPicker => text(lang, "Показать выбор"),
                crate::rules::RuleAction::DoNothing => text(lang, "Не открывать"),
            };
            lines.push(TestDetailLine::Line(format!(
                "{}; {}",
                fill2(
                    text(lang, "Выбрано правило {} → {}"),
                    &rule.pattern,
                    &target_label(rule),
                ),
                fill1(text(lang, "Действие правила: {}"), action_label),
            )));
            if let Some(priority) = &explanation.priority {
                lines.push(TestDetailLine::Line(format!(
                    "{}; {}",
                    fill1(
                        text(lang, "Приоритет: {}"),
                        &test_priority_fragment(lang, priority),
                    ),
                    test_source_fragment(lang, explanation.source_condition.as_deref()),
                )));
            } else {
                lines.push(TestDetailLine::Line(test_source_fragment(
                    lang,
                    explanation.source_condition.as_deref(),
                )));
            }
            if rule.action != crate::rules::RuleAction::DoNothing && !browser_available(rule) {
                lines.push(TestDetailLine::Line(
                    text(lang, "Браузер правила недоступен — откроется окно выбора.").to_string(),
                ));
            }
            // Объяснение этапа: замена видна результатом, промах вхождения
            // и отказ — причиной; «Не открывать» этап не несёт вовсе.
            if let Some((_, outcome)) = &staged_details {
                push_test_stage_lines(&mut lines, lang, rule, outcome);
            }
        }
        crate::rules::RuleResolution::Tie(reps) => {
            // Ничья #12: представители разных целей при равном наивысшем ранге.
            // Тестер только показывает спор и следствие настройки — выбор
            // остаётся за общим резолвером и окном выбора.
            let dispute: Vec<String> = reps
                .iter()
                .map(|hit| format!("{} → {}", hit.rule.pattern, target_label(hit.rule)))
                .collect();
            lines.push(TestDetailLine::Line(fill1(
                text(lang, "Ничья равной силы: {}"),
                &dispute.join("; "),
            )));
            if ask_on_rule_tie {
                lines.push(TestDetailLine::Line(
                    text(
                        lang,
                        "Спрашивать при совпадении нескольких правил: включено — откроется окно выбора только с вариантами ничьи; «Показать все» вернёт полный список.",
                    )
                    .to_string(),
                ));
                if reps
                    .iter()
                    .any(|hit| crate::rules::rule_has_stage(hit.rule))
                {
                    lines.push(TestDetailLine::Line(
                        text(
                            lang,
                            "Замена по правилу при ничьей не применяется: сначала выбор варианта.",
                        )
                        .to_string(),
                    ));
                }
            } else if let Some(first) = reps.first() {
                lines.push(TestDetailLine::Line(fill1(
                    text(
                        lang,
                        "Спрашивать при совпадении нескольких правил: выключено — побеждает первое правило в списке: {}",
                    ),
                    &format!(
                        "{} → {}",
                        first.rule.pattern,
                        target_label(first.rule)
                    ),
                )));
                if let Some((_, outcome)) = &staged_details {
                    push_test_stage_lines(&mut lines, lang, first.rule, outcome);
                }
            }
            if let Some(first) = reps.first()
                && let Some(explanation) = check
                    .explanations
                    .iter()
                    .find(|e| std::ptr::eq(e.rule, first.rule))
                && let Some(priority) = &explanation.priority
            {
                lines.push(TestDetailLine::Line(format!(
                    "{}; {}",
                    fill1(
                        text(lang, "Приоритет: {}"),
                        &test_priority_fragment(lang, priority),
                    ),
                    test_source_fragment(lang, explanation.source_condition.as_deref()),
                )));
            }
        }
    }

    lines.push(TestDetailLine::Header(text(lang, "Правила").to_string()));
    for explanation in &check.explanations {
        let rule = explanation.rule;
        let mut tail = test_source_fragment(lang, explanation.source_condition.as_deref());
        if let Some(priority) = &explanation.priority {
            tail = format!("{}; {}", test_priority_fragment(lang, priority), tail);
        }
        lines.push(TestDetailLine::Line(format!(
            "{}. {} → {}: {}; {}",
            explanation.index + 1,
            rule.pattern,
            target_label(rule),
            test_verdict_text(lang, explanation, test_source_given, ask_on_rule_tie),
            tail,
        )));
    }
    lines
}

/// Адрес из тест-строки: http/https как есть; голый хост/путь — с `https://`;
/// другая схема, пробелы или хост без точки (кроме localhost) — недоступен.
fn normalize_test_url(raw: &str) -> Result<String, TestUrlError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(TestUrlError::Empty);
    }
    if trimmed.chars().any(|c| c.is_whitespace()) {
        return Err(TestUrlError::Invalid);
    }
    let lower = trimmed.to_lowercase();
    let full = if lower.starts_with("http://") || lower.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.contains("://") {
        return Err(TestUrlError::Invalid);
    } else {
        format!("https://{trimmed}")
    };
    let host = host_of(&full);
    if host.is_empty() || !(host.contains('.') || host == "localhost") {
        return Err(TestUrlError::Invalid);
    }
    Ok(full)
}

/// Профиль/контейнер, который редактор правила запишет при сохранении:
/// явные выборы селектов; профиль по умолчанию браузера — `None`.
/// Один расчёт для проверки дубля перед показом и для самой записи.
fn rule_editor_profile_ref(
    disc: Option<&crate::profiles::Discovered>,
    container_profile_id: Option<&str>,
    profile_choice: usize,
    container_choice: usize,
) -> Option<crate::rules::ProfileRef> {
    match (disc, container_profile_id) {
        (Some(d), Some(pid)) if profile_choice > 0 || container_choice > 0 => {
            let container = if container_choice > 0 {
                d.containers_of(pid)
                    .get(container_choice - 1)
                    .map(|c| c.id.clone())
            } else {
                None
            };
            Some(crate::rules::ProfileRef {
                profile: pid.to_string(),
                container,
            })
        }
        _ => None,
    }
}

/// Значение флага окна приложения, которое редактор запишет при сохранении:
/// только отмеченное, для известного поддерживаемого браузера и не при
/// действии «Не открывать» — неподдерживаемая комбинация не сохраняется,
/// чтобы прямой маршрут не пытался открыть её обычным запуском молча.
fn rule_editor_app_window(
    checked: bool,
    action: crate::rules::RuleAction,
    supported: bool,
) -> bool {
    checked && supported && action != crate::rules::RuleAction::DoNothing
}

/// Индекс вида цели редактора по сохранённому правилу: браузер — 0,
/// пресет по нормализованному префиксу (без учёта регистра) — его место,
/// протокол без пресета — после пресетов (свой).
fn target_kind_for_protocol(protocol: Option<&str>) -> usize {
    let Some(raw) = protocol else {
        return 0;
    };
    let Ok(prefix) = crate::url_rewrite::validate_protocol_prefix(raw) else {
        return crate::url_rewrite::PROTOCOL_PRESETS.len() + 1;
    };
    crate::url_rewrite::preset_for_prefix(&prefix).map_or(
        crate::url_rewrite::PROTOCOL_PRESETS.len() + 1,
        |preset| {
            crate::url_rewrite::PROTOCOL_PRESETS
                .iter()
                .position(|p| p == preset)
                .map_or(0, |pos| pos + 1)
        },
    )
}

/// Этап, который редактор запишет при сохранении: при «Не открывать» —
/// ничего (явный запрет гасит запуск до этапа); без непустого «Найти» —
/// без замены; протокол нормализуется валидацией (битый сюда не попадает:
/// сохранение блокирует проверка в диалоге).
fn editor_rule_stage(
    action: crate::rules::RuleAction,
    protocol_prefix: Option<&str>,
    find: &str,
    replace: &str,
) -> (Option<String>, Option<crate::url_rewrite::Rewrite>) {
    if action == crate::rules::RuleAction::DoNothing {
        return (None, None);
    }
    let protocol =
        protocol_prefix.and_then(|raw| crate::url_rewrite::validate_protocol_prefix(raw).ok());
    let rewrite = (!find.is_empty()).then(|| crate::url_rewrite::Rewrite {
        find: find.to_string(),
        replace: replace.to_string(),
    });
    (protocol, rewrite)
}

/// Действие, которое редактор запишет при сохранении с протоколом:
/// «Показать выбор» у приложения по протоколу бессмысленно (строки в окне
/// выбора нет) — понижается до «Открыть сразу», как несохраняемое окно
/// приложения у неподдерживаемого браузера.
fn editor_rule_action(
    action: crate::rules::RuleAction,
    has_protocol: bool,
) -> crate::rules::RuleAction {
    if has_protocol && action == crate::rules::RuleAction::ShowPicker {
        crate::rules::RuleAction::Open
    } else {
        action
    }
}

/// Живой тест редактора одним расчётом этапа: адрес примера прогоняется
/// тем же `stage_url`, что живой запуск; диалог только переводит итог.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StagePreview {
    Off,
    Ready(String),
    NotFound,
    Invalid(crate::url_rewrite::StageError),
}

fn editor_stage_preview(
    sample: &str,
    action: crate::rules::RuleAction,
    protocol_prefix: Option<&str>,
    find: &str,
    replace: &str,
) -> StagePreview {
    if action == crate::rules::RuleAction::DoNothing {
        return StagePreview::Off;
    }
    let rewrite = (!find.is_empty()).then(|| crate::url_rewrite::Rewrite {
        find: find.to_string(),
        replace: replace.to_string(),
    });
    if rewrite.is_none() && protocol_prefix.is_none() {
        return StagePreview::Off;
    }
    match crate::url_rewrite::stage_url(sample, rewrite.as_ref(), protocol_prefix) {
        crate::url_rewrite::StageOutcome::NoStage => StagePreview::Off,
        crate::url_rewrite::StageOutcome::Http { url, occurrences }
        | crate::url_rewrite::StageOutcome::Protocol { url, occurrences } => {
            if occurrences == 0 && find.is_empty() {
                StagePreview::Ready(url)
            } else if occurrences == 0 {
                StagePreview::NotFound
            } else {
                StagePreview::Ready(url)
            }
        }
        crate::url_rewrite::StageOutcome::Invalid { reason } => StagePreview::Invalid(reason),
    }
}

/// Подпись причины отказа этапа для тестера и живого теста редактора.
fn stage_error_label(lang: Lang, reason: crate::url_rewrite::StageError) -> String {
    use crate::url_rewrite::StageError;
    let key = match reason {
        StageError::EmptyFind => "Найти пусто",
        StageError::InvalidChars => "Недопустимые символы в замене",
        StageError::TooLong => "Слишком длинный адрес после замены",
        StageError::NotHttp => "Результат не является http-адресом",
        StageError::BadProtocolPrefix => "Некорректный протокол",
        StageError::ProtocolMismatch => "Результат не начинается с протокола приложения",
        StageError::BadProtocolUrl => "Адрес приложения не строится",
        StageError::InvalidInput => "Неверный адрес",
    };
    text(lang, key).to_string()
}

fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.is_empty() || a.chars().any(|c| c.is_whitespace()) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Подпись группы вкладок по макету: 13px semibold приглушённым, обычным
/// регистром (наборный `section_label` — заглавными 11px, макет спокойнее).
fn group_label(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(
        RichText::new(text)
            .font(anvil_ui::semibold(13.0))
            .color(p.weak),
    );
}

/// Кадр сгруппированной карточки вкладок: заливка `card`, кромка `border`,
/// радиус набора, поля 12 по бокам и 8 сверху/снизу.
fn group_card_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(anvil_ui::theme::radius::CARD)
        .inner_margin(Margin::symmetric(12, 8))
}

/// Спокойный разделитель строк внутри сгруппированной карточки: hairline
/// цветом `border` от текстовой колонки (`indent` от левого края контента).
/// Остался только у «Оформления» (параллельная ветка его не трогает здесь).
fn card_divider(ui: &mut egui::Ui, p: &Palette, indent: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.0), Sense::hover());
    let x0 = (rect.left() + indent).min(rect.right());
    ui.painter().hline(
        x0..=rect.right(),
        rect.center().y,
        Stroke::new(1.0, p.border),
    );
}

/// Кадр остальных групп вкладок — токены picker: заливка `card`, кромка
/// `surface_border` (середина между `border` и `border_strong`), радиус
/// карточки, единый отступ содержимого 14 по бокам и 8 сверху/снизу.
fn rest_group_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, crate::switcheroo_ui::surface_border(p)))
        .corner_radius(anvil_ui::theme::radius::CARD)
        .inner_margin(Margin::symmetric(14, 8))
}

/// Внутренний разделитель остальных групп — как в picker: 1 px тоном кромки
/// на всю ширину контента (отступ 14 от краёв поверхности с обеих сторон).
fn group_divider(ui: &mut egui::Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, crate::switcheroo_ui::surface_border(p)),
    );
}

/// Ширина текстового столбца строки при закреплённом рельсе действий:
/// остаток ширины минус рельс и один межвиджетный зазор. Имя измеряется
/// по этой ширине и не уходит под кнопки.
fn row_text_width(ui: &egui::Ui, rail_w: f32) -> f32 {
    (ui.available_width() - rail_w - ui.spacing().item_spacing.x).max(56.0)
}

/// Показываемая форма подписи статуса и её ширина при колонке `max_w`:
/// подпись режется раньше моно-пути/цели, но позже имени (имя — первая
/// строка своей колонки и в обрезке второй не участвует).
fn status_shown_width(ui: &egui::Ui, label: &str, max_w: f32) -> (String, f32) {
    let font = FontId::proportional(12.5);
    // Минимум 40 px на слово и 64 px на остаток второй строки (путь/цель).
    let budget = (max_w - 74.0).max(40.0);
    let shown = fit_to_width(ui, label, font.clone(), budget);
    let text_w = ui
        .painter()
        .layout_no_wrap(shown.clone(), font, egui::Color32::PLACEHOLDER)
        .size()
        .x;
    (shown, text_w)
}

/// Ширина второй строки со статусом вместе с хвостом после слова: точка 10,
/// зазор 4, слово; с разделителем — зазор, черта 1 и зазор, без — только зазор.
fn status_used_width(text_w: f32, separator: bool) -> f32 {
    let tail = if separator {
        STATUS_SEPARATOR_GAP * 2.0 + STATUS_SEPARATOR_W
    } else {
        STATUS_SEPARATOR_GAP
    };
    10.0 + 4.0 + text_w + tail
}

/// Моно-путь уходит третьей строкой, когда после статуса в текстовой колонке
/// остаётся меньше гарантированного минимума: вторая строка для пути нечитаема.
fn path_wraps_to_third_line(text_w: f32, status_used: f32) -> bool {
    status_used > 0.0 && text_w - status_used < MIN_INLINE_PATH_W
}

/// Статус второй строкой, как в picker: точка тона и слово 12.5 тем же тоном
/// (без пилюли-бейджа). При `separator` после слова — вертикальная черта 1 px
/// тоном `border_strong` с зазорами по бокам: моно следом читается отдельно
/// от статуса. Возвращает занятую ширину вместе с хвостом после слова.
fn status_second_line(
    ui: &mut egui::Ui,
    p: &Palette,
    status: Option<(&str, Tone)>,
    max_w: f32,
    separator: bool,
) -> f32 {
    let Some((label, tone)) = status else {
        return 0.0;
    };
    let color = tone.color(p);
    let (shown, text_w) = status_shown_width(ui, label, max_w);
    widgets::dot(ui, tone);
    ui.add_space(4.0);
    let _ = ui.label(
        RichText::new(shown)
            .font(FontId::proportional(12.5))
            .color(color),
    );
    if separator {
        ui.add_space(STATUS_SEPARATOR_GAP);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(STATUS_SEPARATOR_W, 12.0), Sense::hover());
        ui.painter().vline(
            rect.center().x,
            rect.y_range(),
            Stroke::new(1.0, p.border_strong),
        );
        ui.add_space(STATUS_SEPARATOR_GAP);
    } else {
        ui.add_space(STATUS_SEPARATOR_GAP);
    }
    status_used_width(text_w, separator)
}

/// Текстовое действие по макету: подпись без подложки (главное — semibold
/// основным цветом, второстепенное — обычным приглушённым), клик по подписи.
fn text_action(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    semibold: bool,
    color: egui::Color32,
    enabled: bool,
) -> egui::Response {
    let font = if semibold {
        anvil_ui::semibold(14.0)
    } else {
        FontId::proportional(14.0)
    };
    let shown = if enabled { color } else { p.faint };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, shown);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(galley.size().x, 24.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    ui.painter().galley(
        egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        shown,
    );
    if enabled {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Пилюля значения с шевроном (макет «Оформления»): мягкий акцентный фон,
/// акцентный текст; по щелчку — меню набора с галочкой текущего. Возвращает
/// `true`, если значение изменилось.
fn pill_select<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let p = Palette::of(ui);
    let current = options
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, l)| *l)
        .unwrap_or("");
    let galley =
        ui.painter()
            .layout_no_wrap(current.to_string(), anvil_ui::semibold(13.0), p.accent_text);
    let width = galley.size().x + 11.0 + 18.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
    let fill = if response.hovered() {
        p.badge_fill(p.accent)
    } else {
        p.soft(p.accent)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    ui.painter().galley(
        egui::pos2(rect.left() + 11.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.accent_text,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "›",
        FontId::proportional(14.0),
        p.accent_text,
    );
    widgets::focus_ring(ui, rect, &response, 8);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let entries: Vec<(&str, Option<&str>)> = options.iter().map(|(_, l)| (*l, None)).collect();
    let picked = widgets::menu_fit(&response, 140.0, &entries, |ui| {
        let mut picked = None;
        for (v, l) in options {
            if widgets::menu_check(ui, *value == *v, l).clicked() {
                picked = Some(*v);
            }
        }
        picked
    });
    match picked {
        Some(Some(v)) if v != *value => {
            *value = v;
            true
        }
        _ => false,
    }
}

/// Вкладки окна настроек по утверждённому макету (12.12): три равные области
/// на всю ширину содержимого; подпись по центру своей области в обоих языках
/// и состояниях — полужирность выбранной геометрию не двигает: горизонтальный
/// центр считается от фактической ширины глифов, вертикаль — от центра области
/// (замер по снимкам всех трёх вкладок: центры и базовая линия совпадают
/// при любом выборе, см. §12 гайдлайна). Индикатор занимает всю выбранную
/// область — зона кнопки и зона индикатора одни и те же.
fn settings_tabs(ui: &mut egui::Ui, p: &Palette, lang: Lang, tab: &mut usize) {
    let labels = [
        text(lang, "Браузеры"),
        text(lang, "Правила"),
        text(lang, "Настройки"),
    ];
    let width = ui.available_width();
    let slot_w = width / 3.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, p.border),
    );
    for (i, label) in labels.iter().enumerate() {
        let slot = egui::Rect::from_min_size(
            egui::pos2(rect.left() + slot_w * i as f32, rect.top()),
            Vec2::new(slot_w, 28.0),
        );
        let resp = ui.interact(
            slot,
            ui.make_persistent_id(("switcheroo-settings-tab", i)),
            Sense::click(),
        );
        if resp.clicked() {
            *tab = i;
        }
        let selected = *tab == i;
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, *label)
        });
        let mut color = if selected { p.text } else { p.weak };
        if resp.hovered() && !selected {
            color = p.text;
        }
        let font = if selected {
            anvil_ui::semibold(14.0)
        } else {
            FontId::proportional(14.0)
        };
        let galley = ui.painter().layout_no_wrap(label.to_string(), font, color);
        ui.painter().galley(
            egui::pos2(
                slot.center().x - galley.size().x / 2.0,
                slot.center().y - galley.size().y / 2.0,
            ),
            galley,
            color,
        );
        widgets::focus_ring(ui, slot, &resp, 6);
        resp.on_hover_cursor(CursorIcon::PointingHand);
        if selected {
            let bar = egui::Rect::from_min_max(
                egui::pos2(slot.left(), rect.bottom() - 3.0),
                egui::pos2(slot.right(), rect.bottom()),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(1), p.accent);
        }
    }
}

/// Кадр диалогов — та же спокойная поверхность, что у picker и групп вкладок:
/// заливка `card`, кромка `surface_border`, радиус карточки, отступ 14 со всех
/// сторон (заголовок — пояснение — группа полей — единый футер кнопок).
fn modal_frame(ctx: &egui::Context) -> egui::Frame {
    let p = Palette::of_ctx(ctx);
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, crate::switcheroo_ui::surface_border(&p)))
        .corner_radius(anvil_ui::theme::radius::CARD)
        .shadow(ctx.global_style().visuals.window_shadow)
        .inner_margin(Margin::same(14))
}

/// Высота прокручиваемой группы полей диалога: на обычной высоте окна —
/// замерная `desired`, на минимальной (300) диалог укладывается в окно —
/// шапка и закреплённый футер остаются на месте, поля прокручиваются.
/// `outside` — всё вне прокрутки (шапка, пояснение, закреплённые строки,
/// футер и поля кадра), минимум 56 px на саму прокрутку. `viewport_h` —
/// высота окна, снятая ДО `Modal` (внутри модалки `content_rect` уже
/// ограничен её собственной прокруткой и сжимается кадр за кадром).
fn dialog_scroll_h(viewport_h: f32, desired: f32, outside: f32) -> f32 {
    // 6 px запаса над и под диалогом, чтобы кромка не касалась краёв окна.
    let avail = viewport_h - 12.0 - outside;
    desired.min(avail).max(56.0)
}

/// Поле ввода паттерном набора (`search_field`): рамка `field`, в фокусе — акцент.
fn text_field(
    ui: &mut egui::Ui,
    seed: &str,
    value: &mut String,
    mono: bool,
    error: bool,
    hint: &str,
) -> egui::Response {
    let p = Palette::of(ui);
    let id = ui.make_persistent_id(seed);
    let focused = ui.memory(|m| m.has_focus(id));
    let border = if error {
        p.danger
    } else if focused {
        p.accent
    } else {
        p.border
    };
    let mut edit = TextEdit::singleline(value)
        .id(id)
        .margin(Margin::ZERO)
        .frame(egui::Frame::NONE)
        .desired_width(ui.available_width())
        .hint_text(RichText::new(hint.to_string()).color(p.faint));
    if mono {
        edit = edit.font(FontId::monospace(13.0));
    }
    egui::Frame::new()
        .fill(p.field)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(anvil_ui::theme::radius::CONTROL)
        .inner_margin(Margin {
            left: 8,
            right: 8,
            top: 3,
            bottom: 3,
        })
        .show(ui, |ui| ui.add(edit))
        .inner
}

fn error_line(ui: &mut egui::Ui, p: &Palette, message: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        anvil_ui::icons::paint(ui.painter(), rect, Icon::Warning, p.danger);
        ui.add_space(5.0);
        ui.label(RichText::new(message).size(13.0).color(p.danger));
    });
}

/// Неблокирующее предупреждение поля (например, путь не найден): тот же вид,
/// но тоном warning — сохранение оно не запрещает.
fn warning_line(ui: &mut egui::Ui, p: &Palette, message: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        anvil_ui::icons::paint(ui.painter(), rect, Icon::Warning, p.warning);
        ui.add_space(5.0);
        ui.label(RichText::new(message).size(13.0).color(p.warning));
    });
}

/// Ряд кнопок диалога: главная справа, «Отмена» левее (паттерн `widgets::confirm`).
fn dialog_buttons(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    primary_label: &str,
    primary_enabled: bool,
    primary_kind: widgets::Kind,
) -> (bool, bool) {
    let mut primary = false;
    let mut cancel = false;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_enabled_ui(primary_enabled, |ui| {
            if widgets::button(ui, primary_kind, None, primary_label).clicked() {
                primary = true;
            }
        });
        if widgets::button(
            ui,
            widgets::Kind::Secondary,
            None,
            anvil_ui::lang::tr(ctx, "Отмена"),
        )
        .clicked()
        {
            cancel = true;
        }
    });
    (primary, cancel)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowserEditorError {
    EmptyCommand,
    Duplicate,
}

impl BrowserEditor {
    fn validate(&self, app: &SettingsApp) -> Option<BrowserEditorError> {
        let command = self.command.trim();
        // Пуст после разбора (в т.ч. голые кавычки) — та же ошибка, что пустое поле.
        if split_custom_command(command).0.trim().is_empty() {
            return Some(BrowserEditorError::EmptyCommand);
        }
        // Дубль — по раскрытому exe: кавычки и %VAR% ту же запись не прячут.
        let norm = crate::config::custom_norm(command);
        let self_norm = self.editing.as_deref();
        // Строки окна уже содержат найденные и свои записи (включая скрытые).
        let dup = app
            .rows
            .iter()
            .any(|r| normalize_exe(&r.browser.exe) == norm && Some(norm.as_str()) != self_norm);
        if dup {
            return Some(BrowserEditorError::Duplicate);
        }
        None
    }
}

impl SettingsApp {
    fn browser_editor_dialog(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(mut editor) = self.browser_editor.take() else {
            return;
        };
        let error = editor.validate(self);
        // Неблокирующая проверка пути: отсутствует — предупреждение под полем,
        // главную кнопку оно не отключает (путь может появиться позже).
        let path_missing = error.is_none() && !crate::config::command_path_exists(&editor.command);
        let title = if editor.editing.is_some() {
            text(self.lang, "Изменить браузер").to_string()
        } else {
            text(self.lang, "Добавить браузер…").to_string()
        };
        let mut open = true;
        let mut save = false;
        let mut browse_clicked = false;
        let viewport_h = ctx.content_rect().height();
        let modal = Modal::new(egui::Id::new("switcheroo-browser-editor"))
            .frame(modal_frame(ctx))
            .backdrop_color(egui::Color32::from_black_alpha(if p.dark {
                150
            } else {
                90
            }))
            .show(ctx, |ui| {
                ui.set_width(DIALOG_CONTENT_W);
                // Межвиджетный вертикальный спейсинг обнулён: все зазоры диалога —
                // явные `add_space` выше, иначе расчёт высоты прокрутки врёт.
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&title)
                            .font(anvil_ui::semibold(17.0))
                            .color(p.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Close, anvil_ui::lang::tr(ctx, "Закрыть"))
                            .clicked()
                        {
                            open = false;
                        }
                    });
                });
                ui.add_space(8.0);
                // Группа полей прокручивается между шапкой и закреплёнными
                // пояснением/футером: на минимальной высоте окна диалог
                // укладывается в окно, кнопки остаются на месте.
                let note_text = text(
                    self.lang,
                    "%1 подставит ссылку; без него ссылка добавится последним аргументом.",
                );
                let note_h = ui
                    .painter()
                    .layout(
                        note_text.to_string(),
                        FontId::proportional(13.0),
                        p.weak,
                        DIALOG_CONTENT_W,
                    )
                    .size()
                    .y;
                let outside = 30.0 + 8.0 + 4.0 + note_h + 8.0 + 12.0 + 30.0 + 28.0;
                // Желаемая высота — замер контента полей без межвиджетного
                // спейсинга (обнулён выше): ниже поле «Аргументы» клиппилось.
                let scroll_h = dialog_scroll_h(viewport_h, 204.0, outside);
                egui::ScrollArea::vertical()
                    .max_height(scroll_h)
                    .min_scrolled_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(text(self.lang, "Имя")).color(p.text));
                        ui.add_space(4.0);
                        text_field(ui, "sw-editor-name", &mut editor.name, false, false, "");
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(text(self.lang, "Команда")).color(p.text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::button(
                                    ui,
                                    widgets::Kind::Secondary,
                                    None,
                                    text(self.lang, "Обзор…"),
                                )
                                .clicked()
                                {
                                    browse_clicked = true;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        text_field(
                            ui,
                            "sw-editor-command",
                            &mut editor.command,
                            true,
                            error.is_some(),
                            r"C:\Tools\browser.exe",
                        );
                        match error {
                            Some(BrowserEditorError::EmptyCommand) => {
                                ui.add_space(4.0);
                                error_line(ui, p, text(self.lang, "Укажите команду"));
                            }
                            Some(BrowserEditorError::Duplicate) => {
                                ui.add_space(4.0);
                                error_line(ui, p, text(self.lang, "Такая запись уже есть"));
                            }
                            None if path_missing => {
                                ui.add_space(4.0);
                                warning_line(ui, p, text(self.lang, "Путь не найден"));
                            }
                            None => {
                                ui.add_space(4.0);
                                let _ =
                                    ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                            }
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(text(self.lang, "Аргументы")).color(p.text));
                        ui.add_space(4.0);
                        text_field(
                            ui,
                            "sw-editor-args",
                            &mut editor.args,
                            true,
                            false,
                            "--single-argument %1",
                        );
                        ui.add_space(4.0);
                    });
                ui.add_space(4.0);
                widgets::note(ui, note_text);
                ui.add_space(12.0);
                let (primary, cancel) = dialog_buttons(
                    ui,
                    ctx,
                    text(
                        self.lang,
                        if editor.editing.is_some() {
                            "Сохранить"
                        } else {
                            "Добавить"
                        },
                    ),
                    error.is_none(),
                    widgets::Kind::Primary,
                );
                if primary {
                    save = true;
                    open = false;
                }
                if cancel {
                    open = false;
                }
            });
        if modal.should_close() {
            open = false;
        }
        if browse_clicked && self.shots.is_none() {
            // Нативный диалог — после кадра редактора; отмена возвращает None
            // и все поля остаются как были.
            if let Some(picked) =
                crate::browsers::pick_executable(text(self.lang, "Обзор…"), &editor.command)
            {
                editor.command = picked;
            }
        }
        if save {
            // Кавычки сняты, %VAR% сохранены как введены; хвостовые аргументы
            // из строки команды (если вставили целиком) идут перед полем
            // «Аргументы», прежние команды без хвоста не меняются.
            let (exe_part, mut args) = split_custom_command(&editor.command);
            args.extend(tokenize(editor.args.trim()));
            let entry = CustomEntry {
                name: editor.name.trim().to_string(),
                command: exe_part.trim().to_string(),
                args,
            };
            match &editor.editing {
                Some(norm) => {
                    if let Some(slot) = self
                        .config
                        .custom
                        .iter_mut()
                        .find(|c| crate::config::custom_norm(&c.command) == *norm)
                    {
                        *slot = entry;
                    }
                }
                None => self.config.custom.push(entry),
            }
            self.rebuild_rows();
            self.record_and_save_order();
        } else if open {
            self.browser_editor = Some(editor);
        }
    }

    fn rule_editor_dialog(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(mut editor) = self.rule_editor.take() else {
            return;
        };
        let options: Vec<(usize, String)> = {
            let mut v = vec![(0usize, text(self.lang, "Выберите браузер").to_string())];
            for (i, row) in self.rows.iter().enumerate() {
                v.push((i + 1, row.browser.name.clone()));
            }
            v
        };
        let option_refs: Vec<(usize, &str)> =
            options.iter().map(|(i, s)| (*i, s.as_str())).collect();
        let parsed = classify(&editor.pattern);
        let no_browser = editor.choice == 0;
        // Цель и этап редактора: протокол — отдельный вид цели (пресеты и
        // свой префикс полем ниже); этап активен не при «Не открывать».
        // Браузер обязателен при браузерной цели и при «Не открывать»
        // (протокол там сохранением снимается, см. `editor_rule_stage`).
        let protocol_mode = editor.target_kind > 0;
        let protocol_valid = !protocol_mode
            || crate::url_rewrite::validate_protocol_prefix(&editor.protocol_custom).is_ok();
        let stage_active = editor.action != crate::rules::RuleAction::DoNothing
            && (protocol_mode
                || !editor.rewrite_find.is_empty()
                || !editor.rewrite_replace.is_empty());
        let rewrite_problem = stage_active
            && ((!editor.rewrite_find.is_empty()
                && crate::url_rewrite::validate_rewrite(&crate::url_rewrite::Rewrite {
                    find: editor.rewrite_find.clone(),
                    replace: editor.rewrite_replace.clone(),
                })
                .is_err())
                || (editor.rewrite_find.is_empty() && !editor.rewrite_replace.is_empty()));
        let save_problem: Option<&str> = if (editor.target_kind == 0
            || editor.action == crate::rules::RuleAction::DoNothing)
            && no_browser
        {
            Some("Укажите браузер")
        } else if protocol_mode && !protocol_valid {
            Some("Некорректный протокол")
        } else if rewrite_problem {
            Some("Некорректная замена")
        } else {
            None
        };
        let target_options: Vec<(usize, String)> = {
            let mut v = vec![(0usize, text(self.lang, "Браузер").to_string())];
            for (i, preset) in crate::url_rewrite::PROTOCOL_PRESETS.iter().enumerate() {
                v.push((i + 1, preset.name.to_string()));
            }
            v.push((
                crate::url_rewrite::PROTOCOL_PRESETS.len() + 1,
                text(self.lang, "Свой протокол…").to_string(),
            ));
            v
        };
        let target_option_refs: Vec<(usize, &str)> = target_options
            .iter()
            .map(|(i, s)| (*i, s.as_str()))
            .collect();
        let selected_norm = if editor.choice > 0 {
            self.rows
                .get(editor.choice - 1)
                .map(|r| normalize_exe(&r.browser.exe))
                .unwrap_or_default()
        } else {
            String::new()
        };
        if editor.last_browser != selected_norm {
            editor.profile_choice = 0;
            editor.container_choice = 0;
            editor.last_browser = selected_norm.clone();
        }
        let disc = self.discovered.get(&selected_norm).cloned();
        // Окно приложения — только известные поддерживаемые Chromium-браузеры
        // (свои записи исключены той же проверкой, что запуск: гейт в
        // `profiles::app_window_supported`). Выбор сохранён за кадром до
        // селектов ниже — как сброс профиля при смене браузера выше.
        let app_supported = if editor.choice > 0 {
            self.rows.get(editor.choice - 1).is_some_and(|row| {
                crate::profiles::app_window_supported(&row.browser.exe, row.custom)
            })
        } else {
            false
        };
        let profile_options: Vec<(usize, String)> = {
            let mut v = vec![(0usize, text(self.lang, "По умолчанию").to_string())];
            if let Some(d) = &disc {
                for (i, profile) in d.profiles.iter().enumerate() {
                    v.push((i + 1, profile.name.clone()));
                }
            }
            v
        };
        let profile_option_refs: Vec<(usize, &str)> = profile_options
            .iter()
            .map(|(i, s)| (*i, s.as_str()))
            .collect();
        if editor.profile_choice >= profile_options.len() {
            editor.profile_choice = 0;
        }
        let container_profile_id: Option<String> = if editor.profile_choice > 0 {
            disc.as_ref()
                .and_then(|d| d.profiles.get(editor.profile_choice - 1))
                .map(|pr| pr.id.clone())
        } else {
            disc.as_ref().and_then(|d| d.single_profile.clone())
        };
        let container_options: Vec<(usize, String)> = {
            let mut v = vec![(0usize, text(self.lang, "По умолчанию").to_string())];
            if let (Some(d), Some(pid)) = (&disc, &container_profile_id) {
                for (i, cont) in d.containers_of(pid).iter().enumerate() {
                    v.push((i + 1, cont.name.clone()));
                }
            }
            v
        };
        let container_option_refs: Vec<(usize, &str)> = container_options
            .iter()
            .map(|(i, s)| (*i, s.as_str()))
            .collect();
        if editor.container_choice >= container_options.len() {
            editor.container_choice = 0;
        }
        // Нормализованный дубль: тот же разобранный шаблон и профиль у
        // другого правила (себя при редактировании не считаем) — как
        // проверка в редакторе браузера, но семантическая по шаблону.
        let candidate_profile =
            if protocol_mode && editor.action != crate::rules::RuleAction::DoNothing {
                None
            } else {
                rule_editor_profile_ref(
                    disc.as_ref(),
                    container_profile_id.as_deref(),
                    editor.profile_choice,
                    editor.container_choice,
                )
            };
        // Источник — третья ось идентичности правила: тот же шаблон с другим
        // источником дублем не считается и сосуществует (приоритет — у
        // совпавшего условия при равном шаблоне, см. rules).
        let candidate_source = crate::source_app::clean_source_exe(&editor.source_exe);
        let duplicate = parsed.as_ref().ok().is_some_and(|pattern| {
            crate::rules::find_duplicate_rule(
                &self.config.rules,
                editor.editing,
                pattern,
                candidate_profile.as_ref(),
                candidate_source.as_deref(),
            )
            .is_some()
        });
        let title = if editor.editing.is_some() {
            text(self.lang, "Изменить правило").to_string()
        } else {
            text(self.lang, "Добавить правило…").to_string()
        };
        // Высота группы полей по фактически видимым строкам — замер контента
        // пустого редактора без межвиджетного спейсинга (обнулён в диалоге):
        // шаблон с подсказкой/ошибкой, источник (зазор 8 + строка подписи с
        // кнопкой 30 + поле 26 + подсказка 17 + зазоры ≈ 98; снимок редактора
        // на высоте 420 держит сегмент «Действие» целиком: запас снаружи
        // диалога ниже 130 — фактические шапка/ошибка/кнопки ≈118, при меньшей
        // высоте окна прокрутка группы полей сохраняется), браузер, действие;
        // строки профиля и контейнера добавляют по 44 (зазор 8 + строка 36).
        let rule_content_h = 182.0
            + 98.0
            // Переключатель окна приложения с заметкой под действием:
            // зазор 8 + строка переключателя + зазор 4 + заметка в две строки.
            + 70.0
            // Этап после правила: подпись + «Найти» + «На что заменить» +
            // заметка в три строки + живой тест (подпись, поле, результат);
            // замер по снимкам сцены редактора (420/мин. высота, прокрутка
            // до конца кадра — секция целиком, ничего не обрезано).
            + 285.0
            + if protocol_mode { 52.0 } else { 0.0 }
            + if profile_options.len() > 1 { 44.0 } else { 0.0 }
            + if container_options.len() > 1 {
                44.0
            } else {
                0.0
            };
        let rule_scroll_h = dialog_scroll_h(ctx.content_rect().height(), rule_content_h, 118.0);
        // Снимки редактора с прокруткой (`--scroll-frac`/`--scroll-bottom`):
        // та же доля, что у тела вкладки, — только кадры снимков, живой вид
        // прокрутку не трогает.
        let shot_dialog_offset = self
            .shots
            .as_ref()
            .and_then(|shots| shots.queue.front())
            .map_or(0.0, |item| {
                item.scroll_frac * (rule_content_h - rule_scroll_h).max(0.0)
            });
        let mut open = true;
        let mut save = false;
        let mut browse_source_clicked = false;
        let modal = Modal::new(egui::Id::new("switcheroo-rule-editor"))
            .frame(modal_frame(ctx))
            .backdrop_color(egui::Color32::from_black_alpha(if p.dark {
                150
            } else {
                90
            }))
            .show(ctx, |ui| {
                ui.set_width(DIALOG_CONTENT_W);
                // Межвиджетный вертикальный спейсинг обнулён (см. редактор браузера).
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&title)
                            .font(anvil_ui::semibold(17.0))
                            .color(p.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Close, anvil_ui::lang::tr(ctx, "Закрыть"))
                            .clicked()
                        {
                            open = false;
                        }
                    });
                });
                ui.add_space(8.0);
                // Одна группа полей между шапкой и закреплённым футером —
                // как в редакторе браузера: шаблон, выборы и действие едут
                // в одной прокрутке; на минимальной высоте окна диалог
                // укладывается в окно (высота — `dialog_scroll_h`).
                let mut rule_scroll = egui::ScrollArea::vertical()
                    .max_height(rule_scroll_h)
                    .min_scrolled_height(rule_scroll_h)
                    .auto_shrink([false, false]);
                if shot_dialog_offset > 0.0 {
                    rule_scroll = rule_scroll.vertical_scroll_offset(shot_dialog_offset);
                }
                rule_scroll.show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(text(self.lang, "Шаблон")).color(p.text));
                        ui.add_space(4.0);
                        let pattern_err = parsed.is_err() || duplicate;
                        text_field(
                            ui,
                            "sw-rule-pattern",
                            &mut editor.pattern,
                            true,
                            pattern_err,
                            "youtube.com",
                        );
                        ui.add_space(4.0);
                        match &parsed {
                            Err(PatternError::Empty) => {
                                error_line(ui, p, text(self.lang, "Укажите шаблон"))
                            }
                            Err(PatternError::Invalid) => {
                                error_line(ui, p, text(self.lang, "Некорректный шаблон"))
                            }
                            Ok(_) if duplicate => {
                                error_line(ui, p, text(self.lang, "Такая запись уже есть"))
                            }
                            Ok(pattern) => {
                                // Подсказка по хосту плюс заданные порт и путь:
                                // «Только этот хост · порт 3000 · путь /docs/*».
                                let mut label = match pattern_hint(pattern) {
                                    Hint::ExactHost => {
                                        text(self.lang, "Только этот хост").to_string()
                                    }
                                    Hint::DomainAllSubdomains => {
                                        text(self.lang, "Домен и все поддомены").to_string()
                                    }
                                    Hint::Zone(suffix) => {
                                        fill1(text(self.lang, "Любой хост в зоне .{}"), &suffix)
                                    }
                                    Hint::MaskHost => text(self.lang, "Маска хоста").to_string(),
                                };
                                if let Some(port) = pattern.port() {
                                    label.push_str(&format!(
                                        " · {}",
                                        fill1(text(self.lang, "порт {}"), port)
                                    ));
                                }
                                if let Some(path) = pattern.path() {
                                    label.push_str(&format!(
                                        " · {}",
                                        fill1(text(self.lang, "путь {}"), path)
                                    ));
                                }
                                widgets::note(ui, &label);
                            }
                        }
                        ui.add_space(8.0);
                        // Условие по исходному приложению: пусто — любое;
                        // путь или только имя файла — только из него. Выбор
                        // файла — та же нативная кнопка «Обзор…», что у команды
                        // своей записи; ввод текстом равноправен.
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(text(self.lang, "Приложение-источник")).color(p.text),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if widgets::button(
                                    ui,
                                    widgets::Kind::Secondary,
                                    None,
                                    text(self.lang, "Обзор…"),
                                )
                                .clicked()
                                {
                                    browse_source_clicked = true;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        text_field(
                            ui,
                            "sw-rule-source",
                            &mut editor.source_exe,
                            true,
                            false,
                            r"C:\Tools\app.exe",
                        );
                        ui.add_space(4.0);
                        match crate::source_app::clean_source_exe(&editor.source_exe) {
                            None => {
                                widgets::note(ui, text(self.lang, "Любое приложение"));
                            }
                            Some(source) => {
                                let file = source.rsplit('\\').next().unwrap_or(source.as_str());
                                widgets::note(
                                    ui,
                                    fill1(text(self.lang, "Только из приложения {}"), file),
                                );
                            }
                        }
                        ui.add_space(8.0);
                        // Цель правила: браузер (как раньше) или приложение
                        // по протоколу отдельным видом цели. Выбор пресета
                        // заполняет префикс, предлагаемую замену и пример
                        // живого теста — всё остаётся правимым полями ниже.
                        anvil_ui::chrome::setting_row(ui, text(self.lang, "Цель"), |ui| {
                                let sel_resp = widgets::select(
                                    ui,
                                    &mut editor.target_kind,
                                    &target_option_refs,
                                    210.0,
                                );
                                if sel_resp.changed()
                                    && editor.target_kind != editor.last_target_kind
                                {
                                    editor.last_target_kind = editor.target_kind;
                                    if let Some(preset) =
                                        crate::url_rewrite::PROTOCOL_PRESETS
                                            .get(editor.target_kind.wrapping_sub(1))
                                            .filter(|_| editor.target_kind > 0)
                                    {
                                        editor.protocol_custom = preset.prefix.to_string();
                                        editor.rewrite_find = preset.find.to_string();
                                        editor.rewrite_replace = preset.replace.to_string();
                                        editor.rewrite_test = preset.example.to_string();
                                    }
                                }
                            },
                        );
                        if protocol_mode {
                            ui.add_space(4.0);
                            text_field(
                                ui,
                                "sw-rule-protocol",
                                &mut editor.protocol_custom,
                                true,
                                !protocol_valid,
                                "spotify:",
                            );
                            ui.add_space(4.0);
                            if protocol_valid {
                                widgets::note(
                                    ui,
                                    fill1(
                                        text(self.lang, "Приложение по протоколу: {}"),
                                        &editor.protocol_custom,
                                    ),
                                );
                            } else {
                                error_line(ui, p, text(self.lang, "Некорректный протокол"));
                            }
                        } else {
                            anvil_ui::chrome::setting_row(ui, text(self.lang, "Браузер"), |ui| {
                                let sel_resp =
                                    widgets::select(ui, &mut editor.choice, &option_refs, 210.0);
                                let _ = sel_resp.changed();
                                if no_browser {
                                    ui.painter().rect(
                                        sel_resp.rect,
                                        anvil_ui::theme::radius::CONTROL,
                                        egui::Color32::TRANSPARENT,
                                        Stroke::new(1.0, p.danger),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                            });
                            if profile_options.len() > 1 {
                                anvil_ui::chrome::setting_row(
                                    ui,
                                    text(self.lang, "Профиль"),
                                    |ui| {
                                        let _ = widgets::select(
                                            ui,
                                            &mut editor.profile_choice,
                                            &profile_option_refs,
                                            210.0,
                                        )
                                        .changed();
                                    },
                                );
                            }
                            if container_options.len() > 1 {
                                anvil_ui::chrome::setting_row(
                                    ui,
                                    text(self.lang, "Контейнер"),
                                    |ui| {
                                        let _ = widgets::select(
                                            ui,
                                            &mut editor.container_choice,
                                            &container_option_refs,
                                            210.0,
                                        )
                                        .changed();
                                    },
                                );
                            }
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(text(self.lang, "Действие")).color(p.text));
                        ui.add_space(4.0);
                        let _ = widgets::segmented_full(
                            ui,
                            &mut editor.action,
                            &[
                                (
                                    crate::rules::RuleAction::Open,
                                    None,
                                    text(self.lang, "Открыть сразу"),
                                ),
                                (
                                    crate::rules::RuleAction::ShowPicker,
                                    None,
                                    text(self.lang, "Показать выбор"),
                                ),
                                (
                                    crate::rules::RuleAction::DoNothing,
                                    None,
                                    text(self.lang, "Не открывать"),
                                ),
                            ],
                        );
                        ui.add_space(8.0);
                        // Окно приложения — режим запуска цели, не действие:
                        // доступно только известным поддерживаемым браузерам
                        // и не при «Не открывать»; иначе переключатель выключен
                        // и флаг при сохранении сбрасывается тем же условием.
                        let app_ok = app_supported
                            && !protocol_mode
                            && editor.action != crate::rules::RuleAction::DoNothing;
                        if !app_ok {
                            editor.app_window = false;
                        }
                        ui.add_enabled_ui(app_ok, |ui| {
                            widgets::switch(
                                ui,
                                &mut editor.app_window,
                                text(self.lang, "Открывать отдельным окном приложения"),
                            );
                        });
                        ui.add_space(4.0);
                        widgets::note(
                            ui,
                            text(
                                self.lang,
                                "Без панелей браузера (--app=ссылка); профиль сохраняется. Только для Chrome, Chromium, Brave, Vivaldi и Edge.",
                            ),
                        );
                        // Этап после правила: замена применяется ровно один
                        // раз к уже выбранному правилом адресу; при
                        // «Не открывать» секция выключена и при сохранении
                        // этап снимается (`editor_rule_stage`). Живой тест —
                        // тот же расчёт, что запуск.
                        ui.add_space(8.0);
                        let stage_ok =
                            editor.action != crate::rules::RuleAction::DoNothing;
                        ui.add_enabled_ui(stage_ok, |ui| {
                            ui.label(RichText::new(
                                text(self.lang, "Замена адреса после правила"),
                            )
                            .color(p.text));
                            ui.add_space(4.0);
                            ui.label(RichText::new(text(self.lang, "Найти")).color(p.text));
                            ui.add_space(4.0);
                            text_field(
                                ui,
                                "sw-rule-rewrite-find",
                                &mut editor.rewrite_find,
                                true,
                                false,
                                "https://example.com/old",
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(text(self.lang, "На что заменить")).color(p.text),
                            );
                            ui.add_space(4.0);
                            text_field(
                                ui,
                                "sw-rule-rewrite-replace",
                                &mut editor.rewrite_replace,
                                true,
                                false,
                                "https://example.com/new",
                            );
                            ui.add_space(4.0);
                            widgets::note(
                                ui,
                                text(
                                    self.lang,
                                    "Буквальная замена по всему адресу после выбора правила; регулярные выражения недоступны: нет разрешённой зависимости.",
                                ),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(text(self.lang, "Проверка замены")).color(p.text),
                            );
                            ui.add_space(4.0);
                            text_field(
                                ui,
                                "sw-rule-rewrite-test",
                                &mut editor.rewrite_test,
                                true,
                                false,
                                "https://example.com/old",
                            );
                            ui.add_space(4.0);
                            let preview = editor_stage_preview(
                                &editor.rewrite_test,
                                editor.action,
                                protocol_mode.then_some(editor.protocol_custom.as_str()),
                                &editor.rewrite_find,
                                &editor.rewrite_replace,
                            );
                            match preview {
                                StagePreview::Off => {
                                    let _ = ui.allocate_exact_size(
                                        Vec2::new(1.0, 17.0),
                                        Sense::hover(),
                                    );
                                }
                                StagePreview::Ready(url) => {
                                    widgets::note(
                                        ui,
                                        fill1(text(self.lang, "Результат: {}"), &url),
                                    );
                                }
                                StagePreview::NotFound => {
                                    error_line(
                                        ui,
                                        p,
                                        &fill1(
                                            text(self.lang, "«{}» не найдено в адресе"),
                                            &editor.rewrite_find,
                                        ),
                                    );
                                }
                                StagePreview::Invalid(reason) => {
                                    error_line(
                                        ui,
                                        p,
                                        &fill1(
                                            text(self.lang, "Замена не сработала: {}"),
                                            &stage_error_label(self.lang, reason),
                                        ),
                                    );
                                }
                            }
                        });
                    });
                // Ошибка выбора цели/этапа закреплена под прокруткой: видна без скролла.
                ui.add_space(4.0);
                if let Some(problem) = save_problem {
                    error_line(ui, p, text(self.lang, problem));
                } else {
                    let _ = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                }
                ui.add_space(12.0);
                let enabled = parsed.is_ok() && save_problem.is_none() && !duplicate;
                let (primary, cancel) = dialog_buttons(
                    ui,
                    ctx,
                    text(
                        self.lang,
                        if editor.editing.is_some() {
                            "Сохранить"
                        } else {
                            "Добавить"
                        },
                    ),
                    enabled,
                    widgets::Kind::Primary,
                );
                if primary {
                    save = true;
                    open = false;
                }
                if cancel {
                    open = false;
                }
            });
        if modal.should_close() {
            open = false;
        }
        if browse_source_clicked && self.shots.is_none() {
            // Нативный диалог — после кадра редактора; отмена оставляет поле.
            if let Some(picked) =
                crate::browsers::pick_executable(text(self.lang, "Обзор…"), &editor.source_exe)
            {
                editor.source_exe = picked;
            }
        }
        if save {
            let browser_target =
                editor.target_kind == 0 || editor.action == crate::rules::RuleAction::DoNothing;
            let row = if browser_target && editor.choice > 0 {
                self.rows.get(editor.choice - 1)
            } else {
                None
            };
            // Диалог сохранение при пустой браузерной цели не предлагает;
            // протокольная цель строки браузера не требует вовсе.
            if !browser_target || row.is_some() {
                let (protocol, rewrite) = editor_rule_stage(
                    editor.action,
                    (editor.target_kind > 0).then_some(editor.protocol_custom.as_str()),
                    &editor.rewrite_find,
                    &editor.rewrite_replace,
                );
                let action = editor_rule_action(editor.action, protocol.is_some());
                let (target, profile_ref, app_window) = match row {
                    Some(row) => (
                        normalize_exe(&row.browser.exe),
                        rule_editor_profile_ref(
                            disc.as_ref(),
                            container_profile_id.as_deref(),
                            editor.profile_choice,
                            editor.container_choice,
                        ),
                        rule_editor_app_window(
                            editor.app_window,
                            editor.action,
                            crate::profiles::app_window_supported(&row.browser.exe, row.custom),
                        ),
                    ),
                    None => (String::new(), None, false),
                };
                let rule = Rule {
                    pattern: normalize_pattern_text(&editor.pattern),
                    target,
                    enabled: match editor.editing {
                        Some(i) => self.config.rules.get(i).is_none_or(|r| r.enabled),
                        None => true,
                    },
                    profile: profile_ref,
                    action,
                    source_exe: crate::source_app::clean_source_exe(&editor.source_exe),
                    app_window,
                    rewrite,
                    protocol,
                };
                match editor.editing {
                    Some(i) => {
                        if let Some(slot) = self.config.rules.get_mut(i) {
                            *slot = rule;
                        }
                    }
                    None => self.config.rules.push(rule),
                }
                self.save();
            }
        } else if open {
            self.rule_editor = Some(editor);
        }
    }

    /// Подтверждение удаления: макет кита сужен под окно 440 вместо фиксированных 420 контента.
    fn delete_dialog(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(kind) = &self.delete_confirm else {
            return;
        };
        let heading = match kind {
            DeleteKind::Browser { name, .. } => {
                fill1(text(self.lang, "Удалить браузер «{}»?"), name)
            }
            DeleteKind::Rule { pattern, .. } => {
                fill1(text(self.lang, "Удалить правило «{}»?"), pattern)
            }
            DeleteKind::FileRule { folder, .. } => {
                fill1(text(self.lang, "Удалить правило «{}»?"), folder)
            }
        };
        let mut open = true;
        let mut confirmed = false;
        let modal = Modal::new(egui::Id::new("switcheroo-delete-confirm"))
            .frame(modal_frame(ctx))
            .backdrop_color(egui::Color32::from_black_alpha(if p.dark {
                150
            } else {
                90
            }))
            .show(ctx, |ui| {
                ui.set_width(DIALOG_CONTENT_W);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(&heading)
                        .font(anvil_ui::semibold(17.0))
                        .color(p.text),
                );
                ui.add_space(8.0);
                match kind {
                    DeleteKind::Browser { exe, custom, .. } => {
                        widgets::mono(ui, exe, Some(p.text));
                        ui.add_space(4.0);
                        widgets::note(
                            ui,
                            text(
                                self.lang,
                                if *custom {
                                    "Запись будет удалена из списка. Найденные браузеры не затрагиваются."
                                } else {
                                    "Браузер будет скрыт из списка до обновления списка."
                                },
                            ),
                        );
                    }
                    DeleteKind::Rule { .. } => {
                        widgets::note(
                            ui,
                            text(self.lang, "Правило перестанет открывать сайт сразу в браузере."),
                        );
                    }
                    DeleteKind::FileRule { .. } => {
                        widgets::note(
                            ui,
                            text(
                                self.lang,
                                "Правило перестанет открывать файлы из этой папки сразу в браузере.",
                            ),
                        );
                    }
                }
                ui.add_space(12.0);
                let (primary, cancel) = dialog_buttons(
                    ui,
                    ctx,
                    text(self.lang, "Удалить"),
                    true,
                    widgets::Kind::Danger,
                );
                if primary {
                    confirmed = true;
                    open = false;
                }
                if cancel {
                    open = false;
                }
            });
        if modal.should_close() {
            open = false;
        }
        if confirmed {
            match self.delete_confirm.take() {
                Some(DeleteKind::Browser { norm, custom, .. }) => {
                    if custom {
                        self.config
                            .custom
                            .retain(|c| crate::config::custom_norm(&c.command) != norm);
                    } else if !self.config.is_removed(&norm) {
                        self.config.removed.push(norm.clone());
                    }
                    self.config.set_hidden(&norm, false);
                    self.config.profiles.retain(|pr| pr.browser != norm);
                    self.rebuild_rows();
                    self.record_and_save_order();
                }
                Some(DeleteKind::Rule { index, .. }) if index < self.config.rules.len() => {
                    self.config.rules.remove(index);
                    self.save();
                }
                Some(DeleteKind::FileRule { index, .. })
                    if index < self.config.file_rules.len() =>
                {
                    self.config.file_rules.remove(index);
                    self.save();
                }
                Some(DeleteKind::Rule { .. }) | Some(DeleteKind::FileRule { .. }) | None => {}
            }
        } else if open {
            // Подтверждение остаётся открытым.
        } else {
            self.delete_confirm = None;
        }
    }

    /// Подтверждение импорта (опасное) и сброса настроек.
    fn data_confirm_dialog(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(kind) = &self.data_confirm else {
            return;
        };
        let (heading, primary_label, import_name) = match kind {
            DataConfirm::Import { path } => (
                text(self.lang, "Импорт настроек?").to_string(),
                text(self.lang, "Импорт").to_string(),
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ),
            DataConfirm::Reset => (
                text(self.lang, "Сбросить настройки?").to_string(),
                text(self.lang, "Сбросить настройки").to_string(),
                String::new(),
            ),
            DataConfirm::ClearJournal => (
                text(self.lang, "Очистить журнал?").to_string(),
                text(self.lang, "Очистить журнал").to_string(),
                String::new(),
            ),
        };
        let is_import = matches!(kind, DataConfirm::Import { .. });
        let is_clear_journal = matches!(kind, DataConfirm::ClearJournal);
        let mut open = true;
        let mut confirmed = false;
        let modal = Modal::new(egui::Id::new("switcheroo-data-confirm"))
            .frame(modal_frame(ctx))
            .backdrop_color(egui::Color32::from_black_alpha(if p.dark {
                150
            } else {
                90
            }))
            .show(ctx, |ui| {
                ui.set_width(DIALOG_CONTENT_W);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(&heading)
                        .font(anvil_ui::semibold(17.0))
                        .color(p.text),
                );
                ui.add_space(8.0);
                if is_import {
                    widgets::note(
                        ui,
                        fill1(
                            text(
                                self.lang,
                                "Текущие настройки будут заменены резервной копией {}",
                            ),
                            &import_name,
                        ),
                    );
                } else if is_clear_journal {
                    widgets::note(
                        ui,
                        text(
                            self.lang,
                            "Записи будут удалены из файла журнала; сами браузеры и запуски это не меняет.",
                        ),
                    );
                } else {
                    widgets::note(
                        ui,
                        text(
                            self.lang,
                            "Все настройки будут заменены значениями по умолчанию.",
                        ),
                    );
                }
                ui.add_space(12.0);
                let (primary, cancel) =
                    dialog_buttons(ui, ctx, &primary_label, true, widgets::Kind::Danger);
                if primary {
                    confirmed = true;
                    open = false;
                }
                if cancel {
                    open = false;
                }
            });
        if modal.should_close() {
            open = false;
        }
        if confirmed && matches!(self.data_confirm, Some(DataConfirm::ClearJournal)) {
            self.data_confirm = None;
            if self.shots.is_none() && crate::journal::clear() {
                self.journal_entries.clear();
                self.journal_bytes = 0;
                self.journal_loaded = true;
                self.journal_result = Some(Ok(text(self.lang, "Журнал очищен").to_string()));
            } else {
                self.journal_result = Some(Err(
                    text(self.lang, "Не удалось очистить журнал").to_string()
                ));
            }
        } else if confirmed {
            let active = crate::config::settings_path();
            let outcome: Result<Settings, String> = match (self.data_confirm.take(), &active) {
                (Some(DataConfirm::Import { path }), Some(active)) => {
                    crate::config::import_settings_file(active, &path)
                }
                (Some(DataConfirm::Reset), Some(active)) => {
                    crate::config::reset_settings_file(active)
                }
                _ => Err(text(self.lang, "Путь настроек недоступен").to_string()),
            };
            match outcome {
                Ok(config) => {
                    let imported = is_import;
                    self.apply_reloaded_config(ctx, config);
                    let message = if imported {
                        text(self.lang, "Настройки импортированы")
                    } else {
                        text(self.lang, "Настройки сброшены")
                    };
                    self.exported_path = None;
                    self.data_result = Some(Ok(message.to_string()));
                }
                Err(err) => self.data_result = Some(Err(self.data_error(&err))),
            }
        } else if open {
            // Подтверждение остаётся открытым.
        } else {
            self.data_confirm = None;
        }
    }

    fn about_dialog(&mut self, ctx: &egui::Context, p: &Palette) {
        if !self.about_open {
            return;
        }
        if self.program_icon.is_none() {
            self.program_icon = Some(crate::picker::window_icon_data().map(|data| {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [data.width as usize, data.height as usize],
                    &data.rgba,
                );
                ctx.load_texture(
                    "switcheroo-program-icon",
                    image,
                    egui::TextureOptions::default(),
                )
            }));
        }
        let program_icon = self.program_icon.as_ref().and_then(|o| o.as_ref());
        let mut check_clicked = false;
        let mut open = true;
        let viewport_h = ctx.content_rect().height();
        let modal = Modal::new(egui::Id::new("switcheroo-about"))
            .frame(modal_frame(ctx))
            .backdrop_color(egui::Color32::from_black_alpha(if p.dark {
                150
            } else {
                90
            }))
            .show(ctx, |ui| {
                ui.set_width(DIALOG_CONTENT_W);
                // Содержимое прокручивается только на минимальной высоте окна:
                // на обычной прокрутка сжимается под содержимое (`auto_shrink`),
                // на 300 диалог укладывается в окно вместо обрезки краёв.
                let about_h = dialog_scroll_h(viewport_h, 1000.0, 28.0);
                egui::ScrollArea::vertical()
                    .max_height(about_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(8.0);
                            match program_icon {
                                Some(handle) => {
                                    ui.add(
                                        egui::Image::new(handle)
                                            .fit_to_exact_size(Vec2::splat(56.0)),
                                    );
                                }
                                None => {
                                    anvil_ui::chrome::app_mark(ui, Icon::Window, 56.0);
                                }
                            }
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("Switcheroo")
                                    .font(anvil_ui::semibold(20.0))
                                    .color(p.text),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} {}",
                                    anvil_ui::lang::tr(ctx, "Версия"),
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .size(13.0)
                                .color(p.weak),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(text(
                                    self.lang,
                                    "Выбор браузера для Windows: какой браузер откроет ссылку",
                                ))
                                .color(p.text),
                            );
                            ui.add_space(12.0);
                            // Проверка обновлений тем же путём, что авто-проверка при
                            // открытии настроек; в снимковом запуске сеть не трогаем.
                            ui.add_enabled_ui(self.shots.is_none(), |ui| {
                                if widgets::button(
                                    ui,
                                    widgets::Kind::Secondary,
                                    Some(Icon::Refresh),
                                    anvil_ui::lang::tr(ctx, "Проверить обновления"),
                                )
                                .clicked()
                                {
                                    check_clicked = true;
                                }
                            });
                            // Строка статуса проверки зарезервирована всегда (как
                            // строки ошибок полей): её появление не двигает подпись
                            // «Часть семьи Anvil» под ней.
                            ui.add_space(4.0);
                            match anvil_update::ui::about_status(ctx, &self.updater) {
                                Some(status) => {
                                    widgets::note(ui, &status);
                                }
                                None => {
                                    let _ = ui
                                        .allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                                }
                            }
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(anvil_ui::lang::tr(ctx, "Часть семьи Anvil"))
                                    .size(12.0)
                                    .color(p.faint),
                            );
                        });
                    });
                let _ = &mut open;
            });
        if modal.should_close() {
            self.about_open = false;
        }
        if check_clicked && self.shots.is_none() {
            self.check_started = Some(std::time::Instant::now());
            self.check_logged = false;
            self.updater.check(
                self.config.prerelease,
                self.config.skip_version.as_deref(),
                true,
            );
        }
        // Закрытие — Esc/щелчком мимо (Modal); крестика у макета About кита нет.
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.about_open = false;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn container_rows(
        &self,
        ui: &mut egui::Ui,
        p: &Palette,
        action: &mut Option<RowAction>,
        norm: &str,
        disc: &crate::profiles::Discovered,
        prefs: Option<&crate::config::BrowserProfiles>,
        profile_id: &str,
        indent: f32,
    ) {
        let lang = self.lang;
        let eff_container = crate::profiles::effective_default_container(disc, prefs, profile_id)
            .map(|c| c.id.clone());
        for cont in disc.containers_of(profile_id) {
            let hidden = prefs.is_some_and(|pr| {
                pr.hidden_containers
                    .iter()
                    .any(|(prof, cid)| prof == profile_id && cid == &cont.id)
            });
            let dot = cont
                .color
                .as_deref()
                .and_then(crate::profiles::container_color_hex)
                .map(|(r, g, b)| egui::Color32::from_rgb(r, g, b));
            let is_default = eff_container.as_deref() == Some(cont.id.as_str());
            // Плоская строка внутри сгруппированной карточки: ребёнок профиля выше.
            ui.horizontal(|ui| {
                ui.add_space(indent);
                // Слот 24px у каждой строки контейнера (точка по центру
                // или пусто): имена между строками не прыгают.
                if let Some(color) = dot {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 5.5, color);
                } else {
                    ui.add_space(24.0);
                }
                ui.add_space(8.0);
                // Точная подсказка у имени и id: ext+container: без расширения
                // не открывается (тот же текст RU/EN, что в picker). Полные
                // имя/id — первыми строками подсказок; видимая вёрстка строки
                // (статус второй строкой, моно-id) не меняется.
                let container_hint = text(
                    lang,
                    "Для открытия ссылки в контейнере нужно расширение «Open external links in a container» — оно обрабатывает ext+container:; без него Firefox такой адрес не откроет.",
                );
                let text_w = row_text_width(ui, RAIL_PROFILE_W);
                let cont_status = if is_default {
                    Some((text(lang, "Основной"), Tone::Accent))
                } else if hidden {
                    Some((text(lang, "Выключен"), Tone::Neutral))
                } else {
                    None
                };
                ui.allocate_ui_with_layout(
                    Vec2::new(text_w, ROW_H),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.add_space(2.0);
                        let name_color = if hidden { p.faint } else { p.text };
                        let name_text =
                            fit_to_width(ui, &cont.name, FontId::proportional(14.0), text_w);
                        ui.label(RichText::new(name_text).size(14.0).color(name_color))
                            .on_hover_text(format!("{}\n{container_hint}", cont.name));
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let used = status_second_line(ui, p, cont_status, text_w, true);
                            let path_color = if hidden { Some(p.faint) } else { None };
                            let mono_text = fit_to_width(
                                ui,
                                &cont.id,
                                FontId::monospace(12.5),
                                (text_w - used).max(20.0),
                            );
                            widgets::mono(ui, &mono_text, path_color)
                                .on_hover_text(format!("{}\n{container_hint}", cont.id));
                        });
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(RAIL_PROFILE_W, ROW_H),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let mut show = !hidden;
                        let toggle = widgets::toggle(ui, &mut show, "");
                        toggle
                            .on_hover_text(text(lang, "Показать в окне выбора"))
                            .clicked()
                            .then(|| {
                                *action = Some(RowAction::ToggleContainerHidden(
                                    norm.to_string(),
                                    profile_id.to_string(),
                                    cont.id.clone(),
                                ))
                            });
                        ui.add_space(RAIL_GAP);
                        ui.allocate_ui_with_layout(
                            Vec2::new(28.0, ROW_H),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                if ui
                                    .add(egui::RadioButton::new(is_default, ""))
                                    .on_hover_text(text(lang, "Сделать основным"))
                                    .clicked()
                                {
                                    *action = Some(RowAction::SetDefaultContainer(
                                        norm.to_string(),
                                        profile_id.to_string(),
                                        cont.id.clone(),
                                    ));
                                }
                            },
                        );
                    },
                );
            });
            ui.add_space(4.0);
        }
    }

    fn browsers_tab(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let lang = self.lang;
        let mut action: Option<RowAction> = None;
        group_label(ui, p, text(lang, "Порядок в окне выбора"));
        ui.add_space(6.0);
        let ctx = ui.ctx().clone();
        let row_icons: Vec<Option<egui::TextureHandle>> = self
            .rows
            .iter()
            .map(|r| r.browser.exe.clone())
            .collect::<Vec<_>>()
            .into_iter()
            .map(|exe| self.icons.texture_for(&ctx, &exe))
            .collect();
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.rows.is_empty() {
                widgets::empty_state(
                    ui,
                    Icon::Window,
                    text(lang, "Браузеры не найдены"),
                    text(lang, "Установите браузер и запустите Switcheroo снова."),
                );
                return;
            }
            for ((idx, row), icon) in self.rows.iter().enumerate().zip(row_icons.iter()) {
                let browser = &row.browser;
                let norm = normalize_exe(&browser.exe);
                let hidden = self.config.is_hidden(&norm);
                let multi_profile = self
                    .discovered
                    .get(&norm)
                    .is_some_and(|d| d.profiles.len() > 1);
                if idx > 0 {
                    group_divider(ui, p);
                }
                ui.add_space(9.0);
                ui.horizontal(|ui| {
                    // Значок строки: левый щелчок разворачивает профили
                    // (только многопрофильный браузер), правый — папка браузера.
                    // Плитка тона группы без своей рамки и картинка в боксе 24
                    // по центру слота — как значок строки picker; запасной
                    // знак — прежний `item_mark` со своей плиткой.
                    let icon_rect = match icon {
                        Some(handle) => {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(anvil_ui::theme::radius::CONTROL),
                                crate::switcheroo_ui::tile_fill(p),
                            );
                            let ts = handle.size();
                            let ts = Vec2::new(ts[0] as f32, ts[1] as f32);
                            let scale = (24.0 / ts.x.max(1.0)).min(24.0 / ts.y.max(1.0));
                            ui.painter().image(
                                handle.id(),
                                egui::Rect::from_center_size(rect.center(), ts * scale),
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                egui::Color32::WHITE,
                            );
                            rect
                        }
                        None => widgets::item_mark(ui, None, Icon::Window, 28.0).rect,
                    };
                    let icon_resp = ui.interact(
                        icon_rect,
                        ui.make_persistent_id(("settings-browser-icon", idx)),
                        Sense::click(),
                    );
                    if icon_resp.secondary_clicked() {
                        crate::browsers::open_browser_folder(&browser.exe, browser.exists);
                    } else if multi_profile && icon_resp.clicked() {
                        action = Some(RowAction::ToggleBrowserProfiles(norm.clone()));
                    }
                    let folder_tip = text(lang, "Открыть папку браузера");
                    let icon_tip = if multi_profile {
                        format!("{}\n{}", text(lang, "Профили"), folder_tip)
                    } else {
                        folder_tip.to_string()
                    };
                    let icon_resp = icon_resp.on_hover_text(icon_tip);
                    if multi_profile {
                        icon_resp.on_hover_cursor(CursorIcon::PointingHand);
                    }
                    ui.add_space(8.0);
                    // Статус-исключение — второй строкой перед путём, как
                    // статусы picker: имя получает всю текстовую колонку,
                    // скрытый виден по тумблеру, доступность — норма.
                    let status: Option<(&'static str, Tone)> = if hidden {
                        None
                    } else if row.custom {
                        Some((text(lang, "Свой"), Tone::Neutral))
                    } else {
                        let (label, tone) = Self::status(browser, lang);
                        if label == text(lang, "Доступен") {
                            None
                        } else {
                            Some((label, tone))
                        }
                    };
                    let text_w = row_text_width(ui, RAIL_WIDE_W);
                    // После статуса на моно-путь может остаться нечитаемый
                    // остаток («По умолчанию C:\Progra…»): меньше минимума —
                    // путь третьей строкой на всю текстовую колонку, высота
                    // строки растёт, рельс действий по x не сдвигается.
                    let status_used = match status {
                        Some((label, _)) => {
                            let (_, w) = status_shown_width(ui, label, text_w);
                            status_used_width(w, true)
                        }
                        None => 0.0,
                    };
                    let path_third = path_wraps_to_third_line(text_w, status_used);
                    let text_h = if path_third {
                        ROW_H + EXTRA_LINE_H
                    } else {
                        ROW_H
                    };
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, text_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.add_space(2.0);
                            let name_color = if hidden { p.faint } else { p.text };
                            let name_font = if hidden {
                                FontId::proportional(14.0)
                            } else {
                                anvil_ui::semibold(14.0)
                            };
                            let name_text =
                                fit_to_width(ui, &browser.name, name_font.clone(), text_w);
                            ui.label(RichText::new(name_text).font(name_font).color(name_color))
                                .on_hover_text(browser.name.clone());
                            ui.add_space(2.0);
                            let path_color = if hidden { Some(p.faint) } else { None };
                            if path_third {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let _ = status_second_line(ui, p, status, text_w, false);
                                });
                                ui.add_space(2.0);
                                let path_text =
                                    fit_to_width(ui, &browser.exe, FontId::monospace(12.5), text_w);
                                widgets::mono(ui, &path_text, path_color)
                                    .on_hover_text(browser.exe.clone());
                            } else {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let used = status_second_line(ui, p, status, text_w, true);
                                    let path_text = fit_to_width(
                                        ui,
                                        &browser.exe,
                                        FontId::monospace(12.5),
                                        (text_w - used).max(20.0),
                                    );
                                    widgets::mono(ui, &path_text, path_color)
                                        .on_hover_text(browser.exe.clone());
                                });
                            }
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(RAIL_WIDE_W, text_h),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            // Редкие действия строки — через меню «⋯» в закреплённом
                            // рельсе: слоты кнопок на одних x у всех строк группы.
                            let menu_resp = widgets::icon_button(ui, Icon::More, text(lang, "Ещё"));
                            ui.add_space(RAIL_GAP);
                            let custom = row.custom;
                            let entries: Vec<(&str, Option<&str>)> = if custom {
                                vec![
                                    (text(lang, "Изменить…"), None),
                                    (text(lang, "Удалить"), None),
                                ]
                            } else {
                                vec![(text(lang, "Удалить"), None)]
                            };
                            let picked = widgets::menu_fit(&menu_resp, 170.0, &entries, |ui| {
                                let mut picked = None;
                                if custom
                                    && widgets::menu_item(
                                        ui,
                                        Some(Icon::Pencil),
                                        text(lang, "Изменить…"),
                                        None,
                                    )
                                    .clicked()
                                {
                                    picked = Some(RowAction::EditCustom(idx));
                                }
                                if custom {
                                    widgets::menu_separator(ui);
                                }
                                if widgets::menu_item_danger(
                                    ui,
                                    Some(Icon::Trash),
                                    text(lang, "Удалить"),
                                )
                                .clicked()
                                {
                                    picked = Some(RowAction::DeleteBrowser(idx));
                                }
                                picked
                            });
                            if let Some(Some(a)) = picked {
                                action = Some(a);
                            }
                            let mut show = !hidden;
                            let toggle = widgets::toggle(ui, &mut show, "");
                            toggle
                                .on_hover_text(text(lang, "Показать в окне выбора"))
                                .clicked()
                                .then(|| action = Some(RowAction::ToggleHidden(idx)));
                            ui.add_space(RAIL_GAP);
                            let down_enabled = idx + 1 < self.rows.len();
                            ui.add_enabled_ui(down_enabled, |ui| {
                                if widgets::icon_button(ui, Icon::ArrowDown, text(lang, "Ниже"))
                                    .clicked()
                                {
                                    action = Some(RowAction::MoveDown(idx));
                                }
                            });
                            ui.add_space(RAIL_GAP);
                            let up_enabled = idx > 0;
                            ui.add_enabled_ui(up_enabled, |ui| {
                                if widgets::icon_button(ui, Icon::ChevronUp, text(lang, "Выше"))
                                    .clicked()
                                {
                                    action = Some(RowAction::MoveUp(idx));
                                }
                            });
                        },
                    );
                });
                if let Some(disc) = self.discovered.get(&norm)
                    && profile_rows_visible(&self.expanded_browsers, &norm, disc)
                {
                    let prefs = self.config.profiles_for(&norm);
                    let eff_default_id = crate::profiles::effective_default_profile(disc, prefs)
                        .map(|pr| pr.id.clone());
                    for prof in disc.profiles.clone() {
                        let prof_hidden = prefs.is_some_and(|pr| pr.hidden.contains(&prof.id));
                        let is_default = eff_default_id.as_deref() == Some(prof.id.as_str());
                        let avatar = self.avatars.texture_for_profile(&ctx, &browser.exe, &prof);
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.add_space(34.0);
                            // Слот аватара 24px есть у каждой строки профиля
                            // (без картинки пуст): имена между строками не прыгают.
                            if let Some(tex) = &avatar {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(24.0, 24.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().image(
                                    tex.id(),
                                    rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );
                            } else {
                                ui.add_space(24.0);
                            }
                            ui.add_space(8.0);
                            let text_w = row_text_width(ui, RAIL_PROFILE_W);
                            let prof_status = if is_default {
                                Some((text(lang, "Основной"), Tone::Accent))
                            } else if prof_hidden {
                                Some((text(lang, "Выключен"), Tone::Neutral))
                            } else {
                                None
                            };
                            ui.allocate_ui_with_layout(
                                Vec2::new(text_w, ROW_H),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.add_space(2.0);
                                    let name_color = if prof_hidden { p.faint } else { p.text };
                                    let name_text = fit_to_width(
                                        ui,
                                        &prof.name,
                                        FontId::proportional(14.0),
                                        text_w,
                                    );
                                    ui.label(RichText::new(name_text).size(14.0).color(name_color))
                                        .on_hover_text(prof.name.clone());
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        let used =
                                            status_second_line(ui, p, prof_status, text_w, true);
                                        let path_color =
                                            if prof_hidden { Some(p.faint) } else { None };
                                        let mono_text = fit_to_width(
                                            ui,
                                            &prof.id,
                                            FontId::monospace(12.5),
                                            (text_w - used).max(20.0),
                                        );
                                        widgets::mono(ui, &mono_text, path_color)
                                            .on_hover_text(prof.id.clone());
                                    });
                                },
                            );
                            ui.allocate_ui_with_layout(
                                Vec2::new(RAIL_PROFILE_W, ROW_H),
                                Layout::right_to_left(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let mut show = !prof_hidden;
                                    let toggle = widgets::toggle(ui, &mut show, "");
                                    toggle
                                        .on_hover_text(text(lang, "Показать в окне выбора"))
                                        .clicked()
                                        .then(|| {
                                            action = Some(RowAction::ToggleProfileHidden(
                                                norm.clone(),
                                                prof.id.clone(),
                                            ))
                                        });
                                    ui.add_space(RAIL_GAP);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(28.0, ROW_H),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            if ui
                                                .add(egui::RadioButton::new(is_default, ""))
                                                .on_hover_text(text(lang, "Сделать основным"))
                                                .clicked()
                                            {
                                                action = Some(RowAction::SetDefaultProfile(
                                                    norm.clone(),
                                                    prof.id.clone(),
                                                ));
                                            }
                                        },
                                    );
                                },
                            );
                        });
                        self.container_rows(ui, p, &mut action, &norm, disc, prefs, &prof.id, 70.0);
                    }
                    if disc.profiles.len() <= 1
                        && let Some(single) = disc.single_profile.clone()
                    {
                        let single_hidden = prefs.is_some_and(|pr| pr.hidden.contains(&single));
                        let single_name = disc
                            .profiles
                            .first()
                            .map(|pr| pr.name.clone())
                            .unwrap_or_else(|| single.clone());
                        let avatar =
                            disc.profiles
                                .iter()
                                .find(|pr| pr.id == single)
                                .and_then(|pr| {
                                    self.avatars.texture_for_profile(&ctx, &browser.exe, pr)
                                });
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.add_space(34.0);
                            if let Some(tex) = &avatar {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(24.0, 24.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().image(
                                    tex.id(),
                                    rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );
                            } else {
                                ui.add_space(24.0);
                            }
                            ui.add_space(8.0);
                            let text_w = row_text_width(ui, RAIL_PROFILE_W);
                            ui.allocate_ui_with_layout(
                                Vec2::new(text_w, ROW_H),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.add_space(2.0);
                                    let name_color = if single_hidden { p.faint } else { p.text };
                                    let name_text = fit_to_width(
                                        ui,
                                        &single_name,
                                        FontId::proportional(14.0),
                                        text_w,
                                    );
                                    ui.label(RichText::new(name_text).size(14.0).color(name_color))
                                        .on_hover_text(single_name.clone());
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        let _ = status_second_line(
                                            ui,
                                            p,
                                            Some((text(lang, "Основной"), Tone::Accent)),
                                            text_w,
                                            false,
                                        );
                                    });
                                },
                            );
                            ui.allocate_ui_with_layout(
                                Vec2::new(RAIL_PROFILE_W, ROW_H),
                                Layout::right_to_left(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let mut show = !single_hidden;
                                    let toggle = widgets::toggle(ui, &mut show, "");
                                    toggle
                                        .on_hover_text(text(lang, "Показать в окне выбора"))
                                        .clicked()
                                        .then(|| {
                                            action = Some(RowAction::ToggleProfileHidden(
                                                norm.clone(),
                                                single.clone(),
                                            ))
                                        });
                                    ui.add_space(RAIL_GAP);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(28.0, ROW_H),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            let _ = ui.add(egui::RadioButton::new(true, ""));
                                        },
                                    );
                                },
                            );
                        });
                        self.container_rows(ui, p, &mut action, &norm, disc, prefs, &single, 70.0);
                    }
                }
            }
            ui.add_space(8.0);
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if text_action(ui, p, text(lang, "Добавить браузер…"), true, p.text, true).clicked()
            {
                action = Some(RowAction::AddBrowser);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if text_action(ui, p, text(lang, "Обновить список"), false, p.weak, true).clicked()
                {
                    action = Some(RowAction::Refresh);
                }
            });
        });
        ui.add_space(14.0);
        group_label(ui, p, text(lang, "Системные настройки"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if text_action(
                ui,
                p,
                text(lang, "Браузер по умолчанию…"),
                false,
                p.text,
                true,
            )
            .clicked()
            {
                action = Some(RowAction::DefaultBrowser);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if text_action(ui, p, text(lang, "Зарегистрировать…"), false, p.text, true)
                    .clicked()
                {
                    action = Some(RowAction::Register);
                }
            });
        });
        ui.add_space(6.0);
        // Диагностика `--doctor` рядом с причиной: регистрация текущего exe
        // и выбор http/https раздельно; «не назначен» не путать с «неизвестно».
        // `UserChoice` только читается (см. doctor.rs).
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(text(lang, "Регистрация"))
                    .size(13.0)
                    .color(p.weak),
            );
            ui.add_space(8.0);
            let (label, color) = match &self.system_diag.registration {
                crate::doctor::RegistrationStatus::CurrentExe => {
                    (text(lang, "текущий exe"), p.success)
                }
                crate::doctor::RegistrationStatus::OtherExe(_) => {
                    (text(lang, "другой exe"), p.warning)
                }
                crate::doctor::RegistrationStatus::NotRegistered => {
                    (text(lang, "не зарегистрирован"), p.weak)
                }
                crate::doctor::RegistrationStatus::Unknown => (text(lang, "неизвестно"), p.faint),
            };
            ui.label(RichText::new(label).size(13.0).color(color));
        });
        if let crate::doctor::RegistrationStatus::OtherExe(path) = &self.system_diag.registration {
            ui.add_space(2.0);
            let path_text = fit_to_width(ui, path, FontId::monospace(12.5), ui.available_width());
            widgets::mono(ui, &path_text, None).on_hover_text(path.clone());
        }
        ui.add_space(4.0);
        for (scheme, choice) in [
            ("http", &self.system_diag.http),
            ("https", &self.system_diag.https),
        ] {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(48.0, 18.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(RichText::new(format!("{scheme}:")).size(13.0).color(p.weak));
                    },
                );
                ui.add_space(8.0);
                match choice {
                    crate::doctor::DefaultChoiceStatus::Switcheroo => {
                        ui.label(RichText::new("Switcheroo").size(13.0).color(p.success));
                    }
                    crate::doctor::DefaultChoiceStatus::Other(progid) => {
                        ui.label(
                            RichText::new(text(lang, "другой обработчик"))
                                .size(13.0)
                                .color(p.weak),
                        );
                        ui.add_space(6.0);
                        let progid_w = ui.available_width();
                        let progid_text =
                            fit_to_width(ui, progid, FontId::monospace(12.5), progid_w);
                        widgets::mono(ui, &progid_text, None).on_hover_text(progid.clone());
                    }
                    crate::doctor::DefaultChoiceStatus::NotAssigned => {
                        ui.label(
                            RichText::new(text(lang, "не назначен"))
                                .size(13.0)
                                .color(p.weak),
                        );
                    }
                    crate::doctor::DefaultChoiceStatus::Unknown => {
                        ui.label(
                            RichText::new(text(lang, "неизвестно"))
                                .size(13.0)
                                .color(p.faint),
                        );
                    }
                }
            });
            ui.add_space(2.0);
        }
        match &self.register_result {
            Some(Ok(())) => {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    anvil_ui::icons::paint(ui.painter(), rect, Icon::Check, p.success);
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new(text(lang, "Обработчик ссылок зарегистрирован"))
                            .size(13.0)
                            .color(p.success),
                    );
                });
            }
            Some(Err(err)) => {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    anvil_ui::icons::paint(ui.painter(), rect, Icon::Warning, p.danger);
                    ui.add_space(5.0);
                    widgets::mono(ui, err, Some(p.danger));
                });
            }
            None => {
                let _ = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
            }
        }
        if let Some(action) = action {
            self.apply_action(action);
        }
    }

    fn rules_tab(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let lang = self.lang;
        let mut action: Option<RowAction> = None;
        group_label(ui, p, text(lang, "Правила для сайтов"));
        ui.add_space(6.0);
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.config.rules.is_empty() {
                widgets::empty_state(
                    ui,
                    Icon::Window,
                    text(lang, "Правил пока нет"),
                    text(
                        lang,
                        "Добавьте правило, чтобы сайт открывался сразу в нужном браузере.",
                    ),
                );
                return;
            }
            for (idx, rule) in self.config.rules.clone().iter().enumerate() {
                let target = self.find_row(&rule.target).cloned_browser();
                let (browser_name, badge_label, badge_tone) = match &target {
                    Some(browser) => {
                        let (label, tone) = Self::status(browser, lang);
                        (self.rule_target_label(rule), label, tone)
                    }
                    None => (
                        exe_stem(&rule.target),
                        text(lang, "Путь не найден"),
                        Tone::Warning,
                    ),
                };
                // Условие по источнику — частью второй строки: имя файла
                // приложения, полный путь — подсказкой по строке цели. Видимая
                // форма с суффиксом — только целиком (`shown_target_text` ниже):
                // висячего «из …» в строке нет, полный источник всегда в подсказке.
                let browser_plain = browser_name.clone();
                let (mut browser_hover, mut browser_shown) = match crate::rules::rule_source(rule) {
                    Some(source) => {
                        let file = source
                            .rsplit('\\')
                            .next()
                            .unwrap_or(source.as_str())
                            .to_string();
                        (
                            format!("{browser_name}\n{source}"),
                            format!(
                                "{} · {}",
                                browser_name,
                                fill1(text(lang, "из приложения {}"), &file)
                            ),
                        )
                    }
                    None => (browser_name.clone(), browser_name.clone()),
                };
                // Окно приложения — часть второй строки цели, как условие
                // источника; полная форма не влезает — остаётся plain без него.
                if rule.app_window {
                    let suffix = format!(" · {}", text(lang, "окно приложения"));
                    browser_hover.push_str(&suffix);
                    browser_shown.push_str(&suffix);
                }
                let dim = !rule.enabled;
                if idx > 0 {
                    group_divider(ui, p);
                }
                ui.add_space(9.0);
                ui.horizontal(|ui| {
                    let text_w = row_text_width(ui, RAIL_WIDE_W);
                    let rule_status = if badge_label != text(lang, "Доступен") {
                        Some((badge_label, badge_tone))
                    } else {
                        None
                    };
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, ROW_H),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.add_space(2.0);
                            let pattern_color = if dim { p.faint } else { p.text };
                            let pattern_font = anvil_ui::semibold(14.0);
                            let pattern_text =
                                fit_to_width(ui, &rule.pattern, pattern_font.clone(), text_w);
                            ui.label(
                                RichText::new(pattern_text)
                                    .font(pattern_font)
                                    .color(pattern_color),
                            )
                            .on_hover_text(rule.pattern.clone());
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                let used = status_second_line(ui, p, rule_status, text_w, false);
                                let name_color = if dim { p.faint } else { p.weak };
                                let avail_w = (text_w - used).max(20.0);
                                let full_w = ui
                                    .painter()
                                    .layout_no_wrap(
                                        browser_shown.clone(),
                                        FontId::proportional(13.0),
                                        p.text,
                                    )
                                    .size()
                                    .x;
                                let shown = shown_target_text(
                                    &browser_shown,
                                    &browser_plain,
                                    full_w,
                                    avail_w,
                                );
                                let target_text =
                                    fit_to_width(ui, &shown, FontId::proportional(13.0), avail_w);
                                ui.label(RichText::new(target_text).size(13.0).color(name_color))
                                    .on_hover_text(browser_hover.clone());
                            });
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(RAIL_WIDE_W, ROW_H),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            // Редкие действия строки — через меню «⋯» в закреплённом рельсе.
                            let menu_resp = widgets::icon_button(ui, Icon::More, text(lang, "Ещё"));
                            ui.add_space(RAIL_GAP);
                            let entries: Vec<(&str, Option<&str>)> = vec![
                                (text(lang, "Изменить…"), None),
                                (text(lang, "Удалить"), None),
                            ];
                            let picked = widgets::menu_fit(&menu_resp, 170.0, &entries, |ui| {
                                let mut picked = None;
                                if widgets::menu_item(
                                    ui,
                                    Some(Icon::Pencil),
                                    text(lang, "Изменить…"),
                                    None,
                                )
                                .clicked()
                                {
                                    picked = Some(RowAction::EditRule(idx));
                                }
                                widgets::menu_separator(ui);
                                if widgets::menu_item_danger(
                                    ui,
                                    Some(Icon::Trash),
                                    text(lang, "Удалить"),
                                )
                                .clicked()
                                {
                                    picked = Some(RowAction::DeleteRule(idx));
                                }
                                picked
                            });
                            if let Some(Some(a)) = picked {
                                action = Some(a);
                            }
                            let mut enabled = rule.enabled;
                            let toggle = widgets::toggle(ui, &mut enabled, "");
                            toggle
                                .on_hover_text(text(lang, "Включено"))
                                .clicked()
                                .then(|| action = Some(RowAction::ToggleRule(idx)));
                            ui.add_space(RAIL_GAP);
                            let down_enabled = idx + 1 < self.config.rules.len();
                            ui.add_enabled_ui(down_enabled, |ui| {
                                if widgets::icon_button(ui, Icon::ArrowDown, text(lang, "Ниже"))
                                    .clicked()
                                {
                                    action = Some(RowAction::MoveRuleDown(idx));
                                }
                            });
                            ui.add_space(RAIL_GAP);
                            let up_enabled = idx > 0;
                            ui.add_enabled_ui(up_enabled, |ui| {
                                if widgets::icon_button(ui, Icon::ChevronUp, text(lang, "Выше"))
                                    .clicked()
                                {
                                    action = Some(RowAction::MoveRuleUp(idx));
                                }
                            });
                        },
                    );
                });
            }
            ui.add_space(8.0);
        });
        ui.add_space(10.0);
        if text_action(ui, p, text(lang, "Добавить правило…"), true, p.text, true).clicked()
        {
            action = Some(RowAction::AddRule);
        }
        if let Some(action) = action {
            self.apply_action(action);
        }

        // Правила для папок локальных файлов (настройка «Локальные файлы»,
        // вкладка программы): список только со включённостью и удалением —
        // создать правило можно из окна выбора («Запоминать для этой папки»),
        // редактора папок здесь нет осознанно (см. docs).
        ui.add_space(14.0);
        group_label(ui, p, text(lang, "Правила для папок"));
        ui.add_space(6.0);
        let mut file_action: Option<RowAction> = None;
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.config.file_rules.is_empty() {
                widgets::empty_state(
                    ui,
                    Icon::Window,
                    text(lang, "Правил для папок пока нет"),
                    text(
                        lang,
                        "Правило для папки создаётся из окна выбора: при открытии файла отметьте «Запоминать для этой папки».",
                    ),
                );
                return;
            }
            for (idx, rule) in self.config.file_rules.clone().iter().enumerate() {
                // Порядок строки: папка (выше), пометка «и подпапки», затем цель —
                // наследование подпапок видно без открытия правила.
                let target_name = self
                    .find_row(&rule.target)
                    .cloned_browser()
                    .map(|b| b.name.clone())
                    .unwrap_or_else(|| exe_stem(&rule.target));
                let mut second = format!("{} · {}", text(lang, "и подпапки"), target_name);
                if let Some(pr) = &rule.profile {
                    second.push_str(&format!(" · {}", pr.profile));
                    if let Some(container) = &pr.container {
                        second.push_str(&format!(" / {container}"));
                    }
                }
                let dim = !rule.enabled;
                if idx > 0 {
                    group_divider(ui, p);
                }
                ui.add_space(9.0);
                ui.horizontal(|ui| {
                    let text_w = row_text_width(ui, RAIL_WIDE_W);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, ROW_H),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.add_space(2.0);
                            let folder_font = anvil_ui::semibold(14.0);
                            let folder_text =
                                fit_to_width(ui, &rule.folder, folder_font.clone(), text_w);
                            ui.label(
                                RichText::new(folder_text)
                                    .font(folder_font)
                                    .color(if dim { p.faint } else { p.text }),
                            )
                            .on_hover_text(rule.folder.clone());
                            ui.add_space(2.0);
                            let second_text =
                                fit_to_width(ui, &second, FontId::proportional(13.0), text_w);
                            ui.label(
                                RichText::new(second_text)
                                    .size(13.0)
                                    .color(if dim { p.faint } else { p.weak }),
                            )
                            .on_hover_text(second.clone());
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(RAIL_WIDE_W, ROW_H),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if widgets::icon_button(ui, Icon::Trash, text(lang, "Удалить"))
                                .clicked()
                            {
                                file_action = Some(RowAction::DeleteFileRule(idx));
                            }
                            ui.add_space(RAIL_GAP);
                            let mut enabled = rule.enabled;
                            let toggle = widgets::toggle(ui, &mut enabled, "");
                            toggle
                                .on_hover_text(text(lang, "Включено"))
                                .clicked()
                                .then(|| file_action = Some(RowAction::ToggleFileRule(idx)));
                        },
                    );
                });
            }
            ui.add_space(8.0);
        });
        if let Some(action) = file_action {
            self.apply_action(action);
        }

        ui.add_space(14.0);
        group_label(ui, p, text(lang, "Проверка ссылки"));
        ui.add_space(6.0);
        let test_explanation = self.test_explanation();
        let result_text = test_explanation.summary.clone();
        let open_url = normalize_test_url(&self.test_url).ok();
        // Поле проверки — тем же паттерном, что поля редакторов: рамка поля,
        // в фокусе акцент (раньше фокус рамки не показывал).
        let test_id = egui::Id::new("sw-test-url");
        let test_focused = ui.memory(|m| m.has_focus(test_id));
        egui::Frame::new()
            .fill(p.field)
            .stroke(Stroke::new(
                1.0,
                if test_focused { p.accent } else { p.border },
            ))
            .corner_radius(anvil_ui::theme::radius::CONTROL)
            .inner_margin(Margin::symmetric(14, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let open_label = text(lang, "Открыть");
                    let open_w = ui
                        .painter()
                        .layout_no_wrap(open_label.to_string(), anvil_ui::semibold(14.0), p.text)
                        .size()
                        .x;
                    let field_w = (ui.available_width() - open_w - 12.0).max(80.0);
                    ui.add(
                        TextEdit::singleline(&mut self.test_url)
                            .id(test_id)
                            .frame(egui::Frame::NONE)
                            .font(FontId::monospace(13.0))
                            .desired_width(field_w),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if text_action(ui, p, open_label, true, p.text, open_url.is_some())
                            .clicked()
                            && let Some(url) = &open_url
                        {
                            // Тест открывает адрес с источником тестера, а не
                            // переднего окна (переднее окно сейчас — настройки).
                            // Shift в момент клика «Открыть» — тот же жест, что
                            // Shift при открытии ссылки снаружи: снимок сейчас,
                            // в настройки входит как force_picker.
                            *self.outcome.lock().unwrap() = Some(crate::ipc::Incoming {
                                url: url.clone(),
                                source_exe: crate::source_app::clean_source_exe(
                                    &self.test_source_exe,
                                ),
                                force_picker: crate::shift_key::shift_held(),
                            });
                            self.close_after_test = true;
                        }
                    });
                });
            });
        ui.add_space(10.0);
        // Источник проверки: пусто — неизвестный (правила с условием не
        // совпадают), путь/имя файла — совпадение как в живом входе.
        let mut browse_test_source = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(text(lang, "Приложение-источник")).color(p.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, widgets::Kind::Secondary, None, text(lang, "Обзор…"))
                    .clicked()
                {
                    browse_test_source = true;
                }
            });
        });
        ui.add_space(4.0);
        text_field(
            ui,
            "sw-test-source",
            &mut self.test_source_exe,
            true,
            false,
            r"C:\Tools\app.exe",
        );
        ui.add_space(4.0);
        match crate::source_app::clean_source_exe(&self.test_source_exe) {
            None => {
                widgets::note(ui, text(lang, "Источник: любой (неизвестный)"));
            }
            Some(source) => {
                let file = source.rsplit('\\').next().unwrap_or(source.as_str());
                widgets::note(ui, fill1(text(lang, "Источник: {}"), file));
            }
        }
        if browse_test_source
            && self.shots.is_none()
            && let Some(picked) =
                crate::browsers::pick_executable(text(lang, "Обзор…"), &self.test_source_exe)
        {
            self.test_source_exe = picked;
        }
        ui.add_space(6.0);
        ui.label(RichText::new(result_text).size(13.0).color(p.weak));
        // Подробности проверки — свёрнуты по умолчанию и раскрываются только
        // явным действием; сам показ ничего не запускает (запуск — только
        // кнопка «Открыть» в поле выше).
        if !test_explanation.details.is_empty() {
            ui.add_space(4.0);
            let toggle_key = if self.test_details_open {
                "Скрыть подробности"
            } else {
                "Подробнее"
            };
            if text_action(ui, p, text(lang, toggle_key), false, p.text, true).clicked() {
                self.test_details_open = !self.test_details_open;
            }
            if self.test_details_open {
                ui.add_space(6.0);
                for line in &test_explanation.details {
                    match line {
                        TestDetailLine::Header(header) => {
                            group_label(ui, p, header);
                        }
                        TestDetailLine::Line(body) => {
                            ui.label(RichText::new(line.as_str()).size(12.5).color(p.weak))
                                .on_hover_text(body.as_str());
                        }
                    }
                    ui.add_space(2.0);
                }
            }
        }
    }

    /// «Браузер · Профиль · Контейнер» для правила (имя браузера, если цель не найдена — stem exe);
    /// у правила по протоколу — «Имя (префикс)» пресета или сам префикс.
    fn rule_target_label(&self, rule: &crate::rules::Rule) -> String {
        if let Some(protocol) = &rule.protocol {
            return match crate::url_rewrite::preset_for_prefix(protocol) {
                Some(preset) => format!("{} ({})", preset.name, protocol),
                None => protocol.clone(),
            };
        }
        self.target_label(&rule.target, rule.profile.as_ref())
    }

    /// Та же видимая цель для запасного браузера настройки «если нет
    /// совпадений»: нормализованный exe цели и её профиль/контейнер.
    fn target_label(&self, target: &str, profile: Option<&crate::rules::ProfileRef>) -> String {
        let browser_name = self
            .find_row(target)
            .map(|b| b.name.clone())
            .unwrap_or_else(|| exe_stem(target));
        let Some(pr) = profile else {
            return browser_name;
        };
        let disc = self.discovered.get(target);
        let profile_name = disc
            .and_then(|d| d.profile_by_id(&pr.profile))
            .map(|p| p.name.clone())
            .unwrap_or_else(|| pr.profile.clone());
        let mut label = format!("{browser_name} · {profile_name}");
        if let Some(cid) = &pr.container {
            let container_name = disc
                .and_then(|d| d.container_by_id(&pr.profile, cid))
                .map(|c| c.name.clone())
                .unwrap_or_else(|| cid.clone());
            label.push_str(&format!(" · {container_name}"));
        }
        label
    }

    /// Проверка ссылки одним расчётом: строка результата и подробности под
    /// ней. Проверка — тот же единый путь подготовки, что живой вход:
    /// известная обёртка распутывается, внутренний адрес чистится, общий
    /// расчёт правил с ничьей (`check_url_source` поверх общего резолвера —
    /// тот же, что у маршрутизации и окна выбора) решает
    /// с источником тестера (пусто — неизвестный, правил с условием не
    /// видно). Кнопка «Открыть» уходит маршруту с исходным адресом и
    /// подготовит его заново; сама проверка ничего не запускает.
    fn test_explanation(&self) -> TestExplanation {
        let lang = self.lang;
        let url = match normalize_test_url(&self.test_url) {
            Err(TestUrlError::Empty) => {
                return TestExplanation {
                    summary: text(lang, "Введите адрес").to_string(),
                    details: Vec::new(),
                };
            }
            Err(TestUrlError::Invalid) => {
                return TestExplanation {
                    summary: text(lang, "Неверный адрес").to_string(),
                    details: Vec::new(),
                };
            }
            Ok(url) => url,
        };
        let prepared = crate::picker::PreparedUrl::prepare(
            &url,
            &self.config,
            Some(self.test_source_exe.clone()),
            false,
        );
        // Общий расчёт с ничьей (`rules::check_url_source` поверх
        // `resolution_for_url_source`/`ranked_rules_*` — та же точка входа,
        // что у окна выбора): строка итога — единое решение ядра
        // (`no_match::decide_resolution` поверх того же `check.resolution`:
        // спрашивающая ничья прежней строкой #12, выключенная — прежний
        // победитель по порядку, без правила — запасная настройка #10);
        // подробности ниже — вердикты того же расчёта.
        let check = crate::rules::check_url_source(
            &prepared.cleaned.url,
            &self.config.rules,
            prepared.source_exe.as_deref(),
        );
        // Проверка решает тем же ядром, что живой вход и IPC: кандидаты —
        // строки настроек (полный список без удалённых), видимость — по
        // скрытости в picker, запущенность — снимок в поле выше.
        let full: Vec<Browser> = self.rows.iter().map(|r| r.browser.clone()).collect();
        let visible_norms: std::collections::HashSet<String> = self
            .rows
            .iter()
            .map(|r| normalize_exe(&r.browser.exe))
            .filter(|norm| !self.config.is_hidden(norm))
            .collect();
        let candidates =
            crate::no_match::candidates_from(&full, &visible_norms, &self.test_running_names);
        let decision = crate::no_match::decide_resolution(
            &check.resolution,
            self.config.ask_on_rule_tie,
            false,
            self.config.no_match,
            self.config.no_match_fallback.as_ref(),
            &candidates,
            |target: &str, profile: Option<&crate::rules::ProfileRef>| {
                let disc = self.discovered.get(target).cloned().unwrap_or_default();
                let prefs = self.config.profiles_for(target).cloned();
                let synthetic = crate::rules::Rule {
                    pattern: String::new(),
                    target: target.to_string(),
                    enabled: true,
                    profile: profile.cloned(),
                    action: crate::rules::RuleAction::Open,
                    source_exe: None,
                    app_window: false,
                    rewrite: None,
                    protocol: None,
                };
                crate::profiles::resolve_rule(&synthetic, &disc, prefs.as_ref()).0
                    == crate::profiles::RuleResolve::Launch
            },
        );
        let hit = check.resolution.winner_rule();
        // Этап тестера — тот же единственный расчёт, что запуск (по
        // очищенному адресу, спрашивающая ничья пропускает): строка итога
        // обещает протокол/замену только по его неделимому итогу.
        let staged_hit = if crate::url_rewrite::stage_applies(
            self.config.ask_on_rule_tie,
            check.resolution.is_tie(),
        ) {
            hit.map(|rule| crate::rules::stage_for_rule(&prepared.cleaned.url, rule))
        } else {
            None
        };
        // Протокол без зарегистрированного обработчика живой маршрут в
        // окно выбора уводит (открытие отказывает до запуска) — строка
        // итога обещает то же, молча браузером адрес не запускается.
        let staged_protocol_unavailable = matches!(
            staged_hit,
            Some(crate::url_rewrite::StageOutcome::Protocol { .. })
        ) && hit.is_some_and(|rule| {
            rule.protocol
                .as_deref()
                .is_some_and(|prefix| !crate::url_rewrite::protocol_handler_registered(prefix))
        });
        let summary = match decision {
            crate::no_match::RouteDecision::Suppress => {
                // Совпадение есть всегда в этой ветке («Не открывать»).
                let pattern = hit.map_or("", |r| r.pattern.as_str());
                fill1(text(lang, "Не откроется — правило {}"), pattern)
            }
            crate::no_match::RouteDecision::Direct {
                target,
                profile,
                cause,
                app_window,
            } => {
                let label = self.target_label(&target, profile.as_ref());
                match cause {
                    crate::no_match::DirectCause::Rule => {
                        let pattern = hit.map_or("", |r| r.pattern.as_str());
                        // Этап решает итог раньше окна приложения: протокол
                        // открывается приложением, негодный этап уходит в
                        // окно выбора — как живой маршрут.
                        if staged_protocol_unavailable {
                            fill1(
                                text(
                                    lang,
                                    "Откроется: окно выбора — правило {}, приложение по протоколу недоступно",
                                ),
                                pattern,
                            )
                        } else if let Some(crate::url_rewrite::StageOutcome::Protocol { .. }) =
                            &staged_hit
                        {
                            let app_label = hit
                                .map_or_else(|| label.clone(), |rule| self.rule_target_label(rule));
                            fill2(
                                text(lang, "Откроется: приложение {} — правило {}"),
                                &app_label,
                                pattern,
                            )
                        } else if let Some(crate::url_rewrite::StageOutcome::Invalid { .. }) =
                            &staged_hit
                        {
                            fill1(
                                text(
                                    lang,
                                    "Откроется: окно выбора — правило {}, замена адреса не сработала",
                                ),
                                pattern,
                            )
                        } else {
                            // Окно приложения обещаем только поддерживаемой
                            // комбинации — как маршрутизация: известный браузер,
                            // не своя запись, без контейнера в профиле цели.
                            // Запасные причины сюда не попадают (`app_window`
                            // ядра у них всегда `false`).
                            let app_ok = app_window
                                && self.find_row(&target).is_some_and(|b| {
                                    crate::profiles::app_window_supported(
                                        &b.exe,
                                        self.config.custom.iter().any(|c| {
                                            crate::config::custom_norm(&c.command) == target
                                        }),
                                    )
                                })
                                && profile.as_ref().is_none_or(|pr| pr.container.is_none());
                            if app_ok {
                                fill2(
                                    text(
                                        lang,
                                        "Откроется: {} — правило {}, отдельным окном приложения",
                                    ),
                                    &label,
                                    pattern,
                                )
                            } else {
                                fill2(text(lang, "Откроется: {} — правило {}"), &label, pattern)
                            }
                        }
                    }
                    crate::no_match::DirectCause::OnlyRunningBrowser => fill1(
                        text(lang, "Откроется: {} — единственный запущенный браузер"),
                        &label,
                    ),
                    crate::no_match::DirectCause::FallbackBrowser => {
                        fill1(text(lang, "Откроется: {} — запасной браузер"), &label)
                    }
                }
            }
            crate::no_match::RouteDecision::Picker {
                preselect,
                reason,
                app_window,
            } => {
                use crate::no_match::PickerReason;
                match reason {
                    PickerReason::RuleBrowserUnavailable | PickerReason::RuleProfileUnavailable => {
                        let pattern = hit.map_or("", |r| r.pattern.as_str());
                        if staged_protocol_unavailable {
                            fill1(
                                text(
                                    lang,
                                    "Откроется: окно выбора — правило {}, приложение по протоколу недоступно",
                                ),
                                pattern,
                            )
                        } else if let Some(crate::url_rewrite::StageOutcome::Protocol { .. }) =
                            &staged_hit
                        {
                            // Протокол живому ядру браузерной цели не даёт;
                            // живой маршрут открывает его раньше ядра.
                            let app_label =
                                hit.map_or_else(String::new, |rule| self.rule_target_label(rule));
                            fill2(
                                text(lang, "Откроется: приложение {} — правило {}"),
                                &app_label,
                                pattern,
                            )
                        } else {
                            fill1(
                                text(
                                    lang,
                                    "Откроется: окно выбора — правило {}, браузер недоступен",
                                ),
                                pattern,
                            )
                        }
                    }
                    PickerReason::FallbackUnavailable
                    | PickerReason::FallbackProfileUnavailable => {
                        text(lang, "Откроется: окно выбора — запасной браузер недоступен")
                            .to_string()
                    }
                    PickerReason::FallbackNotSelected => {
                        text(lang, "Откроется: окно выбора — запасной браузер не выбран")
                            .to_string()
                    }
                    PickerReason::MultipleRunningBrowsers => text(
                        lang,
                        "Откроется: окно выбора — запущено несколько браузеров",
                    )
                    .to_string(),
                    PickerReason::NoRunningBrowser => {
                        text(lang, "Откроется: окно выбора — ни один браузер не запущен")
                            .to_string()
                    }
                    PickerReason::RuleTie => test_summary(
                        lang,
                        &check.resolution,
                        self.config.ask_on_rule_tie,
                        true,
                        "",
                    ),
                    PickerReason::Plain => {
                        // «Показать выбор» совпавшего правила — прежний текст
                        // с предвыбором; недоступный браузер правила — прежний
                        // отказ. Прочего Plain с совпадением не бывает.
                        match hit {
                            Some(rule) if rule.action == crate::rules::RuleAction::ShowPicker => {
                                match self.find_row(&rule.target) {
                                    Some(browser) if browser.exists => {
                                        let app_ok = app_window
                                            && crate::profiles::app_window_supported(
                                                &browser.exe,
                                                self.config.custom.iter().any(|c| {
                                                    crate::config::custom_norm(&c.command)
                                                        == rule.target
                                                }),
                                            )
                                            && rule
                                                .profile
                                                .as_ref()
                                                .is_none_or(|pr| pr.container.is_none());
                                        if app_ok {
                                            fill2(
                                                text(
                                                    lang,
                                                    "Откроется: окно выбора — правило {}, предвыбран {}, затем отдельным окном приложения",
                                                ),
                                                &rule.pattern,
                                                &self.rule_target_label(rule),
                                            )
                                        } else {
                                            fill2(
                                                text(
                                                    lang,
                                                    "Откроется: окно выбора — правило {}, предвыбран {}",
                                                ),
                                                &rule.pattern,
                                                &self.rule_target_label(rule),
                                            )
                                        }
                                    }
                                    _ if rule.protocol.is_some() => fill2(
                                        text(
                                            lang,
                                            "Откроется: окно выбора — правило {}, предвыбран {}",
                                        ),
                                        &rule.pattern,
                                        &self.rule_target_label(rule),
                                    ),
                                    _ => fill1(
                                        text(
                                            lang,
                                            "Откроется: окно выбора — правило {}, браузер недоступен",
                                        ),
                                        &rule.pattern,
                                    ),
                                }
                            }
                            _ => {
                                let _ = preselect;
                                text(lang, "Откроется: окно выбора").to_string()
                            }
                        }
                    }
                }
            }
        };
        let browser_available_for = |rule: &Rule| {
            // Протокольной цели браузер не нужен: недоступность браузера
            // у неё не ошибка, этап объясняет итог своими строками.
            rule.protocol.is_some()
                || self
                    .find_row(&rule.target)
                    .is_some_and(|browser| browser.exists)
        };
        let details = build_test_details(
            lang,
            &self.config,
            TestDetailInputs {
                raw_entered: self.test_url.trim(),
                prepared: &prepared,
                check: &check,
                test_source_given: prepared.source_exe.is_some(),
            },
            &|rule: &Rule| self.rule_target_label(rule),
            &browser_available_for,
        );
        TestExplanation { summary, details }
    }

    fn program_tab(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let ctx = ui.ctx().clone();
        let lang = self.lang;
        let mut common = crate::updates::common_settings(&self.config);
        // Баннер обновлений кита — первым в теле вкладки (STYLE §7: единственный
        // допустимый способ сказать об обновлении — баннер в начале основной
        // области). «Пропустить» пишет `skip_version` в CommonSettings кита;
        // возвращённый `true` — повод сохранить настройки.
        let dirty = anvil_update::ui::banner(ui, &self.updater, &mut common);
        // Тихая строка исхода проверки: ошибка сети/API видна только здесь,
        // одной строкой под баннером; модалок и тостов нет.
        if let Some(line) =
            crate::updates::check_status_line(&self.updater.state(), self.lang == Lang::Ru)
        {
            widgets::note(ui, &line);
            ui.add_space(6.0);
        }
        // «Оформление» программы своим разделом, а не `chrome::common_settings`
        // целиком: у кита тема — только ThemeChoice без нашего
        // HighContrastSystem, а свою тему с четвёртым сегментом и масштабом
        // шрифта кит не умеет. Секция «Обновления» ниже повторяет китовую.
        // Значения — пилюлями справа (макет), выбор — меню с галочкой текущего.
        group_label(ui, p, anvil_ui::lang::tr(&ctx, "Оформление"));
        ui.add_space(6.0);
        let mut theme_cfg = self.config.theme;
        let mut kit_lang = self.config.language;
        let mut font_scale = self.config.font_scale_pct();
        let mut picker_density = self.config.picker_density;
        let mut picker_position = self.config.picker_position;
        let mut appearance_changed = false;
        let row_label = |ui: &mut egui::Ui, text: &str| {
            ui.label(
                RichText::new(text)
                    .font(anvil_ui::semibold(14.0))
                    .color(Palette::of(ui).text),
            );
        };
        group_card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                row_label(ui, anvil_ui::lang::tr(&ctx, "Тема"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    appearance_changed = pill_select(
                        ui,
                        &mut theme_cfg,
                        &[
                            (
                                crate::config::ThemeCfg::System,
                                anvil_ui::lang::tr(&ctx, "Система"),
                            ),
                            (
                                crate::config::ThemeCfg::Light,
                                anvil_ui::lang::tr(&ctx, "Светлая"),
                            ),
                            (
                                crate::config::ThemeCfg::Dark,
                                anvil_ui::lang::tr(&ctx, "Тёмная"),
                            ),
                            (
                                crate::config::ThemeCfg::HighContrastSystem,
                                text(lang, "Высокий контраст"),
                            ),
                        ],
                    ) || appearance_changed;
                });
            });
            card_divider(ui, p, 0.0);
            ui.horizontal(|ui| {
                row_label(ui, anvil_ui::lang::tr(&ctx, "Язык"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    appearance_changed = pill_select(
                        ui,
                        &mut kit_lang,
                        &[(LangCfg::Ru, "Русский"), (LangCfg::En, "English")],
                    ) || appearance_changed;
                });
            });
            card_divider(ui, p, 0.0);
            ui.horizontal(|ui| {
                row_label(ui, text(lang, "Размер текста"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    appearance_changed = pill_select(
                        ui,
                        &mut font_scale,
                        &[(100_u8, "100%"), (125, "125%"), (150, "150%")],
                    ) || appearance_changed;
                });
            });
            card_divider(ui, p, 0.0);
            ui.horizontal(|ui| {
                row_label(ui, text(lang, "Плотность строк"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    appearance_changed = pill_select(
                        ui,
                        &mut picker_density,
                        &[
                            (
                                crate::config::PickerDensity::Compact,
                                text(lang, "Компактно"),
                            ),
                            (crate::config::PickerDensity::Large, text(lang, "Крупно")),
                        ],
                    ) || appearance_changed;
                });
            });
            card_divider(ui, p, 0.0);
            ui.horizontal(|ui| {
                row_label(ui, text(lang, "Положение окна выбора"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    appearance_changed = pill_select(
                        ui,
                        &mut picker_position,
                        &[
                            (
                                crate::config::PickerPosition::AtCursor,
                                text(lang, "У курсора"),
                            ),
                            (
                                crate::config::PickerPosition::Centered,
                                text(lang, "По центру экрана"),
                            ),
                            (
                                crate::config::PickerPosition::Last,
                                text(lang, "Последнее положение"),
                            ),
                        ],
                    ) || appearance_changed;
                });
            });
        });
        ui.add_space(14.0);
        // Известные обёртки: распознавание локально в модуле `link_unwrap`;
        // корпоративную ссылку по умолчанию ведём через Safe Links.
        group_label(ui, p, text(lang, "Ссылки"));
        ui.add_space(6.0);
        let mut unwrap_known_links = self.config.unwrap_known_links;
        let mut open_safelinks_directly = self.config.open_safelinks_directly;
        let mut clean_tracking = self.config.clean_tracking;
        let mut ask_on_rule_tie = self.config.ask_on_rule_tie;
        let mut local_files = self.config.local_files;
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::switch(
                ui,
                &mut clean_tracking,
                text(lang, "Очищать параметры отслеживания"),
            );
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Удаляет utm_*, fbclid, gclid и другие рекламные метки до открытия; ссылки с распознанной подписью не трогает. Исходная ссылка доступна в окне выбора.",
                ),
            );
            group_divider(ui, p);
            widgets::switch(
                ui,
                &mut unwrap_known_links,
                text(lang, "Распаковывать известные редиректы"),
            );
            group_divider(ui, p);
            ui.add_enabled_ui(unwrap_known_links, |ui| {
                widgets::switch(
                    ui,
                    &mut open_safelinks_directly,
                    text(lang, "Открывать Outlook Safe Links напрямую"),
                );
            });
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Outlook Safe Links и Facebook распознаются локально: в окне выбора и правилах — настоящий адрес. Корпоративную ссылку по умолчанию открываем через Safe Links; напрямую — только этой опцией или переключением в окне выбора. Facebook открывается сразу на настоящий адрес.",
                ),
            );
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Очистка применяется к настоящему адресу внутри оболочки; пока открывается исходная оболочка, очищенная ссылка не обещается и не запускается.",
                ),
            );
            group_divider(ui, p);
            widgets::switch(
                ui,
                &mut ask_on_rule_tie,
                text(lang, "Спрашивать при совпадении нескольких правил"),
            );
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Если несколько правил совпали одинаково точно, но ведут в разные браузеры или профили, окно выбора покажет только их варианты; выключено — побеждает первое правило в списке, как раньше.",
                ),
            );
            group_divider(ui, p);
            widgets::switch(
                ui,
                &mut local_files,
                text(lang, "Локальные файлы (.html/.htm и file://)"),
            );
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "По умолчанию выключено. Когда включено, локальный .html/.htm файл или адрес file:// открывает окно выбора, а правило папки действует и на подпапки. Программа не регистрирует себя обработчиком файлов; сетевые (UNC) пути и несуществующие файлы не принимаются.",
                ),
            );
        });
        let links_changed = (unwrap_known_links, open_safelinks_directly)
            != (
                self.config.unwrap_known_links,
                self.config.open_safelinks_directly,
            );
        ui.add_space(14.0);
        // Настройка «если нет совпадений»: что делать без совпавшего
        // правила. Значение — пилюлей справа, как в «Оформлении»; запасной
        // браузер с профилем/контейнером — селектами редактора правила.
        // Цель хранится и при других режимах: уход с запасного режима и
        // возврат к нему выбор не стирают.
        group_label(ui, p, text(lang, "Если нет совпадений"));
        ui.add_space(6.0);
        let mut no_match = self.config.no_match;
        let mut fallback_choice: usize = self
            .config
            .no_match_fallback
            .as_ref()
            .and_then(|fb| {
                self.rows
                    .iter()
                    .position(|r| normalize_exe(&r.browser.exe) == fb.browser)
            })
            .map_or(0, |i| i + 1);
        let (mut fallback_profile_choice, mut fallback_container_choice) = (0usize, 0usize);
        if let Some(fb) = &self.config.no_match_fallback
            && let Some(disc) = self.discovered.get(&fb.browser)
            && let Some(pr) = &fb.profile
        {
            if let Some(pos) = disc.profiles.iter().position(|p| p.id == pr.profile) {
                fallback_profile_choice = pos + 1;
            }
            if let Some(cid) = &pr.container
                && let Some(cpos) = disc
                    .containers_of(&pr.profile)
                    .iter()
                    .position(|c| &c.id == cid)
            {
                fallback_container_choice = cpos + 1;
            }
        }
        let mut fallback_candidate = self.config.no_match_fallback.clone();
        let mut no_match_touched = false;
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                row_label(ui, text(lang, "Действие"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    no_match_touched = pill_select(
                        ui,
                        &mut no_match,
                        &[
                            (
                                crate::config::NoMatchAction::Picker,
                                text(lang, "Окно выбора"),
                            ),
                            (
                                crate::config::NoMatchAction::OnlyRunningBrowser,
                                text(lang, "Единственный запущенный"),
                            ),
                            (
                                crate::config::NoMatchAction::FallbackBrowser,
                                text(lang, "Выбранный браузер"),
                            ),
                        ],
                    ) || no_match_touched;
                });
            });
            if no_match == crate::config::NoMatchAction::FallbackBrowser {
                group_divider(ui, p);
                let fb_options: Vec<(usize, String)> = {
                    let mut v = vec![(0usize, text(lang, "Не выбран").to_string())];
                    for (i, row) in self.rows.iter().enumerate() {
                        v.push((i + 1, row.browser.name.clone()));
                    }
                    v
                };
                let fb_option_refs: Vec<(usize, &str)> =
                    fb_options.iter().map(|(i, s)| (*i, s.as_str())).collect();
                anvil_ui::chrome::setting_row(ui, text(lang, "Запасной браузер"), |ui| {
                    no_match_touched =
                        widgets::select(ui, &mut fallback_choice, &fb_option_refs, 210.0)
                            .changed()
                            || no_match_touched;
                });
                let fb_norm = if fallback_choice > 0 {
                    self.rows
                        .get(fallback_choice - 1)
                        .map(|r| normalize_exe(&r.browser.exe))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                // Смена запасного браузера сбрасывает профиль/контейнер —
                // как редактор правила: чужой профиль цели не принадлежит.
                let stored_norm = self
                    .config
                    .no_match_fallback
                    .as_ref()
                    .map_or("", |fb| fb.browser.as_str());
                if fb_norm != stored_norm {
                    fallback_profile_choice = 0;
                    fallback_container_choice = 0;
                }
                let fb_disc = self.discovered.get(&fb_norm).cloned();
                let profile_options: Vec<(usize, String)> = {
                    let mut v = vec![(0usize, text(lang, "По умолчанию").to_string())];
                    if let Some(d) = &fb_disc {
                        for (i, profile) in d.profiles.iter().enumerate() {
                            v.push((i + 1, profile.name.clone()));
                        }
                    }
                    v
                };
                let profile_option_refs: Vec<(usize, &str)> = profile_options
                    .iter()
                    .map(|(i, s)| (*i, s.as_str()))
                    .collect();
                if fallback_profile_choice >= profile_options.len() {
                    fallback_profile_choice = 0;
                }
                let container_profile_id: Option<String> = if fallback_profile_choice > 0 {
                    fb_disc
                        .as_ref()
                        .and_then(|d| d.profiles.get(fallback_profile_choice - 1))
                        .map(|pr| pr.id.clone())
                } else {
                    fb_disc.as_ref().and_then(|d| d.single_profile.clone())
                };
                let container_options: Vec<(usize, String)> = {
                    let mut v = vec![(0usize, text(lang, "По умолчанию").to_string())];
                    if let (Some(d), Some(pid)) = (&fb_disc, &container_profile_id) {
                        for (i, cont) in d.containers_of(pid).iter().enumerate() {
                            v.push((i + 1, cont.name.clone()));
                        }
                    }
                    v
                };
                let container_option_refs: Vec<(usize, &str)> = container_options
                    .iter()
                    .map(|(i, s)| (*i, s.as_str()))
                    .collect();
                if fallback_container_choice >= container_options.len() {
                    fallback_container_choice = 0;
                }
                if profile_options.len() > 1 {
                    anvil_ui::chrome::setting_row(ui, text(lang, "Профиль"), |ui| {
                        no_match_touched = widgets::select(
                            ui,
                            &mut fallback_profile_choice,
                            &profile_option_refs,
                            210.0,
                        )
                        .changed()
                            || no_match_touched;
                    });
                }
                if container_options.len() > 1 {
                    anvil_ui::chrome::setting_row(ui, text(lang, "Контейнер"), |ui| {
                        no_match_touched = widgets::select(
                            ui,
                            &mut fallback_container_choice,
                            &container_option_refs,
                            210.0,
                        )
                        .changed()
                            || no_match_touched;
                    });
                }
                let candidate_profile = rule_editor_profile_ref(
                    fb_disc.as_ref(),
                    container_profile_id.as_deref(),
                    fallback_profile_choice,
                    fallback_container_choice,
                );
                fallback_candidate = if fallback_choice > 0 && !fb_norm.is_empty() {
                    Some(crate::config::FallbackTarget {
                        browser: fb_norm.clone(),
                        profile: candidate_profile,
                    })
                } else {
                    None
                };
                }
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Если ни одно правило не совпало, а запустить нельзя однозначно, открывается окно выбора: несколько запущенных браузеров, недоступный запасной браузер или ошибка запуска. Удержанный Shift всегда показывает окно выбора.",
                ),
            );
        });
        let no_match_changed = no_match_touched
            && (no_match != self.config.no_match
                || fallback_candidate != self.config.no_match_fallback);
        ui.add_space(14.0);
        // Горячая клавиша буфера: собственный ярлык в меню «Пуск» создаётся
        // только кнопкой здесь и только по своему пути (см. hotkey_shortcut);
        // запись сочетания слушает события ввода, пока идёт.
        self.poll_clipboard_capture(ui);
        group_label(ui, p, text(lang, "Горячая клавиша"));
        ui.add_space(6.0);
        let mut record_clicked = false;
        let mut create_clicked = false;
        let mut remove_clicked = false;
        let shortcut_exists = matches!(
            self.clipboard_status,
            crate::hotkey_shortcut::ShortcutStatus::Ours { .. }
        );
        // Без гейта по persist: снимки не сохраняют (обработчики сами
        // возвращаются без persist), кнопки в демо выглядят как живые.
        let can_change_shortcut = !matches!(
            self.clipboard_status,
            crate::hotkey_shortcut::ShortcutStatus::Foreign
                | crate::hotkey_shortcut::ShortcutStatus::Unreadable(_)
        );
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(text(lang, "Ссылка из буфера обмена"))
                        .font(anvil_ui::semibold(14.0))
                        .color(p.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let chosen = self
                        .clipboard_hotkey
                        .map(|h| h.display())
                        .unwrap_or_else(|| "—".to_string());
                    widgets::mono(ui, &chosen, None);
                });
            });
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Создаёт собственный ярлык в меню «Пуск» (программы → Switcheroo) с горячей клавишей: нажатие запускает Switcheroo с --clipboard, и только тогда читается буфер. Фонового процесса нет, чужие ярлыки не меняются.",
                ),
            );
            if self.clipboard_capture {
                ui.add_space(4.0);
                widgets::note(
                    ui,
                    text(lang, "Нажмите сочетание клавиш… Esc — отмена"),
                );
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if widgets::button(ui, widgets::Kind::Secondary, None, text(lang, "Записать"))
                    .clicked()
                {
                    record_clicked = true;
                }
                ui.add_enabled_ui(can_change_shortcut && !self.clipboard_capture, |ui| {
                    let label = if shortcut_exists {
                        text(lang, "Обновить ярлык")
                    } else {
                        text(lang, "Создать ярлык")
                    };
                    if widgets::button(ui, widgets::Kind::Primary, None, label).clicked() {
                        create_clicked = true;
                    }
                });
                ui.add_enabled_ui(can_change_shortcut && shortcut_exists, |ui| {
                    if widgets::button(
                        ui,
                        widgets::Kind::Secondary,
                        None,
                        text(lang, "Удалить ярлык"),
                    )
                    .clicked()
                    {
                        remove_clicked = true;
                    }
                });
            });
            ui.add_space(8.0);
            // Состояние своего файла рядом с местом действия: чужой и
            // непрочитанный файл виден сразу, кнопки при этом недоступны.
            match &self.clipboard_status {
                crate::hotkey_shortcut::ShortcutStatus::Missing => {
                    ui.label(
                        RichText::new(text(lang, "Ярлык не создан"))
                            .size(13.0)
                            .color(p.weak),
                    );
                }
                crate::hotkey_shortcut::ShortcutStatus::Ours { hotkey: Some(hk) } => {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        anvil_ui::icons::paint(ui.painter(), rect, Icon::Check, p.success);
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(fill1(text(lang, "Ярлык создан: {}"), &hk.display()))
                                .size(13.0)
                                .color(p.success),
                        );
                    });
                }
                crate::hotkey_shortcut::ShortcutStatus::Ours { hotkey: None } => {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        anvil_ui::icons::paint(ui.painter(), rect, Icon::Warning, p.warning);
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(text(lang, "Ярлык создан, горячая клавиша не задана"))
                                .size(13.0)
                                .color(p.warning),
                        );
                    });
                }
                crate::hotkey_shortcut::ShortcutStatus::Foreign => {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        anvil_ui::icons::paint(ui.painter(), rect, Icon::Warning, p.warning);
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(text(
                                lang,
                                "Файл по этому пути уже есть, но это не наш ярлык — он не будет изменён.",
                            ))
                            .size(13.0)
                            .color(p.warning),
                        )
                        .on_hover_text(text(
                            lang,
                            "Файл по этому пути уже есть, но это не наш ярлык — он не будет изменён.",
                        ));
                    });
                }
                crate::hotkey_shortcut::ShortcutStatus::Unreadable(detail) => {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        anvil_ui::icons::paint(ui.painter(), rect, Icon::Warning, p.danger);
                        ui.add_space(5.0);
                        let line =
                            fill1(text(lang, "Состояние ярлыка неизвестно: {}"), detail);
                        ui.label(RichText::new(line.clone()).size(13.0).color(p.danger))
                            .on_hover_text(line);
                    });
                }
            }
            // Итог последнего действия — тут же, ошибка целиком в подсказке.
            match &self.clipboard_result {
                Some(Ok(message)) => {
                    ui.add_space(4.0);
                    ui.label(RichText::new(message).size(13.0).color(p.success));
                }
                Some(Err(message)) => {
                    ui.add_space(4.0);
                    let fitted = fit_to_width(
                        ui,
                        message,
                        FontId::proportional(13.0),
                        ui.available_width(),
                    );
                    ui.label(RichText::new(fitted).size(13.0).color(p.danger))
                        .on_hover_text(message.clone());
                }
                None => {}
            }
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Если сочетание уже занято другой программой, Windows может не показать ошибку: ярлык создастся, но клавиша не сработает — выберите другое сочетание.",
                ),
            );
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Ярлык указывает на текущий exe: пересборка по тому же пути подхватится сама, после переезда exe нажмите «Обновить ярлык»; удалённый exe ярлык не запустит.",
                ),
            );
        });
        if record_clicked {
            self.clipboard_capture = !self.clipboard_capture;
            self.clipboard_result = None;
        }
        if create_clicked {
            self.create_clipboard_shortcut();
        }
        if remove_clicked {
            self.remove_clipboard_shortcut();
        }
        ui.add_space(14.0);
        group_label(ui, p, anvil_ui::lang::tr(&ctx, "Обновления"));
        ui.add_space(6.0);
        let updates_before = (common.check_updates, common.prerelease);
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::switch(
                ui,
                &mut common.check_updates,
                anvil_ui::lang::tr(&ctx, "Проверять при запуске"),
            );
            group_divider(ui, p);
            ui.add_enabled_ui(common.check_updates, |ui| {
                widgets::switch(
                    ui,
                    &mut common.prerelease,
                    anvil_ui::lang::tr(&ctx, "Предлагать пред-выпуски"),
                );
            });
            ui.add_space(4.0);
            widgets::note(
                ui,
                anvil_ui::lang::tr(
                    &ctx,
                    "Программа сама узнаёт о новых версиях на GitHub. Больше ничего наружу не отправляет.",
                ),
            );
        });
        let updates_changed = (common.check_updates, common.prerelease) != updates_before;
        let clean_changed = clean_tracking != self.config.clean_tracking;
        let tie_changed = ask_on_rule_tie != self.config.ask_on_rule_tie;
        let files_changed = local_files != self.config.local_files;
        if dirty
            || appearance_changed
            || updates_changed
            || clean_changed
            || links_changed
            || no_match_changed
            || tie_changed
            || files_changed
        {
            let theme_before = self.config.theme;
            crate::updates::apply_common_settings(&mut self.config, &common);
            self.config.clean_tracking = clean_tracking;
            self.config.unwrap_known_links = unwrap_known_links;
            self.config.open_safelinks_directly = open_safelinks_directly;
            if no_match_changed {
                self.config.no_match = no_match;
                self.config.no_match_fallback = fallback_candidate;
            }
            self.config.ask_on_rule_tie = ask_on_rule_tie;
            self.config.local_files = local_files;
            if appearance_changed {
                self.config.theme = theme_cfg;
                crate::accent::apply_theme(&ctx, theme_cfg);
                // Смена масштаба: окно вырастет парным ресайзом со следующего
                // кадра (`logic`), высота — текущая в базовых точках, место
                // и прокрутка не теряются (состояние ScrollArea не сбрасывается).
                if font_scale != self.config.font_scale_pct() && self.shots.is_none() {
                    self.pending_zoom_height = Some(self.last_height);
                }
                self.config.font_scale = font_scale;
                self.config.picker_density = picker_density;
                self.config.picker_position = picker_position;
                ctx.set_zoom_factor(crate::accent::zoom_factor(font_scale));
                self.config.language = kit_lang;
                self.lang = kit_lang.to_kit();
                anvil_ui::lang::set_language(&ctx, self.lang);
            } else if theme_before == crate::config::ThemeCfg::HighContrastSystem {
                // apply_common_settings вернул тему из кита (System):
                // выбор HC и override в контексте не трогаем.
                self.config.theme = crate::config::ThemeCfg::HighContrastSystem;
            }
            self.save();
        }
        ui.add_space(14.0);
        group_label(ui, p, text(lang, "Данные"));
        ui.add_space(6.0);
        let mut export_clicked = false;
        let mut import_clicked = false;
        let mut reset_clicked = false;
        let mut open_folder_clicked = false;
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if widgets::button(
                ui,
                widgets::Kind::Secondary,
                None,
                text(lang, "Экспорт настроек"),
            )
            .clicked()
            {
                export_clicked = true;
            }
            ui.add_space(8.0);
            let has_backups = !self.backup_files.is_empty();
            let options: Vec<(usize, String)> = if has_backups {
                self.backup_files
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        (
                            i,
                            p.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        )
                    })
                    .collect()
            } else {
                vec![(0, text(lang, "Резервных копий нет").to_string())]
            };
            let option_refs: Vec<(usize, &str)> =
                options.iter().map(|(i, s)| (*i, s.as_str())).collect();
            ui.horizontal(|ui| {
                ui.add_enabled_ui(has_backups, |ui| {
                    let _ =
                        widgets::select(ui, &mut self.backup_choice, &option_refs, 252.0).changed();
                });
                ui.add_enabled_ui(has_backups, |ui| {
                    if widgets::button(ui, widgets::Kind::Secondary, None, text(lang, "Импорт"))
                        .clicked()
                    {
                        import_clicked = true;
                    }
                });
            });
            ui.add_space(6.0);
            // Итог — рядом с причиной: ошибка поверх прочего, затем точный путь
            // созданной копии (моно, обрезан по ширине карточки, полный — в
            // подсказке: окно путь не раздвигает), затем прочие итоги.
            match &self.data_result {
                Some(Err(err)) => {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        anvil_ui::icons::paint(ui.painter(), rect, Icon::Warning, p.danger);
                        ui.add_space(5.0);
                        let fitted =
                            fit_to_width(ui, err, FontId::monospace(12.5), ui.available_width());
                        widgets::mono(ui, &fitted, Some(p.danger)).on_hover_text(err.clone());
                    });
                }
                _ if self.exported_path.is_some() => {
                    let full = self
                        .exported_path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        anvil_ui::icons::paint(ui.painter(), rect, Icon::Check, p.success);
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(text(lang, "Сохранено:"))
                                .size(13.0)
                                .color(p.success),
                        );
                        ui.add_space(4.0);
                        let fitted =
                            fit_to_width(ui, &full, FontId::monospace(12.5), ui.available_width());
                        widgets::mono(ui, &fitted, Some(p.success)).on_hover_text(full.clone());
                    });
                }
                Some(Ok(message)) => {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        anvil_ui::icons::paint(ui.painter(), rect, Icon::Check, p.success);
                        ui.add_space(5.0);
                        let fitted = fit_to_width(
                            ui,
                            message,
                            FontId::proportional(13.0),
                            ui.available_width(),
                        );
                        ui.label(RichText::new(fitted).size(13.0).color(p.success))
                            .on_hover_text(message.clone());
                    });
                }
                None => {
                    let _ = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                }
            }
            ui.add_space(4.0);
            if text_action(ui, p, text(lang, "Открыть папку"), false, p.weak, true).clicked()
            {
                open_folder_clicked = true;
            }
            ui.add_space(2.0);
            group_divider(ui, p);
            ui.add_space(8.0);
            if widgets::button(
                ui,
                widgets::Kind::Danger,
                None,
                text(lang, "Сбросить настройки"),
            )
            .clicked()
            {
                reset_clicked = true;
            }
        });
        if export_clicked {
            self.export_settings();
        }
        if import_clicked {
            self.request_import();
        }
        if open_folder_clicked {
            self.open_backups_folder();
        }
        if reset_clicked && self.persist {
            self.data_result = None;
            self.data_confirm = Some(DataConfirm::Reset);
        }

        ui.add_space(14.0);
        // Журнал открытий — отдельной группой после «Данных» (#14).
        self.journal_group(ui, p);
        ui.add_space(14.0);
        // Строка «О программе» — та же групповая поверхность, что у остальных
        // групп: кромка `surface_border`, отступ содержимого 14, подложка
        // hover внутри кромки и кольцо фокуса при доступе с клавиатуры.
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
        crate::switcheroo_ui::group_surface(ui, p, rect);
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect.shrink(1.0), anvil_ui::theme::radius::CARD, p.hover);
        }
        widgets::focus_ring(ui, rect, &resp, anvil_ui::theme::radius::CARD);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                anvil_ui::lang::tr(&ctx, "О программе"),
            )
        });
        let about_clicked = resp.clicked();
        resp.on_hover_cursor(CursorIcon::PointingHand);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(14.0);
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                anvil_ui::icons::paint(ui.painter(), icon_rect, Icon::Info, p.weak);
                ui.add_space(10.0);
                ui.label(RichText::new(anvil_ui::lang::tr(&ctx, "О программе")).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new("›").color(p.weak));
                    ui.add_space(8.0);
                    widgets::mono(ui, env!("CARGO_PKG_VERSION"), None);
                });
            });
        });
        if about_clicked {
            self.about_open = true;
        }
    }
}

trait ClonedBrowser {
    fn cloned_browser(&self) -> Option<Browser>;
}

impl ClonedBrowser for Option<&Browser> {
    fn cloned_browser(&self) -> Option<Browser> {
        self.cloned()
    }
}

/// Демо-настройки сцен снимков: выдуманные браузеры, правила и свои записи.
fn demo_config() -> Settings {
    let demos = crate::picker::demo_browsers();
    let norm = |i: usize| normalize_exe(&demos[i].exe);
    let offline = normalize_exe(r"C:\Tools\offline.exe");
    let mut settings = Settings {
        custom: vec![CustomEntry {
            name: "Offline Browser".to_string(),
            command: r"C:\Tools\offline.exe".to_string(),
            args: vec!["%1".to_string()],
        }],
        rules: vec![
            Rule {
                pattern: "ru.youtube.com".to_string(),
                target: norm(0),
                enabled: true,
                profile: Some(crate::rules::ProfileRef {
                    profile: "Default".to_string(),
                    container: None,
                }),
                action: crate::rules::RuleAction::ShowPicker,
                source_exe: None,
                app_window: false,
                rewrite: None,
                protocol: None,
            },
            Rule {
                pattern: "us.youtube.com".to_string(),
                target: offline.clone(),
                enabled: true,
                profile: None,
                action: crate::rules::RuleAction::DoNothing,
                source_exe: None,
                app_window: false,
                rewrite: None,
                protocol: None,
            },
            Rule {
                pattern: "youtube.com".to_string(),
                target: norm(2),
                enabled: true,
                profile: None,
                action: crate::rules::RuleAction::Open,
                source_exe: None,
                app_window: false,
                rewrite: None,
                protocol: None,
            },
            Rule {
                pattern: "*.com".to_string(),
                target: norm(1),
                enabled: true,
                profile: None,
                action: crate::rules::RuleAction::Open,
                source_exe: Some(r"c:\tools\mail.exe".to_string()),
                app_window: false,
                rewrite: None,
                protocol: None,
            },
        ],
        // Демо локальных файлов: переключатель включён, два выдуманных правила папок
        // (включённое с профилем и выключенное) — группа видна на снимках вкладки правил.
        local_files: true,
        file_rules: vec![
            crate::file_link::FileRule {
                folder: r"C:\Example\Docs".to_string(),
                target: norm(0),
                enabled: true,
                profile: Some(crate::rules::ProfileRef {
                    profile: "Default".to_string(),
                    container: None,
                }),
            },
            crate::file_link::FileRule {
                folder: r"C:\Example\Archive\2026".to_string(),
                target: norm(2),
                enabled: false,
                profile: None,
            },
        ],
        profiles: vec![crate::config::BrowserProfiles {
            browser: norm(0),
            default: Some("Default".to_string()),
            hidden: vec!["Profile 3".to_string()],
            default_containers: Vec::new(),
            hidden_containers: Vec::new(),
        }],
        // Демо снимка программной вкладки: запасной режим с целью — видны
        // селекты браузера/профиля; браузер выдуманный.
        no_match: crate::config::NoMatchAction::FallbackBrowser,
        no_match_fallback: Some(crate::config::FallbackTarget {
            browser: norm(0),
            profile: Some(crate::rules::ProfileRef {
                profile: "Default".to_string(),
                container: None,
            }),
        }),
        ..Settings::default()
    };
    settings.set_hidden(&norm(2), true);
    settings
}

impl SettingsApp {
    /// Группа «Журнал открытий» (#14) во вкладке «Настройки» после
    /// «Данных»: переключатель необязательного журнала, путь и счётчики
    /// файла, поиск по записям и очистка с подтверждением — всё в одной
    /// карточке группы, список внутри неё же (своя прокручиваемая область
    /// 200px; страница крутится снаружи целиком, список — внутри, колесо
    /// над списком крутит список). Записи с конца файла (новые сверху, не
    /// больше 200), строкой вида «время · источник · причина · цель ·
    /// итог» (длинное режется с подсказкой) и моно-строкой адресов;
    /// адреса в записях — только `scheme://host`.
    fn journal_group(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let lang = self.lang;
        if !self.journal_loaded && self.shots.is_none() {
            if let Some(dir) = crate::journal::journal_dir() {
                self.journal_entries = crate::journal::load_all(&dir);
                self.journal_bytes = crate::journal::stats_in(&dir).1;
            }
            self.journal_loaded = true;
        }
        let source_label = |code: &str| match code {
            "cli" => text(lang, "Из командной строки"),
            "ipc" => text(lang, "Из другого экземпляра"),
            "clipboard" => text(lang, "Из буфера обмена"),
            _ => text(lang, "Из проверки в настройках"),
        };
        let decision_label = |code: &str| match code {
            "rule" => text(lang, "Правило"),
            "rule-tie" => text(lang, "Ничья правил"),
            "fallback" => text(lang, "Запасной браузер"),
            "only-running" => text(lang, "Единственный запущенный"),
            "user" => text(lang, "Выбор пользователя"),
            _ => text(lang, "Окно выбора"),
        };
        let result_label = |code: &str| match code {
            "launched" => text(lang, "Запущено"),
            "failed" => text(lang, "Не удалось"),
            "suppressed" => text(lang, "Подавлено"),
            _ => text(lang, "Окно выбора"),
        };
        group_label(ui, p, text(lang, "Журнал открытий"));
        ui.add_space(6.0);
        let mut enabled = self.config.journal_enabled;
        let mut clear_clicked = false;
        let filtered = crate::journal::filter_entries(&self.journal_entries, &self.journal_query);
        rest_group_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::switch(ui, &mut enabled, text(lang, "Вести журнал решений"));
            ui.add_space(4.0);
            widgets::note(
                ui,
                text(
                    lang,
                    "Записывает время, источник, схему и хост адреса до и после подготовки, решившее правило или режим, цель (имя файла браузера) и итог запуска — локально, в journal.jsonl рядом с настройками (до 1 МиБ, со сдвинутой копией — до 2 МиБ). Путь, параметры и фрагмент адреса не пишутся; приватные и оконные запуски не записываются вовсе. Ошибка записи журнал молча пропускает и запуск не мешает.",
                ),
            );
            group_divider(ui, p);
            // Путь файла и счётчики — тем же приёмом, что путь копии в
            // «Данных»: моноширинно по ширине карточки, полный — в подсказке.
            let display_path = if self.shots.is_some() {
                PathBuf::from(r"C:\Users\Example\AppData\Local\Switcheroo\journal.jsonl")
            } else {
                crate::journal::journal_path().unwrap_or_default()
            };
            let full = display_path.display().to_string();
            if !full.is_empty() {
                let fitted =
                    fit_to_width(ui, &full, FontId::monospace(12.5), ui.available_width());
                widgets::mono(ui, &fitted, Some(p.weak)).on_hover_text(full);
                ui.add_space(4.0);
            }
            ui.label(
                RichText::new(fill2(
                    text(lang, "{} записей, {} байт"),
                    &self.journal_entries.len().to_string(),
                    &self.journal_bytes.to_string(),
                ))
                .size(13.0)
                .color(p.text),
            );
            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.journal_query)
                    .hint_text(text(lang, "Поиск по журналу"))
                    .desired_width(ui.available_width()),
            );
            ui.add_space(8.0);
            let can_clear = !self.journal_entries.is_empty() && self.shots.is_none();
            ui.add_enabled_ui(can_clear, |ui| {
                if widgets::button(ui, widgets::Kind::Danger, None, text(lang, "Очистить журнал"))
                    .clicked()
                {
                    clear_clicked = true;
                }
            });
            match &self.journal_result {
                Some(Ok(message)) => {
                    ui.add_space(6.0);
                    ui.label(RichText::new(message).size(13.0).color(p.success));
                }
                Some(Err(err)) => {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(13.0).color(p.danger));
                }
                None => {}
            }
            group_divider(ui, p);
            if self.journal_entries.is_empty() {
                let note = if enabled {
                    text(lang, "Журнал пуст")
                } else {
                    text(
                        lang,
                        "Журнал выключен: включите переключатель выше, и решения начнут записываться.",
                    )
                };
                widgets::note(ui, note);
            } else if filtered.is_empty() {
                widgets::note(ui, text(lang, "Ничего не найдено"));
            } else {
                // Список внутри карточки группы: своя область 200px с
                // прокруткой (`min_scrolled_height` держит её высоту и в
                // прокрутке страницы — проверено снимками), страница
                // крутится снаружи целиком.
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .min_scrolled_height(200.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if filtered.len() > 200 {
                            widgets::note(
                                ui,
                                fill2(
                                    text(lang, "Показано {} из {} записей"),
                                    "200",
                                    &filtered.len().to_string(),
                                ),
                            );
                            group_divider(ui, p);
                        }
                        for (i, entry) in filtered.iter().rev().take(200).enumerate() {
                            if i > 0 {
                                group_divider(ui, p);
                            }
                            let line1 = format!(
                                "{} · {} · {} · {} · {}",
                                crate::journal::short_time(&entry.ts),
                                source_label(&entry.source),
                                decision_label(&entry.decision),
                                entry.target.as_deref().unwrap_or("—"),
                                result_label(&entry.result),
                            );
                            let fitted1 = fit_to_width(
                                ui,
                                &line1,
                                anvil_ui::semibold(13.0),
                                ui.available_width(),
                            );
                            ui.label(
                                RichText::new(fitted1)
                                    .font(anvil_ui::semibold(13.0))
                                    .color(p.text),
                            )
                            .on_hover_text(line1);
                            ui.add_space(2.0);
                            let mut detail = if entry.url_before == entry.url_after {
                                entry.url_after.clone()
                            } else {
                                format!("{} → {}", entry.url_before, entry.url_after)
                            };
                            if let Some(rule) = &entry.rule {
                                detail.push_str(&format!(" · {rule}"));
                            }
                            let fitted2 = fit_to_width(
                                ui,
                                &detail,
                                FontId::monospace(12.5),
                                ui.available_width(),
                            );
                            ui.label(
                                RichText::new(fitted2)
                                    .font(FontId::monospace(12.5))
                                    .color(p.weak),
                            )
                            .on_hover_text(detail);
                            ui.add_space(4.0);
                        }
                    });
            }
        });
        if enabled != self.config.journal_enabled {
            self.config.journal_enabled = enabled;
            self.journal_result = None;
            self.save();
        }
        if clear_clicked && self.persist {
            self.journal_result = None;
            self.data_confirm = Some(DataConfirm::ClearJournal);
        }
    }
}

impl SettingsApp {
    /// Общая логика кадра для обоих запусков: eframe зовёт её из
    /// `App::logic`, d3d-окно — в начале `Content::ui` того же кадра.
    fn logic(&mut self, ctx: &egui::Context) {
        if self.shots.is_some() {
            let _ = self.run_shot_step(ctx);
        } else {
            // Парный ресайз после смены масштаба: зум применён на входе этого
            // кадра (`set_zoom_factor` действует со следующего прохода), и
            // теперь бэкенд умножит базовые точки команд на новые
            // `pixels_per_point` — физическое окно вырастет пропорционально
            // зуму, точек в нём останется столько же. Границы шлются первыми:
            // старый физический максимум при новом зуме резал бы рост.
            if let Some(height) = self.pending_zoom_height {
                let target = crate::accent::zoom_factor(self.config.font_scale_pct());
                if (ctx.zoom_factor() - target).abs() < 0.001 {
                    // Windows/d3d: команды viewport там игнорируются, окно
                    // ставится прямыми вызовами сохранённого `Window`;
                    // non-Windows — прежние команды eframe.
                    #[cfg(windows)]
                    if let Some(window) = &self.window {
                        let ppp = ctx.pixels_per_point();
                        window.set_limits(
                            Vec2::new(WIDTH, crate::config::WINDOW_MIN_HEIGHT),
                            Vec2::new(WIDTH, crate::config::WINDOW_MAX_HEIGHT),
                            ppp,
                        );
                        window.set_inner_size(Vec2::new(WIDTH, height), ppp);
                    }
                    #[cfg(not(windows))]
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(
                            WIDTH,
                            crate::config::WINDOW_MIN_HEIGHT,
                        )));
                        ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(Vec2::new(
                            WIDTH,
                            crate::config::WINDOW_MAX_HEIGHT,
                        )));
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                            WIDTH, height,
                        )));
                    }
                    self.pending_zoom_height = None;
                    self.awaiting_zoom_height = Some(height);
                }
            }
            // Принятый по каналу адрес — тот же исход, что у тест-кнопки «Открыть»:
            // окно закрывается, main маршрутизирует адрес после настроек.
            // Несколько адресов подряд: побеждает последний.
            let incoming = crate::ipc::drain_incoming();
            if let Some(last) = incoming.last() {
                *self.outcome.lock().unwrap() = Some(last.clone());
                self.close_after_test = true;
            }
            // Контекст принятого сообщения (источник, `force_picker`) уходит
            // маршруту целиком — замена адреса его не сбрасывает.
            if crate::ipc::server_alive() {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            // Возврат фокуса (из Параметров после «Браузер по умолчанию…»):
            // выбор http/https мог измениться — перечитать диагностику.
            let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
            if focused && !self.system_focused {
                self.refresh_system_diag();
                self.refresh_test_running();
                self.refresh_clipboard_status();
            }
            self.system_focused = focused;
            // Правка полей проверки — повод освежить снимок запущенных:
            // проверка ссылки обещает тот же маршрут, что живой вход.
            let inputs = (self.test_url.clone(), self.test_source_exe.clone());
            if inputs != self.test_inputs_seen {
                self.test_inputs_seen = inputs;
                self.refresh_test_running();
            }
        }
    }

    /// Общий кадр окна для обоих запусков (тело прежнего `App::ui`).
    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if let Some(rect) = ctx.input(|i| i.viewport().inner_rect)
            && rect.height() > 0.0
        {
            // После ресайза масштаба переходный кадр видит высоту в точках,
            // уменьшенную новым зумом до прихода физического размера:
            // такую в `last_height` не берём, пока окно не вернётся к базе.
            match self.awaiting_zoom_height {
                Some(expected) if (rect.height() - expected).abs() > 2.0 => {}
                Some(_) => {
                    self.last_height = rect.height();
                    self.awaiting_zoom_height = None;
                }
                None => {
                    self.last_height = rect.height();
                }
            }
        }
        let p = Palette::of_ctx(&ctx);
        self.poll_updater();
        ui.painter()
            .rect_filled(ui.max_rect(), CornerRadius::ZERO, p.bg);
        let lang = self.lang;
        egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                settings_tabs(ui, &p, lang, &mut self.tab);
                ui.add_space(12.0);
                if let Some(err) = self.save_error.clone() {
                    // Отказ записи настроек: виден на любой вкладке рядом с
                    // местом действия, повтор — только запись (изменение уже
                    // применено в памяти, повторные действия не дублируются).
                    error_line(ui, &p, text(lang, "Не удалось сохранить настройки"));
                    ui.horizontal(|ui| {
                        ui.add_space(19.0);
                        // Моноширинный текст ОС может быть длинным — переносим,
                        // а не режем краем окна.
                        ui.add(
                            egui::Label::new(
                                RichText::new(&err)
                                    .font(FontId::monospace(13.0))
                                    .color(p.danger),
                            )
                            .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    });
                    ui.add_space(2.0);
                    let retry = text_action(
                        ui,
                        &p,
                        text(lang, "Повторить сохранение"),
                        true,
                        p.accent_text,
                        true,
                    )
                    .clicked();
                    if retry {
                        self.save();
                    }
                    ui.add_space(8.0);
                }
                let body_h = ui.available_height();
                let scroll_output = egui::ScrollArea::vertical()
                    .max_height(body_h)
                    .min_scrolled_height(body_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        1 => self.rules_tab(ui, &p),
                        2 => self.program_tab(ui, &p),
                        _ => self.browsers_tab(ui, &p),
                    });
                // Снимки с прокруткой (`--scroll-bottom`/`--scroll-frac`): тело
                // вкладки на долю спуска, чтобы нужная группа попала в кадр
                // целиком по частям (живое окно не трогаем).
                let scroll_frac = self
                    .shots
                    .as_ref()
                    .and_then(|shots| shots.queue.front())
                    .map_or(0.0, |item| item.scroll_frac);
                if scroll_frac > 0.0 {
                    let mut state = scroll_output.state;
                    let span =
                        (scroll_output.content_size.y - scroll_output.inner_rect.height()).max(0.0);
                    state.offset.y = span * scroll_frac.clamp(0.0, 1.0);
                    state.store(&ctx, scroll_output.id);
                }
                let _ = body_h;
            });
        self.browser_editor_dialog(&ctx, &p);
        self.rule_editor_dialog(&ctx, &p);
        self.delete_dialog(&ctx, &p);
        self.data_confirm_dialog(&ctx, &p);
        self.about_dialog(&ctx, &p);
        if self.close_after_test {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Сохранение на выходе: высота окна в настройки и запись файла.
    /// На non-Windows зовётся из eframe `on_exit`, на Windows — из `Drop`
    /// (у d3d-содержимого отдельного хука выхода нет); флаг `exited`
    /// держит работу ровно один раз при любом пути.
    fn exit(&mut self) {
        if self.exited {
            return;
        }
        self.exited = true;
        if self.persist {
            self.config.set_window_height(self.last_height);
            SettingsApp::save(self);
        }
    }
}

impl eframe::App for SettingsApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ui(ui);
    }

    fn on_exit(&mut self) {
        self.exit();
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        anvil_ui::chrome::clear_color(visuals, crate::accent::MAGENTA)
    }
}

/// Windows-запуск на Direct3D (`anvil_d3d` через `crate::d3d`): логика идёт
/// перед кадром, как `App::logic` у eframe; закрытие/снимок — по-прежнему
/// командами egui (`Close`/`Screenshot`), остальное — прямой `Window`.
#[cfg(windows)]
impl anvil_d3d::Content for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.logic(&ctx);
        self.ui(ui);
    }

    fn clear(&self, ctx: &egui::Context) -> egui::Color32 {
        let c = anvil_ui::chrome::clear_color(&ctx.global_style().visuals, crate::accent::MAGENTA);
        egui::Color32::from_rgba_unmultiplied(
            (c[0] * 255.0).round() as u8,
            (c[1] * 255.0).round() as u8,
            (c[2] * 255.0).round() as u8,
            (c[3] * 255.0).round() as u8,
        )
    }
}

/// Windows-путь сохранения на выходе: d3d-цикл уничтожает содержимое при
/// закрытии окна, `Drop` зовёт общий `exit` ровно один раз (флаг внутри).
#[cfg(windows)]
impl Drop for SettingsApp {
    fn drop(&mut self) {
        self.exit();
    }
}

/// Обычный запуск окна настроек (без URL и по `--settings`).
/// `Ok(Some(message))` — из тест-строки «Открыть» или по IPC запрошено
/// сообщение для маршрутизации (адрес с контекстом целиком);
/// `Ok(None)` — обычное закрытие без адреса.
pub fn run_settings(config: Settings) -> Result<Option<crate::ipc::Incoming>, ExitCode> {
    // Убрать следы прошлого самообновления (`.old-<метка>` рядом с exe).
    anvil_update::cleanup();
    crate::ipc::start_server_once();
    let initial_h = config.settings_window_height();
    let outcome: std::sync::Arc<std::sync::Mutex<Option<crate::ipc::Incoming>>> =
        std::sync::Arc::new(std::sync::Mutex::new(None));
    let outcome_for_app = outcome.clone();
    // Стартовый размер и границы — базовые точки × зум из настроек: окно
    // создаётся при факторе 1.0, зум ставится в конструкторе (см.
    // `accent::builder_size`); высота хранится в настройках в базовых
    // точках и после зума занимает те же точки (дефект D-A аудита).
    let zoom = crate::accent::zoom_factor(config.font_scale_pct());
    // Windows: Direct3D-окно; размеры и границы — те же значения, что шли
    // в исходный `ViewportBuilder` (базовые точки × зум на старте).
    #[cfg(windows)]
    let result = {
        let size = crate::accent::builder_size([WIDTH, initial_h], zoom);
        let min = crate::accent::builder_size([WIDTH, crate::config::WINDOW_MIN_HEIGHT], zoom);
        let max = crate::accent::builder_size([WIDTH, crate::config::WINDOW_MAX_HEIGHT], zoom);
        let options = crate::d3d::Options {
            title: "Switcheroo".to_string(),
            size: Vec2::new(size[0], size[1]),
            min: Some(Vec2::new(min[0], min[1])),
            max: Some(Vec2::new(max[0], max[1])),
            position: None,
            centered: true,
            resizable: true,
            screenshot: false,
            icon: crate::picker::window_icon_data(),
        };
        match crate::d3d::run(options, move |ctx, window| {
            let mut app = SettingsApp::new(ctx, config, outcome_for_app);
            app.window = Some(window);
            Box::new(app) as Box<dyn anvil_d3d::Content>
        }) {
            Ok(()) => Ok(outcome.lock().unwrap().take()),
            Err(err) => {
                eprintln!("switcheroo: {err}");
                Err(ExitCode::from(1))
            }
        }
    };
    #[cfg(not(windows))]
    let result = {
        let mut options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Switcheroo")
                .with_inner_size(crate::accent::builder_size([WIDTH, initial_h], zoom))
                .with_min_inner_size(crate::accent::builder_size(
                    [WIDTH, crate::config::WINDOW_MIN_HEIGHT],
                    zoom,
                ))
                .with_max_inner_size(crate::accent::builder_size(
                    [WIDTH, crate::config::WINDOW_MAX_HEIGHT],
                    zoom,
                ))
                .with_resizable(true),
            centered: true,
            persist_window: false,
            ..Default::default()
        };
        if let Some(icon) = crate::picker::window_icon_data() {
            options.viewport = options.viewport.with_icon(icon);
        }
        match eframe::run_native(
            "Switcheroo",
            options,
            Box::new(move |cc| {
                Ok(Box::new(SettingsApp::new(
                    &cc.egui_ctx,
                    config,
                    outcome_for_app,
                )))
            }),
        ) {
            Ok(()) => Ok(outcome.lock().unwrap().take()),
            Err(err) => {
                eprintln!("switcheroo: {err}");
                Err(ExitCode::from(1))
            }
        }
    };
    result
}

/// Запуск окна настроек для снимков `--screenshot --scene settings`.
pub fn run_screenshots(shots: Shots) -> ExitCode {
    let failed = shots.failed.clone();
    // Windows: то же снимковое окно на Direct3D за экраном (`screenshot:
    // true` — снимок кадра по команде egui, позиция логическая).
    #[cfg(windows)]
    let result = {
        let options = crate::d3d::Options {
            title: "Switcheroo screenshots".to_string(),
            size: Vec2::new(shots.size[0], shots.size[1]),
            min: None,
            max: None,
            position: Some(egui::Pos2::new(-4000.0, -4000.0)),
            centered: false,
            resizable: false,
            screenshot: true,
            icon: crate::picker::window_icon_data(),
        };
        match crate::d3d::run(options, move |ctx, window| {
            let mut app = SettingsApp::shots(ctx, shots);
            app.window = Some(window);
            Box::new(app) as Box<dyn anvil_d3d::Content>
        }) {
            Ok(()) if failed.load(std::sync::atomic::Ordering::Relaxed) => {
                eprintln!("switcheroo: a screenshot could not be written");
                ExitCode::from(1)
            }
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("switcheroo: {err}");
                ExitCode::from(1)
            }
        }
    };
    #[cfg(not(windows))]
    let result = {
        let mut options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Switcheroo screenshots")
                .with_inner_size(shots.size)
                .with_position([-4000.0, -4000.0])
                .with_taskbar(false)
                .with_resizable(false),
            persist_window: false,
            persistence_path: Some(shots.persist_path.clone()),
            ..Default::default()
        };
        if let Some(icon) = crate::picker::window_icon_data() {
            options.viewport = options.viewport.with_icon(icon);
        }
        match eframe::run_native(
            "Switcheroo screenshots",
            options,
            Box::new(move |cc| Ok(Box::new(SettingsApp::shots(&cc.egui_ctx, shots)))),
        ) {
            Ok(()) if failed.load(std::sync::atomic::Ordering::Relaxed) => {
                eprintln!("switcheroo: a screenshot could not be written");
                ExitCode::from(1)
            }
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("switcheroo: {err}");
                ExitCode::from(1)
            }
        }
    };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_hotkey_maps_keys_and_requires_a_modifier() {
        use crate::hotkey_shortcut::{Hotkey, MOD_ALT, MOD_CONTROL, MOD_SHIFT};
        assert_eq!(
            hotkey_from_key(Key::B, true, true, false),
            Some(Hotkey {
                modifiers: MOD_CONTROL | MOD_ALT,
                vk: b'B',
            })
        );
        assert_eq!(
            hotkey_from_key(Key::Num7, false, false, true),
            Some(Hotkey {
                modifiers: MOD_SHIFT,
                vk: b'7',
            })
        );
        assert_eq!(
            hotkey_from_key(Key::F12, true, false, false),
            Some(Hotkey {
                modifiers: MOD_CONTROL,
                vk: 0x7B,
            })
        );
        // Без модификатора и служебные клавиши записью не становятся.
        assert_eq!(hotkey_from_key(Key::B, false, false, false), None);
        assert_eq!(hotkey_from_key(Key::Space, true, true, false), None);
        assert_eq!(hotkey_from_key(Key::Escape, true, true, true), None);
        assert_eq!(hotkey_from_key(Key::ArrowDown, true, false, false), None);
    }

    #[test]
    fn capture_decision_never_carries_an_invalid_combination() {
        use crate::hotkey_shortcut::{Hotkey, MOD_ALT, MOD_CONTROL};
        // Допустимое сочетание — записано и только оно уйдёт в настройки.
        assert_eq!(
            capture_decision(Key::B, true, true, false),
            CaptureDecision::Recorded(Hotkey {
                modifiers: MOD_CONTROL | MOD_ALT,
                vk: b'B',
            })
        );
        // Недопустимые (без модификатора, служебные клавиши, голые
        // модификаторы) — Invalid без значения: сохранять нечего, прежний
        // выбор вызывающий не трогает.
        for (key, ctrl, alt, shift) in [
            (Key::B, false, false, false),
            (Key::Space, true, true, false),
            (Key::ArrowDown, true, false, false),
            (Key::Tab, false, true, false),
            (Key::Enter, true, false, true),
        ] {
            assert_eq!(
                capture_decision(key, ctrl, alt, shift),
                CaptureDecision::Invalid,
                "{key:?} ctrl={ctrl} alt={alt} shift={shift}"
            );
        }
        assert_eq!(
            capture_decision(Key::Escape, false, false, false),
            CaptureDecision::Cancelled
        );
    }

    #[test]
    fn stored_hotkey_falls_back_to_suggested() {
        // Нет выбора или он не разбирается — предлагается Ctrl+Alt+B,
        // но сам ярлык от этого не появляется.
        assert_eq!(
            stored_clipboard_hotkey(&Settings::default()),
            crate::hotkey_shortcut::Hotkey::suggested()
        );
        let broken = Settings {
            clipboard_hotkey: Some("Hyper+B".to_string()),
            ..Settings::default()
        };
        assert_eq!(
            stored_clipboard_hotkey(&broken),
            crate::hotkey_shortcut::Hotkey::suggested()
        );
        let chosen = Settings {
            clipboard_hotkey: Some("Shift+F5".to_string()),
            ..Settings::default()
        };
        assert_eq!(
            stored_clipboard_hotkey(&chosen),
            crate::hotkey_shortcut::Hotkey::parse("Shift+F5").unwrap()
        );
    }

    #[test]
    fn every_string_has_english_translation() {
        for (ru, en) in STRINGS {
            assert!(!en.is_empty(), "нет перевода: {ru}");
            assert_ne!(ru, en, "перевод совпадает с ключом: {ru}");
            assert_eq!(text(Lang::Ru, ru), *ru);
            assert_eq!(text(Lang::En, ru), *en);
        }
    }

    #[test]
    fn rule_editor_app_window_only_checked_supported_not_do_nothing() {
        use crate::rules::RuleAction;
        assert!(rule_editor_app_window(true, RuleAction::Open, true));
        assert!(rule_editor_app_window(true, RuleAction::ShowPicker, true));
        assert!(!rule_editor_app_window(true, RuleAction::Open, false));
        assert!(!rule_editor_app_window(true, RuleAction::DoNothing, true));
        assert!(!rule_editor_app_window(false, RuleAction::Open, true));
    }

    #[test]
    fn every_used_string_key_is_translated() {
        let source = include_str!("settings.rs");
        let head = source.split("\n#[cfg(test)]").next().unwrap_or(source);
        let mut used: Vec<&str> = Vec::new();
        for (start, _) in head.match_indices("text(") {
            let rest = &head[start + "text(".len()..];
            let Some(quote) = rest.find('"') else {
                continue;
            };
            let prefix = rest[..quote].trim();
            if prefix != "lang," && prefix != "self.lang," {
                continue;
            }
            let literal = &rest[quote + 1..];
            let Some(end) = literal.find('"') else {
                continue;
            };
            used.push(&literal[..end]);
        }
        assert!(
            !used.is_empty(),
            "сканер ключей ничего не нашёл — он сломан"
        );
        for key in used {
            assert!(
                STRINGS.iter().any(|(ru, _)| *ru == key),
                "нет перевода для «{key}»"
            );
        }
    }

    #[test]
    fn container_extension_hint_matches_picker_in_both_languages() {
        // Подсказка строки контейнера настроек — тот же текст, что в picker
        // (по имени строки): RU-ключ и EN-перевод совпадают дословно.
        const HINT: &str = "Для открытия ссылки в контейнере нужно расширение «Open external links in a container» — оно обрабатывает ext+container:; без него Firefox такой адрес не откроет.";
        assert_eq!(text(Lang::Ru, HINT), HINT);
        assert_eq!(
            text(Lang::En, HINT),
            crate::picker::text(Lang::En, HINT),
            "EN-подсказка настроек разошлась с picker"
        );
        assert_eq!(
            crate::picker::text(Lang::Ru, HINT),
            HINT,
            "picker не знает RU-ключ подсказки контейнера"
        );
        assert!(text(Lang::En, HINT).contains("Open external links in a container"));
    }

    fn test_plain_rule(
        pattern: &str,
        action: crate::rules::RuleAction,
        source: Option<&str>,
    ) -> Rule {
        Rule {
            pattern: pattern.to_string(),
            target: "chrome".to_string(),
            enabled: true,
            profile: None,
            action,
            source_exe: source.map(str::to_string),
            app_window: false,
            rewrite: None,
            protocol: None,
        }
    }

    #[test]
    fn test_summary_keeps_existing_result_strings() {
        use crate::rules::{Match, RuleAction, RuleResolution};
        let open = test_plain_rule("example.com", RuleAction::Open, None);
        let picker = test_plain_rule("example.com", RuleAction::ShowPicker, None);
        let nothing = test_plain_rule("example.com", RuleAction::DoNothing, None);
        let none = RuleResolution::None;
        assert_eq!(
            test_summary(Lang::Ru, &none, true, false, ""),
            "Откроется: окно выбора"
        );
        assert_eq!(
            test_summary(Lang::En, &none, true, false, ""),
            "Will open: the picker window"
        );
        assert_eq!(
            test_summary(
                Lang::Ru,
                &RuleResolution::Winner(Match { rule: &open }),
                true,
                true,
                "Chrome"
            ),
            "Откроется: Chrome — правило example.com"
        );
        assert_eq!(
            test_summary(
                Lang::En,
                &RuleResolution::Winner(Match { rule: &open }),
                true,
                true,
                "Chrome"
            ),
            "Will open: Chrome — rule example.com"
        );
        assert_eq!(
            test_summary(
                Lang::Ru,
                &RuleResolution::Winner(Match { rule: &picker }),
                true,
                true,
                "Chrome"
            ),
            "Откроется: окно выбора — правило example.com, предвыбран Chrome"
        );
        assert_eq!(
            test_summary(
                Lang::Ru,
                &RuleResolution::Winner(Match { rule: &nothing }),
                true,
                true,
                "Chrome"
            ),
            "Не откроется — правило example.com"
        );
        assert_eq!(
            test_summary(
                Lang::En,
                &RuleResolution::Winner(Match { rule: &open }),
                true,
                false,
                "Chrome"
            ),
            "Will open: the picker window — rule example.com, browser unavailable"
        );
        // «Не открывать» недоступность браузера не меняет.
        assert_eq!(
            test_summary(
                Lang::Ru,
                &RuleResolution::Winner(Match { rule: &nothing }),
                true,
                false,
                "Chrome"
            ),
            "Не откроется — правило example.com"
        );
        // Ничья #12: при спрашивающей настройке — окно со списком шаблонов
        // спорящих правил; при выключенной — прежний победитель по порядку.
        let other = test_plain_rule("*.example.com", RuleAction::Open, None);
        let tie = RuleResolution::Tie(vec![Match { rule: &open }, Match { rule: &other }]);
        assert_eq!(
            test_summary(Lang::Ru, &tie, true, true, "Chrome"),
            "Откроется: окно выбора — несколько правил совпало (example.com, *.example.com)"
        );
        assert_eq!(
            test_summary(Lang::En, &tie, true, true, "Chrome"),
            "Will open: the picker window — several rules tie (example.com, *.example.com)"
        );
        assert_eq!(
            test_summary(Lang::Ru, &tie, false, true, "Chrome"),
            "Откроется: Chrome — правило example.com"
        );
    }

    #[test]
    fn test_details_explain_winner_chain_and_misses() {
        use crate::rules::RuleAction;
        let config = Settings {
            rules: vec![
                test_plain_rule("=ru.youtube.com", RuleAction::Open, None),
                test_plain_rule("youtube.com", RuleAction::Open, None),
                test_plain_rule("*.com", RuleAction::Open, Some(r"c:\tools\mail.exe")),
            ],
            ..Settings::default()
        };
        let prepared = crate::picker::PreparedUrl::prepare(
            "https://ru.youtube.com/watch",
            &config,
            None,
            false,
        );
        let check = crate::rules::check_rules(
            &crate::rules::target_of(&prepared.cleaned.url),
            &config.rules,
            prepared.source_exe.as_deref(),
        );
        assert_eq!(
            test_summary(Lang::Ru, &check.resolution, true, true, "chrome"),
            "Откроется: chrome — правило =ru.youtube.com"
        );
        for (lang, chosen, matched, weaker, source_line) in [
            (
                Lang::Ru,
                "Выбрано правило =ru.youtube.com → chrome",
                "совпало — выбрано",
                "совпало, но слабее выбранного (класс шаблона)",
                "источник проверки не задан",
            ),
            (
                Lang::En,
                "Chosen rule =ru.youtube.com → chrome",
                "matched — chosen",
                "matched, but weaker than the chosen one (pattern class)",
                "no test source given",
            ),
        ] {
            let lines = build_test_details(
                lang,
                &config,
                TestDetailInputs {
                    raw_entered: "https://ru.youtube.com/watch",
                    prepared: &prepared,
                    check: &check,
                    test_source_given: false,
                },
                &|rule: &Rule| rule.target.clone(),
                &|_: &Rule| true,
            );
            let joined: String = lines
                .iter()
                .map(|line| line.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let original = if lang == Lang::Ru {
                "Исходный адрес: https://ru.youtube.com/watch"
            } else {
                "Original address: https://ru.youtube.com/watch"
            };
            assert!(joined.contains(original), "{joined}");
            assert!(joined.contains(chosen), "{joined}");
            assert!(joined.contains(matched), "{joined}");
            assert!(joined.contains(weaker), "{joined}");
            assert!(joined.contains(source_line), "{joined}");
            assert!(joined.contains("*.com"), "{joined}");
        }
    }

    #[test]
    fn editor_stage_save_preview_and_kind_rules() {
        use crate::rules::RuleAction;
        // «Не открывать» снимает этап при сохранении целиком.
        assert_eq!(
            editor_rule_stage(RuleAction::DoNothing, Some("spotify:"), "/old", "/new"),
            (None, None)
        );
        // Без непустого «Найти» замены нет; префикс нормализуется.
        assert_eq!(
            editor_rule_stage(RuleAction::Open, Some("Spotify:"), "", ""),
            (Some("spotify:".to_string()), None)
        );
        assert_eq!(
            editor_rule_stage(RuleAction::Open, None, "/old", "/new").1,
            Some(crate::url_rewrite::Rewrite {
                find: "/old".to_string(),
                replace: "/new".to_string(),
            })
        );
        // Протокол с «Показать выбор» понижается до прямого открытия.
        assert_eq!(
            editor_rule_action(RuleAction::ShowPicker, true),
            RuleAction::Open
        );
        assert_eq!(
            editor_rule_action(RuleAction::ShowPicker, false),
            RuleAction::ShowPicker
        );
        // Виды цели по префиксу: пресеты по порядку, свой — после них.
        assert_eq!(target_kind_for_protocol(Some("spotify:")), 1);
        assert_eq!(target_kind_for_protocol(Some("zoomus://")), 2);
        assert_eq!(target_kind_for_protocol(Some("TG://")), 3);
        assert_eq!(
            target_kind_for_protocol(Some("custom:")),
            crate::url_rewrite::PROTOCOL_PRESETS.len() + 1
        );
        assert_eq!(target_kind_for_protocol(None), 0);
        // Живой тест — тот же расчёт, что запуск.
        assert_eq!(
            editor_stage_preview(
                "https://example.com/old",
                RuleAction::Open,
                None,
                "/old",
                "/new"
            ),
            StagePreview::Ready("https://example.com/new".to_string())
        );
        assert_eq!(
            editor_stage_preview(
                "https://example.com/a",
                RuleAction::Open,
                None,
                "/absent",
                "/new"
            ),
            StagePreview::NotFound
        );
        assert_eq!(
            editor_stage_preview(
                "https://open.spotify.com/track/7",
                RuleAction::Open,
                Some("spotify:"),
                "https://open.spotify.com/",
                "spotify:"
            ),
            StagePreview::Ready("spotify:track/7".to_string())
        );
        assert_eq!(
            editor_stage_preview(
                "https://example.com/old",
                RuleAction::DoNothing,
                None,
                "/old",
                "/new"
            ),
            StagePreview::Off
        );
    }

    #[test]
    fn test_details_explain_rewrite_protocol_and_tie_stage() {
        use crate::rules::RuleAction;
        let details_for = |config: &Settings, raw: &str, lang: Lang| {
            let prepared = crate::picker::PreparedUrl::prepare(raw, config, None, false);
            let check = crate::rules::check_rules(
                &crate::rules::target_of(&prepared.cleaned.url),
                &config.rules,
                prepared.source_exe.as_deref(),
            );
            let lines = build_test_details(
                lang,
                config,
                TestDetailInputs {
                    raw_entered: raw,
                    prepared: &prepared,
                    check: &check,
                    test_source_given: false,
                },
                &|rule: &Rule| rule.target.clone(),
                &|_: &Rule| true,
            );
            lines
                .iter()
                .map(|line| line.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        };
        // Браузерная замена: цепочка показывает заменённый адрес запуска.
        let mut rw_rule = test_plain_rule("example.com", RuleAction::Open, None);
        rw_rule.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "/old".to_string(),
            replace: "/new".to_string(),
        });
        let config = Settings {
            rules: vec![rw_rule],
            ..Settings::default()
        };
        let joined = details_for(&config, "https://example.com/old", Lang::Ru);
        assert!(
            joined.contains("Замена по правилу «/old» → «/new»: https://example.com/new"),
            "{joined}"
        );
        assert!(
            joined.contains("Адрес запуска: https://example.com/new (после правила)"),
            "{joined}"
        );
        // Протокол: запуск — адрес приложения, отдельной строкой.
        let mut proto = test_plain_rule("open.spotify.com", RuleAction::Open, None);
        proto.target = String::new();
        proto.protocol = Some("spotify:".to_string());
        proto.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "https://open.spotify.com/".to_string(),
            replace: "spotify:".to_string(),
        });
        let config = Settings {
            rules: vec![proto],
            ..Settings::default()
        };
        let joined = details_for(&config, "https://open.spotify.com/track/7", Lang::Ru);
        assert!(
            joined.contains("Приложение по протоколу: spotify:track/7"),
            "{joined}"
        );
        assert!(
            joined.contains("Адрес запуска: spotify:track/7 (после правила)"),
            "{joined}"
        );
        // Спрашивающая ничья: этап пропущен, тестер объясняет почему.
        let mut first = test_plain_rule("example.com", RuleAction::Open, None);
        first.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "/old".to_string(),
            replace: "/new".to_string(),
        });
        let second = test_plain_rule("example.com", RuleAction::Open, None);
        let mut second = second;
        second.target = "other".to_string();
        let config = Settings {
            rules: vec![first, second],
            ..Settings::default()
        };
        assert!(config.ask_on_rule_tie);
        let joined = details_for(&config, "https://example.com/old", Lang::Ru);
        assert!(
            joined.contains("Замена по правилу при ничьей не применяется: сначала выбор варианта."),
            "{joined}"
        );
        assert!(
            joined.contains("Адрес запуска: https://example.com/old"),
            "ничья этап не применяет: {joined}"
        );
        // Та же ничья по-английски — строка отказа этапа дословно.
        let joined_en = details_for(&config, "https://example.com/old", Lang::En);
        assert!(
            joined_en.contains("The rule rewrite is not applied on a tie: choose an option first."),
            "{joined_en}"
        );
        // Протокол несуществующей схемы: обработчика нет ни на какой
        // машине — тестер отказывает дословно в обеих локалях, адрес
        // приложения при этом не обещается запуском молча.
        let mut ghost = test_plain_rule("example.com", RuleAction::Open, None);
        ghost.target = String::new();
        ghost.protocol = Some("switcherootest9x:".to_string());
        ghost.rewrite = Some(crate::url_rewrite::Rewrite {
            find: "https://".to_string(),
            replace: "switcherootest9x://".to_string(),
        });
        let config = Settings {
            rules: vec![ghost],
            ..Settings::default()
        };
        for (lang, unavailable) in [
            (
                Lang::Ru,
                "Приложение по протоколу недоступно: обработчик не зарегистрирован.",
            ),
            (
                Lang::En,
                "The protocol app is unavailable: no handler is registered.",
            ),
        ] {
            let joined = details_for(&config, "https://example.com/page", lang);
            assert!(joined.contains(unavailable), "{joined}");
        }
    }

    #[test]
    fn test_details_show_unwrap_clean_and_launch_address() {
        use crate::rules::RuleAction;
        fn enc(raw: &str) -> String {
            let mut out = String::new();
            for b in raw.bytes() {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                    out.push(b as char);
                } else {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            out
        }
        let config = Settings {
            clean_tracking: true,
            unwrap_known_links: true,
            open_safelinks_directly: false,
            rules: vec![test_plain_rule("example.com", RuleAction::Open, None)],
            ..Settings::default()
        };
        let inner = "https://example.com/page?utm_source=x&id=1";
        let wrapper = format!(
            "https://safelinks.protection.outlook.com/?url={}",
            enc(inner)
        );
        let prepared = crate::picker::PreparedUrl::prepare(&wrapper, &config, None, false);
        assert!(prepared.wrapped.is_some());
        assert!(prepared.open_wrapper);
        assert_eq!(prepared.launch_url(), wrapper.as_str());
        let check = crate::rules::check_rules(
            &crate::rules::target_of(&prepared.cleaned.url),
            &config.rules,
            prepared.source_exe.as_deref(),
        );
        let lines = build_test_details(
            Lang::Ru,
            &config,
            TestDetailInputs {
                raw_entered: &wrapper,
                prepared: &prepared,
                check: &check,
                test_source_given: false,
            },
            &|rule: &Rule| rule.target.clone(),
            &|_: &Rule| true,
        );
        let joined: String = lines
            .iter()
            .map(|line| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            joined.contains(&format!("Распаковка (Outlook Safe Links): {inner}")),
            "{joined}"
        );
        assert!(
            joined.contains("Очистка: удалены utm_source → https://example.com/page?id=1"),
            "{joined}"
        );
        assert!(
            joined.contains(&format!("Адрес запуска: {wrapper} (исходная обёртка)")),
            "{joined}"
        );
    }

    #[test]
    fn test_details_report_no_match() {
        use crate::rules::RuleAction;
        let config = Settings {
            rules: vec![test_plain_rule("example.com", RuleAction::Open, None)],
            ..Settings::default()
        };
        let prepared =
            crate::picker::PreparedUrl::prepare("https://other.org/page", &config, None, false);
        let check = crate::rules::check_rules(
            &crate::rules::target_of(&prepared.cleaned.url),
            &config.rules,
            prepared.source_exe.as_deref(),
        );
        assert!(matches!(
            check.resolution,
            crate::rules::RuleResolution::None
        ));
        let lines = build_test_details(
            Lang::Ru,
            &config,
            TestDetailInputs {
                raw_entered: "https://other.org/page",
                prepared: &prepared,
                check: &check,
                test_source_given: false,
            },
            &|rule: &Rule| rule.target.clone(),
            &|_: &Rule| true,
        );
        let joined: String = lines
            .iter()
            .map(|line| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            joined.contains("Совпавших правил нет — откроется окно выбора."),
            "{joined}"
        );
        assert!(joined.contains("хост не совпал"), "{joined}");
    }

    #[test]
    fn test_details_tie_ask_on_and_off() {
        use crate::rules::RuleAction;
        let mut first = test_plain_rule("example.com", RuleAction::Open, None);
        first.target = "chrome.exe".to_string();
        let mut second = test_plain_rule("*.example.com", RuleAction::Open, None);
        second.target = "firefox.exe".to_string();
        for (ask, tie_line, verdict) in [
            (
                true,
                "Спрашивать при совпадении нескольких правил: включено — откроется окно выбора только с вариантами ничьи; «Показать все» вернёт полный список.",
                "ничья равной силы — вариант в окне выбора",
            ),
            (
                false,
                "Спрашивать при совпадении нескольких правил: выключено — побеждает первое правило в списке: example.com → chrome.exe",
                "ничья равной силы — решает порядок списка",
            ),
        ] {
            let config = Settings {
                ask_on_rule_tie: ask,
                rules: vec![first.clone(), second.clone()],
                ..Settings::default()
            };
            let prepared = crate::picker::PreparedUrl::prepare(
                "https://example.com/page",
                &config,
                None,
                false,
            );
            let check = crate::rules::check_rules(
                &crate::rules::target_of(&prepared.cleaned.url),
                &config.rules,
                prepared.source_exe.as_deref(),
            );
            assert!(check.resolution.is_tie());
            let lines = build_test_details(
                Lang::Ru,
                &config,
                TestDetailInputs {
                    raw_entered: "https://example.com/page",
                    prepared: &prepared,
                    check: &check,
                    test_source_given: false,
                },
                &|rule: &Rule| rule.target.clone(),
                &|_: &Rule| true,
            );
            let joined: String = lines
                .iter()
                .map(|line| line.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains(
                    "Ничья равной силы: example.com → chrome.exe; *.example.com → firefox.exe"
                ),
                "{joined}"
            );
            assert!(joined.contains(tie_line), "{joined}");
            assert!(joined.contains(verdict), "{joined}");
            let summary = test_summary(Lang::Ru, &check.resolution, ask, true, "chrome.exe");
            if ask {
                assert_eq!(
                    summary,
                    "Откроется: окно выбора — несколько правил совпало (example.com, *.example.com)"
                );
            } else {
                // Выключенная настройка: тестер объясняет порядок — побеждает
                // первое правило в списке прежней строкой результата.
                assert_eq!(summary, "Откроется: chrome.exe — правило example.com");
            }
        }
    }

    #[test]
    fn test_details_tie_with_source_and_port() {
        use crate::rules::RuleAction;
        let mut generic = test_plain_rule("example.org:3000/docs/*", RuleAction::Open, None);
        generic.target = "generic.exe".to_string();
        let mut sourced1 = test_plain_rule(
            "example.org:3000/docs/*",
            RuleAction::Open,
            Some(r"c:\tools\mail.exe"),
        );
        sourced1.target = "s1.exe".to_string();
        let mut sourced2 = test_plain_rule(
            "example.org:3000/docs/*",
            RuleAction::Open,
            Some(r"c:\tools\mail.exe"),
        );
        sourced2.target = "s2.exe".to_string();
        let config = Settings {
            rules: vec![generic, sourced1, sourced2],
            ..Settings::default()
        };
        let prepared = crate::picker::PreparedUrl::prepare(
            "https://example.org:3000/docs/a",
            &config,
            Some(r"c:\tools\mail.exe".to_string()),
            false,
        );
        let check = crate::rules::check_rules(
            &crate::rules::target_of(&prepared.cleaned.url),
            &config.rules,
            prepared.source_exe.as_deref(),
        );
        assert!(check.resolution.is_tie());
        assert_eq!(
            check.explanations[0].lost_by,
            Some(crate::rules::PriorityAxis::Source)
        );
        let lines = build_test_details(
            Lang::Ru,
            &config,
            TestDetailInputs {
                raw_entered: "https://example.org:3000/docs/a",
                prepared: &prepared,
                check: &check,
                test_source_given: true,
            },
            &|rule: &Rule| rule.target.clone(),
            &|_: &Rule| true,
        );
        let joined: String = lines
            .iter()
            .map(|line| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            joined.contains(
                "Ничья равной силы: example.org:3000/docs/* → s1.exe; example.org:3000/docs/* → s2.exe"
            ),
            "{joined}"
        );
        assert!(
            joined.contains("совпало, но слабее выбранного (условие источника)"),
            "{joined}"
        );
        assert_eq!(
            test_summary(Lang::Ru, &check.resolution, true, true, "s1.exe"),
            "Откроется: окно выбора — несколько правил совпало (example.org:3000/docs/*, example.org:3000/docs/*)"
        );
    }

    #[test]
    fn profile_rows_visible_collapsed_by_default_single_always() {
        let multi = crate::profiles::Discovered {
            profiles: vec![
                crate::profiles::DiscoveredProfile {
                    id: "Default".into(),
                    name: "Main".into(),
                    path: "Default".into(),
                    native_default: true,
                },
                crate::profiles::DiscoveredProfile {
                    id: "Profile 1".into(),
                    name: "Alt".into(),
                    path: "Profile 1".into(),
                    native_default: false,
                },
            ],
            ..crate::profiles::Discovered::default()
        };
        let single = crate::profiles::Discovered {
            profiles: vec![crate::profiles::DiscoveredProfile {
                id: "Default".into(),
                name: "Main".into(),
                path: "Default".into(),
                native_default: true,
            }],
            ..crate::profiles::Discovered::default()
        };
        let empty: std::collections::HashSet<String> = std::collections::HashSet::new();
        assert!(!profile_rows_visible(&empty, "x", &multi));
        assert!(profile_rows_visible(&empty, "x", &single));
        let expanded: std::collections::HashSet<String> = ["x".to_string()].into_iter().collect();
        assert!(profile_rows_visible(&expanded, "x", &multi));
    }

    #[test]
    fn shown_target_hides_source_suffix_instead_of_dangling_ellipsis() {
        // Целиком влезает — полная строка с источником.
        assert_eq!(
            shown_target_text(
                "Demo Browser · из приложения mail.exe",
                "Demo Browser",
                100.0,
                120.0
            ),
            "Demo Browser · из приложения mail.exe"
        );
        // Не влезает — только имя без висячего «из …» (полный путь в подсказке).
        assert_eq!(
            shown_target_text(
                "Demo Browser · из приложения mail.exe",
                "Demo Browser",
                200.0,
                120.0
            ),
            "Demo Browser"
        );
        // Ровно по ширине — полная.
        assert_eq!(shown_target_text("full", "plain", 120.0, 120.0), "full");
    }

    #[test]
    fn browser_path_wraps_below_minimum_inline_width() {
        // Без статуса (used = 0) путь всегда второй строкой, как раньше.
        assert!(!path_wraps_to_third_line(80.0, 0.0));
        // Ровно минимум — ещё вторая строка; меньше — третья.
        assert!(!path_wraps_to_third_line(200.0, 80.0));
        assert!(path_wraps_to_third_line(200.0, 81.0));
        assert!(path_wraps_to_third_line(180.0, 120.0));
        // Длинный статус при обрезанной подписи: остаток по построению мал.
        assert!(path_wraps_to_third_line(150.0, 103.0));
    }

    #[test]
    fn status_separator_counts_into_used_width() {
        let word = 50.0;
        assert_eq!(status_used_width(word, false), 10.0 + 4.0 + word + 6.0);
        assert_eq!(
            status_used_width(word, true),
            10.0 + 4.0 + word + STATUS_SEPARATOR_GAP * 2.0 + STATUS_SEPARATOR_W
        );
        assert!(status_used_width(word, true) > status_used_width(word, false));
    }

    #[test]
    fn demo_config_is_invented_only() {
        let config = demo_config();
        for entry in &config.custom {
            assert!(entry.command.to_lowercase().contains("offline"));
            assert!(entry.command.starts_with(r"C:\Tools\"));
        }
    }
}
