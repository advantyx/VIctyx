//! Auto mode hides the stationary Windows pointer on a physical pad gesture.
//! The window thread owns the cursor. Mouse movement or opening Settings
//! resumes normal Windows handling.
use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, PtInRect, ScreenToClient};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

const REFRESH: u32 = wm::WM_APP + 0x50;
pub(super) const SETTINGS_OPENED: u32 = wm::WM_APP + 0x51;
type Anchor = (usize, i32, i32);

thread_local! {
    static HIDDEN_AT: Cell<Option<Anchor>> = const { Cell::new(None) };
}

fn position() -> Option<POINT> {
    let mut p = POINT::default();
    // SAFETY: valid output buffer.
    (unsafe { wm::GetCursorPos(&mut p) } != 0).then_some(p)
}

fn is_foreground(hwnd: HWND) -> bool {
    !hwnd.is_null() && unsafe { wm::GetForegroundWindow() == hwnd }
}

fn over_client(hwnd: HWND, p: POINT) -> bool {
    let under = unsafe { wm::WindowFromPoint(p) };
    if under.is_null() || (under != hwnd && unsafe { wm::IsChild(hwnd, under) } == 0) {
        return false;
    }
    // Test the actual client under the pointer to preserve caption and resize cursors.
    let mut client = p;
    let mut bounds = RECT::default();
    // SAFETY: the queries take live window handles and writable stack values.
    unsafe {
        wm::GetClientRect(under, &mut bounds) != 0
            && ScreenToClient(under, &mut client) != 0
            && PtInRect(&bounds, client) != 0
    }
}

fn auto_target() -> Option<HWND> {
    if super::controls_mode() != super::ControlsMode::Auto || !super::mnk_enabled() {
        return None;
    }
    let hwnd = super::raw_input_hwnd() as HWND;
    is_foreground(hwnd).then_some(hwnd)
}

pub(crate) fn on_controller_gesture() {
    if !crate::settings::is_open()
        && let Some(hwnd) = auto_target()
        && let Some(p) = position()
    {
        // The window thread checks this position again before hiding.
        unsafe { wm::PostMessageW(hwnd, REFRESH, p.x as usize, p.y as isize) };
    }
}

/// The window the menu shows in, if it is in front: the one that reads the mouse, or with a pad
/// alone, where none does, the one the title's picture is in.
fn menu_window() -> Option<HWND> {
    let reads = super::raw_input_hwnd() as HWND;
    let hwnd = if reads.is_null() { victyx_gpu::presentation_hwnd() as HWND } else { reads };
    is_foreground(hwnd).then_some(hwnd)
}

/// The settings menu opened: its window thread shows the pointer, whatever plays the game.
pub(crate) fn on_settings_opened() {
    if let Some(hwnd) = menu_window() {
        unsafe { wm::PostMessageW(hwnd, SETTINGS_OPENED, 0, 0) };
    }
}

/// The settings menu closed: with a pad alone the pointer goes at once, not at its next move.
pub(crate) fn on_settings_closed() {
    if !super::mnk_enabled()
        && let Some(hwnd) = menu_window()
    {
        let over_the_inside = (wm::WM_MOUSEMOVE << 16 | wm::HTCLIENT) as isize;
        unsafe { wm::PostMessageW(hwnd, wm::WM_SETCURSOR, hwnd as usize, over_the_inside) };
    }
}

/// Puts the pointer in the middle of the window's inside, if it is not over it already.
fn bring_over(hwnd: HWND) {
    if position().is_some_and(|p| over_client(hwnd, p)) {
        return;
    }
    let mut inside = RECT::default();
    // SAFETY: the queries take a live window handle and writable stack values.
    unsafe {
        if wm::GetClientRect(hwnd, &mut inside) == 0 {
            return;
        }
        let mut middle = POINT { x: inside.right / 2, y: inside.bottom / 2 };
        if ClientToScreen(hwnd, &mut middle) != 0 {
            wm::SetCursorPos(middle.x, middle.y);
        }
    }
}

fn owns_cursor(hwnd: HWND) -> bool {
    HIDDEN_AT.get().is_some_and(|(owner, ..)| owner == hwnd as usize)
}

