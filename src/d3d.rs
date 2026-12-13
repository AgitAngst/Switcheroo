#![cfg(windows)]
//! Windows-адаптер общего окна поверх `anvil_d3d` вместо `eframe::run_native`.
//!
//! Контракт для приложений: [`Options`] — значения как у исходного
//! `egui::ViewportBuilder` (размер/граница — точки создания окна, позиция —
//! логическая (`egui::Pos2`), снимковые окна — за экраном); [`Window`] хранит
//! приложение и дёргает размер/границы/topmost напрямую, а `Close` и
//! `Screenshot` по-прежнему уходят через `egui` (`ViewportCommand`), потому
//! что их обрабатывает сам цикл `anvil_d3d`.
//!
//! Живучесть и реентерабельность:
//! - всё рабочее состояние окна живёт в [`Shared`] за `Arc` и состоит только
//!   из атомиков. `Mutex`/`RefCell` здесь нельзя: `SetWindowPos` и
//!   `SendMessageW(WM_SETICON)` синхронно заходят в назначенный подкласс окна
//!   (`WM_GETMINMAXINFO` и др.) на том же потоке — заблокированное или занятое
//!   состояние процедурой окна не прочитать, а второй `borrow` запаникует;
//! - указатель на `Shared` передаётся подклассу как `dwRefData` и живёт, пока
//!   живёт окно: `Arc` держат [`Window`] приложения и обёртка содержимого,
//!   которую цикл `anvil_d3d` отпускает только после уничтожения окна
//!   (поле окна оболочки цикла старше поля содержимого). В `WM_NCDESTROY`
//!   процедура обнуляет HWND в состоянии и уничтожает значок ровно один раз
//!   (обменом атомика); поздние вызовы [`Window`] после этого — no-op;
//! - границы при перетаскивании решает `WM_GETMINMAXINFO`: процедура окна
//!   дочитывает значения из атомиков и пересчитывает внешнюю рамку под
//!   текущий DPI окна, поэтому смена монитора в полёте не ломает пределы.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
    EnumDisplayMonitors, GetDC, GetMenu, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, ReleaseDC,
};
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor,
    GetDpiForWindow, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SUBCLASSPROC, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, GetWindowRect,
    HICON, HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG, ICON_SMALL, ICONINFO, IsWindow, MINMAXINFO,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetWindowPos,
    WM_GETMINMAXINFO, WM_NCDESTROY, WM_SETICON,
};

/// Параметры окна; значения — как у исходного `ViewportBuilder`.
pub(crate) struct Options {
    pub(crate) title: String,
    pub(crate) size: egui::Vec2,
    pub(crate) min: Option<egui::Vec2>,
    pub(crate) max: Option<egui::Vec2>,
    pub(crate) position: Option<egui::Pos2>,
    pub(crate) centered: bool,
    pub(crate) resizable: bool,
    pub(crate) screenshot: bool,
    pub(crate) icon: Option<egui::IconData>,
}

/// Идентификатор подкласса этого модуля (один на окно, окно одно на запуск).
const SUBCLASS_ID: usize = 0x5357_4943;

fn sanitize_axis(v: f32) -> Option<f32> {
    (v.is_finite() && v > 0.0).then_some(v)
}

fn sanitize_factor(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 1.0 }
}

/// Логическая величина в физические пиксели: неконечная/отрицательная — ноль,
/// масштаб — санитарный у вызывающего.
fn logical_px(v: f32, scale: f32) -> i32 {
    let v = if v.is_finite() && v > 0.0 { v } else { 0.0 };
    let scale = sanitize_factor(scale);
    (v * scale).round().clamp(0.0, i32::MAX as f32) as i32
}

fn dpi_for_window(hwnd: HWND) -> u32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 96 } else { dpi }
}

/// `pixels_per_point` из вызова приложения; мусор — масштаб окна по DPI.
fn sanitize_ppp(ppp: f32, hwnd: HWND) -> f32 {
    if ppp.is_finite() && ppp > 0.0 {
        ppp
    } else {
        dpi_for_window(hwnd) as f32 / 96.0
    }
}

