//! Состояние и логика окна настроек без egui: строки RU/EN, действия строк,
//! редакторы браузера/правила, проверка ссылки, демо-конфиг.
//! Перенесено из `settings.rs` (STRINGS, хелперы, demo_config, тест ссылки)
//! с заменой типов UI-набора на свои.

#![allow(dead_code)]

use std::path::PathBuf;

use crate::browsers::{Browser, normalize_exe};
use crate::config::{CustomEntry, LangCfg, Settings};
use crate::data::demo_browsers;
use crate::rules::Rule;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BrowserEditorError {
    EmptyCommand,
    Duplicate,
}

pub(crate) const HELP_TRACKING: &str = "Удаляет utm_*, fbclid, gclid и другие рекламные метки до открытия; ссылки с распознанной подписью не трогает. Исходная ссылка доступна в окне выбора.";
pub(crate) const HELP_WRAPPER: &str = "Очистка применяется к настоящему адресу внутри оболочки; пока открывается исходная оболочка, очищенная ссылка не обещается и не запускается.";
pub(crate) const HELP_REDIRECT: &str = "Outlook Safe Links и Facebook распознаются локально: в окне выбора и правилах — настоящий адрес. Корпоративную ссылку по умолчанию открываем через Safe Links; напрямую — только этой опцией или переключением в окне выбора. Facebook открывается сразу на настоящий адрес.";
pub(crate) const HELP_DIRECT: &str = "Для прямого открытия включите раскрытие перенаправлений. Иначе ссылка откроется через Outlook Safe Links.";
pub(crate) const HELP_TIE: &str = "Если несколько правил совпали одинаково точно, но ведут в разные браузеры или профили, окно выбора покажет только их варианты; выключено — побеждает первое правило в списке, как раньше.";
pub(crate) const HELP_FILES: &str = "По умолчанию выключено. Когда включено, локальный .html/.htm файл или адрес file:// открывает окно выбора, а правило папки действует и на подпапки. Программа не регистрирует себя обработчиком файлов; сетевые (UNC) пути и несуществующие файлы не принимаются.";
pub(crate) const HELP_FALLBACK: &str = "Если ни одно правило не совпало, а запустить нельзя однозначно, открывается окно выбора: несколько запущенных браузеров, недоступный запасной браузер или ошибка запуска. Удержанный Shift всегда показывает окно выбора.";
pub(crate) const HELP_CLIPBOARD: &str = "Создаёт собственный ярлык в меню «Пуск» (программы → Switcheroo) с горячей клавишей: нажатие запускает Switcheroo с --clipboard, и только тогда читается буфер. Фонового процесса нет, чужие ярлыки не меняются.";
pub(crate) const HELP_CONFLICT: &str = "Если сочетание уже занято другой программой, Windows может не показать ошибку: ярлык создастся, но клавиша не сработает — выберите другое сочетание.";
pub(crate) const HELP_SHORTCUT: &str = "Ярлык указывает на текущий exe: пересборка по тому же пути подхватится сама, после переезда exe нажмите «Обновить ярлык»; удалённый exe ярлык не запустит.";
pub(crate) const HELP_UPDATES: &str =
    "Программа сама узнаёт о новых версиях на GitHub. Больше ничего наружу не отправляет.";
pub(crate) const HELP_PRERELEASE: &str =
    "Включите проверку при запуске, чтобы получать и предварительные версии.";
pub(crate) const HELP_JOURNAL: &str = "Записывает время, источник, схему и хост адреса до и после подготовки, решившее правило или режим, цель (имя файла браузера) и итог запуска — локально, в journal.jsonl рядом с настройками (до 1 МиБ, со сдвинутой копией — до 2 МиБ). Путь, параметры и фрагмент адреса не пишутся; приватные и оконные запуски не записываются вовсе. Ошибка записи журнал молча пропускает и запуск не мешает.";

