//! UI-модуль окна выбора, адаптированный из присланного владельцем
//! `switcheroo_ui.rs` (оригинал под egui 0.31: карточки 65px, карточка
//! запоминания, шапка с доменом). Приведён к egui 0.36 проекта: цвета —
//! токены Palette + акцент chromium MAGENTA (синий из файла не используется),
//! иконки — настоящие текстуры exe (монограмма — только fallback без
//! текстуры), окно — нативные декорации ОС (фейковые «× □ —» и глобус
//! из оригинала выброшены).
//!
//! Модуль только рисует и возвращает действия мышиных событий; состояние,
//! клавиатура (стрелки/цифры/Esc/Ctrl+C/F1), поиск, MRU, плотность и зум
//! остаются у picker.rs единственным источником правды — второго
//! обработчика клавиш здесь нет by design.

use anvil_ui::theme::radius;
use anvil_ui::{Icon, Lang, Palette, Tone, widgets};
use eframe::egui::{
    self, Align, Align2, CornerRadius, CursorIcon, FontId, Layout, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, Vec2,
};

use crate::picker::text;

/// Действие мыши, возвращаемое модулем вызывающему picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiAction {
    /// Клик по карточке — запустить выбор (picker: Confirm).
    Activate { index: usize },
    /// Клик по кнопке приватного запуска (picker: ConfirmPrivate).
    Private { index: usize },
    /// Клик по шеврону — раскрыть/свернуть группу (picker: ToggleExpand).
    ToggleExpand { index: usize },
    /// Правый клик по значку — папка браузера (picker: open_browser_folder).
    Folder { index: usize },
}

/// Кромка «спокойной поверхности»: середина между `border` и `border_strong` —
/// тот же тон, что у групп эталона настроек (#343439 в тёмной теме) — и потому
/// спокойнее отдельной рамки карточки, но заметнее простого разделителя.
pub(crate) fn surface_border(p: &Palette) -> egui::Color32 {
    p.border.lerp_to_gamma(p.border_strong, 0.5)
}

/// Плитка значка (слот браузера): тон группы без своей рамки. В HC палитре
/// `border == text`, сплошная плитка съела бы инициал — там остаётся `raised`.
pub(crate) fn tile_fill(p: &Palette) -> egui::Color32 {
    if p.border == p.text {
        p.raised
    } else {
        surface_border(p)
    }
}

/// Заливка и кромка групповой поверхности списка (эталон настроек: radius 10).
pub(crate) fn group_surface(ui: &egui::Ui, p: &Palette, rect: Rect) {
    ui.painter().rect(
        rect,
        CornerRadius::same(radius::CARD),
        p.card,
        Stroke::new(1.0, surface_border(p)),
        StrokeKind::Inside,
    );
}

/// Разделитель внутри группы: на всю ширину минус 14 с каждого края, 1 px.
pub(crate) fn inset_divider(ui: &egui::Ui, p: &Palette, x0: f32, x1: f32, y: f32) {
    ui.painter()
        .hline(x0..=x1, y, Stroke::new(1.0, surface_border(p)));
}

/// Разбить ссылку на хост и остаток пути (порт остаётся в хвосте, как раньше).
/// Локальный файл — наоборот: имя файла в слот хоста, родительская папка
/// моноширинным хвостом (режется по ширине раньше имени, полная — подсказка
/// строки заголовка); `file://`-адрес в слот хоста целиком не попадает.
pub(crate) fn split_host_path(url: &str) -> (String, String) {
    if let Some(file) = crate::file_link::parse_file_input(url, None) {
        return (file.file_name, file.folder);
    }
    let host = crate::rules::host_of(url);
    if host.is_empty() {
        return (url.to_string(), String::new());
    }
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    if rest.len() >= host.len() && rest[..host.len()].eq_ignore_ascii_case(&host) {
        let path = rest[host.len()..].to_string();
        // Одинокий слэш в конце домена не показываем: висячий разделитель.
        let path = if path == "/" { String::new() } else { path };
        (host, path)
    } else {
        (host, String::new())
    }
}

/// Кнопка карандаша у адреса в шапке: хит-зона 28 у правого края строки,
/// глиф 16; возвращает активацию (клик или Enter/Space при фокусе) —
/// само состояние правки полного URL держит picker, здесь только кнопка.
pub(crate) const PENCIL_ZONE_W: f32 = 28.0;

/// Кнопка-шестерёнка настроек в шапке: та же компактная зона 28 и глиф 16,
/// что у карандаша; стоит у самого правого края, карандаш — следом слева.
pub(crate) const SETTINGS_ZONE_W: f32 = 28.0;

/// Зазор между кнопками правого кластера шапки (карандаш и шестерёнка).
const HEADER_BUTTON_GAP: f32 = 4.0;

