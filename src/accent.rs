//! Собственный акцент программы — MAGENTA (оттенок 322°), выбран владельцем
//! 10.12.2026 вместо нейтрального BLUE набора. Тройки тёмной и светлой темы
//! посчитаны по образцу таблицы кита (STYLE §2.2 Anvil): тёмная заливка
//! яркая, текст на ней — почти чёрный тонированный, accent_text светлее
//! заливки; светлая — заливка темнее, on_fill белый, accent_text темнее.
//! Контраст всех пар ≥ 4.5:1 проверен тестами ниже.
//!
//! Механизм: значение Accent собирается здесь (поля набора pub, сам набор
//! не редактируется), `install` сохраняет его в контекст (`set_accent`),
//! а `theme::choose` при смене темы лишь переключает предпочтение egui —
//! стили обеих тем уже перестроены из сохранённого акцента. Поэтому флипы
//! System/Light/Dark в настройках берут MAGENTA в обеих темах без ручного
//! переприменения. Альтернатива — `set_palette_override`: она держит одну
//! палитру, и тему пришлось бы перевыставлять на каждом флипе.

use anvil_ui::ThemeChoice;
use anvil_ui::theme::{Accent, Swatch};
use eframe::egui::Color32;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Акцент Switcheroo: между PLUM (Klavesin, 290°) и ROSE (FFMincer, 351°),
/// насыщенный розовый, не сливается ни с ними, ни с danger (356°).
pub(crate) const MAGENTA: Accent = Accent {
    name: "Magenta",
    dark: Swatch {
        fill: rgb(0xF5_5C_BD),
        on_fill: rgb(0x28_06_1C),
        text: rgb(0xFA_80_CD),
    },
    light: Swatch {
        fill: rgb(0xD1_1A_8E),
        on_fill: rgb(0xFF_FF_FF),
        text: rgb(0xBA_12_7C),
    },
};

/// Установить шрифты, MAGENTA-акцент и выбор темы одним вызовом взамен
/// прежних вызовов с синим акцентом набора на всех точках входа.
pub(crate) fn install(ctx: &eframe::egui::Context, choice: ThemeChoice) {
    anvil_ui::install(ctx, MAGENTA, choice);
}

/// Цвета системы для высококонтрастной темы (образец Kamerton:
/// `contrast.rs` — те же шесть цветов GetSysColor, RGB).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SysColors {
    /// Системный HC сейчас включён (SPI_GETHIGHCONTRAST).
    pub active: bool,
    pub window: (u8, u8, u8),
    pub window_text: (u8, u8, u8),
    /// Серый текст (`COLOR_GRAYTEXT`): недоступное.
    pub gray_text: (u8, u8, u8),
    pub highlight: (u8, u8, u8),
    pub highlight_text: (u8, u8, u8),
    /// Ссылка (`COLOR_HOTLIGHT`).
    pub hotlight: (u8, u8, u8),
}

fn rel_luminance(c: (u8, u8, u8)) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