const STRINGS: &[(&str, &str)] = &[
    ("Браузеры", "Browsers"),
    ("Правила", "Rules"),
    ("Настройки", "Settings"),
    ("К выбору браузера", "Back to picker"),
    ("Разделы настроек", "Settings sections"),
    ("Сайты", "Sites"),
    ("Папки", "Folders"),
    ("Проверка", "Test"),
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
        "Windows выбирает другой обработчик — смените его в «Параметры → Приложения по умолчанию».",
        "Windows still picks another handler — change it in Settings → Default apps.",
    ),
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
    ("Отмена", "Cancel"),
    ("Закрыть", "Close"),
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
        "Заменяются все вхождения текста в адресе. Регулярные выражения не поддерживаются.",
        "Every occurrence of the text in the address is replaced. Regular expressions are not supported.",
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
        "Спрашивать при ничьей правил: включено — откроется окно выбора только с вариантами ничьи; «Показать все» вернёт полный список.",
        "Ask on matching rules: on — the picker opens with only the tied options; “Show all” restores the full list.",
    ),
    (
        "Спрашивать при ничьей правил: выключено — побеждает первое правило в списке: {}",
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
        "При следующем открытии ссылки это правило не будет учитываться.",
        "This rule will no longer apply when you open a link.",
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
    ("Папка резервных копий", "Backup folder"),
    ("Путь недоступен", "Path unavailable"),
    ("Выбрать папку…", "Choose folder…"),
    (
        "Выберите папку для резервных копий",
        "Choose a backup folder",
    ),
    ("Высокий контраст", "High contrast"),
    ("Размер текста", "Font size"),
    ("Плотность строк", "Row density"),
    ("Компактно", "Compact"),
    ("Крупно", "Large"),
    ("Положение окна", "Picker position"),
    ("У курсора", "At cursor"),
    ("По центру экрана", "Centered on screen"),
    ("Последнее положение", "Last position"),
    ("Ссылки", "Links"),
    ("Поведение", "Behavior"),
    ("Если нет правила", "No matching rule"),
    (
        HELP_DIRECT,
        "Enable redirect unwrapping to open the destination directly. Otherwise the link opens via Outlook Safe Links.",
    ),
    (
        HELP_PRERELEASE,
        "Enable update checks at startup to include pre-release versions.",
    ),
    ("Удалять рекламные метки", "Remove tracking parameters"),
    (
        HELP_TRACKING,
        "Removes utm_*, fbclid, gclid and other advertising markers before opening; links with a recognized signature are left untouched. The original link is available in the picker window.",
    ),
    ("Раскрывать перенаправления", "Unwrap known redirects"),
    ("Safe Links напрямую", "Open Safe Links directly"),
    (
        HELP_REDIRECT,
        "Outlook Safe Links and Facebook are recognised locally: the picker and rules use the real address. Corporate links open via Safe Links by default; directly only with this option or the picker toggle. Facebook opens the real address right away.",
    ),
    (
        HELP_WRAPPER,
        "Cleaning applies to the real address inside the wrapper; while the original wrapper opens, the cleaned link is neither promised nor launched.",
    ),
    ("Если нет совпадений", "When nothing matches"),
    ("Окно выбора", "Picker window"),
    ("Единственный запущенный", "Only running"),
    ("Выбранный браузер", "Chosen browser"),
    ("Запасной браузер", "Fallback browser"),
    ("Не выбран", "Not selected"),
    (
        HELP_FALLBACK,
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
        HELP_CLIPBOARD,
        "Creates its own shortcut in the Start menu (Programs → Switcheroo) with a hotkey: pressing it launches Switcheroo with --clipboard, and the clipboard is read only then. There is no background process and other shortcuts are not touched.",
    ),
    ("Сочетание", "Combination"),
    ("Записать", "Record"),
    (
        "Нажмите сочетание клавиш… Esc — отмена",
        "Press a key combination… Esc cancels",
    ),
    ("Esc — отмена", "Esc cancels"),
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
        HELP_CONFLICT,
        "If another program already uses the combination, Windows may show no error: the shortcut is created but the key will not work — choose a different combination.",
    ),
    (
        "Откроется: окно выбора — несколько правил совпало ({})",
        "Will open: the picker window — several rules tie ({})",
    ),
    ("Спрашивать при ничьей правил", "Ask when several rules tie"),
    (
        HELP_TIE,
        "When several rules match with equal specificity but lead to different browsers or profiles, the picker shows only their options; when off, the first rule in the list wins, as before.",
    ),
    (
        HELP_SHORTCUT,
        "The shortcut points at the current exe: a rebuild in the same place is picked up automatically; after moving the exe, press “Update shortcut”; a deleted exe will not be launched by the shortcut.",
    ),
    ("Журнал открытий", "Opening log"),
    ("Вести журнал решений", "Keep a decision journal"),
    (
        HELP_JOURNAL,
        "Records the time, source, scheme and host of the address before and after preparation, the deciding rule or mode, the target (browser exe file name) and the launch result — locally, in the Logs folder next to the program (Logs\\journal.jsonl; up to 1 MiB, plus a rotated copy). Path, parameters and fragment are not written; private and app-window launches are not recorded at all. A write error is skipped silently and never blocks a launch.",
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
    ("Открывать HTML-файлы", "Open HTML files"),
    (
        HELP_FILES,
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
    ("Оформление", "Appearance"),
    ("Обновления", "Updates"),
    ("О программе", "About"),
    ("Резервная копия", "Backup"),
    ("Установить", "Install"),
    ("Позже", "Later"),
    ("Пропустить эту версию", "Skip this version"),
    ("Сохранено", "Saved"),
    ("Доступно обновление", "Update available"),
    ("Проверять при запуске", "Check on startup"),
    ("Предлагать пред-выпуски", "Offer pre-releases"),
    ("Профили в браузере…", "Profiles in browser…"),
    ("Загрузка обновления v{}…", "Downloading update v{}…"),
    ("Обновление установлено", "Update installed"),
    (
        "Перезапустите программу, чтобы перейти на v{}",
        "Restart the program to switch to v{}",
    ),
    ("Перезапустить", "Restart"),
    ("Не удалось перезапуститься", "Could not restart"),
    ("Обновление не удалось", "Update failed"),
    ("Скрыть", "Hide"),
    ("Повторить", "Retry"),
];

pub(crate) fn text(lang: LangCfg, key: &str) -> &str {
    match lang {
        LangCfg::Ru => key,
        LangCfg::En => STRINGS
            .iter()
            .find(|(ru, _)| *ru == key)
            .map_or(key, |(_, en)| *en),
    }
}

pub(crate) fn fill1(template: &str, arg: &str) -> String {
    template.replacen("{}", arg, 1)
}

pub(crate) fn fill2(template: &str, first: &str, second: &str) -> String {
    template.replacen("{}", first, 1).replacen("{}", second, 1)
}

pub(crate) fn fill3(template: &str, first: &str, second: &str, third: &str) -> String {
    fill2(template, first, second).replacen("{}", third, 1)
}

pub(crate) fn stored_clipboard_hotkey(config: &Settings) -> crate::hotkey_shortcut::Hotkey {
    config
        .clipboard_hotkey
        .as_deref()
        .and_then(crate::hotkey_shortcut::Hotkey::parse)
        .unwrap_or_else(crate::hotkey_shortcut::Hotkey::suggested)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureDecision {
    Recorded(crate::hotkey_shortcut::Hotkey),
    Invalid,
    Cancelled,
}

pub(crate) fn capture_decision_gpui(
    key: &str,
    control: bool,
    alt: bool,
    shift: bool,
) -> CaptureDecision {
    if key == "escape" {
        return CaptureDecision::Cancelled;
    }
    let mut modifiers = 0u8;
    if control {
        modifiers |= crate::hotkey_shortcut::MOD_CONTROL;
    }
    if alt {
        modifiers |= crate::hotkey_shortcut::MOD_ALT;
    }
    if shift {
        modifiers |= crate::hotkey_shortcut::MOD_SHIFT;
    }
    let vk: Option<u8> = match key {
        "a" => Some(b'A'),
        "b" => Some(b'B'),
        "c" => Some(b'C'),
        "d" => Some(b'D'),
        "e" => Some(b'E'),
        "f" => Some(b'F'),
        "g" => Some(b'G'),
        "h" => Some(b'H'),
        "i" => Some(b'I'),
        "j" => Some(b'J'),
        "k" => Some(b'K'),
        "l" => Some(b'L'),
        "m" => Some(b'M'),
        "n" => Some(b'N'),
        "o" => Some(b'O'),
        "p" => Some(b'P'),
        "q" => Some(b'Q'),
        "r" => Some(b'R'),
        "s" => Some(b'S'),
        "t" => Some(b'T'),
        "u" => Some(b'U'),
        "v" => Some(b'V'),
        "w" => Some(b'W'),
        "x" => Some(b'X'),
        "y" => Some(b'Y'),
        "z" => Some(b'Z'),
        "0" => Some(b'0'),
        "1" => Some(b'1'),
        "2" => Some(b'2'),
        "3" => Some(b'3'),
        "4" => Some(b'4'),
        "5" => Some(b'5'),
        "6" => Some(b'6'),
        "7" => Some(b'7'),
        "8" => Some(b'8'),
        "9" => Some(b'9'),
        "f1" => Some(0x70),
        "f2" => Some(0x71),
        "f3" => Some(0x72),
        "f4" => Some(0x73),
        "f5" => Some(0x74),
        "f6" => Some(0x75),
        "f7" => Some(0x76),
        "f8" => Some(0x77),
        "f9" => Some(0x78),
        "f10" => Some(0x79),
        "f11" => Some(0x7A),
        "f12" => Some(0x7B),
        _ => None,
    };
    match vk.and_then(|vk| crate::hotkey_shortcut::Hotkey::new(modifiers, vk)) {
        Some(hotkey) => CaptureDecision::Recorded(hotkey),
        None => CaptureDecision::Invalid,
    }
}

/// Строка браузера в окне настроек: запись списка + признак своей (редактируемой).
pub(crate) struct Row {
    pub(crate) browser: Browser,
    pub(crate) custom: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum RowAction {
    MoveUp(usize),
    MoveDown(usize),
    ToggleHidden(usize),
    EditCustom(usize),
    DeleteBrowser(usize),
    OpenBrowserProfiles(String),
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

#[derive(Debug, Clone)]
pub(crate) enum DeleteKind {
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

#[derive(Debug, Clone)]
pub(crate) enum DataConfirm {
    Import { path: PathBuf },
    Reset,
    ClearJournal,
}

#[derive(Debug, Clone)]
pub(crate) struct BrowserEditor {
    pub(crate) name: String,
    pub(crate) command: String,
    pub(crate) args: String,
    /// Нормализованный exe редактируемой записи; `None` — новая.
    pub(crate) editing: Option<String>,
}

/// Пункт списка для сохранённой цели, которой нет в текущем обнаружении.
/// Нулевой пункт имеет другое значение: убрать явную привязку.
pub(crate) const MISSING_CHOICE: usize = usize::MAX;

#[derive(Debug, Clone)]
pub(crate) struct RuleEditor {
    pub(crate) pattern: String,
    /// Условие по исходному приложению текстом (пусто — любое приложение);
    /// нормализуется при сохранении в `Rule::source_exe`.
    pub(crate) source_exe: String,
    /// Выбор селекта: 0 — пусто, дальше по списку всех браузеров.
    pub(crate) choice: usize,
    /// Выбор профиля: 0 — по умолчанию браузера, дальше профили выбранного.
    pub(crate) profile_choice: usize,
    /// Выбор контейнера: 0 — без контейнера, дальше контейнеры выбранного профиля.
    pub(crate) container_choice: usize,
    /// Действие правила при совпадении (`Open` — прежнее поведение).
    pub(crate) action: crate::rules::RuleAction,
    /// Открывать отдельным окном приложения (`--app=URL`); сохраняется
    /// только для известных поддерживаемых браузеров и не при «Не открывать»
    /// (см. `rule_editor_app_window`).
    pub(crate) app_window: bool,
    /// Цель правила: 0 — браузер (прежний путь), 1..=3 — пресеты протоколов
    /// (`url_rewrite::PROTOCOL_PRESETS`), дальше — свой протокол из поля.
    pub(crate) target_kind: usize,
    /// Префикс протокола текстом (пресет его заполняет; свой вводится здесь).
    pub(crate) protocol_custom: String,
    /// Буквальная замена этапа: найти (пусто — без замены).
    pub(crate) rewrite_find: String,
    /// Буквальная замена этапа: на что заменить (может быть пусто —
    /// удаление вхождения; значимо только при непустом `rewrite_find`).
    pub(crate) rewrite_replace: String,
    /// Пример адреса живого теста замены в редакторе.
    pub(crate) rewrite_test: String,
    /// Прошлое значение `target_kind` (автозаполнение пресета при выборе).
    pub(crate) last_target_kind: usize,
    /// Нормализованный exe прошлого выбранного браузера (сброс выборов при смене).
    pub(crate) last_browser: String,
    pub(crate) editing: Option<usize>,
}

/// Строка подробностей проверки ссылки: заголовок секции или обычная строка.
/// Подробности только объясняют уже посчитанный итог — ничего не запускают.
pub(crate) enum TestDetailLine {
    Header(String),
    Line(String),
}

impl TestDetailLine {
    pub(crate) fn as_str(&self) -> &str {
        match self {
            TestDetailLine::Header(s) | TestDetailLine::Line(s) => s,
        }
    }
}

/// Итог проверки ссылки для показа: одна строка результата (как раньше) и
/// подробности под ней (раскрываются по явному действию).
pub(crate) struct TestExplanation {
    pub(crate) summary: String,
    pub(crate) details: Vec<TestDetailLine>,
}

pub(crate) fn test_kind_label(lang: LangCfg, kind: crate::rules::PatternKind) -> &'static str {
    use crate::rules::PatternKind;
    match kind {
        PatternKind::Exact => text(lang, "Точный хост"),
        PatternKind::Domain => text(lang, "Домен"),
        PatternKind::Zone => text(lang, "Зона"),
        PatternKind::Mask => text(lang, "Маска хоста"),
    }
}

pub(crate) fn test_axis_label(lang: LangCfg, axis: crate::rules::PriorityAxis) -> &'static str {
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
pub(crate) fn test_priority_fragment(
    lang: LangCfg,
    priority: &crate::rules::RulePriority,
) -> String {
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
pub(crate) fn test_source_fragment(lang: LangCfg, condition: Option<&str>) -> String {
    match condition {
        None => text(lang, "источник: любой").to_string(),
        Some(source) => {
            let file = source.rsplit('\\').next().unwrap_or(source);
            fill1(text(lang, "источник: из {}"), file)
        }
    }
}

/// Текст вердикта одного правила из общего расчёта.
pub(crate) fn test_verdict_text(
    lang: LangCfg,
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
pub(crate) fn test_summary(
    lang: LangCfg,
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
pub(crate) struct TestDetailInputs<'a, 'r> {
    pub(crate) raw_entered: &'a str,
    pub(crate) prepared: &'a crate::model::Prepared,
    pub(crate) check: &'a crate::rules::RuleCheck<'r>,
    pub(crate) test_source_given: bool,
}

/// Строки объяснения этапа правила в подробностях проверки: применённая
/// замена результатом, промах вхождения — поиском, отказ — причиной;
/// «Не открывать» этап не несёт (явный запрет виден своей строкой).
pub(crate) fn push_test_stage_lines(
    lines: &mut Vec<TestDetailLine>,
    lang: LangCfg,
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
pub(crate) fn build_test_details<L, A>(
    lang: LangCfg,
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
                        "Спрашивать при ничьей правил: включено — откроется окно выбора только с вариантами ничьи; «Показать все» вернёт полный список.",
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
                        "Спрашивать при ничьей правил: выключено — побеждает первое правило в списке: {}",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TestUrlError {
    Empty,
    Invalid,
}

pub(crate) fn normalize_test_url(raw: &str) -> Result<String, TestUrlError> {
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
    let host = crate::rules::host_of(&full);
    if host.is_empty() || !(host.contains('.') || host == "localhost") {
        return Err(TestUrlError::Invalid);
    }
    Ok(full)
}

/// Профиль/контейнер, который редактор правила запишет при сохранении:
/// явные выборы селектов; профиль по умолчанию браузера — `None`.
/// Один расчёт для проверки дубля перед показом и для самой записи.
pub(crate) fn rule_editor_profile_ref(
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
pub(crate) fn rule_editor_app_window(
    checked: bool,
    action: crate::rules::RuleAction,
    supported: bool,
) -> bool {
    checked && supported && action != crate::rules::RuleAction::DoNothing
}

/// Индекс вида цели редактора по сохранённому правилу: браузер — 0,
/// пресет по нормализованному префиксу (без учёта регистра) — его место,
/// протокол без пресета — после пресетов (свой).
pub(crate) fn target_kind_for_protocol(protocol: Option<&str>) -> usize {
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
pub(crate) fn editor_rule_stage(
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
pub(crate) fn editor_rule_action(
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
pub(crate) enum StagePreview {
    Off,
    Ready(String),
    NotFound,
    Invalid(crate::url_rewrite::StageError),
}

pub(crate) fn editor_stage_preview(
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
pub(crate) fn stage_error_label(lang: LangCfg, reason: crate::url_rewrite::StageError) -> String {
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

pub(crate) fn join_args(args: &[String]) -> String {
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

pub(crate) fn demo_config() -> Settings {
    let demos = demo_browsers();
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
                pattern: "work.example.com".to_string(),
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
                pattern: "ads.example.com".to_string(),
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
                pattern: "example.com".to_string(),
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