/// Активации кнопок правого кластера шапки за один кадр: карандаш правки
/// адреса и шестерёнка настроек; что делать с каждой — решает picker.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HeaderActions {
    pub pencil: bool,
    pub settings: bool,
}

/// Одна кнопка-значок правого кластера шапки по готовому rect зоны 28:
/// глиф 16, подсказка она же доступное имя; выключенная приглушена и не
/// срабатывает. Rect'ы кластера считает `header` вручную в визуальном
/// порядке слева направо — тем же порядком идут Tab и доступное чтение
/// (правый кластер через RTL-layout вёл фокус справа налево).
#[allow(clippy::too_many_arguments)]
fn header_icon_button(
    ui: &mut egui::Ui,
    p: &Palette,
    rect: Rect,
    icon: Icon,
    label: &str,
    tip: &str,
    enabled: bool,
    id: &str,
) -> bool {
    let resp = ui.interact(rect, ui.make_persistent_id(id), Sense::click());
    let active = resp.hovered() || resp.has_focus();
    if active && enabled {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius::CONTROL), p.hover);
    }
    let glyph = if !enabled {
        p.faint
    } else if active {
        p.text
    } else {
        p.weak
    };
    anvil_ui::icons::paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        icon,
        glyph,
    );
    widgets::focus_ring(ui, rect, &resp, radius::CONTROL);
    let resp = resp
        .on_hover_cursor(if enabled {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Default
        })
        .on_hover_text(tip.to_string());
    let clicked = enabled && (resp.clicked() || keyboard_activated(ui, &resp));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    clicked
}

/// Шапка: слот favicon 16 (зарезервирован всегда — хост не прыгает при поздней
/// загрузке), вертикальный разделитель, домен semibold 25, путь моно faint 12,5
/// на той же строке и правый кластер действий адреса: карандаш правки адреса
/// и шестерёнка настроек у правого края (зоны зарезервированы всегда, путь
/// режется раньше них). Глобус из оригинала не рисуется (функции не несёт).
/// `pencil_enabled=false` — приглушённый карандаш (браузер уже запущен:
/// старый URL не переоткрыть); `settings_enabled=false` — так же приглушённая
/// шестерёнка (после успешного запуска переход в настройки уже не нужен:
/// повторный маршрут после них открыл бы ссылку второй раз).
pub(crate) fn header(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    url: &str,
    pencil_enabled: bool,
    settings_enabled: bool,
) -> HeaderActions {
    let (host, path) = split_host_path(url);
    let mut actions = HeaderActions::default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        // Хвост пути режется раньше кнопок кластера: зоны зарезервированы.
        let avail =
            ui.available_width() - 33.0 - SETTINGS_ZONE_W - HEADER_BUTTON_GAP - PENCIL_ZONE_W - 6.0;
        let (slot, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        if let Some(tex) = crate::favicon::favicon_texture(ui.ctx(), url) {
            ui.painter().image(
                tex.id(),
                slot,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        ui.add_space(6.0);
        let host_font = anvil_ui::semibold(25.0);
        let host_fit = crate::settings::fit_to_width(ui, &host, host_font.clone(), avail);
        let host_galley = ui
            .painter()
            .layout_no_wrap(host_fit.clone(), host_font.clone(), p.text);
        let host_w = host_galley.size().x;
        // Вертикальный разделитель между favicon и доменом (из оригинала).
        let line_x = ui.cursor().min.x + 0.5;
        let line_y0 = ui.cursor().top() + 2.0;
        let line_y1 = line_y0 + (host_galley.size().y - 4.0).max(12.0);
        ui.painter()
            .vline(line_x, line_y0..=line_y1, Stroke::new(1.0, p.border));
        ui.allocate_exact_size(Vec2::new(1.0, host_galley.size().y), Sense::hover());
        ui.add_space(10.0);
        ui.label(RichText::new(host_fit).font(host_font).color(p.text));
        if !path.is_empty() {
            let path_max = (avail - host_w - 6.0).max(0.0);
            if path_max >= 20.0 {
                ui.add_space(6.0);
                let fitted =
                    crate::settings::fit_to_width(ui, &path, FontId::monospace(12.5), path_max);
                ui.label(
                    RichText::new(fitted)
                        .font(FontId::monospace(12.5))
                        .color(p.weak),
                );
            }
        }
        // Правый кластер у правого края строки: карандаш правки адреса
        // (вход в правку полного URL, тот же путь, что F2; саму правку
        // рисует picker) и следом шестерёнка настроек у самой кромки.
        // Rect'ы кластера — вручную от правого края, interact — в
        // визуальном порядке слева направо (Tab и чтение диктором идут
        // тем же порядком). Шестерёнка доступна всегда, кроме уже
        // запущенного показа (см. `settings_enabled` выше).
        let cluster_w = SETTINGS_ZONE_W + HEADER_BUTTON_GAP + PENCIL_ZONE_W;
        let row_h = ui.cursor().height().max(PENCIL_ZONE_W);
        ui.add_space((ui.available_width() - cluster_w).max(0.0));
        let (cluster, _) = ui.allocate_exact_size(Vec2::new(cluster_w, row_h), Sense::hover());
        let cy = cluster.center().y;
        let pencil_rect = Rect::from_center_size(
            egui::pos2(cluster.left() + PENCIL_ZONE_W / 2.0, cy),
            Vec2::splat(PENCIL_ZONE_W),
        );
        let gear_rect = Rect::from_center_size(
            egui::pos2(cluster.right() - SETTINGS_ZONE_W / 2.0, cy),
            Vec2::splat(SETTINGS_ZONE_W),
        );
        let pencil_label = text(lang, "Изменить адрес");
        actions.pencil = header_icon_button(
            ui,
            p,
            pencil_rect,
            Icon::Pencil,
            pencil_label,
            &format!("{pencil_label} · F2"),
            pencil_enabled,
            "picker-url-edit-pencil",
        );
        let settings_label = text(lang, "Настройки");
        actions.settings = header_icon_button(
            ui,
            p,
            gear_rect,
            Icon::Gear,
            settings_label,
            settings_label,
            settings_enabled,
            "picker-settings-gear",
        );
    });
    actions
}

/// Значок exe по центру слота в боксе с сохранением пропорций.
fn paint_icon_centred(ui: &egui::Ui, slot: Rect, tex: &egui::TextureHandle, max_box: f32) {
    let ts = tex.size();
    let ts = Vec2::new(ts[0] as f32, ts[1] as f32);
    let scale = (max_box / ts.x.max(1.0)).min(max_box / ts.y.max(1.0));
    let rect = Rect::from_center_size(slot.center(), ts * scale);
    ui.painter().image(
        tex.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// Вид счётчика подстрок: профили или контейнеры.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CountKind {
    Profiles,
    Containers,
}

/// Подпись счётчика второй строки: «3 профиля», «2 profiles».
pub(crate) fn count_label(lang: Lang, kind: CountKind, n: usize) -> String {
    let form = match lang {
        Lang::Ru => {
            let (one, few, many) = match kind {
                CountKind::Profiles => ("профиль", "профиля", "профилей"),
                CountKind::Containers => ("контейнер", "контейнера", "контейнеров"),
            };
            if (11..=14).contains(&(n % 100)) {
                many
            } else {
                match n % 10 {
                    1 => one,
                    2..=4 => few,
                    _ => many,
                }
            }
        }
        Lang::En => match kind {
            CountKind::Profiles => {
                if n == 1 {
                    "profile"
                } else {
                    "profiles"
                }
            }
            CountKind::Containers => {
                if n == 1 {
                    "container"
                } else {
                    "containers"
                }
            }
        },
    };
    format!("{n} {}", text(lang, form))
}

/// Активация кастомной кнопки с клавиатуры: Enter/Space при фокусе.
pub(crate) fn keyboard_activated(ui: &egui::Ui, resp: &egui::Response) -> bool {
    resp.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space))
}

