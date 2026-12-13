//! Место окна выбора у курсора: чистый расчёт прямоугольника плюс чтение
//! курсора и рабочей области его монитора (Windows). Расчёт — в логических
//! пикселях egui/winit; нативный запрос делит физические координаты Win32
//! на масштаб монитора курсора, чтобы на экранах >100 % точка не уезжала.
//!
//! Единицы и зум (фикс J1): позиция окна задаётся в точках создания окна —
//! до того, как конструктор приложения ставит `set_zoom_factor`, бэкенд
//! умножает размер и позицию на фактор 1.0 × native scale монитора. Окно при
//! этом создаётся выросшим (`accent::builder_size`: база × зум), и последующая
//! установка зума окно не двигает — финальный прямоугольник в точках создания:
//! позиция … позиция + база × зум. Поэтому кламп/отражение считают именно
//! выросший размер (`window × zoom`); при зуме 1.0 расчёт прежний побайтно.
//!
//! Режимы положения окна выбора (`PickerPosition`): у курсора — этот файл
//! как раньше; по центру экрана — центр внешнего окна в рабочей области
//! монитора курсора (`place_centered`: выросший внутренний прямоугольник
//! плюс нативная рамка монитора по его DPI); последнее положение —
//! фактическая внешняя позиция хранится в физических px виртуального
//! экрана (не зависит от DPI/зума между запусками), восстанавливается
//! прижатием внешнего прямоугольника целиком в рабочую область
//! сохранённого монитора (`restore_physical`); монитор отключён или
//! сохранения нет — тот же центр внешнего окна у курсора.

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

fn sanitized_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    }
}

/// Прижатие позиции в рабочую область по одной оси: окно не помещается
/// целиком — угол области (диапазон пуст, иначе `clamp` паникует).
fn clamp_axis(pos: f32, work_min: f32, work_size: f32, window_size: f32) -> f32 {
    if work_size <= 0.0 || window_size >= work_size {
        return work_min;
    }
    pos.clamp(work_min, work_min + work_size - window_size)
}

/// Прижать внешнее окно в рабочую область по обеим осям: размер не
/// меняется, левый верхний угол сдвигается только на вылезающую часть —
/// рост у нижнего/правого края поднимает окно вверх/влево, а не выносит его
/// за край. Окно больше области — её начало (как `clamp_axis`).
pub fn fit_outer(work: WorkArea, outer_top: (f32, f32), outer: (f32, f32)) -> (f32, f32) {
    (
        clamp_axis(outer_top.0, work.x, work.w, outer.0),
        clamp_axis(outer_top.1, work.y, work.h, outer.1),
    )
}

/// Наименьшая полезная высота контента (базовые точки): ниже не режем даже на
/// крошечной работе — список прокручивается, а футер с действиями остаётся.
pub const MIN_FIT_INNER_H: f32 = 180.0;

/// Потолок высоты контента (базовые точки) на мониторе: выросшее на зум окно
/// (`height × zoom`) плюс полная нативная рамка `frame` (точки создания окна)
/// целиком помещается в рабочую область `work` (те же точки). Работа
/// неизвестна или пуста — `None`: потолка нет, действует прежний предел окна
/// выбора (`MAX_WINDOW_H` в picker).
pub fn height_cap(work: WorkArea, frame: (f32, f32), zoom: f32) -> Option<f32> {
    if !work.h.is_finite() || work.h <= 0.0 {
        return None;
    }
    let frame = sanitized_frame(frame);
    let zoom = sanitized_zoom(zoom);
    Some(((work.h - frame.1) / zoom).max(MIN_FIT_INNER_H))
}

fn place_axis(cursor: f32, work_min: f32, work_size: f32, window_size: f32, offset: f32) -> f32 {
    let mut pos = cursor + offset;
    if window_size < work_size && pos + window_size > work_min + work_size {
        // Не влезает справа/снизу от курсора — перекинуть окно на другую
        // сторону точки, отступ наружу сохраняется.
        pos = cursor - offset - window_size;
    }
    clamp_axis(pos, work_min, work_size, window_size)
}

/// Верхний левый угол окна у курсора: предпочтительно `offset` правее и ниже
/// точки (курсор остаётся снаружи), у правого/нижнего края — отражённое
/// положение, затем прижатие целиком в рабочую область. Оси независимы;
/// монитор с отрицательными координатами — та же арифметика.
///
/// `window` — базовые точки (ширина по плотности × высота), `zoom` —
/// фактор зума текста (`accent::zoom_factor`): при создании окно выросло
/// на зум, поэтому отражение и кламп считают `window × zoom`, а не базу —
/// иначе у правого/нижнего края при 125/150% окно уезжало за рабочую
/// область до `(zoom − 1) × размер` (J1). При `zoom = 1.0` результат
/// побайтно прежний. Неположительный/не-конечный зум — как 1.0.
pub fn place_near_cursor(
    cursor: (f32, f32),
    work: WorkArea,
    window: (f32, f32),
    offset: f32,
    zoom: f32,
) -> (f32, f32) {
    let zoom = sanitized_zoom(zoom);
    let grown = (window.0 * zoom, window.1 * zoom);
    (
        place_axis(cursor.0, work.x, work.w, grown.0, offset),
        place_axis(cursor.1, work.y, work.h, grown.1, offset),
    )
}

fn center_axis(work_min: f32, work_size: f32, window_size: f32) -> f32 {
    if work_size <= 0.0 || window_size >= work_size {
        return work_min;
    }
    work_min + (work_size - window_size) / 2.0
}

fn sanitized_frame(frame: (f32, f32)) -> (f32, f32) {
    let axis = |v: f32| if v.is_finite() && v > 0.0 { v } else { 0.0 };
    (axis(frame.0), axis(frame.1))
}

