# Design

## Context

Текущие точки входа окон Switcheroo (коммит `db0f5d2`):

- `picker.rs`: `run_picker_with_preselect` (`eframe::run_native`,
  `NativeOptions`/`ViewportBuilder`: титул, `builder_size` × зум, границы
  180…720, позиция `[f32;2]` или `centered`, иконка окна) и
  `run_screenshots` (позиция −4000, без панели задач, не ресайзится).
  `PickerApp` — `eframe::App` (`logic` до `ui` в том же кадре), конструктор
  берёт `&eframe::CreationContext` (нужен только `egui_ctx`), `on_exit`
  пишет последнее положение при закрытии.
- `settings.rs`: `run_settings` (`centered: true`, границы
  `WINDOW_MIN/MAX_HEIGHT`, высота из настроек) и `run_screenshots` для
  `--scene settings`; `on_exit` сохраняет высоту окна и конфиг.
- Команды viewport по обоим окнам: `Close`, `Screenshot`, `InnerSize`
  (picker `apply_height`, settings — парный ресайз при зуме),
  `MinInnerSize`/`MaxInnerSize` (та же пара настроек), `WindowLevel`
  (F1 в picker).
- `accent.rs` и модули иконок ссылаются на `eframe::egui::*`; транспорт
  `anvil_update` независим от рантайма.

У `anvil-d3d` (`E:\dev_personal\Anvil`, крейт набора с 0.7.0, в теге
`kit-v1.1.0` тождествен main по `crates/anvil-d3d` и `crates/anvil-ui`):
`Config{title,size,position(физические px),decorations,resizable,
always_on_top,skip_taskbar,active}` + `Config::popup`, `Content{ui, clear,
after_present, close_requested, window_event}`, `run(config, make)` где
`make(&egui::Context, hwnd)`. Оболочка обрабатывает только
`ViewportCommand::Close` и `Screenshot` (кадр читается до `Present`),
несколько viewport/persistence/значка окна/AccessKit нет (`docs/D3D.md`,
«Чего нет»).

## Goals / Non-Goals

**Goals:** оба окна и `--screenshot` на `anvil-d3d` с прежней геометрией,
поведением и доступностью; недостающие аналоги виджетов — в `anvil-ui`,
перенос копий Switcheroo на аналоги тонкими адаптерами; локальная
интеграция без push/тега/выпуска.

**Non-Goals:** несколько viewport и `PaintCallback` в `anvil-d3d`;
перевод `anvil-ui` с крейта `eframe` на крейт `egui` (транзитивная
зависимость набора остаётся, устройство eframe не создаётся); окна вне
Windows; версия и `docs/` (отдельный шаг после интеграции).

## Decisions

### 1. Адаптеры окон: `Content` вместо `eframe::App`

`PickerApp`/`SettingsApp` реализуют `anvil_d3d::Content`: `ui()` сначала
выполняет прежний `logic()` (шаг снимков, IPC-дренаж, клавиши, парный ресайз
зума), затем прежний `ui()` — порядок кадров eframe 0.36 сохранён.
Конструкторы принимают `&egui::Context` вместо
`&eframe::CreationContext` (использовался только `egui_ctx`); `hwnd` из
`make` приложениям не нужен, кроме возможного будущего позиционирования.
`clear()` переопределяется тем же `anvil_ui::chrome::clear_color(visuals,
MAGENTA)`, что прежний `clear_color` в `eframe::App`.
`on_exit` переносится в `Drop`: условия те же (picker — живой режим и
`PickerPosition::Last`; настройки — `persist`), запись — один раз при
закрытии любым путём. Альтернатива (общее состояние в `Arc` и вызов после
`run`) отклонена: перекраивает сигнатуры обоих приложений ради одного
хука, а `Drop` вызывается оболочкой при любом выходе цикла.

### 2. Оболочка `anvil-d3d`: недостающие команды и стартовые поля

В `anvil-d3d` добавляются:

- `Config.min_size/max_size: Option<[f32; 2]>` — логические размеры winit
  при создании (`with_min/max_inner_size`); стартовые значения вызывающий
  по-прежнему даёт `builder_size(base, zoom)` (окно создаётся до зума).
- Команды кадра: `InnerSize` → `window.request_inner_size`, `MinInnerSize`/
  `MaxInnerSize` → `window.set_min/max_inner_size`, `WindowLevel` →
  `window.set_window_level`, `Title` не добавляется (приложения не шлют).
  Конверсия: команды egui — точки при активном зуме; winit-логический размер
  = точки × `ctx.zoom_factor()` (физические px = точки × pixels_per_point
  в обоих бэкендах), поэтому квадрат масштаба как в D-A не возникает.
  Стартовые `Config.size/min/max` — уже winit-логические, без множителя.