/// Силуэт карнавальной маски: цельный, 19×19, с двумя вырезами глаз.
/// Вырезы рисуются цветом строки — маска лежит на непрозрачной поверхности.
fn paint_carnival_mask(
    ui: &egui::Ui,
    centre: egui::Pos2,
    size: f32,
    color: egui::Color32,
    bg: egui::Color32,
) {
    let (cx, cy) = (centre.x, centre.y);
    let w = size;
    let h = size * 0.58;
    // Боковые острия.
    for side in [-1.0f32, 1.0] {
        let tip = cx + side * w * 0.50;
        let base = cx + side * w * 0.38;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(base, cy - h * 0.18),
                egui::pos2(tip, cy - h * 0.05),
                egui::pos2(base, cy + h * 0.30),
            ],
            color,
            egui::Stroke::NONE,
        ));
    }
    // Полотно маски.
    ui.painter().add(egui::Shape::ellipse_filled(
        centre,
        Vec2::new(w * 0.44, h * 0.5),
        color,
    ));
    // Выемка сверху по центру.
    ui.painter().add(egui::Shape::ellipse_filled(
        egui::pos2(cx, cy - h * 0.48),
        Vec2::new(w * 0.10, h * 0.12),
        bg,
    ));
    // Два выреза глаз.
    for side in [-1.0f32, 1.0] {
        ui.painter().add(egui::Shape::ellipse_filled(
            egui::pos2(cx + side * w * 0.18, cy),
            Vec2::new(w * 0.10, h * 0.16),
            bg,
        ));
    }
}

