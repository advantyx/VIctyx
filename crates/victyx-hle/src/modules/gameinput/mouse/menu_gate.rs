//! Keeps the mouse from a controls mod while the settings menu is open.
//!
//! A mod that binds the mouse itself ([`super::native_controls`]) takes it before our layer does:
//! it puts its window procedure over ours and reads the wheel there, reads raw input there or on a
//! thread of its own, and asks the system for the buttons. So, for such a mod only:
//!
//! - a procedure of ours goes over the mod's when the menu opens, and hands mouse messages to our
//!   own one past the mod's for as long as the menu is open;
//! - user32's `GetAsyncKeyState` and `GetRawInputData`, as looked up in its export table after
//!   start-up, give the mouse's buttons up and the mouse at rest while the menu is open. The layer's
//!   own calls were bound at start-up and read what is so.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{Mutex, Once};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory as mem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RAWMOUSE, RID_INPUT, RIM_TYPEMOUSE,
};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// Whether `message` is the mouse's: a move, a button, the wheels, raw input, the pointer's picture
/// (a mod may answer that one with none).
fn is_mouse(message: u32) -> bool {
    matches!(message, wm::WM_INPUT | wm::WM_SETCURSOR) || (wm::WM_MOUSEFIRST..=wm::WM_MOUSELAST).contains(&message)
}

/// The bit of a mouse button's virtual key in [`HELD_BACK`] (`VK_LBUTTON` 1, `VK_RBUTTON` 2,
/// `VK_MBUTTON` 4, `VK_XBUTTON1` 5, `VK_XBUTTON2` 6); 0 for any other key.
fn button_bit(vk: i32) -> u8 {
    match vk {
        1 | 2 | 4 | 5 | 6 => 1 << vk,
        _ => 0,
    }
}

/// Whether the button `bit`, really `down`, is kept from the mod: always while the menu is open, and
/// after it until the button is let go, so the click that closes the menu fires nothing.
fn kept(held_back: &AtomicU8, bit: u8, open: bool, down: bool) -> bool {
    if open {
        held_back.fetch_or(bit, Ordering::Relaxed);
        return true;
    }
    if held_back.load(Ordering::Relaxed) & bit == 0 {
        return false;
    }
    if !down {
        held_back.fetch_and(!bit, Ordering::Relaxed);
    }
    down
}

static HELD_BACK: AtomicU8 = AtomicU8::new(0);

unsafe extern "system" fn async_key_state(vk: i32) -> i16 {
    // SAFETY: a plain query, through this image's own import.
    let real = unsafe { GetAsyncKeyState(vk) };
    let bit = button_bit(vk);
    if bit != 0 && kept(&HELD_BACK, bit, crate::settings::is_open(), real < 0) { 0 } else { real }
}