- `Config.icon: Option<winit::window::Icon>` при создании окна; Switcheroo
  конвертирует `window_icon_data()` (`IconData.rgba/width/height`) через
  `Icon::from_rgba`. Альтернатива (рисовать `WM_SETICON` из приложения по
  hwnd) отклонена: иконка титула — часть создания окна, набор уже даёт
  hwnd только внутрь `make`, а гонка с первым кадром не нужна.

### 3. Позиционирование: физика на стороне Switcheroo

`Config.position` — физические пиксели, а `cursor_placement` считает в
логических точках через native-масштаб монитора курсора. В
`cursor_placement` добавляются физические варианты тех же чистых расчётов
(у курсора / центр рабочей области / последнее положение; та же арифметика
и кламп, существующие тесты не меняются, добавляются тесты на перевод
масштаба). Настройки по центру: центр рабочей области монитора курсора по
выросшему размеру (база × зум × native), недоступна — `None` (решит
система). Ветка `centered` оконного конструктора уходит.

### 4. AccessKit в оболочке

`anvil-d3d` включает фичу `accesskit` у `egui-winit` (у eframe она в
default; без неё `WidgetInfo` в дереве просто не строится). Оболочка:
поле `Wake` становится enum `{Repaint(Instant), AccessKit(accesskit_winit::Event)}`
с `From<accesskit_winit::Event>`; после создания `State` зовётся
`state.init_accesskit(el, &window, event_loop_proxy)`; в `user_event`
события AccessKit уходят в `state.on_accesskit_action_request(...)`;
обновления дерева уже шлёт `handle_platform_output` при включённой фиче
(проверено по `egui-winit` 0.36.2). Приложениям менять ничего не надо:
имена/`WidgetInfo::selected|labeled` уже выставляются виджетами. Проверка
живая — UIA-проба окна по образцу гайдлайна; без слов владельца «живая
проверка пройдена» не отмечается.

### 5. Снимки `--screenshot`

Очереди `Shots` и шаги (`shoot_step`/`run_shot_step`) переезжают в начало
`ui()` без изменений логики (кадр ≥ 4 или ожидание замеренной высоты,
`Screenshot`, сохранение PNG, следующий элемент, `Close` в конце).
Окно снимков: `Config{skip_taskbar: true, resizable: false,
position: Some([-4000, -4000]), ..}` — оболочка показывает окно после
первого кадра, но позиция за экранами это скрывает, как раньше.
`persistence_path` и временный `switcheroo-screenshots.ron` удаляются:
потребителей хранилища eframe в коде нет (`persist_window: false`
везде), файл был мёртвым грузом. Прямую зависимость Switcheroo `eframe`
заменяет `egui 0.36.2` (уже в lock дерева набора; `default_fonts` даёт
те же встроенные шрифты, набор поверх ставит Segoe UI/Cascadia).

### 6. Аналоги виджетов в `anvil-ui` (геометрия — у вызывающего)

Набор не хардкодит числа Switcheroo: размеры/зоны — параметры или
существующие константы набора; числа гайдлайна программы остаются в
адаптерах Switcheroo.

| Копия Switcheroo сегодня | Аналог в `anvil-ui` |
|---|---|
| `switcheroo_ui::browser_card`, `two_line_text`, `row_rail` | `widgets::choice_row` + структура данных строки: плитка (текстура/инициал замыканием рисования), имя, вторая строка (точка+слово тона, счётчик), моно справа ≤150, рельса: цифра 20, маска 32 (рабочая/приглушённая + подсказка), шеврон 28; grouped/selected (полоса 3×28), `WidgetInfo::selected`, вторичный клик по плитке |
| `header_icon_button` (зона 28, глиф 16) | расширение `icon_button`: зона/глиф параметрами, `enabled`, подсказка = доступное имя |
| `settings::text_action` (текст 24 px, без подложки) | `widgets::text_button(label, semibold, color, enabled)` |
| `PickerApp::search_field` (× 22/14 при непустом) | расширение поиска набора: режим очистки (подсказка кнопки, зона 22, глиф 14), возврат `(Response, cleared)`; прежняя сигнатура `search_field_with_id` сохранена |
| `switcheroo_ui::remember_card` | `widgets::toggle_card`: плитка 44 рисуется вызывающим (глиф закладки — бренд программы), заголовок/подпись, превью сегментами, предупреждение, тумблер 38×20 вверху справа, клик по всей карточке |
| `elide_middle_to_budget` | `widgets::elide_middle(text, budget, measure)` — общий помощник |
| `PickerApp::help_panel` | `widgets::shortcuts_panel`: подложка-дим (120/50), панель 300 у правого низа над футером, закреплённые шапка с крестиком 24/14 и примечание, прокручиваемый список (kbd mono 11.5 + описание, общая колонка ключей), результат закрытия; клавиши и фокус остаются у picker |
| `settings_tabs` (3 равные области) | вариант `widgets::tabs` равными долями на всю ширину: высота 28, линия `border`, центр по глифам, semibold выбранной, индикатор 3 px акцент на всю область, `WidgetInfo::selected` |
| `settings::text_field` | `widgets::text_field(id, value, {mono, error, hint})`: заливка `field`, рамка акцент/danger/`border`, поля 8/3, радиус `CONTROL` |
| `settings::pill_select` | `widgets::pill_select` (мягкий акцент, радиус 8, высота 28, шеврон, меню с галочкой текущего, кольцо фокуса) |
| `modal_frame`, `dialog_scroll_h`, `dialog_buttons` | `widgets::dialog_frame(p)`, `widgets::dialog_scroll_h(viewport_h, desired, outside)`, `widgets::dialog_footer(...)`; сам `egui::Modal` остаётся вызовом приложения — закреплённый футер и прокрутка полей не перекраиваются |
| `group_surface`, `inset_divider`, `group_card_frame`, `rest_group_frame`, `card_divider`, `group_divider` | `theme::surface_border(p)`, `widgets::group_frame(p, stroke, margin)`, `widgets::inset_divider(ui, p, indent)` (зона 9 px, линия 1 px) |