/// Маска строки: нет, рабочая кнопка приватного запуска или приглушённая
/// (комбинация не поддерживается — подсказка сообщает ограничение, клик
/// уходит тем же путём приватного запуска в гейт picker, ничего не обещая).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MaskKind {
    Hidden,
    Active,
    Blocked,
}

/// Правый рельс строки: закреплённая колонка цифры 20, кнопка маски 32 и
/// слот шеврона 28 (занят по ширине всегда). Статусы живут ниже имени, в
/// рельс не входят — x маски одинаков на строках с разными статусами.
pub(crate) struct RowRail {
    pub text_right: f32,
    pub chevron_clicked: bool,
    pub private_clicked: bool,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn row_rail(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    row_rect: Rect,
    digit: Option<usize>,
    mask_kind: MaskKind,
    mask_tip: &str,
    mask_bg: egui::Color32,
    chevron: Option<bool>,
    chevron_label: &str,
    name: &str,
    row_idx: usize,
) -> RowRail {
    use crate::picker::{CHEV_ZONE_W, DIGIT_ZONE_W, MASK_ZONE_W, RAIL_GAP, SCROLLBAR_RESERVE};
    let right = row_rect.right() - SCROLLBAR_RESERVE;
    let chev = Rect::from_min_size(
        egui::pos2(right - CHEV_ZONE_W, row_rect.top()),
        Vec2::new(CHEV_ZONE_W, row_rect.height()),
    );
    let mask_slot = Rect::from_min_size(
        egui::pos2(chev.left() - RAIL_GAP - MASK_ZONE_W, row_rect.top()),
        Vec2::new(MASK_ZONE_W, row_rect.height()),
    );
    let digit_rect = Rect::from_min_size(
        egui::pos2(mask_slot.left() - RAIL_GAP - DIGIT_ZONE_W, row_rect.top()),
        Vec2::new(DIGIT_ZONE_W, row_rect.height()),
    );
    // Только цифра; доступная подпись — «Клавиша N — имя».
    if let Some(n) = digit {
        ui.painter().text(
            digit_rect.center(),
            Align2::CENTER_CENTER,
            n.to_string(),
            FontId::monospace(13.0),
            p.weak,
        );
        let label = text(lang, "Клавиша {} — {}")
            .replacen("{}", &n.to_string(), 1)
            .replacen("{}", name, 1);
        ui.interact(
            digit_rect,
            ui.make_persistent_id(("switcheroo-digit", row_idx)),
            Sense::hover(),
        )
        .on_hover_text(&label)
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, label.clone()));
    }
    // Маска: хит-зона 32, значок 19; клик — приватный запуск без выбора режима.
    // Приглушённая маска комбинации не обещает: подсказка и доступное имя —
    // само ограничение, курсор обычный.
    let mask_btn = Rect::from_center_size(mask_slot.center(), Vec2::splat(MASK_ZONE_W));
    let mut private_clicked = false;
    if mask_kind != MaskKind::Hidden {
        let blocked = mask_kind == MaskKind::Blocked;
        let resp = ui.interact(
            mask_btn,
            ui.make_persistent_id(("switcheroo-mask", row_idx)),
            Sense::click(),
        );
        let active = resp.hovered() || resp.has_focus();
        if active {
            ui.painter()
                .rect_filled(mask_btn, CornerRadius::same(radius::CONTROL), p.hover);
        }
        let glyph = if blocked {
            if active { p.weak } else { p.faint }
        } else if active {
            p.text
        } else {
            p.weak
        };
        paint_carnival_mask(
            ui,
            mask_btn.center(),
            19.0,
            glyph,
            if active { p.hover } else { mask_bg },
        );
        widgets::focus_ring(ui, mask_btn, &resp, radius::CONTROL);
        let (base, tip) = if blocked {
            (mask_tip.to_string(), mask_tip.to_string())
        } else {
            let base = text(lang, "Открыть приватно в {}").replacen("{}", name, 1);
            let tip = match digit {
                Some(n) => format!("{base} · Alt+{n}"),
                None => base.clone(),
            };
            (base, tip)
        };
        let resp = if blocked {
            resp.on_hover_text(tip)
        } else {
            resp.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tip)
        };
        private_clicked = resp.clicked() || keyboard_activated(ui, &resp);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, base.clone())
        });
    }
    // Шеврон: кнопка 28 в своём слоте; без раскрываемой группы слот пуст.
    let chev_btn = Rect::from_center_size(chev.center(), Vec2::splat(CHEV_ZONE_W));
    let chevron_clicked = if let Some(is_expanded) = chevron {
        let resp = ui.interact(
            chev_btn,
            ui.make_persistent_id(("switcheroo-chevron", row_idx)),
            Sense::click(),
        );
        let active = resp.hovered() || resp.has_focus();
        if active {
            ui.painter()
                .rect_filled(chev_btn, CornerRadius::same(radius::CONTROL), p.hover);
        }
        let icon = if is_expanded {
            Icon::ChevronUp
        } else {
            Icon::ArrowDown
        };
        anvil_ui::icons::paint(
            ui.painter(),
            Rect::from_center_size(chev_btn.center(), Vec2::splat(16.0)),
            icon,
            if active { p.text } else { p.weak },
        );
        widgets::focus_ring(ui, chev_btn, &resp, radius::CONTROL);
        let resp = resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(chevron_label);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, is_expanded, chevron_label)
        });
        resp.clicked() || keyboard_activated(ui, &resp)
    } else {
        false
    };
    RowRail {
        text_right: digit_rect.left() - 8.0,
        chevron_clicked,
        private_clicked,
    }
}

