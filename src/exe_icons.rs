//! Настоящие значки exe браузеров: извлечение в RGBA 32×32 и кэш текстур egui.
//!
//! Windows: `SHGetFileInfoW` даёт HICON, `GetIconInfo`+`GetDIBits` — пиксели;
//! все GDI-хэндлы освобождаются. Любой сбой (нет файла, нет значка, не Windows) —
//! `None`, и вызывающий рисует прежний нейтральный знак набора.

use crate::browsers::normalize_exe;
use eframe::egui;
use std::collections::HashMap;

/// Извлечь значок exe в RGBA 32×32 (всегда 4096 байт при успехе).
pub(crate) fn extract_icon_rgba(exe: &str) -> Option<Vec<u8>> {
    let (pixels, w, h) = extract_raw(exe)?;
    Some(resize_nearest_rgba(&pixels, w, h))
}

/// Ближайший сосед к 32×32: источник любого размера (16/32/64) приводится к одному.
pub(crate) fn resize_nearest_rgba(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    const DST: u32 = 32;
    let mut out = vec![0u8; (DST * DST * 4) as usize];
    if w == 0 || h == 0 {
        return out;
    }
    for y in 0..DST {
        let sy = ((y * h) / DST).min(h - 1) as usize;
        for x in 0..DST {
            let sx = ((x * w) / DST).min(w - 1) as usize;
            let from = (sy * w as usize + sx) * 4;
            let to = ((y * DST + x) * 4) as usize;
            if from + 4 <= src.len() {
                out[to..to + 4].copy_from_slice(&src[from..from + 4]);
            }
        }
    }
    out
}

#[cfg(windows)]
fn extract_raw(exe: &str) -> Option<(Vec<u8>, u32, u32)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::Shell::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    let wide: Vec<u16> = std::ffi::OsStr::new(exe)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut shfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let got = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON,
        )
    };
    if got == 0 || shfi.hIcon.is_null() {
        return None;
    }
    let hicon = shfi.hIcon;
    let result = unsafe {
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(hicon, &mut info) == 0 {
            None
        } else {
            let bitmap = info.hbmColor;
            let mask = info.hbmMask;
            let converted = if bitmap.is_null() {
                None
            } else {
                let mut bm: BITMAP = std::mem::zeroed();
                let got_obj = GetObjectW(
                    bitmap,
                    std::mem::size_of::<BITMAP>() as i32,
                    &mut bm as *mut BITMAP as *mut std::ffi::c_void,
                );
                if got_obj == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
                    None
                } else {
                    let w = bm.bmWidth as u32;
                    let h = bm.bmHeight as u32;
                    let dc = CreateCompatibleDC(std::ptr::null_mut());
                    if dc.is_null() {
                        None
                    } else {
                        let mut bmi: BITMAPINFO = std::mem::zeroed();
                        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                        bmi.bmiHeader.biWidth = w as i32;
                        bmi.bmiHeader.biHeight = -(h as i32);
                        bmi.bmiHeader.biPlanes = 1;
                        bmi.bmiHeader.biBitCount = 32;
                        bmi.bmiHeader.biCompression = BI_RGB;
                        let mut pixels = vec![0u8; (w * h * 4) as usize];
                        let lines = GetDIBits(
                            dc,
                            bitmap,
                            0,
                            h,
                            pixels.as_mut_ptr() as *mut std::ffi::c_void,
                            &mut bmi,
                            DIB_RGB_COLORS,
                        );
                        DeleteDC(dc);
                        if lines == 0 {
                            None
                        } else {
                            // GDI отдаёт BGRA; старые значки приходят с нулевой альфой — чиним в непрозрачную.
                            let mut any_alpha = false;
                            for px in pixels.chunks_exact_mut(4) {
                                px.swap(0, 2);
                                if px[3] != 0 {
                                    any_alpha = true;
                                }
                            }
                            if !any_alpha {
                                for px in pixels.chunks_exact_mut(4) {
                                    px[3] = 255;
                                }
                            }
                            Some((pixels, w, h))
                        }
                    }
                }
            };
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !mask.is_null() {
                DeleteObject(mask);
            }
            converted
        }
    };
    unsafe {
        DestroyIcon(hicon);
    }
    result
}

#[cfg(not(windows))]
fn extract_raw(_exe: &str) -> Option<(Vec<u8>, u32, u32)> {
    None
}

/// Кэш текстур одного запуска окна по нормализованному exe: повторное извлечение
/// не происходит, неудача кэшируется как `None` (нейтральный знак).
#[derive(Default)]
pub(crate) struct IconCache {
    map: HashMap<String, Option<egui::TextureHandle>>,
}

impl IconCache {
    pub(crate) fn texture_for(
        &mut self,
        ctx: &egui::Context,
        exe: &str,
    ) -> Option<egui::TextureHandle> {
        let key = normalize_exe(exe);
        if let Some(cached) = self.map.get(&key) {
            return cached.clone();
        }
        let texture = extract_icon_rgba(exe).map(|rgba| {
            let pixels: Vec<egui::Color32> = rgba
                .chunks_exact(4)
                .map(|px| egui::Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]))
                .collect();
            let image = egui::ColorImage::new([32, 32], pixels);
            ctx.load_texture(
                format!("browser-icon-{key}"),
                image,
                egui::TextureOptions::default(),
            )
        });
        self.map.insert(key, texture.clone());
        texture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_to_32x32_nearest() {
        let src = vec![255, 0, 0, 255, 0, 255, 0, 255]; // 2x1
        let out = resize_nearest_rgba(&src, 2, 1);
        assert_eq!(out.len(), 32 * 32 * 4);
        assert_eq!(&out[0..4], &[255, 0, 0, 255]);
        let last = ((31 * 32 + 31) * 4) as usize;
        assert_eq!(&out[last..last + 4], &[0, 255, 0, 255]);
    }

    #[cfg(windows)]
    #[test]
    fn extracts_real_icon_from_system_exe() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let exe = format!(r"{}\explorer.exe", root);
        let rgba = extract_icon_rgba(&exe).expect("explorer.exe должен иметь значок");
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert!(
            rgba.chunks_exact(4).any(|px| px[3] == 255),
            "хотя бы часть пикселей непрозрачна"
        );
    }

    #[cfg(windows)]
    #[test]
    fn missing_path_has_no_icon() {
        assert!(extract_icon_rgba(r"Z:\no-such-dir\missing.exe").is_none());
    }
}