Подсказки остаются egui (`on_hover_text` на ответах виджетов); аналоги
только пробрасывают тексты и доступные имена в свои параметры, новых
механизмов подсказок не заводится.

### 7. Манифест и локальная интеграция

Switcheroo на ветке интеграции подключает `anvil-ui`, `anvil-update`,
`anvil-d3d` из локального чекаута Anvil (`path`), с комментарием в
`Cargo.toml`, что форма — временная до слова владельца о релизе; прямой
`eframe` удаляется. В `main` путь не попадает как релизная форма:
переключение на git rev/tag — отдельным шагом по команде владельца
(выпуск в объёме изменения запрещён). На не-Windows `anvil-d3d` пуст,
поэтому точки запуска `run_picker/run_settings/run_screenshots` получают
`cfg(not(windows))`-заглушки с прежним путём ошибки (`switcheroo: …`, код
1) — Linux-clippy прогон `checks.py` остаётся зелёным, продуктический
режим был только Windows.

## Risks / Trade-offs

- [Конверсия точек в `InnerSize`/границах при зум × DPI отклонится от
  eframe] → Проверка матрицей зум {100,125,150} × DPI монитора {100,125,150}
  на интеграционном снимке и живом окне; формула зафиксирована решением 2,
  чинится только в оболочке набора.
- [Raster D3D против GL: AA/гамма могут отличаться попиксельно] →
  Приёмка снимков — одинаковые размеры и визуальная идентичность по гайдлайну,
  попиксельный diff только на уровне сглаживания; расхождение геометрии —
  блокер, разница AA — документируется в отчёте интеграции.
- [AccessKit-адаптер требует proxy-типа с `From<Event>`] → Enum `Wake`
  (решение 4); риск ограничен оболочкой, приложения не трогаются.
- [Транзитивный `eframe` набора тянет glow/wgpu в бинарь] → Выигрыш
  рантайма (устройство не создаётся) не зависит от этого; удаление —
  отдельная задача набора вне объёма, зафиксирована как не-цель.
- [`Drop`-вызовы `on_exit` при панике/ошибке окна могут повторить запись,
  которую eframe не делал] → Условия те же, записи идемпотентны
  (перечитано с диска / та же позиция файл не переписывает) — риск принят
  и покрыт существующими тестами настроек/позиции.
- [Окно снимков мелькнёт после первого кадра] → Позиция −4000 за экранами
  и без панели задач сохраняет прежний визуальный контракт.

## Migration Plan

1. Anvil, ветка набора: оболочка `anvil-d3d` (решения 2, 4) + тесты;
   аналоги виджетов `anvil-ui` (решение 6) + тесты набора. Без push.
2. Switcheroo, ветка интеграции от `db0f5d2`: адаптеры окон (решения 1, 3, 5),
   перевод копий на аналоги (решение 6), манифест (решение 7). Сборки и
   тесты — только здесь, после совмещения работ Anvil.
3. Проверка: `checks.py all` на ПК, снимки до/после по всем сценам
   (обе темы × RU/EN, `--scale`, диалоги настроек), живое окно (курсор/
   центр/последнее положение, F1, зум × DPI, UIA-имена AccessKit),
   release-пересборка по правилам программы. Живые проверки словами
   владельца не подменяются.
4. Откат: ветка Switcheroo откатывается к eframe целиком; добавления
   набора аддитивны (новые поля с дефолтами, новые виджеты), их откат
   не требуется.

## Open Questions

- Финальная форма зависимости Switcheroo от Anvil (git tag/rev вместо
  локального пути) — решается словом владельца о релизе; на задачи и
  проверки изменения не влияет.