/// Две строки текста: имя сверху, ниже статусы/счётчик одной метрикой;
/// без второй строки имя центрируется по высоте. Возвращает rect имени.
#[allow(clippy::too_many_arguments)]
pub(crate) fn two_line_text(
    ui: &egui::Ui,
    p: &Palette,
    area: Rect,
    name: &str,
    name_font: FontId,
    name_color: egui::Color32,
    items: &[(String, egui::Color32)],
    mono: Option<&str>,
) -> Rect {
    let name_w = area.width().max(20.0);
    let fitted = crate::settings::fit_to_width(ui, name, name_font.clone(), name_w);
    let name_galley = ui.painter().layout_no_wrap(fitted, name_font, name_color);
    let second_h = 16.0;
    let has_second = !items.is_empty() || mono.is_some_and(|m| !m.is_empty());
    let total = name_galley.size().y + if has_second { 2.0 + second_h } else { 0.0 };
    let top = area.center().y - total / 2.0;
    let name_pos = egui::pos2(area.left(), top);
    ui.painter()
        .galley(name_pos, name_galley.clone(), name_color);
    let name_rect = Rect::from_min_size(name_pos, name_galley.size());
    if !has_second {
        return name_rect;
    }
    let y = top + name_galley.size().y + 2.0;
    let mut x = area.left();
    let mut mono_left = area.right();
    if let Some(mono) = mono.filter(|m| !m.is_empty()) {
        let mono_font = FontId::monospace(12.5);
        let max_w = 150.0_f32.min((area.right() - x - 12.0).max(0.0));
        if max_w >= 20.0 {
            let fitted = crate::settings::fit_to_width(ui, mono, mono_font.clone(), max_w);
            let galley = ui.painter().layout_no_wrap(fitted, mono_font, p.weak);
            let left = area.right() - galley.size().x;
            ui.painter().galley(
                egui::pos2(left, y + (16.0 - galley.size().y) / 2.0),
                galley.clone(),
                p.weak,
            );
            mono_left = left - 12.0;
        }
    }
    for (label, color) in items {
        let font = FontId::proportional(12.5);
        let text_w = ui
            .painter()
            .layout_no_wrap(label.clone(), font.clone(), *color)
            .size()
            .x;
        let item_w = 11.0 + text_w;
        if x + item_w > mono_left.min(area.right()) {
            break;
        }
        ui.painter()
            .circle_filled(egui::pos2(x + 2.5, y + 8.0), 2.5, *color);
        let galley = ui.painter().layout_no_wrap(label.clone(), font, *color);
        ui.painter().galley(
            egui::pos2(x + 11.0, y + (16.0 - galley.size().y) / 2.0),
            galley,
            *color,
        );
        x += item_w + 10.0;
    }
    name_rect
}

/// Данные карточки браузера (picker собирает из живого состояния).
pub(crate) struct BrowserCardData<'a> {
    pub index: usize,
    pub name: &'a str,
    pub icon: Option<&'a egui::TextureHandle>,
    pub digit: Option<usize>,
    pub count: Option<(usize, CountKind)>,
    pub statuses: &'a [(&'a str, Tone)],
    pub running: bool,
    pub selected: bool,
    pub has_expand: bool,
    pub expanded: bool,
    /// Маска приватного запуска: рабочая или приглушённая с подсказкой
    /// (контейнер / нет известного флага) — решает picker по гейту.
    pub mask: MaskKind,
    pub mask_tip: &'a str,
    pub density: crate::picker::RowDensity,
    /// Строка лежит на общей групповой поверхности списка: своей заливки и
    /// рамки нет, только подсветка под курсором и выбранная — как строки
    /// списка в эталоне настроек.
    pub grouped: bool,
}

