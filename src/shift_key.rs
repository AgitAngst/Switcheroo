//! Удержанный Shift в момент открытия ссылки: одноразовый запрос окна выбора
//! поверх автоматических правил (`force_picker` в IPC и маршруте main).
//!
//! Границы Windows, честно:
//! - Состояние снимается один раз на запуск процесса-обработчика (и в момент
//!   нажатия тест-кнопки «Открыть» в настройках) через `GetAsyncKeyState` —
//!   асинхронное состояние физической клавиши, старший бит. Младший бит
//!   («нажимали с прошлого вызова») намеренно игнорируется: он зависит от
//!   того, кто ещё в этом потоке спрашивал клавишу, и дал бы ложные срабатывания.
//! - Это снимок, а не ожидание: пользователь, нажавший Shift уже после щелчка
//!   по ссылке, но до старта процесса, может как попасть, так и не попасть в
//!   снимок (гонка запуска обработчика); отпустивший Shift до старта — не попадёт.
//! - Синтетические события (автоматизация, программы-«залипалы») Windows в
//!   асинхронное состояние тоже отражает, пока они удерживаются; Sticky Keys и
//!   экранная клавиатура видны ровно тем, что сообщает ОС в момент снимка.
//! - Внутри уже открытого picker Shift ничего не значит и никем не
//!   перехватывается: Shift+Tab и печать в поиске работают как раньше.
//!   Повторный опрос в цикле окна не делается — иначе Shift+Tab внутри picker
//!   ошибочно выглядел бы как запрос.
//! - Не-Windows: всегда `false` (регистрации обработчика там нет).

/// Старший бит `GetAsyncKeyState`: клавиша сейчас удерживается.
#[cfg(any(windows, test))]
const DOWN_BIT: i16 = i16::MIN; // 0x8000

/// Чистое решение по трём состояниям (VK_SHIFT, VK_LSHIFT, VK_RSHIFT) —
/// тестируется без Windows; живой опрос — `shift_held` ниже.
#[cfg(any(windows, test))]
pub fn any_shift_down(states: [i16; 3]) -> bool {
    states.iter().any(|state| state & DOWN_BIT != 0)
}

/// Удержан ли любой Shift прямо сейчас (Windows); вне Windows — `false`.
pub fn shift_held() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_LSHIFT, VK_RSHIFT, VK_SHIFT,
        };
        // SAFETY: GetAsyncKeyState без указателей; коды — константы, поток
        // сообщения не требуется, сбой возвращает 0 (не удерживается).
        let states = [
            unsafe { GetAsyncKeyState(VK_SHIFT as i32) },
            unsafe { GetAsyncKeyState(VK_LSHIFT as i32) },
            unsafe { GetAsyncKeyState(VK_RSHIFT as i32) },
        ];
        any_shift_down(states)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::any_shift_down;

    #[test]
    fn any_shiftheld_variants() {
        // Ни одна не удерживается (включая «нажимали с прошлого вызова» — младший бит).
        assert!(!any_shift_down([0, 0, 0]));
        assert!(!any_shift_down([1, 1, 1]));
        // Любой из трёх в старшем бите — удерживается.
        assert!(any_shift_down([i16::MIN, 0, 0]));
        assert!(any_shift_down([0, i16::MIN, 0]));
        assert!(any_shift_down([0, 0, i16::MIN]));
        assert!(any_shift_down([i16::MIN | 1, 0, 0]));
        // Нижние биты без старшего не срабатывают.
        assert!(!any_shift_down([0x4000, 0x00FF, 0x0001]));
    }
}
