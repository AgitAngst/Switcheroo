//! Место окна выбора у курсора: чистый расчёт прямоугольника плюс чтение
//! курсора и рабочей области его монитора (Windows). Расчёт — в логических
//! пикселях egui/winit; нативный запрос делит физические координаты Win32
//! на масштаб монитора курсора, чтобы на экранах >100 % точка не уезжала.

/// Рабочая область монитора в логических пикселях: левый верхний угол и размер.
/// Под не-Windows её строит только нативный запрос (там его нет) — чистый
/// расчёт и тесты живы, поэтому `dead_code` на этой платформе не ругается.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkArea {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Отступ окна от точки курсора, чтобы окно не накрывало курсор, логические px.
pub const CURSOR_OFFSET: f32 = 16.0;

fn place_axis(cursor: f32, work_min: f32, work_size: f32, window_size: f32, offset: f32) -> f32 {
    // Окно не помещается в рабочую область целиком — прижать к её углу:
    // диапазон допустимых позиций пуст, иначе `clamp` паникует (min > max).
    if work_size <= 0.0 || window_size >= work_size {
        return work_min;
    }
    let mut pos = cursor + offset;
    if pos + window_size > work_min + work_size {
        // Не влезает справа/снизу от курсора — перекинуть окно на другую
        // сторону точки, отступ наружу сохраняется.
        pos = cursor - offset - window_size;
    }
    pos.clamp(work_min, work_min + work_size - window_size)
}

/// Верхний левый угол окна у курсора: предпочтительно `offset` правее и ниже
/// точки (курсор остаётся снаружи), у правого/нижнего края — отражённое
/// положение, затем прижатие целиком в рабочую область. Оси независимы;
/// монитор с отрицательными координатами — та же арифметика.
pub fn place_near_cursor(
    cursor: (f32, f32),
    work: WorkArea,
    window: (f32, f32),
    offset: f32,
) -> (f32, f32) {
    (
        place_axis(cursor.0, work.x, work.w, window.0, offset),
        place_axis(cursor.1, work.y, work.h, window.1, offset),
    )
}

/// Курсор и рабочая область его монитора: точка — логические пиксели egui.
/// `None` — позиция недоступна (не Windows или сбой Win32), вызывающий
/// показывает окно по центру, как раньше.
#[cfg(windows)]
fn cursor_and_workarea() -> Option<((f32, f32), WorkArea)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
        SetThreadDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        // До создания окна процесс ещё DPI-unaware (манифеста нет, winit
        // ставит PMv2 только в EventLoop): без временного контекста Win32
        // вернёт виртуализованные координаты, не физические. Контекст
        // возвращаем прежний — winit настраивает свой сам.
        let prev = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut point = POINT::default();
        let result = if GetCursorPos(&mut point) == 0 {
            None
        } else {
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                None
            } else {
                let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
                let scale = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
                    == 0
                    && dpi_x > 0
                {
                    dpi_x as f32 / 96.0
                } else {
                    1.0
                };
                let work = info.rcWork;
                Some((
                    (point.x as f32 / scale, point.y as f32 / scale),
                    WorkArea {
                        x: work.left as f32 / scale,
                        y: work.top as f32 / scale,
                        w: (work.right - work.left) as f32 / scale,
                        h: (work.bottom - work.top) as f32 / scale,
                    },
                ))
            }
        };
        SetThreadDpiAwarenessContext(prev);
        result
    }
}

/// Курсор вне Windows не спрашиваем: всегда `None` (окно по центру).
#[cfg(not(windows))]
fn cursor_and_workarea() -> Option<((f32, f32), WorkArea)> {
    None
}