/// Внешний размер окна при создании: выросший внутренний прямоугольник
/// (`window × zoom`) плюс полная нативная рамка `frame` в тех же точках
/// создания окна (горизонталь/вертикаль суммарно; см. `frame_logical_for_dpi`).
fn outer_size(window: (f32, f32), zoom: f32, frame: (f32, f32)) -> (f32, f32) {
    let frame = sanitized_frame(frame);
    (window.0 * zoom + frame.0, window.1 * zoom + frame.1)
}

/// Центр внешнего окна в рабочей области `work`: внешний прямоугольник
/// (выросший внутренний `window × zoom` + нативная рамка `frame` целевого
/// монитора, точки создания окна) ставится по центру области; окно шире
/// области по оси — её начало. Позиция в точках создания — внешний левый
/// верхний угол, поэтому центрируется именно внешний прямоугольник:
/// без рамки центр уезжал на пол-рамки (live-замер +7/+18 логических px
/// при 125%). Неположительный/не-конечный размер окна — начало области
/// (размер всегда из констант picker, это только страховка).
pub fn place_centered(
    work: WorkArea,
    window: (f32, f32),
    zoom: f32,
    frame: (f32, f32),
) -> (f32, f32) {
    if !window.0.is_finite() || !window.1.is_finite() || window.0 <= 0.0 || window.1 <= 0.0 {
        return (work.x, work.y);
    }
    let outer = outer_size(window, sanitized_zoom(zoom), frame);
    (
        center_axis(work.x, work.w, outer.0),
        center_axis(work.y, work.h, outer.1),
    )
}

/// Рабочая область монитора в физических px виртуального экрана плюс его
/// native scale (`dpi/96`): плоскость одна на все мониторы, поэтому
/// сохранённая физическая позиция проверяется на отключённый монитор
/// без смешения логических плоскостей разных DPI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalWorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub scale: f32,
    /// Полная нативная рамка окна этого монитора в точках создания окна
    /// (физические px метрик / `scale`): внешний размер = внутренний
    /// выросший + эта рамка; кламп восстановления считает внешний.
    pub frame: (f32, f32),
}

impl PhysicalWorkArea {
    fn sanitized_scale(&self) -> f32 {
        if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        }
    }

    fn contains_point(&self, saved: [i32; 2]) -> bool {
        saved[0] >= self.left
            && saved[0] < self.right
            && saved[1] >= self.top
            && saved[1] < self.bottom
    }

    /// Рабочая область в точках создания окна этого монитора.
    fn workarea(&self) -> WorkArea {
        let scale = self.sanitized_scale();
        WorkArea {
            x: self.left as f32 / scale,
            y: self.top as f32 / scale,
            w: (self.right - self.left) as f32 / scale,
            h: (self.bottom - self.top) as f32 / scale,
        }
    }

    /// Пересекается ли вытянутый в физические px прямоугольник окна с областью.
    fn intersects(&self, saved: [i32; 2], grown_physical: (f32, f32)) -> bool {
        let x1 = saved[0] as f32;
        let y1 = saved[1] as f32;
        x1 < self.right as f32
            && x1 + grown_physical.0 > self.left as f32
            && y1 < self.bottom as f32
            && y1 + grown_physical.1 > self.top as f32
    }
}

/// Монитор сохранённой позиции: точка окна внутри области, иначе пересечение
/// его внешнего прямоугольника (монитор отключён — `None`).
fn pick_monitor(
    saved: [i32; 2],
    monitors: &[PhysicalWorkArea],
    window: (f32, f32),
    zoom: f32,
) -> Option<&PhysicalWorkArea> {
    let zoom = sanitized_zoom(zoom);
    monitors
        .iter()
        .find(|m| m.contains_point(saved))
        .or_else(|| {
            monitors.iter().find(|m| {
                let s = m.sanitized_scale();
                let outer = outer_size(window, zoom, m.frame);
                m.intersects(saved, (outer.0 * s, outer.1 * s))
            })
        })
}

/// Восстановление последнего положения: `saved` — физические px, `monitors` —
/// рабочие области физических px. Монитор выбирается по точке окна, иначе —
/// по пересечению внешнего прямоугольника окна; нет ни того ни другого
/// (монитор отключён) — `None`. Выбранный монитор переводится в логику
/// создания окна делением на его native scale, внешний прямоугольник
/// (выросший внутренний `window × zoom` + его рамка) прижимается целиком
/// в рабочую область — смена монитора/DPI/зума/плотности между сохранениями
/// не уводит окно за край.
pub fn restore_physical(
    saved: [i32; 2],
    monitors: &[PhysicalWorkArea],
    window: (f32, f32),
    zoom: f32,
) -> Option<(f32, f32)> {
    if !window.0.is_finite() || !window.1.is_finite() || window.0 <= 0.0 || window.1 <= 0.0 {
        return None;
    }
    let zoom = sanitized_zoom(zoom);
    let monitor = pick_monitor(saved, monitors, window, zoom)?;
    let scale = monitor.sanitized_scale();
    let work = monitor.workarea();
    let outer = outer_size(window, zoom, monitor.frame);
    let saved_logical = (saved[0] as f32 / scale, saved[1] as f32 / scale);
    Some((
        clamp_axis(saved_logical.0, work.x, work.w, outer.0),
        clamp_axis(saved_logical.1, work.y, work.h, outer.1),
    ))
}

/// Итог режима «Последнее положение»: сохранённое, восстановленное на живом
/// мониторе, иначе центр внешнего окна в рабочей области монитора курсора
/// (`cursor_work` + его рамка `cursor_frame`, тот же принцип, что режим
/// «По центру экрана»); курсора нет — `None` (окно по центру средствами бэкенда).
pub fn resolve_saved_or_center(
    saved: Option<[i32; 2]>,
    monitors: &[PhysicalWorkArea],
    cursor_work: Option<WorkArea>,
    cursor_frame: (f32, f32),
    window: (f32, f32),
    zoom: f32,
) -> Option<(f32, f32)> {
    saved
        .and_then(|s| restore_physical(s, monitors, window, zoom))
        .or_else(|| cursor_work.map(|work| place_centered(work, window, zoom, cursor_frame)))
}

