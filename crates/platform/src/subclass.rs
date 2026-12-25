//! Standing in front of a window of Windows. By number: a program without a manifest gets a `comctl32` that lacks one of the names.
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Shell::SUBCLASSPROC;

// SetWindowSubclass, GetWindowSubclass, RemoveWindowSubclass and DefSubclassProc. Under those names the linker would take the ones with a name.

#[link(name = "comctl32", kind = "raw-dylib")]
unsafe extern "system" {
    #[link_ordinal(410)]
    pub(crate) fn subclass_set(h: HWND, f: SUBCLASSPROC, id: usize, data: usize) -> BOOL;
    #[link_ordinal(411)]
    pub(crate) fn subclass_get(h: HWND, f: SUBCLASSPROC, id: usize, data: *mut usize) -> BOOL;
    #[link_ordinal(412)]
    pub(crate) fn subclass_remove(h: HWND, f: SUBCLASSPROC, id: usize) -> BOOL;
    #[link_ordinal(413)]
    pub(crate) fn subclass_next(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT;
}