/// Внешний размер окна по внутреннему клиентскому при данном DPI: рамка
/// считается системной функцией под настоящий стиль окна, а не константами.
fn outer_size(hwnd: HWND, client_w: i32, client_h: i32, dpi: u32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: client_w,
        bottom: client_h,
    };
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    let menu = unsafe { GetMenu(hwnd) };
    let ok = unsafe { AdjustWindowRectExForDpi(&mut rect, style, !menu.is_null(), ex_style, dpi) };
    if ok == 0 {
        (client_w, client_h)
    } else {
        (rect.right - rect.left, rect.bottom - rect.top)
    }
}

/// Состояние окна за `Arc`: только атомики (см. шапку модуля). Логические
/// границы хранятся в точках той фазы, откуда пришли (`Options` — точки
/// создания с зумом 1.0, рантайм-вызовы — базовые точки), а рядом лежит
/// множитель зума: физический предел = логика × зум × native текущего окна.
struct Shared {
    hwnd: AtomicIsize,
    icon: AtomicIsize,
    min: [AtomicU32; 2],
    max: [AtomicU32; 2],
    zoom: AtomicU32,
    has_min: [AtomicBool; 2],
    has_max: [AtomicBool; 2],
}

impl Shared {
    fn new_initial(min: Option<egui::Vec2>, max: Option<egui::Vec2>) -> Self {
        let shared = Self {
            hwnd: AtomicIsize::new(0),
            icon: AtomicIsize::new(0),
            min: [AtomicU32::new(0), AtomicU32::new(0)],
            max: [AtomicU32::new(0), AtomicU32::new(0)],
            zoom: AtomicU32::new(1.0f32.to_bits()),
            has_min: [AtomicBool::new(false), AtomicBool::new(false)],
            has_max: [AtomicBool::new(false), AtomicBool::new(false)],
        };
        // Границы `Options` — точки создания окна, зум на создании ещё 1.0.
        shared.store_limits(min, max, 1.0);
        shared
    }

    fn store_limits(&self, min: Option<egui::Vec2>, max: Option<egui::Vec2>, zoom: f32) {
        let mut lo = [
            min.and_then(|v| sanitize_axis(v.x)),
            min.and_then(|v| sanitize_axis(v.y)),
        ];
        let hi = [
            max.and_then(|v| sanitize_axis(v.x)),
            max.and_then(|v| sanitize_axis(v.y)),
        ];
        for axis in 0..2 {
            // Минимум не шире максимума: иначе системный кламп выше не сойдётся.
            if let (Some(&lo_v), Some(&hi_v)) = (lo[axis].as_ref(), hi[axis].as_ref())
                && lo_v > hi_v
            {
                lo[axis] = Some(hi_v);
            }
        }
        for axis in 0..2 {
            self.min[axis].store(lo[axis].unwrap_or(0.0).to_bits(), Ordering::SeqCst);
            self.has_min[axis].store(lo[axis].is_some(), Ordering::SeqCst);
            self.max[axis].store(hi[axis].unwrap_or(0.0).to_bits(), Ordering::SeqCst);
            self.has_max[axis].store(hi[axis].is_some(), Ordering::SeqCst);
        }
        self.zoom
            .store(sanitize_factor(zoom).to_bits(), Ordering::SeqCst);
    }

    fn zoom(&self) -> f32 {
        sanitize_factor(f32::from_bits(self.zoom.load(Ordering::SeqCst)))
    }

    fn handle(&self) -> Option<HWND> {
        let value = self.hwnd.load(Ordering::SeqCst);
        if value == 0 {
            return None;
        }
        let hwnd = value as HWND;
        if unsafe { IsWindow(hwnd) } == 0 {
            None
        } else {
            Some(hwnd)
        }
    }

