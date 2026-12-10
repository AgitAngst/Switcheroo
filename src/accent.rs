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
}