/// Внешняя позиция окна (логические точки egui) в физические px виртуального
/// экрана: `min × pixels_per_point`, округление до целого. Недоступные
/// значения (не-конечные, неположительный масштаб) — `None`.
pub fn outer_to_physical(min: (f32, f32), pixels_per_point: f32) -> Option<[i32; 2]> {
    if !min.0.is_finite()
        || !min.1.is_finite()
        || !pixels_per_point.is_finite()
        || pixels_per_point <= 0.0
    {
        return None;
    }
    let to_px = |v: f32| {
        (v * pixels_per_point)
            .round()
            .clamp(i32::MIN as f32, i32::MAX as f32) as i32
    };
    Some([to_px(min.0), to_px(min.1)])
}

/// Курсор, рабочая область его монитора и полная нативная рамка окна этого
/// монитора — все в точках создания окна (логических px).
type CursorWork = ((f32, f32), WorkArea, (f32, f32));

/// Полная нативная рамка окна для монитора с заданным DPI в точках создания
/// окна: `GetSystemMetricsForDpi` даёт физические px метрик при этом DPI,
/// деление на native scale переводит их в точки создания. Горизонталь —
/// обе стороны `SM_CXSIZEFRAME + SM_CXPADDEDBORDER`; вертикаль — верх
/// (`SM_CYCAPTION + SM_CYSIZEFRAME + SM_CXPADDEDBORDER`) плюс низ
/// (`SM_CYSIZEFRAME + SM_CXPADDEDBORDER`). Никаких подобранных констант:
/// метрики спрашиваются у системы под DPI целевого монитора.
#[cfg(windows)]
fn frame_logical_for_dpi(dpi: u32, scale: f32) -> (f32, f32) {
    use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYCAPTION, SM_CYSIZEFRAME,
    };
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let metric = |index: i32| unsafe { GetSystemMetricsForDpi(index, dpi) }.max(0) as f32;
    let side_x = metric(SM_CXSIZEFRAME) + metric(SM_CXPADDEDBORDER);
    let side_y = metric(SM_CYSIZEFRAME) + metric(SM_CXPADDEDBORDER);
    let frame_physical = (2.0 * side_x, metric(SM_CYCAPTION) + side_y + side_y);
    (frame_physical.0 / scale, frame_physical.1 / scale)
}

/// Курсор, рабочая область его монитора (точка — логические пиксели egui)
/// и полная нативная рамка окна этого монитора в тех же точках.
/// `None` — позиция недоступна (не Windows или сбой Win32), вызывающий
/// показывает окно по центру, как раньше.
#[cfg(windows)]
fn cursor_and_workarea() -> Option<CursorWork> {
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
                let frame = frame_logical_for_dpi(if dpi_x > 0 { dpi_x } else { 96 }, scale);
                Some((
                    (point.x as f32 / scale, point.y as f32 / scale),
                    WorkArea {
                        x: work.left as f32 / scale,
                        y: work.top as f32 / scale,
                        w: (work.right - work.left) as f32 / scale,
                        h: (work.bottom - work.top) as f32 / scale,
                    },
                    frame,
                ))
            }
        };
        SetThreadDpiAwarenessContext(prev);
        result
    }
}

/// Курсор вне Windows не спрашиваем: всегда `None` (окно по центру).
#[cfg(not(windows))]
fn cursor_and_workarea() -> Option<CursorWork> {
    None
}

/// Режим стартового места окна выбора (`PickerPosition` в config, но без
/// зависимости модуля от config-типа): у курсора, по центру, последнее.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StartPlace {
    Cursor,
    Centered,
    Last(Option<[i32; 2]>),
}

/// Итог расчёта старта: высота контента (базовые точки, уже обрезана
/// потолком монитора), сам потолок (для `max` размера окна) и место в точках
/// создания окна (`None` — монитор/курсор недоступны: центр бэкенда).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickerStart {
    pub height: f32,
    pub cap: f32,
    pub position: Option<[f32; 2]>,
}

/// Стартовые высота и место окна выбора: сначала потолок высоты по рабочей
/// области и рамке монитора, где окно появится (для «последнего положения» —
/// монитор сохранённой точки, иначе монитор курсора), затем место по режиму
/// с уже обрезанной высотой. `ceiling` — прежний предел высоты контента
/// (`MAX_WINDOW_H` picker) на случай, когда потолка монитора нет.
pub fn picker_start(
    window_w: f32,
    window_h: f32,
    zoom: f32,
    ceiling: f32,
    place: StartPlace,
) -> PickerStart {
    let zoom = sanitized_zoom(zoom);
    let monitors = physical_workareas();
    let cursor = cursor_and_workarea();
    let saved = match place {
        StartPlace::Last(saved) => saved,
        _ => None,
    };
    // Потолок — по монитору, на котором окно окажется: сохранённая точка
    // может лежать на втором мониторе с меньшей рабочей областью.
    let target = saved
        .and_then(|s| pick_monitor(s, &monitors, (window_w, window_h), zoom))
        .map(|m| (m.workarea(), m.frame))
        .or_else(|| cursor.map(|(_, work, frame)| (work, frame)));
    let (height, cap) = match target {
        Some((work, frame)) => match height_cap(work, frame, zoom) {
            Some(cap) => (window_h.min(cap), cap.min(ceiling)),
            None => (window_h, ceiling),
        },
        None => (window_h, ceiling),
    };
    let position = match place {
        StartPlace::Last(saved) => resolve_saved_or_center(
            saved,
            &monitors,
            cursor.map(|(_, work, _)| work),
            cursor.map(|(_, _, frame)| frame).unwrap_or((0.0, 0.0)),
            (window_w, height),
            zoom,
        ),
        StartPlace::Cursor => cursor.map(|(pos, work, frame)| {
            let (x, y) = place_near_cursor(pos, work, (window_w, height), CURSOR_OFFSET, zoom);
            // Рамка входит во внешний прямоугольник: прижатие с ней, иначе у
            // нижнего/правого края внешний низ/правый край уходил за работу
            // на высоту рамки (приёмка 13.12.2026).
            fit_outer(work, (x, y), outer_size((window_w, height), zoom, frame))
        }),
        StartPlace::Centered => {
            cursor.map(|(_, work, frame)| place_centered(work, (window_w, height), zoom, frame))
        }
    };
    let position = position.map(|(x, y)| [x, y]);
    PickerStart {
        height,
        cap,
        position,
    }
}