/// The open transition may arrive with no mouse movement or cursor message.
pub(super) fn restore_for_settings(hwnd: HWND) {
    if owns_cursor(hwnd) {
        HIDDEN_AT.set(None);
    }
    #[cfg(test)]
    if super::with_mock_os(|mock| {
        mock.ops.push(super::MockOsOp::RestoreSettingsCursor(hwnd as usize));
    })
    .is_some()
    {
        return;
    }
    if is_foreground(hwnd) {
        bring_over(hwnd);
    }
    if is_foreground(hwnd) && position().is_some_and(|p| over_client(hwnd, p)) {
        // Use the standard client cursor at its current position. The window
        // thread has already released any mouse-look capture and hide count.
        show_arrow();
    }
}

/// Whether Windows draws a pointer now (there is one, and its display count is not negative).
pub(super) fn is_shown() -> bool {
    #[cfg(test)]
    if let Some(hidden) = super::with_mock_os(|mock| mock.hidden_elsewhere) {
        return !hidden;
    }
    let mut info = wm::CURSORINFO { cbSize: size_of::<wm::CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: a valid output buffer that names its size.
    let read = unsafe { wm::GetCursorInfo(&mut info) } != 0;
    !read || info.flags & wm::CURSOR_SHOWING != 0
}

/// The plain arrow as the pointer, on the window's own thread.
pub(super) fn show_arrow() {
    #[cfg(test)]
    if super::with_mock_os(|_| ()).is_some() {
        return;
    }
    // SAFETY: a system cursor, shared and never freed; null is not set.
    unsafe {
        let arrow = wm::LoadCursorW(std::ptr::null_mut(), wm::IDC_ARROW);
        if !arrow.is_null() {
            wm::SetCursor(arrow);
        }
    }
}

fn still_at(anchor: &Cell<Option<Anchor>>, current: Option<Anchor>) -> bool {
    if anchor.get() != current {
        anchor.set(None);
    }
    anchor.get().is_some()
}

fn apply_gesture(hwnd: HWND, x: i32, y: i32) {
    // Discard a stale request if focus, input mode or the pointer changed in transit.
    if is_foreground(hwnd)
        && !crate::settings::is_open()
        && super::mnk_enabled()
        && let Some(p) = position()
        && (p.x, p.y) == (x, y)
        && over_client(hwnd, p)
    {
        HIDDEN_AT.set(Some((hwnd as usize, x, y)));
        unsafe { wm::SetCursor(std::ptr::null_mut()) };
    }
}

pub(super) fn hide_client_cursor(hwnd: HWND, message: u32, lparam: isize) -> bool {
    if !super::should_hide_pad_cursor(message, lparam, is_foreground(hwnd)) {
        return false;
    }
    unsafe { wm::SetCursor(std::ptr::null_mut()) };
    true
}

pub(super) fn handle(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> bool {
    if message == REFRESH {
        apply_gesture(hwnd, wparam as i32, lparam as i32);
        return true;
    }
    if !owns_cursor(hwnd) {
        return false;
    }
    match message {
        wm::WM_SETCURSOR | wm::WM_MOUSEMOVE => {
            let current = position().map(|p| (hwnd as usize, p.x, p.y));
            let stationary = HIDDEN_AT.with(|anchor| still_at(anchor, current));
            if stationary && message == wm::WM_SETCURSOR && !crate::settings::is_open() {
                return hide_client_cursor(hwnd, message, lparam);
            }
        }
        wm::WM_ACTIVATE if wparam & 0xffff == wm::WA_INACTIVE as usize => HIDDEN_AT.set(None),
        wm::WM_KILLFOCUS
        | wm::WM_DESTROY
        | wm::WM_NCDESTROY
        | wm::WM_LBUTTONDOWN
        | wm::WM_RBUTTONDOWN
        | wm::WM_MBUTTONDOWN
        | wm::WM_XBUTTONDOWN
        | wm::WM_MOUSEWHEEL
        | wm::WM_KEYDOWN
        | wm::WM_SYSKEYDOWN => HIDDEN_AT.set(None),
        _ => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stationary_refresh_keeps_the_cursor_hidden_until_the_mouse_moves() {
        let start = Some((1, -125, 56));
        let anchor = Cell::new(start);
        assert!(still_at(&anchor, start));
        assert!(still_at(&anchor, start));
        assert!(!still_at(&anchor, Some((1, -124, 56))));
        assert!(!still_at(&anchor, start));
        anchor.set(start);
        assert!(!still_at(&anchor, None));
    }
}