fn col(c: (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let m = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * t).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Палитра высококонтрастной темы из системных цветов (чистая функция,
/// конструкция Kamerton `Sys::palette`): одна заливка окна, рамки и текст —
/// цветом текста, выбранное — выделением, ссылка — hotlight; состояния
/// (успех/предупреждение/ошибка) цветом не различаются — только значком.
/// Основа тёмная при яркости окна < 0.18.
pub(crate) fn hc_palette(sys: &SysColors) -> anvil_ui::Palette {
    let window = col(sys.window);
    let text = col(sys.window_text);
    let hover = col(mix(sys.window, sys.window_text, 0.25));
    anvil_ui::Palette {
        dark: rel_luminance(sys.window) < 0.18,
        bg: window,
        surface: window,
        card: window,
        raised: window,
        hover,
        border: text,
        border_strong: text,
        field: window,
        popup: window,
        popup_hover: hover,
        text,
        weak: text,
        faint: col(sys.gray_text),
        accent: col(sys.highlight),
        on_accent: col(sys.highlight_text),
        accent_text: col(sys.hotlight),
        success: text,
        warning: text,
        danger: text,
    }
}

#[cfg(windows)]
pub(crate) fn system_colors() -> SysColors {
    use windows_sys::Win32::Graphics::Gdi::{
        COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW,
        COLOR_WINDOWTEXT, GetSysColor,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
    // `HIGHCONTRASTW` из Win32 (его модуль в windows-sys — отдельная
    // функция сборки, а нужны два поля) — как в Kamerton `contrast.rs`.
    #[repr(C)]
    struct HighContrast {
        size: u32,
        flags: u32,
        scheme: *mut u16,
    }
    const HCF_HIGHCONTRASTACTIVE: u32 = 0x1;
    let mut active = false;
    unsafe {
        let mut hc = HighContrast {
            size: std::mem::size_of::<HighContrast>() as u32,
            flags: 0,
            scheme: std::ptr::null_mut(),
        };
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            std::mem::size_of::<HighContrast>() as u32,
            &mut hc as *mut HighContrast as *mut std::ffi::c_void,
            0,
        ) != 0
        {
            active = hc.flags & HCF_HIGHCONTRASTACTIVE != 0;
        }
    }
    let get = |index: i32| {
        let v = unsafe { GetSysColor(index) };
        (
            (v & 0xFF) as u8,
            ((v >> 8) & 0xFF) as u8,
            ((v >> 16) & 0xFF) as u8,
        )
    };
    SysColors {
        active,
        window: get(COLOR_WINDOW),
        window_text: get(COLOR_WINDOWTEXT),
        gray_text: get(COLOR_GRAYTEXT),
        highlight: get(COLOR_HIGHLIGHT),
        highlight_text: get(COLOR_HIGHLIGHTTEXT),
        hotlight: get(COLOR_HOTLIGHT),
    }
}

#[cfg(not(windows))]
pub(crate) fn system_colors() -> SysColors {
    SysColors {
        active: false,
        window: (255, 255, 255),
        window_text: (0, 0, 0),
        gray_text: (128, 128, 128),
        highlight: (0, 0, 255),
        highlight_text: (255, 255, 255),
        hotlight: (0, 0, 255),
    }
}

fn apply_hc_override(ctx: &eframe::egui::Context) {
    let sys = system_colors();
    // Выбор пользователя: палитра из системных цветов и без включённого
    // OS-HC; флаг active здесь не гейтит, а только фиксирует факт.
    let _ = sys.active;
    anvil_ui::theme::set_palette_override(ctx, Some(hc_palette(&sys)));
}

/// Сменить тему с учётом HC: выбор темы кита + override при HC, снятие
/// override при любом другом выборе (MAGENTA снова из сохранённого акцента).
pub(crate) fn apply_theme(ctx: &eframe::egui::Context, theme: crate::config::ThemeCfg) {
    anvil_ui::theme::choose(ctx, theme.to_kit());
    if theme == crate::config::ThemeCfg::HighContrastSystem {
        apply_hc_override(ctx);
    } else {
        anvil_ui::theme::set_palette_override(ctx, None);
    }
}

/// Чистый план внешнего вида из конфигурации: нужен ли HC-override и
/// какой масштаб текста поставить. Тестируется без egui-контекста.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AppearancePlan {
    pub override_hc: bool,
    pub zoom: f32,
}

pub(crate) fn appearance_plan(
    theme: crate::config::ThemeCfg,
    font_scale_pct: u8,
) -> AppearancePlan {
    AppearancePlan {
        override_hc: theme == crate::config::ThemeCfg::HighContrastSystem,
        zoom: zoom_factor(font_scale_pct),
    }
}

/// Масштаб текста (100/125/150%) в фактор зума egui.
pub(crate) fn zoom_factor(font_scale_pct: u8) -> f32 {
    f32::from(font_scale_pct) / 100.0
}

/// Размер для `ViewportBuilder` при старте окна: базовые точки, умноженные
/// на зум. Окно создаётся до того, как `install_with_appearance` поставит
/// зум (конструктор приложения работает после создания окна, а
/// `set_zoom_factor` применяется лишь со следующего кадра), поэтому бэкенд
/// умножает размер конструктора на старый фактор 1.0 — физический размер
/// выходит базовый × зум × native, и после включения зума в окне остаётся
/// ровно столько точек, сколько в базе (тот же макет, крупнее пиксели).
/// Рантайм-команда `ViewportCommand::InnerSize` шлётся уже при активном
/// зуме: бэкенд умножает её на текущие `pixels_per_point` (= зум × native),
/// поэтому там базовые точки идут без умножения — физический размер всё
/// равно пропорционален зуму. Умножать там на зум было бы квадратом.
pub(crate) fn builder_size(base: [f32; 2], zoom: f32) -> [f32; 2] {
    [base[0] * zoom, base[1] * zoom]
}

/// Полная установка окна: MAGENTA-акцент, тема из настроек (HC — override
/// после install, иначе override явно снят), масштаб текста. Единственный
/// путь для реальных окон — старт и переприменение после импорта/сброса;
/// снимковые запуски сюда не ходят (остаются на голом `install` и 1.0).
pub(crate) fn install_with_appearance(
    ctx: &eframe::egui::Context,
    theme: crate::config::ThemeCfg,
    font_scale_pct: u8,
) {
    let plan = appearance_plan(theme, font_scale_pct);
    install(ctx, theme.to_kit());
    if plan.override_hc {
        apply_hc_override(ctx);
    } else {
        anvil_ui::theme::set_palette_override(ctx, None);
    }
    ctx.set_zoom_factor(plan.zoom);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f64 {
        let [r, g, b, _] = c.to_array();
        let lin = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn magenta_triples_match_the_chosen_sheet() {
        assert_eq!(MAGENTA.dark.fill, rgb(0xF55CBD));
        assert_eq!(MAGENTA.dark.on_fill, rgb(0x28061C));
        assert_eq!(MAGENTA.dark.text, rgb(0xFA80CD));
        assert_eq!(MAGENTA.light.fill, rgb(0xD11A8E));
        assert_eq!(MAGENTA.light.on_fill, rgb(0xFFFFFF));
        assert_eq!(MAGENTA.light.text, rgb(0xBA127C));
    }

    /// Те же пары, что проверяет тест кита для своих акцентов:
    /// accent_text на поверхностях темы и надпись на заливке.
    #[test]
    fn magenta_contrast_passes_both_themes() {
        for dark in [true, false] {
            let p = anvil_ui::Palette::new(dark, MAGENTA);
            let theme = if dark { "dark" } else { "light" };
            for (what, fg, bg) in [
                ("accent_text on bg", p.accent_text, p.bg),
                ("accent_text on surface", p.accent_text, p.surface),
                ("accent_text on card", p.accent_text, p.card),
                ("accent_text on raised", p.accent_text, p.raised),
                ("on_accent on accent", p.on_accent, p.accent),
            ] {
                let ratio = contrast(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "MAGENTA {theme}: {what} — {ratio:.2}:1 < 4.5:1"
                );
            }
        }
    }

    fn hc_fixture_dark() -> SysColors {
        // Образец Kamerton `sample("black")` (не точные цвета темы Windows).
        SysColors {
            active: true,
            window: (0, 0, 0),
            window_text: (255, 255, 255),
            gray_text: (63, 242, 63),
            highlight: (26, 235, 255),
            highlight_text: (0, 0, 0),
            hotlight: (255, 255, 0),
        }
    }

    fn hc_fixture_light() -> SysColors {
        // Образец Kamerton `sample("white")`.
        SysColors {
            active: true,
            window: (255, 255, 255),
            window_text: (0, 0, 0),
            gray_text: (96, 0, 0),
            highlight: (55, 0, 110),
            highlight_text: (255, 255, 255),
            hotlight: (0, 0, 159),
        }
    }

    #[test]
    fn hc_palette_maps_system_colours_and_switches_base() {
        let p = hc_palette(&hc_fixture_dark());
        assert!(p.dark);
        assert_eq!(p.bg, rgb(0x000000));
        assert_eq!(p.card, p.bg);
        assert_eq!(p.surface, p.bg);
        assert_eq!(p.text, rgb(0xFFFFFF));
        assert_eq!(p.accent, rgb(0x1AEBFF));
        assert_eq!(p.on_accent, rgb(0x000000));
        assert_eq!(p.accent_text, rgb(0xFFFF00));
        assert_eq!(p.border, rgb(0xFFFFFF));
        assert_eq!(p.border_strong, p.text);
        assert_eq!(p.weak, p.text);
        assert_eq!(p.faint, rgb(0x3FF23F));
        assert_eq!(p.danger, p.text);

        let p = hc_palette(&hc_fixture_light());
        assert!(!p.dark);
        assert_eq!(p.bg, rgb(0xFFFFFF));
        assert_eq!(p.card, p.bg);
        assert_eq!(p.surface, p.bg);
        assert_eq!(p.accent, rgb(0x37006E));
        assert_eq!(p.on_accent, rgb(0xFFFFFF));
        assert_eq!(p.accent_text, rgb(0x00009F));
    }

    /// Ключевые пары HC-палитры на обеих фикстурах. Вторичный текст
    /// (GRAYTEXT — отключённые элементы) — документированное исключение,
    /// как faint у кита: здесь не проверяем.
    #[test]
    fn hc_palette_contrast_pairs_pass() {
        for sys in [hc_fixture_dark(), hc_fixture_light()] {
            let p = hc_palette(&sys);
            for (what, fg, bg) in [
                ("text on bg", p.text, p.bg),
                ("text on card", p.text, p.card),
                ("text on hover", p.text, p.hover),
                ("accent_text on card", p.accent_text, p.card),
                ("on_accent on accent", p.on_accent, p.accent),
            ] {
                let ratio = contrast(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "HC dark={}: {what} — {ratio:.2}:1 < 4.5:1",
                    p.dark
                );
            }
        }
    }

    #[test]
    fn appearance_plan_hc_only_for_high_contrast_theme() {
        use crate::config::ThemeCfg;
        for theme in [ThemeCfg::System, ThemeCfg::Light, ThemeCfg::Dark] {
            assert!(
                !appearance_plan(theme, 100).override_hc,
                "{theme:?} не должен включать override"
            );
        }
        assert!(appearance_plan(ThemeCfg::HighContrastSystem, 100).override_hc);
    }

    #[test]
    fn appearance_plan_zoom_from_clamped_scale() {
        use crate::config::ThemeCfg;
        assert_eq!(appearance_plan(ThemeCfg::System, 100).zoom, 1.0);
        assert_eq!(appearance_plan(ThemeCfg::Dark, 125).zoom, 1.25);
        assert_eq!(appearance_plan(ThemeCfg::Light, 150).zoom, 1.5);
        assert_eq!(appearance_plan(ThemeCfg::HighContrastSystem, 150).zoom, 1.5);
    }

    #[test]
    fn zoom_factor_maps_offered_percents() {
        assert_eq!(zoom_factor(100), 1.0);
        assert_eq!(zoom_factor(125), 1.25);
        assert_eq!(zoom_factor(150), 1.5);
    }

    /// Стартовые размеры окон умножаются на зум (окно создаётся при факторе
    /// 1.0, см. `builder_size`): picker 440×h и настройки 440×420 вместе с
    /// границами высоты остаются 440pt/базовой высоты в точках после зума.
    #[test]
    fn builder_size_scales_base_points_by_zoom() {
        assert_eq!(builder_size([440.0, 420.0], 1.0), [440.0, 420.0]);
        assert_eq!(builder_size([440.0, 420.0], 1.25), [550.0, 525.0]);
        assert_eq!(builder_size([440.0, 420.0], 1.5), [660.0, 630.0]);
        // Границы высоты настроек и picker — тот же множитель.
        assert_eq!(builder_size([440.0, 300.0], 1.5), [660.0, 450.0]);
        assert_eq!(builder_size([440.0, 720.0], 1.5), [660.0, 1080.0]);
        assert_eq!(builder_size([440.0, 180.0], 1.25), [550.0, 225.0]);
    }
}
