# windows-registration Specification

## Purpose
TBD - created by archiving change browser-intercept. Update Purpose after archive.

## Requirements

### Requirement: Регистрация обработчиком http/https в HKCU
Команда `--register` SHALL без прав администратора создать в HKCU ровно:
ProgId `SwitcherooURL` (`URL Protocol`, `FriendlyTypeName` «Switcheroo»,
`shell\open\command` = `"<текущий exe>" "%1"`, `DefaultIcon` = `<exe>,0`),
`Software\Switcheroo\Capabilities` (`ApplicationName` «Switcheroo»,
`ApplicationDescription`, `ApplicationIcon` = `<exe>,0`,
`StartMenu\StartMenuInternet` = «Switcheroo»,
`URLAssociations\http` и `\https` = `SwitcherooURL`), запись
`Software\Clients\StartMenuInternet\Switcheroo` ((Default) «Switcheroo»,
`DefaultIcon`, `InstallInfo\IconsVisible` = 1, `shell\open\command` =
`"<текущий exe>"`) и значение `Switcheroo` в
`Software\RegisteredApplications`. Повторный запуск SHALL обновлять путь к
exe, а не плодить записи.

#### Scenario: Регистрация на машине без Switcheroo
- **WHEN** пользователь запускает `switcheroo --register`
- **THEN** все три места в HKCU записаны, код выхода 0, а Switcheroo
  появляется в списке выбора веб-браузера в Параметрах Windows

#### Scenario: Exe переехал
- **WHEN** после переезда exe `--register` запускают снова
- **THEN** `shell\open\command` указывает на новое место

### Requirement: Снятие регистрации
Команда `--unregister` SHALL удалить только собственные ключи
(`Software\Classes\SwitcherooURL`, `Software\Switcheroo`,
`Software\Clients\StartMenuInternet\Switcheroo`) и собственное
значение `Switcheroo` в `Software\RegisteredApplications`, ничего больше не
трогая. Ошибка удаления значения SHALL возвращаться как ошибка команды,
а не молча проглатываться.

#### Scenario: Отмена регистрации
- **WHEN** пользователь запускает `switcheroo --unregister`
- **THEN** ключей Switcheroo в HKCU не осталось, чужие записи целы

### Requirement: Не назначать себя браузером по умолчанию
Регистрация SHALL NOT писать `UserChoice` (http/https) и SHALL NOT менять
назначение браузера по умолчанию: это делает пользователь в Параметрах.
В документации SHALL быть инструкция, как выбрать Switcheroo браузером по
умолчанию через Параметры → Приложения → Приложения по умолчанию.

#### Scenario: Регистрация не меняет текущий браузер по умолчанию
- **WHEN** до и после `--register` сравнивают `UserChoice\ProgId` для http
- **THEN** значение не изменилось

### Requirement: Только http/https
Регистрация SHALL заявлять только схемы http и https и SHALL NOT заявлять
файловые ассоциации (.html и т. п.).

#### Scenario: Файловые ассоциации не заявлены
- **WHEN** после регистрации смотрят `Capabilities`
- **THEN** подключ `FileAssociations` отсутствует