/// Живое окно при смене высоты: текущий внешний прямоугольник
/// `outer` = [левый, верх, правый, низ] физических px и желаемая высота
/// контента `inner_h` (базовые точки). Возвращает потолок высоты для
/// монитора окна и внешний левый верх (физических px), при котором окно
/// целиком в рабочей области: рост у нижнего края поднимает окно, а не
/// выносит низ за панель задач. `None` — монитор/DPI недоступны (окно не
/// трогаем, действует прежний предел).
#[cfg(windows)]
pub fn fit_live_window(outer: [i32; 4], inner_h: f32, zoom: f32) -> Option<(f32, [i32; 2])> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
        SetThreadDpiAwarenessContext,
    };
    unsafe {
        // Как в `cursor_and_workarea`: PMv2 на время запросов, контекст назад.
        let prev = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let result = (|| {
            let point = POINT {
                x: (outer[0] / 2).saturating_add(outer[2] / 2),
                y: (outer[1] / 2).saturating_add(outer[3] / 2),
            };
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return None;
            }
            let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
            let scale = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0
                && dpi_x > 0
            {
                dpi_x as f32 / 96.0
            } else {
                1.0
            };
            let work_px = info.rcWork;
            let frame = frame_logical_for_dpi(if dpi_x > 0 { dpi_x } else { 96 }, scale);
            let work = WorkArea {
                x: work_px.left as f32 / scale,
                y: work_px.top as f32 / scale,
                w: (work_px.right - work_px.left) as f32 / scale,
                h: (work_px.bottom - work_px.top) as f32 / scale,
            };
            let cap = height_cap(work, frame, zoom)?;
            let inner = inner_h.min(cap);
            // Внешний размер в физических px: выросший внутренний + рамка.
            let outer_h = (inner * sanitized_zoom(zoom) + sanitized_frame(frame).1) * scale;
            let outer_w = (outer[2] - outer[0]) as f32;
            let (x, y) = fit_outer(
                WorkArea {
                    x: work_px.left as f32,
                    y: work_px.top as f32,
                    w: (work_px.right - work_px.left) as f32,
                    h: (work_px.bottom - work_px.top) as f32,
                },
                (outer[0] as f32, outer[1] as f32),
                (outer_w, outer_h),
            );
            Some((cap, [x.round() as i32, y.round() as i32]))
        })();
        SetThreadDpiAwarenessContext(prev);
        result
    }
}

/// Все мониторы: рабочие области в физических px и native scale каждого.
/// Сбой перечисления — пустой список (восстановление уйдёт в центр).
#[cfg(windows)]
fn physical_workareas() -> Vec<PhysicalWorkArea> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
        SetThreadDpiAwarenessContext,
    };
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        unsafe {
            let areas = &mut *(data as *mut Vec<PhysicalWorkArea>);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return 1; // продолжить перечисление остальных
            }
            let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
            let scale = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0
                && dpi_x > 0
            {
                dpi_x as f32 / 96.0
            } else {
                1.0
            };
            let work = info.rcWork;
            areas.push(PhysicalWorkArea {
                left: work.left,
                top: work.top,
                right: work.right,
                bottom: work.bottom,
                scale,
                frame: frame_logical_for_dpi(if dpi_x > 0 { dpi_x } else { 96 }, scale),
            });
            1
        }
    }
    let mut areas: Vec<PhysicalWorkArea> = Vec::new();
    unsafe {
        // Как в `cursor_and_workarea`: PMv2 на время запросов, контекст назад.
        let prev = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut areas as *mut Vec<PhysicalWorkArea> as LPARAM,
        );
        SetThreadDpiAwarenessContext(prev);
    }
    areas
}

/// Вне Windows перечисления мониторов нет: всегда пустой список.
#[cfg(not(windows))]
fn physical_workareas() -> Vec<PhysicalWorkArea> {
    Vec::new()
}

/// Монитор для окна снимка: полный физический размер (не рабочая область)
/// и native scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalMonitor {
    pub w: u32,
    pub h: u32,
    pub scale: f32,
}

/// Потолок окна снимка в точках создания окна — как у прежнего eframe
/// (`clamp_size_to_monitor_size`, по умолчанию включён): полный размер
/// самого большого монитора в точках, физический размер / native scale.
/// `size` — точки до умножения на native scale; масштаб `--scale` в них уже
/// входит (`accent::builder_size`), поэтому второй раз его применять нельзя:
/// на 2560×1440 при 125% DPI получалось бы 768 pt (960 px) вместо прежних
/// 1152 pt (1440 px). Без мониторов размер не меняется.
pub fn shot_size_cap(size: (f32, f32), monitors: &[PhysicalMonitor]) -> (f32, f32) {
    if monitors.is_empty() || !size.0.is_finite() || !size.1.is_finite() {
        return size;
    }
    let mut cap = (0.0f32, 0.0f32);
    for monitor in monitors {
        let scale = if monitor.scale.is_finite() && monitor.scale > 0.0 {
            monitor.scale
        } else {
            1.0
        };
        cap.0 = cap.0.max(monitor.w as f32 / scale);
        cap.1 = cap.1.max(monitor.h as f32 / scale);
    }
    if cap.0 <= 0.0 || cap.1 <= 0.0 {
        return size;
    }
    (size.0.min(cap.0), size.1.min(cap.1))
}

