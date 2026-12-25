//! The marks in a list of Windows, drawn by us: what is selected is painted into the list itself, so that it scrolls with the files;
//! what lies under the pointer is only told, for a mark that glides. Where the files are, the list says to screen readers, and to us.
use crate::subclass::*;
use smooth_core::color::Color;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use windows::core::Interface;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::IDispatch;
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use windows::Win32::UI::WindowsAndMessaging::*;

/// Where the thing under the pointer is: left, top, right, bottom, in pixels of the window all this is in.
pub(crate) type Tell = Rc<dyn Fn(Option<[i32; 4]>)>;

struct Eye {
    dark: bool,
    accent: Rc<Cell<Color>>,
    tell: Tell,
    list: OnceCell<IAccessible>,
    /// The one under the pointer, on the screen.
    on: Cell<Option<RECT>>,
    tracked: Cell<bool>,
    /// There may be scroll bars that are not ours yet.
    bars: Cell<bool>,
}
const LOOK: usize = 0x5303;

/// Mark the files of this list. Doing it twice changes nothing.
pub(crate) fn watch(h: HWND, dark: bool, accent: Rc<Cell<Color>>, tell: Tell) {
    unsafe {
        if subclass_get(h, Some(proc), 1, std::ptr::null_mut()).as_bool() {
            return;
        }
        let e = Eye { dark, accent, tell, list: OnceCell::new(), on: Cell::new(None), tracked: Cell::new(false), bars: Cell::new(false) };
        let p = Rc::into_raw(Rc::new(e));
        if !subclass_set(h, Some(proc), 1, p as usize).as_bool() {
            drop(Rc::from_raw(p));
        }
    }
}

unsafe fn role(a: &IAccessible) -> u32 {
    a.get_accRole(&VARIANT::from(CHILDID_SELF as i32)).ok().and_then(|v| i32::try_from(&v).ok()).unwrap_or(0) as u32
}
unsafe fn place(a: &IAccessible) -> Option<RECT> {
    let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
    a.accLocation(&mut x, &mut y, &mut w, &mut h, &VARIANT::from(CHILDID_SELF as i32)).ok()?;
    Some(RECT { left: x, top: y, right: x + w, bottom: y + h })
}

/// One thing, several, or none.
fn selected(v: &VARIANT) -> Vec<IAccessible> {
    if let Ok(d) = IDispatch::try_from(v) {
        return d.cast().into_iter().collect();
    }
    let mut all = vec![];
    if let Ok(e) = windows::core::IUnknown::try_from(v).and_then(|u| u.cast::<IEnumVARIANT>()) {
        let mut one = [VARIANT::default()];
        let mut n = 0;
        while unsafe { e.Next(&mut one, &mut n) }.is_ok() && n == 1 {
            all.extend(IDispatch::try_from(&one[0]).ok().and_then(|d| d.cast::<IAccessible>().ok()));
            one = Default::default();
        }
    }
    all
}
/// How much of a pixel with this middle belongs to a box with round corners.
fn cover(x: f32, y: f32, w: f32, h: f32, round: f32) -> f32 {
    let (a, b) = ((x - w / 2.0).abs() - w / 2.0 + round, (y - h / 2.0).abs() - h / 2.0 + round);
    (0.5 + round - a.max(b).min(0.0) - a.max(0.0).hypot(b.max(0.0))).clamp(0.0, 1.0)
}
/// Lay a box in this colour behind what is there. A dark list has no alpha between its files, so their pictures keep their colours.
/// A light one is a white sheet all over, and there the box lies on top.
unsafe fn blend(dc: HDC, [x, y, w, h]: [i32; 4], round: f32, c: Color, dark: bool) {
    if w <= 0 || h <= 0 {
        return;
    }
    let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    let Ok(pic) = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
    let mem = CreateCompatibleDC(Some(dc));
    let old = SelectObject(mem, pic.into());
    if BitBlt(mem, 0, 0, w, h, Some(dc), x, y, SRCCOPY).is_ok() {
        let _ = GdiFlush();
        for (i, p) in std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize).iter_mut().enumerate() {
            let a = 0.32 * cover((i as i32 % w) as f32 + 0.5, (i as i32 / w) as f32 + 0.5, w as f32, h as f32, round);
            let was = p.to_le_bytes().map(|v| v as f32);
            let new = [c.b, c.g, c.r, 1.0].map(|v| v * a * 255.0);
            let (keep, add) = if dark { (1.0, 1.0 - was[3] / 255.0) } else { (1.0 - a, 1.0) };
            *p = u32::from_le_bytes(std::array::from_fn(|n| (was[n] * keep + new[n] * add).round().min(255.0) as u8));
        }
        let _ = BitBlt(dc, x, y, w, h, Some(mem), 0, 0, SRCCOPY);
    }
    SelectObject(mem, old);
    let _ = DeleteDC(mem);
    let _ = DeleteObject(pic.into());
}