/// Строка браузера по утверждённой сетке 12.12: значок 28/44, растягиваемый
/// текст (имя сверху, статусы/счётчик ниже), цифра, маска 32, шеврон 28.
pub(crate) fn browser_card(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    data: &BrowserCardData<'_>,
) -> (Rect, Option<UiAction>) {
    let density = data.density;
    // Строка не берёт фокус клавиатуры: Tab ведёт к кнопкам маски/шеврона и
    // помощи, стрелки — по списку.
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), density.browser_h),
        Sense::CLICK,
    );
    let base = if data.selected {
        p.raised
    } else if response.hovered() {
        p.hover
    } else {
        p.card
    };
    let highlight = rect.shrink2(Vec2::new(1.0, 1.0));
    if data.grouped {
        if data.selected || response.hovered() {
            ui.painter()
                .rect_filled(highlight, CornerRadius::same(radius::CONTROL), base);
        }
    } else {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius::CARD), base);
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(radius::CARD),
            Stroke::new(
                1.0,
                if data.selected {
                    p.border_strong
                } else {
                    surface_border(p)
                },
            ),
            StrokeKind::Inside,
        );
    }
    if data.selected {
        let stripe = Rect::from_center_size(
            egui::pos2(highlight.left() + 3.0, rect.center().y),
            Vec2::new(3.0, 28.0),
        );
        ui.painter()
            .rect_filled(stripe, CornerRadius::same(2), p.accent);
    }
    let cy = rect.center().y;
    let slot = Rect::from_center_size(
        egui::pos2(rect.left() + 12.0 + density.icon_slot / 2.0, cy),
        Vec2::splat(density.icon_slot),
    );
    ui.painter()
        .rect_filled(slot, CornerRadius::same(radius::CONTROL), tile_fill(p));
    match data.icon {
        Some(tex) => paint_icon_centred(ui, slot, tex, density.icon_box),
        None => {
            if let Some(initial) = data.name.chars().next() {
                ui.painter().text(
                    slot.center(),
                    Align2::CENTER_CENTER,
                    initial.to_uppercase().to_string(),
                    anvil_ui::semibold(density.icon_box * 0.5),
                    p.weak,
                );
            }
        }
    }
    let icon_resp = ui.interact(
        slot,
        ui.make_persistent_id(("picker-browser-icon", data.index)),
        Sense::CLICK,
    );
    let folder_clicked = icon_resp.secondary_clicked();
    let rail = row_rail(
        ui,
        p,
        lang,
        rect,
        data.digit,
        data.mask,
        data.mask_tip,
        base,
        data.has_expand.then_some(data.expanded),
        text(lang, "Профили"),
        data.name,
        data.index,
    );
    let text_x = rect.left() + 12.0 + density.icon_slot + 8.0;
    let text_area = Rect::from_min_max(
        egui::pos2(text_x, rect.top() + 2.0),
        egui::pos2(rail.text_right, rect.bottom() - 2.0),
    );
    let mut items: Vec<(String, egui::Color32)> = Vec::new();
    if data.running {
        items.push((text(lang, "Запущен").to_string(), p.success));
    }
    for (label, tone) in data.statuses {
        items.push(((*label).to_string(), tone.color(p)));
    }
    if let Some((n, kind)) = data.count {
        items.push((count_label(lang, kind, n), p.weak));
    }
    let name_rect = two_line_text(
        ui,
        p,
        text_area,
        data.name,
        anvil_ui::semibold(density.browser_name_size),
        p.text,
        &items,
        None,
    );
    ui.interact(
        name_rect,
        ui.make_persistent_id(("picker-browser-name", data.index)),
        Sense::hover(),
    )
    .on_hover_text(data.name.to_string());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            data.selected,
            data.name,
        )
    });
    let card_clicked = response.clicked();
    response.on_hover_cursor(CursorIcon::PointingHand);
    if folder_clicked {
        return (rect, Some(UiAction::Folder { index: data.index }));
    }
    if rail.private_clicked {
        return (rect, Some(UiAction::Private { index: data.index }));
    }
    if rail.chevron_clicked {
        return (rect, Some(UiAction::ToggleExpand { index: data.index }));
    }
    if card_clicked {
        return (rect, Some(UiAction::Activate { index: data.index }));
    }
    (rect, None)
}

/// Панель раскрытой группы профилей: внутри общей групповой поверхности
/// списка своей заливки и рамки нет — только отступы 10/6, строки читаются
/// как продолжение группы браузера (эталон настроек: одна спокойная
/// поверхность и разделители, а не вложенная карточка).
pub(crate) fn expanded_panel<R>(
    ui: &mut egui::Ui,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, f)
}

/// Закладка-плитка карточки запоминания: контур ленты своим painter-кодом.
fn bookmark_glyph(ui: &egui::Ui, centre: egui::Pos2, size: f32, color: egui::Color32) {
    let w = size * 0.62;
    let h = size;
    let x0 = centre.x - w / 2.0;
    let y0 = centre.y - h / 2.0;
    let pts = vec![
        egui::pos2(x0, y0),
        egui::pos2(x0 + w, y0),
        egui::pos2(x0 + w, y0 + h),
        egui::pos2(centre.x, y0 + h * 0.72),
        egui::pos2(x0, y0 + h),
    ];
    ui.painter()
        .add(egui::Shape::closed_line(pts, Stroke::new(2.0, color)));
}