/// The offset in a mapped image of the entry that holds the address of export `name`; `None` when
/// the image has no such export or its tables point outside it.
fn export_entry(image: &[u8], name: &[u8]) -> Option<usize> {
    let word = |at: usize| Some(u32::from_le_bytes(image.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize);
    let nt = word(0x3C)?;
    let table = word(nt.checked_add(0x88)?)?;
    let count = word(table.checked_add(0x18)?)?;
    let (functions, names, ordinals) = (word(table + 0x1C)?, word(table + 0x20)?, word(table + 0x24)?);
    for i in 0..count {
        let text = image.get(word(names.checked_add(i * 4)?)?..)?;
        if text.starts_with(name) && text.get(name.len()) == Some(&0) {
            let at = ordinals.checked_add(i * 2)?;
            let ordinal = u16::from_le_bytes(image.get(at..at + 2)?.try_into().ok()?);
            return functions.checked_add(usize::from(ordinal) * 4).filter(|&e| e + 4 <= image.len());
        }
    }
    None
}

/// `GetRawInputData` for a mod, which may read it on a thread and a window of its own: while the menu
/// is open the mouse has not moved and no button has changed.
unsafe extern "system" fn raw_input_data(
    input: HRAWINPUT,
    command: u32,
    data: *mut core::ffi::c_void,
    size: *mut u32,
    header: u32,
) -> u32 {
    // SAFETY: the caller's arguments as they came, through this image's own import.
    let got = unsafe { GetRawInputData(input, command, data, size, header) };
    if command == RID_INPUT
        && !data.is_null()
        && got != u32::MAX
        && got as usize >= size_of::<RAWINPUTHEADER>() + size_of::<RAWMOUSE>()
        && crate::settings::is_open()
    {
        // SAFETY: the system has just written `got` bytes of a `RAWINPUT` there, enough for a mouse's;
        // the caller's buffer need not be aligned.
        unsafe {
            let raw = data.cast::<RAWINPUT>();
            if (&raw const (*raw).header.dwType).read_unaligned() == RIM_TYPEMOUSE {
                let mouse = &raw mut (*raw).data.mouse;
                mouse.write_unaligned(still(mouse.read_unaligned()));
            }
        }
    }
    got
}

/// `mouse` without its movement and buttons.
fn still(mouse: RAWMOUSE) -> RAWMOUSE {
    RAWMOUSE { usFlags: mouse.usFlags, ulExtraInformation: mouse.ulExtraInformation, ..Default::default() }
}

/// Aims user32's exports `GetAsyncKeyState` and `GetRawInputData` at ours, in this process alone.
/// Once, before any of the title's modules runs: a mod among them may look them up as it loads.
/// Without effect when no mod binds the mouse.
pub fn guard_mouse() {
    static ONCE: Once = Once::new();
    if !super::native_controls() {
        return;
    }
    ONCE.call_once(|| match aim() {
        Ok(()) => tracing::info!("settings menu: the mouse is kept from the controls mod while it is open"),
        Err(what) => tracing::warn!(what, "settings menu: the mouse reaches the controls mod too while it is open"),
    });
}

fn aim() -> Result<(), &'static str> {
    const GRANULE: usize = 0x1_0000;
    /// Room for one jump to ours.
    const JUMP: usize = 16;
    let ours: [(&[u8], usize); 2] = [
        (b"GetAsyncKeyState", async_key_state as *const () as usize),
        (b"GetRawInputData", raw_input_data as *const () as usize),
    ];
    let name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    // SAFETY: a terminated name; user32 is linked by this image and never unloaded.
    let base = unsafe { GetModuleHandleW(name.as_ptr()) } as usize;
    if base == 0 {
        return Err("user32 is not loaded");
    }
    let mut entries = [0usize; 2];
    let size = {
        // SAFETY: a loaded module starts with its headers, whose optional header gives its mapped
        // size, and all of a system module's image is readable; nothing writes it while this is read.
        let image = unsafe {
            let nt = base + ((base + 0x3C) as *const u32).read_unaligned() as usize;
            let size = ((nt + 0x50) as *const u32).read_unaligned() as usize;
            std::slice::from_raw_parts(base as *const u8, size)
        };
        for (entry, (name, _)) in entries.iter_mut().zip(&ours) {
            *entry = export_entry(image, name).ok_or("user32 lacks an export")?;
        }
        image.len()
    };
    // An export's address is a 32-bit offset up from the module, so the jumps to ours lie above it.
    let above = (base + size).next_multiple_of(GRANULE);
    let page = (0..0x4000usize)
        .map(|k| above + k * GRANULE)
        .take_while(|at| at - base < u32::MAX as usize - GRANULE)
        .find_map(|at| {
            // SAFETY: a fresh allocation at a free address, or null.
            let p = unsafe {
                mem::VirtualAlloc(at as *const _, 4096, mem::MEM_COMMIT | mem::MEM_RESERVE, mem::PAGE_READWRITE)
            };
            (!p.is_null()).then_some(p as usize)
        })
        .ok_or("no free page above user32")?;
    for (k, (_, to)) in ours.iter().enumerate() {
        // mov rax, to; jmp rax
        let mut code = [0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xE0];
        code[2..10].copy_from_slice(&(*to as u64).to_le_bytes());
        // SAFETY: the page is ours, writable and not shared yet, and holds both jumps.
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), (page + k * JUMP) as *mut u8, code.len()) };
    }
    let mut before = 0;
    // SAFETY: the page is ours; no thread runs in it before an entry names it.
    if unsafe { mem::VirtualProtect(page as *const _, 4096, mem::PAGE_EXECUTE_READ, &mut before) } == 0 {
        return Err("the jumps could not be made executable");
    }
    for (k, entry) in entries.iter().enumerate() {
        let entry = (base + entry) as *mut u32;
        // SAFETY: the entry lies in user32's image, aligned to four bytes, and a reader of it sees the
        // old address or the new one, both of which stay callable.
        unsafe {
            if mem::VirtualProtect(entry.cast(), 4, mem::PAGE_READWRITE, &mut before) == 0 {
                return Err("user32's export table could not be written");
            }
            AtomicU32::from_ptr(entry).store((page + k * JUMP - base) as u32, Ordering::Release);
            mem::VirtualProtect(entry.cast(), 4, before, &mut before);
        }
    }
    Ok(())
}