/// Размер окна снимка с прежним потолком eframe: полный размер самого
/// большого монитора в точках, готовый PNG не обрезается. На non-Windows
/// окно снимка режет сам eframe — размер возвращается как есть.
pub fn screenshot_size(size: [f32; 2]) -> [f32; 2] {
    let monitors = physical_monitors();
    let (w, h) = shot_size_cap((size[0], size[1]), &monitors);
    [w, h]
}

/// Все мониторы: полный физический размер и native scale каждого (не
/// рабочая область: eframe режет окно снимка по полному размеру).
#[cfg(windows)]
fn physical_monitors() -> Vec<PhysicalMonitor> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
        SetThreadDpiAwarenessContext,
    };
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        unsafe {
            let monitors = &mut *(data as *mut Vec<PhysicalMonitor>);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return 1;
            }
            let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
            let scale = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0
                && dpi_x > 0
            {
                dpi_x as f32 / 96.0
            } else {
                1.0
            };
            let full = info.rcMonitor;
            monitors.push(PhysicalMonitor {
                w: (full.right - full.left).max(0) as u32,
                h: (full.bottom - full.top).max(0) as u32,
                scale,
            });
            1
        }
    }
    let mut monitors: Vec<PhysicalMonitor> = Vec::new();
    unsafe {
        let prev = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut monitors as *mut Vec<PhysicalMonitor> as LPARAM,
        );
        SetThreadDpiAwarenessContext(prev);
    }
    monitors
}