    /// Клиентские физические пределы по осям из сохранённой логики и её зума
    /// под текущий DPI окна; `None` по оси — предела нет.
    fn client_limits(&self, hwnd: HWND) -> ([Option<i32>; 2], [Option<i32>; 2]) {
        let scale = self.zoom() * dpi_for_window(hwnd) as f32 / 96.0;
        let pick = |values: &[AtomicU32; 2], has: &[AtomicBool; 2]| {
            [
                has[0]
                    .load(Ordering::SeqCst)
                    .then(|| logical_px(f32::from_bits(values[0].load(Ordering::SeqCst)), scale)),
                has[1]
                    .load(Ordering::SeqCst)
                    .then(|| logical_px(f32::from_bits(values[1].load(Ordering::SeqCst)), scale)),
            ]
        };
        (
            pick(&self.min, &self.has_min),
            pick(&self.max, &self.has_max),
        )
    }

    /// Заполнить `MINMAXINFO` из атомиков: вызывается процедурой окна на
    /// `WM_GETMINMAXINFO`, поэтому только чтение атомиков и чистые Win32
    /// запросы без отправки сообщений этому окну.
    fn apply_minmax(&self, hwnd: HWND, info: &mut MINMAXINFO) {
        let dpi = dpi_for_window(hwnd);
        let (mins, maxs) = self.client_limits(hwnd);
        let outer = |client: [Option<i32>; 2]| {
            outer_size(hwnd, client[0].unwrap_or(0), client[1].unwrap_or(0), dpi)
        };
        let (min_w, min_h) = outer(mins);
        let (max_w, max_h) = outer(maxs);
        let clamp_pair = |lo: i32, hi: i32| if lo > hi { hi } else { lo };
        if mins[0].is_some() {
            info.ptMinTrackSize.x = if maxs[0].is_some() {
                clamp_pair(min_w, max_w)
            } else {
                min_w
            };
        }
        if mins[1].is_some() {
            info.ptMinTrackSize.y = if maxs[1].is_some() {
                clamp_pair(min_h, max_h)
            } else {
                min_h
            };
        }
        if maxs[0].is_some() {
            info.ptMaxTrackSize.x = max_w;
        }
        if maxs[1].is_some() {
            info.ptMaxTrackSize.y = max_h;
        }
    }

    fn install_icon(&self, hwnd: HWND, icon: &egui::IconData) {
        let Some(hicon) = create_hicon(icon) else {
            return;
        };
        let old = self.icon.swap(hicon as isize, Ordering::SeqCst);
        unsafe {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, hicon as LPARAM);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, hicon as LPARAM);
        }
        if old != 0 {
            unsafe {
                DestroyIcon(old as HICON);
            }
        }
    }

    fn destroy_icon(&self) {
        let old = self.icon.swap(0, Ordering::SeqCst);
        if old != 0 {
            unsafe {
                DestroyIcon(old as HICON);
            }
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // Страховка на случай порядка отпускания обёртки: в норме значок уже
        // уничтожен в `WM_NCDESTROY`, и обмен атомика даёт ноль.
        self.destroy_icon();
    }
}

/// Ручка окна для приложения. Не `Clone`: один владелец — состояние;
/// методы безопасны после уничтожения окна (no-op через проверку HWND).
pub(crate) struct Window {
    shared: Arc<Shared>,
}

impl Window {
    /// Внутренний клиентский размер в базовых точках; `pixels_per_point` —
    /// текущий egui-масштаб (зум × native), физика — произведение.
    pub(crate) fn set_inner_size(&self, size: egui::Vec2, pixels_per_point: f32) {
        let Some(hwnd) = self.shared.handle() else {
            return;
        };
        let ppp = sanitize_ppp(pixels_per_point, hwnd);
        let mut w = logical_px(size.x, ppp);
        let mut h = logical_px(size.y, ppp);
        let (mins, maxs) = self.shared.client_limits(hwnd);
        if let Some(lo) = mins[0] {
            w = w.max(lo);
        }
        if let Some(hi) = maxs[0] {
            w = w.min(hi);
        }
        if let Some(lo) = mins[1] {
            h = h.max(lo);
        }
        if let Some(hi) = maxs[1] {
            h = h.min(hi);
        }
        let dpi = dpi_for_window(hwnd);
        let (outer_w, outer_h) = outer_size(hwnd, w, h, dpi);
        let mut rect = RECT::default();
        let (x, y) = if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
            (rect.left, rect.top)
        } else {
            (0, 0)
        };
        unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                outer_w,
                outer_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// Границы внутреннего размера в базовых точках при текущем масштабе egui.
    /// Действуют на перетаскивание (`WM_GETMINMAXINFO`) и клампят следующий
    /// [`Window::set_inner_size`]; сам по себе размер окна не меняет — как
    /// прежние рантайм-команды `Min/MaxInnerSize` рядом с явным `InnerSize`.
    pub(crate) fn set_limits(&self, min: egui::Vec2, max: egui::Vec2, pixels_per_point: f32) {
        let zoom = match self.shared.handle() {
            Some(hwnd) => {
                sanitize_ppp(pixels_per_point, hwnd) / (dpi_for_window(hwnd) as f32 / 96.0)
            }
            None => sanitize_factor(pixels_per_point),
        };
        self.shared.store_limits(Some(min), Some(max), zoom);
    }