/// Середину строки заменить многоточием под бюджет ширины (замер — вызывающим
/// по конкретному шрифту): сначала пробуется строка целиком, затем пары
/// символов с краёв снимаются до влезания или минимального вида с трёх
/// символов каждого края.
pub(crate) fn elide_middle_to_budget(
    text: &str,
    budget: f32,
    measure: impl Fn(&str) -> f32,
) -> String {
    if measure(text) <= budget {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let candidate_for = |keep: usize| {
        let head: String = chars[..keep / 2].iter().collect();
        let tail: String = chars[chars.len() - (keep - keep / 2)..].iter().collect();
        format!("{head}…{tail}")
    };
    let mut keep = chars.len();
    while keep > 6 {
        keep -= 2;
        let candidate = candidate_for(keep);
        if measure(&candidate) <= budget {
            return candidate;
        }
    }
    // Бюджет меньше минимального читаемого вида: три символа с каждого края
    // всё равно короче исходной строки и показывают оба края.
    candidate_for(6)
}

/// Карточка запоминания (плитка + заголовок + подпись + превью + тумблер).
/// Клик по всей карточке переключает; возвращает `true`, если переключила.
/// `warning` — строка под превью, когда реально побеждающее существующее
/// правило не даст запомненному примениться (предупреждение рядом с причиной).
/// `folder_mode` — локальный файл: заголовок и подпись про папку файла
/// (правило действует на папку и подпапки), превью показывает папку.
pub(crate) fn remember_card(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    remember: &mut bool,
    preview: Option<(&str, &str)>,
    warning: Option<&str>,
    folder_mode: bool,
) -> bool {
    let frame_resp = egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, surface_border(p)))
        .corner_radius(CornerRadius::same(radius::CARD))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Плитка закладки 44px: мягкий акцентный фон, контур ленты
                // акцентом — тот же тон, что у акцентных пилюль настроек.
                let (tile, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                ui.painter()
                    .rect_filled(tile, CornerRadius::same(radius::CARD), p.soft(p.accent));
                bookmark_glyph(ui, tile.center(), 22.0, p.accent_text);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    // Текстовый столбец ограничен: подпись переносится, а не
                    // уезжает под тумблер (иначе длинная RU-подпись режется краем).
                    let text_budget = (ui.available_width() - 58.0).max(80.0);
                    ui.set_width(text_budget);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new(text(
                            lang,
                            if folder_mode {
                                "Запоминать для этой папки"
                            } else {
                                "Запоминать для этого сайта"
                            },
                        ))
                        .font(anvil_ui::semibold(15.0))
                        .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(text(
                            lang,
                            if folder_mode {
                                "Ваш выбор будет запомнен для файлов из этой папки и подпапок"
                            } else {
                                "Ваш выбор будет запомнен для следующих визитов"
                            },
                        ))
                        .font(FontId::proportional(12.0))
                        .color(p.weak),
                    );
                    if let Some((host, browser_name)) = preview {
                        ui.add_space(4.0);
                        let tmpl = text(lang, "Создастся правило: {} → {}");
                        let mut parts = tmpl.split("{}");
                        let prefix = parts.next().unwrap_or("").to_string();
                        let mid = parts.next().unwrap_or(" → ").to_string();
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 16.0),
                            Sense::hover(),
                        );
                        // Субъект превью подгоняется под ширину карточки: длинный
                        // хост/папка режется серединой, а не уезжает за кромку
                        // (сегменты рисуются без переноса и без обрезки по rect).
                        let painter = ui.painter().clone();
                        let measure = |s: &str, font: &FontId, color: egui::Color32| {
                            painter
                                .layout_no_wrap(s.to_string(), font.clone(), color)
                                .size()
                                .x
                        };
                        let suffix_w = measure(&prefix, &FontId::proportional(12.5), p.weak)
                            + measure(&mid, &FontId::proportional(12.5), p.weak)
                            + measure(browser_name, &anvil_ui::semibold(12.5), p.accent_text);
                        let budget = (rect.width() - suffix_w - 4.0).max(24.0);
                        let subject = elide_middle_to_budget(host, budget, |s| {
                            measure(s, &FontId::monospace(12.5), p.accent_text)
                        });
                        let mut x = rect.min.x;
                        let segs = [
                            (prefix.as_str(), FontId::proportional(12.5), p.weak),
                            (subject.as_str(), FontId::monospace(12.5), p.accent_text),
                            (mid.as_str(), FontId::proportional(12.5), p.weak),
                            (browser_name, anvil_ui::semibold(12.5), p.accent_text),
                        ];
                        for (txt, font, color) in segs {
                            let galley = ui.painter().layout_no_wrap(txt.to_string(), font, color);
                            ui.painter().galley(
                                egui::pos2(x, rect.min.y + (16.0 - galley.size().y) / 2.0),
                                galley.clone(),
                                color,
                            );
                            x += galley.size().x;
                        }
                    }
                    if let Some(warning) = warning {
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            anvil_ui::icons::paint(
                                ui.painter(),
                                icon_rect,
                                anvil_ui::Icon::Warning,
                                p.danger,
                            );
                            ui.add_space(5.0);
                            // В горизонтальной строке метка иначе не
                            // переносится и уезжает за край карточки.
                            ui.add(
                                egui::Label::new(
                                    RichText::new(warning)
                                        .font(FontId::proportional(12.5))
                                        .color(p.danger),
                                )
                                .wrap_mode(egui::TextWrapMode::Wrap),
                            );
                        });
                    }
                });
                // Тумблер у верха строки: предупреждение под превью растит
                // текстовый столбец, и центрированный тумблер уезжал на него.
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    // Тумблер 38×20 как в эталоне настроек; клик несёт карточка
                    // целиком, но сам тумблер тоже даёт свою хит-зону.
                    let (track, _) = ui.allocate_exact_size(Vec2::new(38.0, 20.0), Sense::hover());
                    let on = *remember;
                    ui.painter().rect_filled(
                        track,
                        CornerRadius::same(10),
                        if on { p.accent } else { p.border_strong },
                    );
                    let knob_x = if on {
                        track.right() - 7.0
                    } else {
                        track.left() + 7.0
                    };
                    // В HC палитре трек и ручка совпадают (border_strong == text) —
                    // ручка берёт фон, иначе выключенный тумблер читается сплошной пилюлей.
                    let knob_off = if p.border_strong == p.text {
                        p.bg
                    } else {
                        p.card
                    };
                    ui.painter().circle_filled(
                        egui::pos2(knob_x, track.center().y),
                        7.0,
                        if on { p.on_accent } else { knob_off },
                    );
                });
            });
        });
    let resp = ui.interact(
        frame_resp.response.rect,
        ui.make_persistent_id("picker-remember-card"),
        Sense::click(),
    );
    let clicked = resp.clicked();
    resp.on_hover_cursor(CursorIcon::PointingHand);
    if clicked {
        *remember = !*remember;
        true
    } else {
        false
    }
}

