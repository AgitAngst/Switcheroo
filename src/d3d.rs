#![cfg(windows)]
//! Windows-адаптер общего окна: тонкая обёртка над `anvil_d3d::run_with_options`
//! вместо `eframe::run_native`. Вся работа с окном (HWND, DPI, min/max при
//! перетаскивании, значок, центрирование, topmost) — безопасные winit API
//! внутри кита; здесь только перевод контракта приложения в `Config` +
//! `WindowOptions` кита и обратно в [`Window`]. Своего Win32 и ручной жизни
//! HWND больше нет: [`Window`] держит `anvil_d3d::WindowHandle` (`Weak` внутри
//! кита), методы после уничтожения окна — no-op.
//!
//! Контракт для приложений: [`Options`] — значения как у исходного
//! `egui::ViewportBuilder` (размер/границы — точки создания окна, позиция —
//! логическая (`egui::Pos2`), снимковые окна — за экраном); [`Window`] хранит
//! приложение и дёргает размер/границы/topmost напрямую, а `Close` и
//! `Screenshot` по-прежнему уходят через `egui` (`ViewportCommand`), потому
//! что их обрабатывает сам цикл `anvil_d3d`.

use eframe::egui;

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

/// Ручка живого окна поверх `anvil_d3d::WindowHandle`. Не `Clone`: один
/// владелец — состояние приложения; после уничтожения окна вызовы — no-op.
pub(crate) struct Window {
    handle: anvil_d3d::WindowHandle,
}

fn sanitize_axis(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 1.0 }
}

impl Window {
    /// Внутренний клиентский размер в базовых точках; `pixels_per_point` —
    /// текущий egui-масштаб (зум × native), физику считает кит.
    pub(crate) fn set_inner_size(&self, size: egui::Vec2, pixels_per_point: f32) {
        self.handle
            .set_inner_size([size.x, size.y], pixels_per_point);
    }

    /// Границы внутреннего размера в базовых точках при текущем масштабе egui.
    /// Действуют на перетаскивание и клампят следующий [`Window::set_inner_size`];
    /// сам по себе размер окна не меняет — как прежние рантайм-команды
    /// `Min/MaxInnerSize` рядом с явным `InnerSize`.
    pub(crate) fn set_limits(&self, min: egui::Vec2, max: egui::Vec2, pixels_per_point: f32) {
        self.handle
            .set_limits([min.x, min.y], [max.x, max.y], pixels_per_point);
    }

    /// Поверх всех окон и обратно.
    pub(crate) fn set_topmost(&self, value: bool) {
        self.handle.set_topmost(value);
    }
}

/// Передвинуть внешний левый верхний угол окна в физических px: только
/// позиция (`SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE`), размер, порядок
/// и активность не меняются. HWND — единственное видимое окно этого потока с
/// заголовком `Switcheroo`: окно настроек живёт в отдельном процессе позже
/// picker, а окно снимков называется иначе. Нужно потому, что anvil-d3d
/// `ViewportCommand::OuterPosition` не обрабатывает (только Close и
/// Screenshot), а `WindowHandle` позицию не выставляет.
pub(crate) fn move_window(x: i32, y: i32) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };

    unsafe extern "system" fn find(hwnd: HWND, data: LPARAM) -> i32 {
        unsafe {
            let slot = &mut *(data as *mut Option<HWND>);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return 1;
            }
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 {
                return 1;
            }
            if String::from_utf16_lossy(&buf[..n as usize]) == "Switcheroo" {
                *slot = Some(hwnd);
                return 0;
            }
            1
        }
    }

    unsafe {
        let mut found: Option<HWND> = None;
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(find),
            &mut found as *mut Option<HWND> as LPARAM,
        );
        if let Some(hwnd) = found {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// Открыть окно по [`Options`] и крутить цикл `anvil_d3d` до закрытия.
///
/// Снимки (`screenshot`) — за экранами физической точкой [-32000, -32000]
/// (как `Config::popup` кита): она не зависит от масштаба монитора — при
/// снимковом зуме 125% логические [-4000, -4000] прежнего запуска тоже уводили
/// окно с экрана, но физическая константа одинакова при любом DPI. Сам размер
/// снимкового окна приходит уже умноженным на масштаб снимков (`Shots`) и
/// уходит в `Config.size` логическим, как у прежнего `ViewportBuilder`.
/// Явная позиция старше центрирования (разрешает кит); центрирование без
/// позиции ставит окно по центру основного монитора средствами winit.
pub(crate) fn run(
    options: Options,
    make: impl FnOnce(&egui::Context, Window) -> Box<dyn anvil_d3d::Content> + 'static,
) -> Result<(), String> {
    let icon = options
        .icon
        .and_then(|icon| anvil_d3d::Icon::from_rgba(icon.rgba, icon.width, icon.height).ok());
    let config = anvil_d3d::Config {
        title: options.title,
        size: [sanitize_axis(options.size.x), sanitize_axis(options.size.y)],
        position: if options.screenshot {
            Some([-32000, -32000])
        } else {
            None
        },
        decorations: true,
        resizable: options.resizable,
        always_on_top: false,
        skip_taskbar: options.screenshot,
        active: !options.screenshot,
    };
    let window_options = anvil_d3d::WindowOptions {
        min_size: options.min.map(|v| [v.x, v.y]),
        max_size: options.max.map(|v| [v.x, v.y]),
        position: if options.screenshot {
            None
        } else {
            options.position.map(|p| [p.x, p.y])
        },
        centered: options.centered && !options.screenshot,
        icon,
    };
    anvil_d3d::run_with_options(
        config,
        window_options,
        Box::new(move |ctx, handle| Ok(make(ctx, Window { handle }))),
    )
}