    /// Поверх всех окон и обратно (`SWP_NOMOVE | SWP_NOSIZE` — только порядок).
    pub(crate) fn set_topmost(&self, value: bool) {
        let Some(hwnd) = self.shared.handle() else {
            return;
        };
        let after = if value { HWND_TOPMOST } else { HWND_NOTOPMOST };
        unsafe {
            SetWindowPos(
                hwnd,
                after,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
}

/// Подкласс окна: только `WM_GETMINMAXINFO` (пределы перетаскивания) и
/// очистка в `WM_NCDESTROY`. Остальное — дальше по цепочке `DefSubclassProc`.
unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        let result = DefSubclassProc(hwnd, msg, wparam, lparam);
        if data == 0 {
            return result;
        }
        // SAFETY: `data` — `Arc<Shared>` из `run()`; дуга держится обёрткой
        // содержимого и `Window` приложения дольше жизни окна (шапка модуля).
        let shared = &*(data as *const Shared);
        match msg {
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam as *mut MINMAXINFO);
                shared.apply_minmax(hwnd, info);
            }
            WM_NCDESTROY => {
                shared.hwnd.store(0, Ordering::SeqCst);
                shared.destroy_icon();
            }
            _ => {}
        }
        result
    }
}

fn install_subclass(hwnd: HWND, shared: &Shared) -> bool {
    let proc: SUBCLASSPROC = Some(subclass_proc);
    unsafe { SetWindowSubclass(hwnd, proc, SUBCLASS_ID, shared as *const Shared as usize) != 0 }
}