#[cfg(not(windows))]
fn physical_monitors() -> Vec<PhysicalMonitor> {
    Vec::new()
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
        place_near_cursor(cursor, WORK, WIN, CURSOR_OFFSET, 1.0)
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
            place_near_cursor((150.0, 100.0), small, WIN, CURSOR_OFFSET, 1.0),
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
            place_near_cursor((200.0, 100.0), narrow, WIN, CURSOR_OFFSET, 1.0),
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
            place_near_cursor((-960.0, 520.0), left, WIN, CURSOR_OFFSET, 1.0),
            (-944.0, 536.0)
        );
        let pos = place_near_cursor((-1.0, 1039.0), left, WIN, CURSOR_OFFSET, 1.0);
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
            place_near_cursor((100.0, 100.0), exact, WIN, CURSOR_OFFSET, 1.0),
            (10.0, 20.0)
        );
    }

    // J1: окно создаётся выросшим (база × зум) — отражение и кламп обязаны
    // считать выросший прямоугольник, иначе у краёв окно уезжало за экран.
    #[test]
    fn zoom150_right_edge_flips_by_grown_width() {
        // Выросшее окно 660×564; курсор у правого края: отражение по grown-ширине.
        let pos = place_near_cursor((1919.0, 0.0), WORK, WIN, CURSOR_OFFSET, 1.5);
        assert_eq!(pos, (1243.0, 16.0));
        assert!(pos.0 + WIN.0 * 1.5 <= WORK.w);
        assert!(1919.0 >= pos.0 + WIN.0 * 1.5); // курсор снаружи выросшего окна
        // Старый расчёт по базе дал бы x=1463 и правый край 1463+660=2123 > 1920.
        // Центр экрана при ×1.5: ось X — как обычно (976+660 влезает); ось Y
        // под курсором не влезает (536+564>1040) — отражение и прижатие к 0.
        let centre = place_near_cursor((960.0, 520.0), WORK, WIN, CURSOR_OFFSET, 1.5);
        assert_eq!(centre, (976.0, 0.0));
    }

    #[test]
    fn zoom125_bottom_edge_flips_by_grown_height() {
        // Выросшее окно 550×470; курсор у нижнего края рабочей области.
        let pos = place_near_cursor((960.0, 1039.0), WORK, WIN, CURSOR_OFFSET, 1.25);
        assert_eq!(pos, (976.0, 553.0));
        assert!(pos.1 + WIN.1 * 1.25 <= WORK.h);
        assert!(1039.0 >= pos.1 + WIN.1 * 1.25);
    }

    #[test]
    fn oversized_at_zoom_pins_to_work_origin() {
        // База помещается (440<600, 376<500), выросшее ×1.5 (660×564) — нет.
        let work = WorkArea {
            x: 100.0,
            y: 50.0,
            w: 600.0,
            h: 500.0,
        };
        assert_eq!(
            place_near_cursor((300.0, 250.0), work, WIN, CURSOR_OFFSET, 1.5),
            (100.0, 50.0)
        );
        // Только высота выросла за рабочую область: ось X считается как обычно.
        let short = WorkArea {
            x: 0.0,
            y: 0.0,
            w: 1920.0,
            h: 500.0,
        };
        assert_eq!(
            place_near_cursor((960.0, 250.0), short, WIN, CURSOR_OFFSET, 1.5),
            (976.0, 0.0)
        );
    }

    #[test]
    fn negative_origin_monitor_at_zoom() {
        let left = WorkArea {
            x: -1920.0,
            y: 0.0,
            w: 1920.0,
            h: 1040.0,
        };
        // Правый нижний угол левого монитора при ×1.5: отражение в обе оси по grown.
        let pos = place_near_cursor((-1.0, 1039.0), left, WIN, CURSOR_OFFSET, 1.5);
        assert_eq!(pos, (-677.0, 459.0));
        assert!(pos.0 + WIN.0 * 1.5 <= 0.0);
        assert!(pos.1 + WIN.1 * 1.5 <= WORK.h);
    }

    fn physical(left: i32, top: i32, right: i32, bottom: i32, scale: f32) -> PhysicalWorkArea {
        physical_f(left, top, right, bottom, scale, (0.0, 0.0))
    }

    fn physical_f(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        scale: f32,
        frame: (f32, f32),
    ) -> PhysicalWorkArea {
        PhysicalWorkArea {
            left,
            top,
            right,
            bottom,
            scale,
            frame,
        }
    }

    /// Пример нативной рамки монитора 125% в точках создания (≈14×38).
    const FRAME: (f32, f32) = (14.0, 37.0);

    #[test]
    fn centered_places_grown_window_in_work_area_centre() {
        // Без рамки (чистая арифметика): 1920×1040, окно 440×376 — центр (740, 332) при ×1.0.
        let pos = place_centered(WORK, WIN, 1.0, (0.0, 0.0));
        assert_eq!(pos, (740.0, 332.0));
        // ×1.5 выросшее 660×564: центр (630, 238).
        let pos = place_centered(WORK, WIN, 1.5, (0.0, 0.0));
        assert_eq!(pos, (630.0, 238.0));
        // Крупная плотность: ширина 560 при ×1.0 — центр (680, 332).
        let pos = place_centered(WORK, (560.0, 376.0), 1.0, (0.0, 0.0));
        assert_eq!(pos, (680.0, 332.0));
        // Отрицательный монитор: та же арифметика от его начала.
        let left = WorkArea {
            x: -1920.0,
            y: -1080.0,
            w: 1920.0,
            h: 1040.0,
        };
        let pos = place_centered(left, WIN, 1.0, (0.0, 0.0));
        assert_eq!(pos, (-1180.0, -748.0));
        // Окно больше рабочей области — её начало по переполненной оси.
        let small = WorkArea {
            x: 100.0,
            y: 50.0,
            w: 300.0,
            h: 1040.0,
        };
        assert_eq!(place_centered(small, WIN, 1.0, (0.0, 0.0)), (100.0, 382.0));
    }

    #[test]
    fn centered_centres_outer_rect_including_native_frame() {
        // Внешнее окно 454×413 (440×376 + рамка 14×37): центр области — по внешнему.
        let pos = place_centered(WORK, WIN, 1.0, FRAME);
        assert_eq!(pos, (733.0, 313.5));
        assert_eq!(pos.0 + 454.0 / 2.0, WORK.w / 2.0);
        assert_eq!(pos.1 + 413.0 / 2.0, WORK.h / 2.0);
        // ×1.5: внешнее 674×601 — центр (623, 219.5).
        let pos = place_centered(WORK, WIN, 1.5, FRAME);
        assert_eq!(pos, (623.0, 219.5));
        // Край: внешнее окно шире рабочей области — начало по этой оси, Y по центру внешнего.
        let small = WorkArea {
            x: 100.0,
            y: 50.0,
            w: 300.0,
            h: 1040.0,
        };
        assert_eq!(place_centered(small, WIN, 1.0, FRAME), (100.0, 363.5));
        // Отрицательный монитор с рамкой: внешний центр от его начала.
        let left = WorkArea {
            x: -1920.0,
            y: -1080.0,
            w: 1920.0,
            h: 1040.0,
        };
        assert_eq!(place_centered(left, WIN, 1.0, FRAME), (-1187.0, -766.5));
    }

    #[test]
    fn restore_inside_monitor_keeps_physical_point() {
        // Монитор 150% (scale 1.5): рабочая область 2880×1560 px = 1920×1040 pt.
        let monitors = [physical(0, 0, 2880, 1560, 1.5)];
        // Сохранено на (1500, 750) px = (1000, 500) pt; зум 1.25 — влезает как есть.
        let pos = restore_physical([1500, 750], &monitors, WIN, 1.25).unwrap();
        assert_eq!(pos, (1000.0, 500.0));
    }

    #[test]
    fn restore_clamps_into_work_area_at_edges_and_zoom_density() {
        let monitors = [physical(0, 0, 1920, 1040, 1.0)];
        // Правый нижний угол при ×1.0: окно прижато целиком внутрь.
        let pos = restore_physical([1900, 1000], &monitors, WIN, 1.0).unwrap();
        assert_eq!(pos, (1480.0, 664.0));
        // Та же точка, плотное крупное окно 560×376 при ×1.5 (840×564):
        // кламп по выросшему размеру.
        let pos = restore_physical([1900, 1000], &monitors, (560.0, 376.0), 1.5).unwrap();
        assert_eq!(pos, (1080.0, 476.0));
        assert!(pos.0 + 840.0 <= 1920.0 && pos.1 + 564.0 <= 1040.0);
        // Точка у нижнего края рабочей области, окно выходит за него — прижато вверх.
        let pos = restore_physical([960, 1030], &monitors, WIN, 1.0).unwrap();
        assert_eq!(pos, (960.0, 664.0));
    }

    #[test]
    fn restore_clamps_outer_rect_at_work_area_edge() {
        // Монитор с рамкой 14×37 (scale 1): внешнее окно 454×413 целиком внутри области.
        let monitors = [physical_f(0, 0, 1920, 1040, 1.0, FRAME)];
        let pos = restore_physical([1900, 1000], &monitors, WIN, 1.0).unwrap();
        assert_eq!(pos, (1466.0, 627.0));
        assert_eq!(pos.0 + 454.0, 1920.0);
        assert_eq!(pos.1 + 413.0, 1040.0);
        // Ровно у края уже не двигается.
        let pos = restore_physical([1466, 627], &monitors, WIN, 1.0).unwrap();
        assert_eq!(pos, (1466.0, 627.0));
        // Крупная плотность при ×1.5: внешнее (840+14)×(564+37) — край в край.
        let pos = restore_physical([1900, 1000], &monitors, (560.0, 376.0), 1.5).unwrap();
        assert_eq!(pos, (1066.0, 439.0));
        assert_eq!(pos.0 + 854.0, 1920.0);
        assert_eq!(pos.1 + 601.0, 1040.0);
        // Левый верхний край отрицательного монитора с рамкой.
        let monitors = [physical_f(-1920, 0, 0, 1040, 1.0, FRAME)];
        let pos = restore_physical([-1930, -5], &monitors, WIN, 1.0).unwrap();
        assert_eq!(pos, (-1920.0, 0.0));
    }

    #[test]
    fn restore_negative_monitor_and_disconnected_monitor() {
        let left = physical(-1920, 0, 0, 1040, 1.0);
        let main = physical(0, 0, 1920, 1040, 1.0);
        // Сохранено на левом (отрицательном) мониторе — восстанавливается там же.
        let pos = restore_physical([-1500, 200], &[left, main], WIN, 1.0).unwrap();
        assert_eq!(pos, (-1500.0, 200.0));
        // Монитор отключён: области сохранённой точки нет ни в одном списке.
        assert_eq!(restore_physical([-1500, 200], &[main], WIN, 1.0), None);
        assert_eq!(
            restore_physical([4000, 4000], &[left, main], WIN, 1.0),
            None
        );
        assert_eq!(restore_physical([0, 0], &[], WIN, 1.0), None);
    }

    #[test]
    fn restore_prefers_monitor_containing_point_over_intersecting() {
        // Окно у стыка: точка на втором мониторе, прямоугольник задевает первый.
        let first = physical(0, 0, 1920, 1040, 1.0);
        let second = physical(1920, 0, 3840, 1040, 1.0);
        let pos = restore_physical([2000, 100], &[first, second], WIN, 1.0).unwrap();
        assert_eq!(pos, (2000.0, 100.0));
        // Точка за левым краем первого, окно пересекается: прижато к началу.
        let pos = restore_physical([-100, 100], &[first, second], WIN, 1.0).unwrap();
        assert_eq!(pos, (0.0, 100.0));
    }

    #[test]
    fn resolve_falls_back_to_centre_without_save_or_monitor() {
        let monitors = [physical(0, 0, 1920, 1040, 1.0)];
        // Нет сохранения — центр внешнего окна монитора курсора (рамка курсора).
        let pos = resolve_saved_or_center(None, &monitors, Some(WORK), FRAME, WIN, 1.0).unwrap();
        assert_eq!(pos, (733.0, 313.5));
        // Монитор отключён — тоже центр курсора с его рамкой.
        let pos =
            resolve_saved_or_center(Some([4000, 4000]), &monitors, Some(WORK), FRAME, WIN, 1.0)
                .unwrap();
        assert_eq!(pos, (733.0, 313.5));
        // Сохранение живо — оно выигрывает у центра.
        let pos = resolve_saved_or_center(Some([10, 20]), &monitors, Some(WORK), FRAME, WIN, 1.0)
            .unwrap();
        assert_eq!(pos, (10.0, 20.0));
        // Ни сохранения, ни курсора — None (центр средствами бэкенда).
        assert_eq!(
            resolve_saved_or_center(None, &monitors, None, FRAME, WIN, 1.0),
            None
        );
    }

    #[test]
    fn outer_to_physical_scales_rounds_and_rejects_garbage() {
        // egui-точка × (зум × native): 100×50 при 2.25 → 225×113 (округление).
        assert_eq!(outer_to_physical((100.0, 50.0), 2.25), Some([225, 113]));
        // Отрицательный монитор сохраняется со знаком.
        assert_eq!(outer_to_physical((-1500.0, 200.0), 1.0), Some([-1500, 200]));
        assert_eq!(outer_to_physical((f32::NAN, 0.0), 1.0), None);
        assert_eq!(outer_to_physical((0.0, 0.0), 0.0), None);
        assert_eq!(outer_to_physical((0.0, 0.0), -1.5), None);
    }

    // Приёмка 13.12.2026: живое окно при 150% уходило низом на 78 px за
    // рабочую область. Потолок высоты обязан считаться по рабочей области,
    // рамке и зуму; рост у нижнего края — поднимать окно, а не выносить низ.

    #[test]
    fn height_cap_small_screen_at_150_percent() {
        // 1366×768 при 100% DPI, панель задач 40 px: работа 728 px, рамка
        // окна 16×31 (точки создания = px при DPI 100%). При зуме 150% окно
        // растёт до 1.5 × высоты контента: потолок 464 точки (не 720!).
        let work = WorkArea {
            x: 0.0,
            y: 0.0,
            w: 1366.0,
            h: 728.0,
        };
        let cap = height_cap(work, (16.0, 31.0), 1.5).unwrap();
        assert!(
            (cap - (728.0 - 31.0) / 1.5).abs() < 0.01,
            "потолок по работе с рамкой: {cap}"
        );
        assert!(
            cap < 720.0,
            "на 768-экранном ноутбуке при 150% потолок ниже 720"
        );
        // Окно с потолком целиком в работе: 464.67 × 1.5 + 31 = 728.
        let outer_h = cap * 1.5 + 31.0;
        assert!(
            (outer_h - 728.0).abs() < 0.02,
            "выросшее окно ровно в работе"
        );
        // Работа неизвестна — потолка нет (остаётся предел окна выбора).
        assert_eq!(
            height_cap(
                WorkArea {
                    x: 0.0,
                    y: 0.0,
                    w: 0.0,
                    h: 0.0
                },
                (0.0, 0.0),
                1.0
            ),
            None
        );
    }

    #[test]
    fn height_cap_secondary_monitor_at_200_percent() {
        // Второй монитор слева: 1920×1080 при 200% DPI, работа 1920×1000 px,
        // точки создания — 960×500 (делим на 2), рамка — 16×31 точек.
        let work = WorkArea {
            x: -960.0,
            y: 0.0,
            w: 960.0,
            h: 500.0,
        };
        let cap = height_cap(work, (16.0, 31.0), 1.5).unwrap();
        assert!((cap - (500.0 - 31.0) / 1.5).abs() < 0.01);
        // Место по центру этого монитора — внутри его области, с рамкой.
        let (x, y) = place_centered(work, (440.0, cap), 1.5, (16.0, 31.0));
        let outer = (440.0 * 1.5 + 16.0, cap * 1.5 + 31.0);
        assert!(
            x >= work.x && x + outer.0 <= work.x + work.w + 0.01,
            "x={x}"
        );
        assert!(
            y >= work.y && y + outer.1 <= work.y + work.h + 0.01,
            "y={y}"
        );
    }

    #[test]
    fn grown_window_near_bottom_edge_moves_up_inside_work_area() {
        // Окно высотой 720 при 125%: внешний 550×931; верх 500 — низ 1431
        // ниже работы 1040: кламп поднимает окно ровно на вылезающую часть.
        let outer = (440.0 * 1.25, 720.0 * 1.25);
        assert_eq!(
            fit_outer(WORK, (733.0, 500.0), outer),
            (733.0, 1040.0 - 900.0)
        );
        // Уже помещается — позиция не меняется.
        assert_eq!(fit_outer(WORK, (733.0, 100.0), outer), (733.0, 100.0));
        // За левым/верхним краем — прижимается к началу области.
        assert_eq!(fit_outer(WORK, (-50.0, -20.0), outer), (0.0, 0.0));
        // Второй монитор с отрицательной координатой: та же арифметика.
        let left = WorkArea {
            x: -1920.0,
            y: -200.0,
            w: 1920.0,
            h: 1040.0,
        };
        assert_eq!(fit_outer(left, (-1500.0, 900.0), outer), (-1500.0, -60.0));
    }

    #[test]
    fn start_composition_caps_height_and_places_inside_small_work_area() {
        // Старт «у курсора» на малом экране (728 px работы) при 150%: высота
        // обрезается потолком до места, а не уходит за низ уже при создании.
        let work = WorkArea {
            x: 0.0,
            y: 0.0,
            w: 1366.0,
            h: 728.0,
        };
        let frame = (16.0, 31.0);
        let cap = height_cap(work, frame, 1.5).unwrap();
        let height = 720.0f32.min(cap);
        assert_eq!(height, cap);
        for cursor in [(100.0, 100.0), (1300.0, 700.0), (0.0, 727.0)] {
            let (x, y) = place_near_cursor(cursor, work, (440.0, height), CURSOR_OFFSET, 1.5);
            let outer = (440.0 * 1.5 + frame.0, height * 1.5 + frame.1);
            // Как `picker_start`: после отражения/клампа внешний прямоугольник
            // с рамкой прижимается в работу целиком.
            let (x, y) = fit_outer(work, (x, y), outer);
            assert!(
                x >= work.x && x + outer.0 <= work.x + work.w + 0.01,
                "x={x}"
            );
            assert!(
                y >= work.y && y + outer.1 <= work.y + work.h + 0.01,
                "y={y}"
            );
        }
    }

    // Потолок окна снимка — прежний eframe: полный размер монитора в точках
    // (физический / native scale), без повторного применения `--scale`.
    // Приёмка 13.12.2026: 2560×1440, 125% DPI, `--scale 1.5` — error и
    // save-error дают 825×1440 (было 825×1536 без потолка).

    const SHOT_MONITOR: PhysicalMonitor = PhysicalMonitor {
        w: 2560,
        h: 1440,
        scale: 1.25,
    };

    #[test]
    fn shot_size_cap_does_not_apply_shot_scale_twice() {
        // Окно error при 1.5: 660×1228.8 точки; прежний eframe резал по
        // 1152 pt (1440 / 1.25). Деление ещё и на 1.5 дало бы 768 pt (960 px).
        let (w, h) = shot_size_cap((660.0, 1228.8), &[SHOT_MONITOR]);
        assert_eq!((w, h), (660.0, 1152.0));
        assert!((h * 1.25 - 1440.0).abs() < 0.01, "физическая высота 1440");
        assert_ne!(h, 768.0, "масштаб снимка не применяется второй раз");
        assert!((w * 1.25 - 825.0).abs() < 0.01, "ширина не менялась");
    }

    #[test]
    fn shot_size_cap_keeps_scenes_that_fit() {
        // Обычные сцены при 1.5 (list 660×1030.4, error без потолка не
        // влезает, help-min 660×...): то, что ниже 1152 pt, не меняется.
        assert_eq!(
            shot_size_cap((660.0, 1030.4), &[SHOT_MONITOR]),
            (660.0, 1030.4)
        );
        assert_eq!(
            shot_size_cap((440.0, 720.0), &[SHOT_MONITOR]),
            (440.0, 720.0)
        );
        // 100% DPI и масштаб 1.0: потолок 2048×1152 точек, всё прежнее.
        let monitor = PhysicalMonitor {
            w: 2560,
            h: 1440,
            scale: 1.0,
        };
        assert_eq!(shot_size_cap((660.0, 1228.8), &[monitor]), (660.0, 1228.8));
    }

    #[test]
    fn shot_size_cap_takes_largest_monitor_in_points() {
        // Три монитора: 1920×1080@100% (1920×1080), основной
        // 2560×1440@125% (2048×1152), 3840×2160@200% (1920×1080). Потолок —
        // максимум по осям (как `largest_monitor_point_size` eframe).
        let monitors = [
            PhysicalMonitor {
                w: 1920,
                h: 1080,
                scale: 1.0,
            },
            SHOT_MONITOR,
            PhysicalMonitor {
                w: 3840,
                h: 2160,
                scale: 2.0,
            },
        ];
        assert_eq!(shot_size_cap((3000.0, 1500.0), &monitors), (2048.0, 1152.0));
        // Вторичный монитор крупнее по точкам — его потолок и побеждает.
        let second = [
            SHOT_MONITOR,
            PhysicalMonitor {
                w: 3840,
                h: 2160,
                scale: 1.0,
            },
        ];
        assert_eq!(shot_size_cap((5000.0, 3000.0), &second), (3840.0, 2160.0));
    }

    #[test]
    fn shot_size_cap_without_monitors_keeps_size() {
        assert_eq!(shot_size_cap((660.0, 1228.8), &[]), (660.0, 1228.8));
        let (w, h) = shot_size_cap((f32::NAN, 1228.8), &[SHOT_MONITOR]);
        assert!(
            w.is_nan() && h == 1228.8,
            "NaN-размер возвращается как есть"
        );
    }
}