impl Eye {
    /// The smallest thing at this place on the screen that is wanted, and where it is.
    fn find(&self, h: HWND, p: POINT, wanted: impl Fn(u32, &RECT) -> bool) -> Option<(IAccessible, RECT)> {
        unsafe {
            let mut all: Option<IAccessible> = None;
            AccessibleObjectFromWindow(h, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut all as *mut _ as _).ok()?;
            // Down to the smallest thing there, then up again: a picture and a name lie in their file.
            let mut a = all?;
            for _ in 0..12 {
                let Some(next) = a.accHitTest(p.x, p.y).ok().and_then(|v| IDispatch::try_from(&v).ok()).and_then(|d| d.cast::<IAccessible>().ok()) else { break };
                if next == a {
                    break;
                }
                a = next;
            }
            for _ in 0..12 {
                if let Some(r) = place(&a).filter(|r| wanted(role(&a), r)) {
                    return Some((a, r));
                }
                a = a.accParent().ok()?.cast().ok()?;
            }
            None
        }
    }
    /// Where the names of the columns end. They are a list of their own, on top of what is scrolled halfway out.
    fn head(&self, h: HWND, x: i32, all: &RECT) -> Option<i32> {
        let (y, half) = (all.top + 4, (all.bottom - all.top) / 2);
        self.find(h, POINT { x, y }, |w, r| w == ROLE_SYSTEM_LIST && r.top == all.top && r.bottom - r.top < half).map(|f| f.1.bottom)
    }
    fn item(&self, h: HWND, p: POINT) -> Option<RECT> {
        let mut r = self.find(h, p, |w, _| w == ROLE_SYSTEM_LISTITEM)?.1;
        let mut all = RECT::default();
        unsafe { GetWindowRect(h, &mut all) }.ok()?;
        r.top = r.top.max(self.head(h, p.x, &all).unwrap_or(r.top));
        Some(r)
    }
    fn set(&self, h: HWND, r: Option<RECT>) {
        if self.on.replace(r) == r {
            return;
        }
        (self.tell)(r.map(|r| {
            let mut p = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
            unsafe { MapWindowPoints(None, Some(GetAncestor(h, GA_ROOT)), &mut p) };
            [p[0].x, p[0].y, p[1].x, p[1].y]
        }));
    }
    /// Paint over what is selected, where the list has just painted.
    fn select(&self, h: HWND, fresh: HRGN) -> Option<()> {
        unsafe {
            let mut z = RECT::default();
            GetWindowRect(h, &mut z).ok()?;
            let list = match self.list.get() {
                Some(l) => l,
                None => {
                    // Whatever is in the middle, the list is around it.
                    let l = self.find(h, POINT { x: (z.left + z.right) / 2, y: (z.top + z.bottom) / 2 }, |w, r| w == ROLE_SYSTEM_LIST && *r == z)?.0;
                    self.list.get_or_init(|| l)
                }
            };
            let all = selected(&list.accSelection().ok()?);
            let places: Vec<RECT> = all.iter().filter_map(|a| place(a)).filter(|r| r.bottom > z.top && r.top < z.bottom).collect();
            if places.is_empty() {
                return None;
            }
            let k = GetDpiForWindow(h) as f32 / 96.0;
            let dc = GetDC(Some(h));
            SelectClipRgn(dc, Some(fresh));
            if let Some(y) = places.iter().find(|r| r.top < z.top + (40.0 * k) as i32).and_then(|r| self.head(h, r.left + 20, &z)) {
                ExcludeClipRect(dc, 0, 0, z.right - z.left, y - z.top);
            }
            for r in places {
                blend(dc, [r.left - z.left, r.top - z.top, r.right - r.left, r.bottom - r.top], 6.0 * k, self.accent.get(), self.dark);
            }
            ReleaseDC(Some(h), dc);
        }
        Some(())
    }
}

unsafe extern "system" fn bar(h: HWND, dark: LPARAM) -> windows::core::BOOL {
    if crate::wins::class(h) == "ScrollBar" {
        crate::scrollbar::dress(h, dark.0 != 0);
    }
    true.into()
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, data: usize) -> LRESULT {
    let p = data as *const Eye;
    // The list may go while it is being asked.
    Rc::increment_strong_count(p);
    let e = Rc::from_raw(p);
    match m {
        WM_MOUSEMOVE => {
            if !e.tracked.replace(true) {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            let _ = ClientToScreen(h, &mut p);
            if w.0 as u32 & (MK_LBUTTON.0 | MK_RBUTTON.0 | MK_MBUTTON.0) != 0 {
                // Something is being dragged, or a frame drawn around files.
                e.set(h, None);
            } else if !e.on.get().is_some_and(|r| PtInRect(&r, p).as_bool()) {
                e.set(h, e.item(h, p));
            }
        }
        WM_MOUSELEAVE => {
            e.tracked.set(false);
            e.set(h, None);
        }
        // The files move away under the pointer.
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            if e.on.get().is_some() {
                e.set(h, None);
                SetTimer(Some(h), LOOK, 150, None);
            }
        }
        // Something looks different, so maybe something else is there now.
        WM_PAINT => {
            if e.on.get().is_some() {
                SetTimer(Some(h), LOOK, 150, None);
            }
            if e.bars.take() {
                let _ = EnumChildWindows(Some(h), Some(bar), LPARAM(e.dark as isize));
            }
            let fresh = CreateRectRgn(0, 0, 0, 0);
            GetUpdateRgn(h, fresh, false);
            let r = subclass_next(h, m, w, l);
            e.select(h, fresh);
            let _ = DeleteObject(fresh.into());
            return r;
        }
        WM_TIMER if w.0 == LOOK => {
            let _ = KillTimer(Some(h), LOOK);
            let mut p = POINT::default();
            if e.tracked.get() && GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == h {
                e.set(h, e.item(h, p));
            }
            return LRESULT(0);
        }
        // Another way to look at the files has scroll bars of its own.
        WM_PARENTNOTIFY if w.0 as u32 & 0xffff == WM_CREATE => {
            e.bars.set(true);
        }
        WM_NCDESTROY => {
            let _ = subclass_remove(h, Some(proc), 1);
            e.set(h, None);
            drop(Rc::from_raw(p));
        }
        _ => {}
    }
    subclass_next(h, m, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_box_has_round_corners() {
        let at = |x, y| cover(x, y, 80.0, 40.0, 6.0);
        assert_eq!((at(40.5, 20.5), at(0.5, 20.5), at(0.5, 0.5)), (1.0, 1.0, 0.0));
    }
}