/// `HICON` из RGBA `IconData`: цветной 32-битный DIB сверху вниз плюс
/// монохромная маска снизу вверх; длинная сторона режется до 256 ближайшим
/// соседом. Нули при создании/копировании — `None`, значок необязателен.
fn create_hicon(icon: &egui::IconData) -> Option<HICON> {
    let (w, h) = (icon.width, icon.height);
    if w == 0 || h == 0 {
        return None;
    }
    let count = (w as usize).checked_mul(h as usize)?;
    if icon.rgba.len() < count.checked_mul(4)? {
        return None;
    }
    let (tw, th) = if w > 256 || h > 256 {
        let scale = 256.0 / w.max(h) as f32;
        (
            ((w as f32 * scale) as u32).max(1),
            ((h as f32 * scale) as u32).max(1),
        )
    } else {
        (w, h)
    };
    let sample = |x: u32, y: u32| -> [u8; 4] {
        let sx = (u64::from(x) * u64::from(w) / u64::from(tw)) as usize;
        let sy = (u64::from(y) * u64::from(h) / u64::from(th)) as usize;
        let i = (sy * w as usize + sx) * 4;
        [
            icon.rgba[i],
            icon.rgba[i + 1],
            icon.rgba[i + 2],
            icon.rgba[i + 3],
        ]
    };
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let dib = |width: i32, height: i32, bits: u16| {
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = width;
            bmi.bmiHeader.biHeight = height;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = bits;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits_ptr,
                std::ptr::null_mut(),
                0,
            );
            (bitmap, bits_ptr)
        };
        // Цвет: DIB RGBA -> BGRA; полностью нулевая альфа чинится в непрозрачную
        // (как у извлечения значков exe в `exe_icons`), иначе значка не видно.
        let (color, color_bits) = dib(tw as i32, -(th as i32), 32);
        if color.is_null() || color_bits.is_null() {
            if !color.is_null() {
                DeleteObject(color);
            }
            ReleaseDC(std::ptr::null_mut(), dc);
            return None;
        }
        let color_dst =
            std::slice::from_raw_parts_mut(color_bits as *mut u8, (tw * th * 4) as usize);
        let mut any_alpha = false;
        for y in 0..th {
            for x in 0..tw {
                let [r, g, b, a] = sample(x, y);
                any_alpha |= a != 0;
                let i = ((y * tw + x) * 4) as usize;
                color_dst[i] = b;
                color_dst[i + 1] = g;
                color_dst[i + 2] = r;
                color_dst[i + 3] = a;
            }
        }
        if !any_alpha {
            for px in color_dst.chunks_mut(4) {
                px[3] = 255;
            }
        }
        // Маска: 1 бит на пиксель, строки снизу вверх (положительная высота);
        // прозрачно — альфа ниже порога, но не при сплошном нуле выше.
        let row_bytes = (((tw + 31) / 32) * 4) as usize;
        let (mask, mask_bits) = dib(tw as i32, th as i32, 1);
        ReleaseDC(std::ptr::null_mut(), dc);
        if mask.is_null() || mask_bits.is_null() {
            if !mask.is_null() {
                DeleteObject(mask);
            }
            DeleteObject(color);
            return None;
        }
        let mask_dst =
            std::slice::from_raw_parts_mut(mask_bits as *mut u8, row_bytes * th as usize);
        for y in 0..th {
            let src_y = th - 1 - y;
            for x in 0..tw {
                if any_alpha && sample(x, src_y)[3] < 128 {
                    mask_dst[(y as usize) * row_bytes + (x / 8) as usize] |= 1u8 << (7 - (x % 8));
                }
            }
        }
        let mut info: ICONINFO = std::mem::zeroed();
        info.fIcon = 1;
        info.hbmColor = color;
        info.hbmMask = mask;
        let hicon = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        if hicon.is_null() { None } else { Some(hicon) }
    }
}

/// Монитор с его физическим прямоугольником и DPI (для перевода логической
/// позиции в физические пиксели до создания окна).
struct MonitorRect {
    rect: RECT,
    dpi: u32,
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _dc: HDC,
    _clip: *mut RECT,
    data: LPARAM,
) -> i32 {
    unsafe {
        let areas = &mut *(data as *mut Vec<MonitorRect>);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return 1;
        }
        let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
        let dpi = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0
            && dpi_x > 0
        {
            dpi_x
        } else {
            96
        };
        areas.push(MonitorRect {
            // Весь монитор, не только рабочая область: логическая точка на
            // полосе панели задач всё равно принадлежит этому монитору.
            rect: info.rcMonitor,
            dpi,
        });
        1
    }
}

/// Логическая внешняя позиция -> физические пиксели монитора, чей логический
/// прямоугольник (физика / его масштаб) содержит точку; нет такого —
/// масштаб основного монитора. До создания окна процесс ещё может быть без
/// PMv2, поэтому запросы идут под временным контекстом, как в `cursor_placement`.
fn physical_position(position: egui::Pos2) -> [i32; 2] {
    let mut monitors: Vec<MonitorRect> = Vec::new();
    let mut primary_dpi = 96u32;
    unsafe {
        let prev = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect_monitor),
            &mut monitors as *mut Vec<MonitorRect> as LPARAM,
        );
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
        if GetDpiForMonitor(primary, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0 && dpi_x > 0 {
            primary_dpi = dpi_x;
        }
        SetThreadDpiAwarenessContext(prev);
    }
    let scale_of = |dpi: u32| (if dpi == 0 { 96 } else { dpi }) as f32 / 96.0;
    let scale = monitors
        .iter()
        .find(|m| {
            let s = scale_of(m.dpi);
            let (left, top) = (m.rect.left as f32 / s, m.rect.top as f32 / s);
            let (right, bottom) = (m.rect.right as f32 / s, m.rect.bottom as f32 / s);
            position.x >= left && position.x < right && position.y >= top && position.y < bottom
        })
        .map_or_else(|| scale_of(primary_dpi), |m| scale_of(m.dpi));
    [logical_px(position.x, scale), logical_px(position.y, scale)]
}