/// Нижняя строка окна: слева «↑ ↓ Выбор · Enter Открыть», справа кнопка
/// «Все клавиши». Одна строка по макету; возвращает ответ кнопки и признак
/// активации (клик или Enter/Space при фокусе). В правке адреса
/// (`editing=true`) подсказки те же клавиши, но с правдивыми действиями —
/// «Enter Подтвердить · Esc Отмена»: стрелки поле не двигают, Enter браузер
/// не открывает, противоречащих подписей в правке нет.
pub(crate) fn footer_row(
    ui: &mut egui::Ui,
    p: &Palette,
    lang: Lang,
    editing: bool,
) -> (egui::Response, bool) {
    ui.add_space(8.0);
    let mut activated = false;
    let response = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if editing {
                let _ = widgets::kbd(ui, "Enter");
                ui.add_space(5.0);
                ui.label(
                    RichText::new(text(lang, "Подтвердить"))
                        .font(FontId::proportional(12.5))
                        .color(p.weak),
                );
                ui.add_space(8.0);
                ui.label(RichText::new("·").size(12.5).color(p.faint));
                ui.add_space(8.0);
                let _ = widgets::kbd(ui, "Esc");
                ui.add_space(5.0);
                ui.label(
                    RichText::new(text(lang, "Отмена"))
                        .font(FontId::proportional(12.5))
                        .color(p.weak),
                );
            } else {
                for (i, key) in ["↑", "↓"].iter().enumerate() {
                    if i > 0 {
                        ui.add_space(2.0);
                    }
                    let _ = widgets::kbd(ui, key);
                }
                ui.add_space(5.0);
                ui.label(
                    RichText::new(text(lang, "Выбор"))
                        .font(FontId::proportional(12.5))
                        .color(p.weak),
                );
                ui.add_space(8.0);
                ui.label(RichText::new("·").size(12.5).color(p.faint));
                ui.add_space(8.0);
                let _ = widgets::kbd(ui, "Enter");
                ui.add_space(5.0);
                ui.label(
                    RichText::new(text(lang, "Открыть"))
                        .font(FontId::proportional(12.5))
                        .color(p.weak),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let resp = widgets::button(
                    ui,
                    widgets::Kind::Secondary,
                    None,
                    text(lang, "Все клавиши"),
                );
                activated = resp.clicked() || keyboard_activated(ui, &resp);
                resp
            })
            .inner
        })
        .inner;
    (response, activated)
}
