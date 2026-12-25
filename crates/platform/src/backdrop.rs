//! The glass of Windows and its dark lists. Neither is documented, so every function is looked up and may be missing.
use smooth_core::color::Color;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Acrylic behind a whole window, which stays when another one is in front. `None` takes it away; `false` if Windows has none.
pub fn acrylic(h: isize, tint: Option<Color>) -> bool {
    #[repr(C)]
    struct Accent {
        state: u32,
        flags: u32,
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Data {
        what: u32,
        data: *mut Accent,
        size: usize,
    }
    const ACCENT_POLICY: u32 = 19;
    const ACRYLIC: u32 = 4;
    // The bytes are red, green, blue and alpha.
    let color = tint.map_or(0, |c| u32::from_le_bytes([c.r, c.g, c.b, c.a].map(|v| (v * 255.0).round() as u8)));
    let mut a = Accent { state: if tint.is_some() { ACRYLIC } else { 0 }, flags: 0, color, animation: 0 };
    let mut d = Data { what: ACCENT_POLICY, data: &mut a, size: size_of::<Accent>() };
    unsafe {
        let Some(f) = GetModuleHandleW(w!("user32.dll")).ok().and_then(|m| GetProcAddress(m, s!("SetWindowCompositionAttribute"))) else { return false };
        let f: unsafe extern "system" fn(HWND, *mut Data) -> BOOL = std::mem::transmute(f);
        f(crate::util::hwnd(h), &mut d).as_bool()
    }
}

/// Functions of the themes that have a number and no name.
fn themes(n: u16) -> FARPROC {
    unsafe { GetProcAddress(LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?, PCSTR(n as usize as _)) }
}
const ALLOW_FOR_WINDOW: u16 = 133;
const SET_APP_MODE: u16 = 135;
const REFRESH_POLICY: u16 = 104;

/// Whether the lists and menus of this process may be dark. `false` if Windows cannot do that: they stay light.
pub fn dark_lists(on: bool) -> bool {
    let (Some(mode), Some(refresh), Some(_)) = (themes(SET_APP_MODE), themes(REFRESH_POLICY), themes(ALLOW_FOR_WINDOW)) else { return false };
    const DEFAULT: i32 = 0;
    const FORCE_DARK: i32 = 2;
    unsafe {
        let mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(mode);
        let refresh: unsafe extern "system" fn() = std::mem::transmute(refresh);
        mode(if on { FORCE_DARK } else { DEFAULT });
        refresh();
    }
    true
}

/// One window of a list. With a name for its theme the list draws no marks and no bar behind the names of the columns: those are ours.
/// Dark only after `dark_lists(true)`.
pub(crate) fn plain(h: HWND, dark: bool) {
    if !dark {
        let _ = unsafe { SetWindowTheme(h, w!("Explorer"), None) };
        return;
    }
    let Some(f) = themes(ALLOW_FOR_WINDOW) else { return };
    unsafe {
        let f: unsafe extern "system" fn(HWND, BOOL) -> BOOL = std::mem::transmute(f);
        let _ = f(h, true.into());
        let _ = SetWindowTheme(h, w!("DarkMode_Explorer"), None);
        SendMessageW(h, WM_THEMECHANGED, None, None);
    }
}