/// The procedure under [`gate`], by window.
static UNDER: Mutex<Option<HashMap<usize, isize>>> = Mutex::new(None);

/// Puts [`gate`] over the procedure of `hwnd` if that is neither `ours` nor was gated before (its
/// own thread's call). It stays: a second one over a procedure that calls the first would loop.
pub(super) fn cover(hwnd: HWND, ours: isize) {
    if !super::native_controls() {
        return;
    }
    let mut under = UNDER.lock().unwrap_or_else(|e| e.into_inner());
    let under = under.get_or_insert_with(HashMap::new);
    if under.contains_key(&(hwnd as usize)) {
        return;
    }
    // SAFETY: this thread's window; the procedure under ours is recorded before ours can run, as
    // only this thread runs either.
    unsafe {
        let top = wm::GetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC);
        if top == 0 || top == ours {
            return;
        }
        under.insert(hwnd as usize, top);
        wm::SetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC, gate as *const () as isize);
    }
    tracing::info!("settings menu: the mouse's messages go past the controls mod while it is open");
}

unsafe extern "system" fn gate(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    if is_mouse(message) && crate::settings::is_open() {
        return crate::modules::lifecycle::window_proc(hwnd, message, wparam, lparam);
    }
    let under = {
        let mut map = UNDER.lock().unwrap_or_else(|e| e.into_inner());
        map.as_mut().and_then(|m| {
            if message == wm::WM_NCDESTROY { m.remove(&(hwnd as usize)) } else { m.get(&(hwnd as usize)).copied() }
        })
    };
    // SAFETY: the window's earlier procedure, as `GetWindowLongPtrW` gave it; the message as it came.
    unsafe {
        match under {
            Some(under) => wm::CallWindowProcW(
                std::mem::transmute::<isize, wm::WNDPROC>(under),
                hwnd,
                message,
                wparam,
                lparam,
            ),
            None => wm::DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_is_kept_through_the_menu_and_until_it_is_let_go() {
        let held = AtomicU8::new(0);
        let left = button_bit(1);
        assert!(!kept(&held, left, false, true), "no menu: the press is the mod's");
        assert!(kept(&held, left, true, true));
        assert!(kept(&held, left, false, true), "the click that closed the menu is still down");
        assert!(!kept(&held, left, false, false));
        assert!(!kept(&held, left, false, true), "the next press is the mod's again");
    }

    #[test]
    fn raw_input_under_the_menu_has_neither_movement_nor_buttons() {
        let mut moved = RAWMOUSE { usFlags: 2, lLastX: 40, lLastY: -7, ulRawButtons: 1, ..Default::default() };
        moved.Anonymous.ulButtons = 1;
        let mouse = still(moved);
        assert_eq!((mouse.lLastX, mouse.lLastY, mouse.ulRawButtons, mouse.usFlags), (0, 0, 0, 2));
        // SAFETY: a union of plain integers of one size.
        assert_eq!(unsafe { mouse.Anonymous.ulButtons }, 0);
    }

    #[test]
    fn only_the_mouse_is_kept() {
        assert!([1, 2, 4, 5, 6].iter().all(|&vk| button_bit(vk) != 0));
        // VK_CANCEL lies among the buttons' codes; F10.
        assert_eq!((button_bit(3), button_bit(0x79)), (0, 0));
        assert!(is_mouse(wm::WM_INPUT) && is_mouse(wm::WM_MOUSEMOVE) && is_mouse(wm::WM_MOUSEWHEEL));
        assert!(is_mouse(wm::WM_SETCURSOR) && !is_mouse(wm::WM_KEYDOWN));
    }

    #[test]
    fn an_export_is_found_by_its_whole_name() {
        let mut image = vec![0u8; 0x200];
        let mut put = |at: usize, v: u32| image[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0x3C, 0x40); // the NT headers
        put(0x40 + 0x88, 0x100); // the export directory
        put(0x118, 2); // names
        put(0x11C, 0x130); // addresses
        put(0x120, 0x140); // names' addresses
        put(0x124, 0x150); // ordinals
        put(0x140, 0x160);
        put(0x144, 0x170);
        image[0x150..0x154].copy_from_slice(&[2, 0, 1, 0]);
        image[0x160..0x165].copy_from_slice(b"KeyUp");
        image[0x170..0x173].copy_from_slice(b"Key");
        assert_eq!(export_entry(&image, b"Key"), Some(0x134));
        assert_eq!(export_entry(&image, b"KeyUp"), Some(0x138));
        assert_eq!(export_entry(&image, b"Ke"), None);
        assert_eq!(export_entry(&image[..0x120], b"Key"), None);
    }
}
