# Design

## Контекст

Switcheroo 0.1.0 — один бинарный крейт без зависимостей, `pick_url` в
`src/main.rs`, тесты разбора аргументов. Гайдлайн интерфейса
(`docs/ui-guideline.md`) написан до первого экрана: числа берутся из набора
семьи Anvil (`Anvil/docs/STYLE.md`), акцент — `BLUE` (программа без своего
цвета). На этой машине рядом лежит `E:\dev_personal\Anvil` с набором
`anvil-ui`; другие программы владельца (Morok, Kamerton) подключают его как
git-зависимость с тегом `kit-v1.0.0`.

## Решения

### Окно: eframe 0.36.2 + anvil-ui (git, `kit-v1.0.0`), акцент BLUE

Обоснование: владелец велел выбрать минимальный набор в духе своих программ и
проверить anvil-ui рядом на E:. Он есть, и прямой путь семьи — git-тег
`kit-v1.0.0` (так уже делают Morok и Kamerton; путь-ссылка на соседнюю папку
сломала бы сборку у любого другого клона). Набор даёт палитру обеих тем,
шрифты Segoe UI, акценты и виджеты; тема — системная (`ThemeChoice::System`),
язык — системный (`anvil_ui::lang::system_language`). Свой набор на голом
egui пришлось бы повторять числа STYLE.md вручную.

Окно: ширина 440, высота по содержимому (шапка с ссылкой, строки по 54 px,
подвал с подсказкой), видимых строк не больше 8, дальше прокрутка; потолок
окна 600, с блоком ошибки до 720. Строка: значок →
имя → под именем путь к exe моноширинным → справа состояние словом
(«Доступен» / «Путь не найден» / «По умолчанию»). Главное действие — щелчок
по строке, Enter; Esc и закрытие окна — отмена без открытия. Ошибка запуска
не закрывает окно: текст ошибки и кнопки «Повторить» и «Выбрать другой».

Снимки: режим `--screenshot <файл|папка> [--theme light|dark] [--lang ru|en]
[--scene list|empty|error]` в духе Morok (`--screenshot`): окно рисуется на
выдуманных браузерах, кадр сохраняется в PNG (`image`, только png). Публичных
снимков в репозитории нет; снимки с живыми данными — только в scratch.

### Обнаружение браузеров: StartMenuInternet, слияние и чистый разбор

Источник правды Windows о браузерах — `Clients\StartMenuInternet` (его читает
и список браузеров в Параметрах). Читаем четыре корня: HKCU и HKLM, каждый в
64-битном виде и через `WOW6432Node`. Для каждой записи: отображаемое имя
((Default) ключа, иначе `Capabilities\ApplicationName`, иначе имя ключа),
команда `shell\open\command` и ProgId из `Capabilities\URLAssociations`
(http, затем https). Шаблон запуска предпочтительно брать из
`HKCR\<ProgId>\shell\open\command` — там браузерные флаги (`--single-argument`,
`-osint -url` и т. п.) и `%1`; у StartMenuInternet команда обычно голый exe,
тогда ссылка добавляется последним аргументом.

Разбор — чистая функция поверх «сырых» записей реестра (имя, кандидаты имени,
две команды), живого реестра не трогает: тестами проверяются кавычки вокруг
exe с пробелами, exe без кавычек до `.exe`, подстановка `%1`/`%s` в середину
токена (`--url=%1`), отсутствие плейсхолдера (ссылка последним аргументом),
раскрытие `%VAR%` по переданной карте окружения, дедупликация по exe без
учёта регистра, сортировка (браузер по умолчанию первым, дальше по имени),
исключение самого Switcheroo и известных чужих программ выбора
(`browserchooser`, `browserpicker` — иначе выбор ушёл бы в чужой выбор).
Браузер по умолчанию: ProgId из `UserChoice` для http/https → команда HKCR →
exe; метка — только сортировка и слово в строке, `UserChoice` не пишется.

Чтение реестра — `winreg` 0.52, только `cfg(windows)`. Не-Windows сборка
(проверка clippy под Linux) получает пустой список: окно покажет пустое
состояние, `--list-browsers` — ничего. Диагностика без окна: `--list-browsers`
печатает имя, exe, шаблон аргументов и признаки (по умолчанию/доступен).

### Регистрация: ProgId SwitcherooURL + Capabilities + RegisteredApplications, только HKCU

Образец на этой же машине — Browser Chooser и BrowserPicker (HKLM):
`RegisteredApplications` → Capabilities с `URLAssociations`, ProgId с
`URL Protocol` и `shell\open\command`, плюс запись `StartMenuInternet` с
`ApplicationIcon` в Capabilities и связкой `StartMenu\StartMenuInternet`.
Switcheroo повторяет этот набор per-user и без админа (в собственном списке
браузеров Switcheroo не появляется: исключение по exe в ядре; другие
программы выбора по StartMenuInternet его увидят — как и BrowserPicker):

- `HKCU\Software\Classes\SwitcherooURL`: (Default) и `FriendlyTypeName` —
  «Switcheroo»; `URL Protocol` (пустой REG_SZ); `DefaultIcon` — `<exe>,0`;
  `shell\open\command` (Default) — `"<exe>" "%1"`.
- `HKCU\Software\Switcheroo\Capabilities`: `ApplicationName` —
  «Switcheroo», `ApplicationDescription` — английская строка про выбор
  браузера для каждой ссылки (строка реестра не локализуется без ресурсов
  exe), `ApplicationIcon` — `<exe>,0`; подключ `StartMenu`:
  `StartMenuInternet` = «Switcheroo»; подключ `URLAssociations`:
  `http` и `https` = `SwitcherooURL`.
- `HKCU\Software\Clients\StartMenuInternet\Switcheroo`: (Default) —
  «Switcheroo», `DefaultIcon` — `<exe>,0`, `InstallInfo\IconsVisible` = 1,
  `shell` (Default) = «open», `shell\open\command` — `"<exe>"` (как у
  BrowserPicker; команду с `%1` несёт ProgId выше).
- `HKCU\Software\RegisteredApplications`: `Switcheroo` =
  `Software\Switcheroo\Capabilities`.

Запуск регистрации — явный `--register` (путь — текущий exe), снятие —
`--unregister` (удаляет только свои ключи и значение). Себя браузером по
умолчанию программа не назначает: Windows запрещает это мимо пользователя
(UserChoice с хешем), поэтому в docs — путь через Параметры → Приложения →
Приложения по умолчанию → веб-браузер. Файлы (.html) не заявляем — только
http/https.

### Консоль и код выхода

`--version`/`-V` и `Usage: switcheroo <url>` с кодом 2 без ссылки — без
изменений. Отмена окна (Esc/крестик) — код 0: Windows как вызывающая сторона
код не смотрит, а шум в консоли при ручном запуске не нужен. Релизная сборка —
`windows_subsystem = "windows"` как у Morok, чтобы вызов из Windows не мигал
консолью; отладочная держит консоль для `--version`/`--list-browsers`.

### Сборка и проверка

Сборки: `CARGO_TARGET_DIR=E:\dev_personal\Switcheroo-scratch\target-browser-intercept`,
`-j 4`, журналы — в `Switcheroo-scratch\logs`. Живые доказательства вне
репозитория: список из `--list-browsers`, `reg query` ключей после
`--register`, снимок окна, запуск подставной команды-рекордера (временная
запись HKCU StartMenuInternet на рекордер, потом удаляется) вместо настоящего
браузера, снимок окна по Esc — отмена без запуска.