/// Место окна выбора размером `window` у текущего курсора, логические px.
/// `None` — курсор недоступен: окно по центру (прежнее поведение).
pub fn picker_position(window_w: f32, window_h: f32) -> Option<[f32; 2]> {
    let (cursor, work) = cursor_and_workarea()?;
    let (x, y) = place_near_cursor(cursor, work, (window_w, window_h), CURSOR_OFFSET);
    Some([x, y])
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: WorkArea = WorkArea {
        x: 0.0,
        y: 0.0,
        w: 1920.0,
        h: 1040.0,
    };
    const WIN: (f32, f32) = (440.0, 376.0);

    fn place(cursor: (f32, f32)) -> (f32, f32) {
        place_near_cursor(cursor, WORK, WIN, CURSOR_OFFSET)
    }

    /// Точка курсора снаружи окна (окно не накрывает курсор) при помещающемся окне.
    fn assert_cursor_outside(cursor: (f32, f32), pos: (f32, f32)) {
        let (x, y) = pos;
        assert!(
            cursor.0 < x || cursor.0 >= x + WIN.0 || cursor.1 < y || cursor.1 >= y + WIN.1,
            "курсор {cursor:?} накрыт окном в {pos:?}"
        );
    }

    #[test]
    fn centre_screen_cursor_places_down_right() {
        let pos = place((960.0, 520.0));
        assert_eq!(pos, (976.0, 536.0));
        assert_cursor_outside((960.0, 520.0), pos);
    }

    #[test]
    fn corner_cursors_flip_inside_work_area() {
        // Левый верхний: окно правее-ниже точки, как есть.
        let pos = place((0.0, 0.0));
        assert_eq!(pos, (16.0, 16.0));
        assert_cursor_outside((0.0, 0.0), pos);
        // Правый верхний: окно отражено по горизонтали.
        let pos = place((1919.0, 0.0));
        assert_eq!(pos, (1463.0, 16.0));
        assert_cursor_outside((1919.0, 0.0), pos);
        // Левый нижний: окно отражено по вертикали.
        let pos = place((0.0, 1039.0));
        assert_eq!(pos, (16.0, 647.0));
        assert_cursor_outside((0.0, 1039.0), pos);
        // Правый нижний: отражено в обе стороны.
        let pos = place((1919.0, 1039.0));
        assert_eq!(pos, (1463.0, 647.0));
        assert_cursor_outside((1919.0, 1039.0), pos);
    }

    #[test]
    fn cursor_over_taskbar_is_clamped_into_work_area() {
        // Точка ниже рабочей области (1040..1080 — панель задач).
        let pos = place((960.0, 1060.0));
        assert_eq!(pos, (976.0, 664.0));
        assert!(pos.1 + WIN.1 <= WORK.h);
    }

    #[test]
    fn oversized_window_pins_to_work_area_origin() {
        let small = WorkArea {
            x: 0.0,
            y: 0.0,
            w: 300.0,
            h: 200.0,
        };
        assert_eq!(
            place_near_cursor((150.0, 100.0), small, WIN, CURSOR_OFFSET),
            (0.0, 0.0)
        );
        // Шире рабочей области только по ширине: ось Y считается как обычно.
        let narrow = WorkArea {
            x: 100.0,
            y: 0.0,
            w: 300.0,
            h: 1040.0,
        };
        assert_eq!(
            place_near_cursor((200.0, 100.0), narrow, WIN, CURSOR_OFFSET),
            (100.0, 116.0)
        );
    }

    #[test]
    fn negative_coordinate_monitor_uses_same_math() {
        let left = WorkArea {
            x: -1920.0,
            y: 0.0,
            w: 1920.0,
            h: 1040.0,
        };
        // Середина левого монитора и его правый нижний угол (стык с основным).
        assert_eq!(
            place_near_cursor((-960.0, 520.0), left, WIN, CURSOR_OFFSET),
            (-944.0, 536.0)
        );
        let pos = place_near_cursor((-1.0, 1039.0), left, WIN, CURSOR_OFFSET);
        assert_eq!(pos, (-457.0, 647.0));
        assert_cursor_outside((-1.0, 1039.0), pos);
    }

    #[test]
    fn window_exactly_work_size_pins_to_origin() {
        let exact = WorkArea {
            x: 10.0,
            y: 20.0,
            w: 440.0,
            h: 376.0,
        };
        assert_eq!(
            place_near_cursor((100.0, 100.0), exact, WIN, CURSOR_OFFSET),
            (10.0, 20.0)
        );
    }
}