/// Центр внешнего окна в рабочей области основного монитора. Вызывается на
/// созданном, ещё скрытом окне: рамка считается по его настоящему стилю/DPI.
fn center_window(hwnd: HWND, size: egui::Vec2) {
    let dpi = dpi_for_window(hwnd);
    let native = dpi as f32 / 96.0;
    let (outer_w, outer_h) = outer_size(
        hwnd,
        logical_px(size.x, native),
        logical_px(size.y, native),
        dpi,
    );
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return;
    }
    let work = info.rcWork;
    let x = work.left + ((work.right - work.left - outer_w).max(0) / 2);
    let y = work.top + ((work.bottom - work.top - outer_h).max(0) / 2);
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            outer_w,
            outer_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Обёртка содержимого приложения: делегирует всё в `inner`, а `Arc<Shared>`
/// держит до конца цикла — подкласс окна читает его по `dwRefData`.
struct AdapterContent {
    inner: Box<dyn anvil_d3d::Content>,
    _shared: Arc<Shared>,
}

impl anvil_d3d::Content for AdapterContent {
    fn ui(&mut self, ui: &mut egui::Ui) {
        self.inner.ui(ui);
    }

    fn clear(&self, ctx: &egui::Context) -> egui::Color32 {
        self.inner.clear(ctx)
    }

    fn after_present(&mut self) {
        self.inner.after_present();
    }

    fn close_requested(&mut self) -> bool {
        self.inner.close_requested()
    }

    fn window_event(&mut self, event: &anvil_d3d::WindowEvent) {
        self.inner.window_event(event);
    }
}

/// Открыть окно по [`Options`] и крутить цикл `anvil_d3d` до закрытия.
///
/// Снимки (`screenshot`) — за экранами без кнопки на панели задач и без
/// фокуса, как снимковые окна прежнего запуска. Явная позиция старше
/// центрирования; центрирование без позиции ставит окно по центру рабочей
/// области основного монитора уже на созданном HWND.
pub(crate) fn run(
    options: Options,
    make: impl FnOnce(&egui::Context, Window) -> Box<dyn anvil_d3d::Content> + 'static,
) -> Result<(), String> {
    let shared = Arc::new(Shared::new_initial(options.min, options.max));
    let size = egui::Vec2::new(
        sanitize_axis(options.size.x).unwrap_or(1.0),
        sanitize_axis(options.size.y).unwrap_or(1.0),
    );
    let centered = options.centered && options.position.is_none() && !options.screenshot;
    let position = if options.screenshot {
        Some([-32000, -32000])
    } else if centered {
        None // ставит `center_window` на созданном окне, по его рамке/DPI
    } else {
        options.position.map(physical_position)
    };
    let config = anvil_d3d::Config {
        title: options.title,
        size: [size.x, size.y],
        position,
        decorations: true,
        resizable: options.resizable,
        always_on_top: false,
        skip_taskbar: options.screenshot,
        active: !options.screenshot,
    };
    let shared_for_make = shared.clone();
    let icon = options.icon;
    let builder_size = options.size;
    let make_box: anvil_d3d::Make = Box::new(move |ctx, hwnd_value| {
        let shared = shared_for_make;
        shared.hwnd.store(hwnd_value, Ordering::SeqCst);
        let hwnd = hwnd_value as HWND;
        if !install_subclass(hwnd, &shared) {
            eprintln!("switcheroo: window subclass failed, drag limits are off");
        }
        if let Some(icon) = &icon {
            shared.install_icon(hwnd, icon);
        }
        if centered {
            center_window(hwnd, builder_size);
        }
        let content = make(
            ctx,
            Window {
                shared: shared.clone(),
            },
        );
        Ok(Box::new(AdapterContent {
            inner: content,
            _shared: shared,
        }) as Box<dyn anvil_d3d::Content>)
    });
    anvil_d3d::run(config, make_box)
}
