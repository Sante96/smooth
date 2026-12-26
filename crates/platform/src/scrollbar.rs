//! The scroll bars of a list of Windows, drawn like ours: a thin line that one can see past, and that grows under the pointer.
//! Windows still keeps the numbers; what it would draw and how it would follow the mouse is done here.
use crate::subclass::*;
use std::cell::Cell;
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use windows::Win32::UI::WindowsAndMessaging::*;

struct Bar {
    dark: bool,
    upright: bool,
    /// How much of it is taken by the names of the columns.
    top: Cell<i32>,
    hover: Cell<bool>,
    /// How far it has grown, from 0 to 1.
    grown: Cell<f32>,
    /// Where on the line the pointer holds it, and the position that gives.
    held: Cell<Option<(i32, i32)>>,
    /// The position the wheel leads it to.
    led: Cell<Option<i32>>,
    /// The way it goes while a place beside the line is pressed.
    push: Cell<Option<SCROLLBAR_COMMAND>>,
}
/// What a dark list has between its files. Without alpha it is light added to the glass. A light list is a white sheet.
const DARK: u32 = 0x19_1919;
const GROW: usize = 0x5301;
const PUSH: usize = 0x5302;

/// Where the line starts and how long it is, on a track this long. `None` if there is nothing to scroll.
fn line(track: i32, least: i32, s: &SCROLLINFO, pos: i32) -> Option<(i32, i32)> {
    let (all, way) = ((s.nMax - s.nMin + 1) as i64, way(s) as i64);
    if way <= 0 || track <= least {
        return None;
    }
    let len = (track as i64 * s.nPage as i64 / all).max(least as i64);
    Some((((track as i64 - len) * (pos - s.nMin).max(0).min(way as i32) as i64 / way) as i32, len as i32))
}
/// The position when the line starts there.
fn position(track: i32, len: i32, s: &SCROLLINFO, at: i32) -> i32 {
    let room = (track - len).max(1) as i64;
    s.nMin + ((at as i64).clamp(0, room) * way(s) as i64 / room) as i32
}
/// How far there is to scroll.
pub(crate) fn way(s: &SCROLLINFO) -> i32 {
    s.nMax - s.nMin + 1 - s.nPage.max(1) as i32
}

/// Take over one scroll bar. Doing it twice changes nothing.
pub(crate) fn dress(h: HWND, dark: bool) {
    unsafe {
        if subclass_get(h, Some(proc), 1, std::ptr::null_mut()).as_bool() {
            return;
        }
        let upright = GetWindowLongW(h, GWL_STYLE) & SBS_VERT != 0;
        let b =
            Rc::new(Bar { dark, upright, top: Default::default(), hover: Default::default(), grown: Default::default(), held: Default::default(), led: Default::default(), push: Default::default() });
        let p = Rc::into_raw(b);
        if !subclass_set(h, Some(proc), 1, p as usize).as_bool() {
            drop(Rc::from_raw(p));
        }
        let _ = InvalidateRect(Some(h), None, false);
    }
}

fn with<R>(h: HWND, f: impl FnOnce(&Bar) -> R) -> Option<R> {
    let mut p = 0;
    if !unsafe { subclass_get(h, Some(proc), 1, &mut p) }.as_bool() {
        return None;
    }
    // The list may take the bar away while it is being told something.
    let p = p as *const Bar;
    let b = unsafe {
        Rc::increment_strong_count(p);
        Rc::from_raw(p)
    };
    Some(f(&b))
}
/// The numbers of Windows, if it is one of ours and there is something to scroll.
pub(crate) fn numbers(h: HWND) -> Option<SCROLLINFO> {
    with(h, |b| b.now(h).map(|n| n.3))?
}
/// It stands beside the files, not beside the names of the columns, which are this high.
pub(crate) fn below(h: HWND, top: i32) {
    with(h, |b| {
        // What lies there is the list's. It has the bar in a window as large as the bar.
        let around = unsafe { GetParent(h) }.unwrap_or_default();
        // The list cuts that window as well, and then ours is gone.
        let mut cut = RECT::default();
        unsafe { GetWindowRgnBox(around, &mut cut) };
        if b.upright && (b.top.replace(top) != top || cut.top != top) {
            unsafe {
                let part = (top > 0).then(|| CreateRectRgn(0, top, i16::MAX as i32, i16::MAX as i32));
                SetWindowRgn(around, part, true);
                let _ = InvalidateRect(Some(h), None, false);
                let _ = InvalidateRect(GetParent(around).ok(), None, false);
            }
        }
    });
}
/// Whether the pointer moves it.
pub(crate) fn held(h: HWND) -> bool {
    with(h, |b| b.held.get().is_some() || b.push.get().is_some()).unwrap_or(false)
}
/// Bring the list there, as if the line had been pulled.
pub(crate) fn lead(h: HWND, pos: i32) {
    with(h, |b| {
        b.led.set(Some(pos));
        b.say(h, SB_THUMBTRACK, pos);
        b.led.set(None);
    });
}

impl Bar {
    /// Length and thickness of the window, and the size of things.
    fn size(&self, h: HWND) -> (i32, i32, f32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(h, &mut r) };
        let k = unsafe { GetDpiForWindow(h) } as f32 / 96.0;
        if self.upright {
            (r.bottom, r.right, k)
        } else {
            (r.right, r.bottom, k)
        }
    }
    /// Where the track begins, the line on it, how long it is and the numbers of Windows.
    fn now(&self, h: HWND) -> Option<(i32, (i32, i32), i32, SCROLLINFO)> {
        let mut s = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..Default::default() };
        unsafe { GetScrollInfo(h, SB_CTL, &mut s) }.ok()?;
        let (long, _, k) = self.size(h);
        let gap = (4.0 * k) as i32;
        let track = long - self.top.get() - 2 * gap;
        let pos = self.held.get().map_or(s.nPos, |d| d.1);
        Some((self.top.get() + gap, line(track, (28.0 * k) as i32, &s, pos)?, track, s))
    }
    fn say(&self, h: HWND, what: SCROLLBAR_COMMAND, pos: i32) {
        let m = if self.upright { WM_VSCROLL } else { WM_HSCROLL };
        let w = what.0 as usize & 0xffff | (pos as usize & 0xffff) << 16;
        if let Ok(p) = unsafe { GetParent(h) } {
            unsafe { SendMessageW(p, m, Some(WPARAM(w)), Some(LPARAM(h.0 as isize))) };
        }
    }
    fn wide(&self) -> bool {
        self.hover.get() || self.held.get().is_some() || self.push.get().is_some()
    }
    /// Grow or shrink. The timer is there only while something moves.
    fn grow(&self, h: HWND) {
        let to = if self.wide() { 1.0 } else { 0.0 };
        let mut moves = windows::core::BOOL(1);
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut moves as *mut _ as _), Default::default());
            let g = self.grown.get();
            self.grown.set(if moves.as_bool() { g + (to - g).clamp(-0.12, 0.12) } else { to });
            if self.grown.get() == to {
                let _ = KillTimer(Some(h), GROW);
            } else {
                SetTimer(Some(h), GROW, 15, None);
            }
            let _ = InvalidateRect(Some(h), None, false);
        }
    }
    fn paint(&self, h: HWND) {
        let (long, thick, k) = self.size(h);
        let g = self.grown.get();
        let g = g * g * (3.0 - 2.0 * g);
        let mut px = vec![if self.dark { DARK } else { u32::MAX }; (long * thick).max(0) as usize];
        if let Some((gap, (at, len), track, _)) = self.now(h) {
            let w = (3.0 + 5.0 * g) * k;
            // It grows away from the edge.
            let mid = thick as f32 - 4.0 * k - w / 2.0;
            let ink = if self.held.get().is_some() { 0.8 } else { 0.36 + 0.24 * g };
            // How much of a pixel lies in a bar with round ends.
            let cover = |a: f32, b: f32, from: i32, len: i32| {
                let (from, to) = (from as f32 + w / 2.0, (from + len) as f32 - w / 2.0);
                (w / 2.0 + 0.5 - (a - a.clamp(from, to.max(from))).hypot(b - mid)).clamp(0.0, 1.0)
            };
            for (i, p) in px.iter_mut().enumerate() {
                let (x, y) = if self.upright { (i as i32 % thick, i as i32 / thick) } else { (i as i32 % long, i as i32 / long) };
                let (a, b) = if self.upright { (y, x) } else { (x, y) };
                let (a, b) = (a as f32 + 0.5, b as f32 + 0.5);
                let v = (cover(a, b, gap, track) * 0.07 * g).max(cover(a, b, gap + at, len) * ink);
                let v = (v * 255.0).round() as u32;
                *p = if self.dark { (v << 24) | ((v + (DARK & 255) * (255 - v) / 255) * 0x01_0101) } else { 0xff00_0000 | ((255 - v) * 0x01_0101) };
            }
        }
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let (w, y) = if self.upright { (thick, long) } else { (long, thick) };
            let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -y, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let info = BITMAPINFO { bmiHeader: head, ..Default::default() };
            // Only a picture that is copied keeps its alpha.
            let mut bits = std::ptr::null_mut();
            if let Ok(pic) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
                let from = CreateCompatibleDC(Some(dc));
                let old = SelectObject(from, pic.into());
                let _ = BitBlt(dc, 0, 0, w, y, Some(from), 0, 0, SRCCOPY);
                SelectObject(from, old);
                let _ = DeleteDC(from);
                let _ = DeleteObject(pic.into());
            }
            let _ = EndPaint(h, &ps);
        }
    }
    /// The pointer is there, along the bar, in its window.
    fn point(&self, h: HWND, at: i32) {
        let Some((_, (_, len), track, s)) = self.now(h) else { return };
        if let Some((grip, was)) = self.held.get() {
            let pos = position(track, len, &s, at - grip);
            if pos != was {
                self.held.set(Some((grip, pos)));
                self.say(h, SB_THUMBTRACK, pos);
            }
        }
    }
    fn press(&self, h: HWND, at: i32) {
        let Some((gap, (from, len), _, s)) = self.now(h) else { return };
        unsafe { SetCapture(h) };
        let on = at - gap - from;
        if (0..len).contains(&on) {
            // `point` counts from the start of the window, the line from the end of the gap.
            self.held.set(Some((gap + on, s.nPos)));
        } else {
            self.push.set(Some(if on < 0 { SB_PAGEUP } else { SB_PAGEDOWN }));
            self.go_on(h, 350);
        }
        self.grow(h);
    }
    /// One page further, until the line is under the pointer.
    fn go_on(&self, h: HWND, wait: u32) {
        let (Some(way), Some((gap, (from, len), ..))) = (self.push.get(), self.now(h)) else { return };
        let mut p = POINT::default();
        let at = unsafe {
            let m = GetMessagePos();
            // The place of the press first, then wherever the pointer is.
            if wait > 100 {
                (p.x, p.y) = (m as i16 as i32, (m >> 16) as i16 as i32)
            } else {
                drop(GetCursorPos(&mut p))
            }
            let _ = ScreenToClient(h, &mut p);
            if self.upright {
                p.y
            } else {
                p.x
            }
        } - gap
            - from;
        if if way == SB_PAGEUP { at < 0 } else { at >= len } {
            self.say(h, way, 0);
        }
        unsafe { SetTimer(Some(h), PUSH, wait, None) };
    }
    fn let_go(&self, h: HWND) {
        unsafe {
            let _ = KillTimer(Some(h), PUSH);
        }
        if let Some((_, pos)) = self.held.get() {
            self.say(h, SB_THUMBPOSITION, pos);
        }
        if self.held.take().is_some() | self.push.take().is_some() {
            self.say(h, SB_ENDSCROLL, 0);
        }
        self.grow(h);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, data: usize) -> LRESULT {
    let p = data as *const Bar;
    // The list may take the bar away while it is being told something.
    Rc::increment_strong_count(p);
    let b = Rc::from_raw(p);
    let at = if b.upright { l.0 >> 16 } else { l.0 } as i16 as i32;
    let again = || {
        let _ = InvalidateRect(Some(h), None, false);
    };
    match m {
        WM_PAINT => b.paint(h),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => {
            if !b.hover.replace(true) {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                b.grow(h);
            }
            b.point(h, at);
        }
        WM_MOUSELEAVE => {
            b.hover.set(false);
            b.grow(h);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => b.press(h, at),
        // What was held is let go of when the capture goes.
        WM_LBUTTONUP => drop(ReleaseCapture()),
        WM_CAPTURECHANGED => b.let_go(h),
        WM_TIMER if w.0 == GROW => b.grow(h),
        WM_TIMER if w.0 == PUSH => b.go_on(h, 45),
        // Windows would draw its own bar with these.
        SBM_SETSCROLLINFO => {
            let r = subclass_next(h, m, WPARAM(0), l);
            again();
            return r;
        }
        SBM_SETPOS => {
            let r = subclass_next(h, m, w, LPARAM(0));
            again();
            return r;
        }
        SBM_SETRANGEREDRAW => {
            let r = subclass_next(h, SBM_SETRANGE, w, l);
            again();
            return r;
        }
        // Windows knows of this only when it follows the mouse itself.
        SBM_GETSCROLLINFO => {
            let r = subclass_next(h, m, w, l);
            if let (Some(pos), Some(s)) = (b.led.get().or(b.held.get().map(|d| d.1)), (l.0 as *mut SCROLLINFO).as_mut()) {
                if s.fMask.contains(SIF_TRACKPOS) {
                    s.nTrackPos = pos;
                }
            }
            return r;
        }
        WM_ENABLE | WM_SIZE | WM_THEMECHANGED | SBM_ENABLE_ARROWS => {
            let r = subclass_next(h, m, w, l);
            again();
            return r;
        }
        WM_NCDESTROY => {
            let _ = subclass_remove(h, Some(proc), 1);
            drop(Rc::from_raw(p));
            return subclass_next(h, m, w, l);
        }
        _ => return subclass_next(h, m, w, l),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_line_and_the_position_agree() {
        let s = SCROLLINFO { nMin: 0, nMax: 999, nPage: 100, ..Default::default() };
        assert_eq!(line(500, 28, &s, 0), Some((0, 50)));
        assert_eq!(line(500, 28, &s, 900), Some((450, 50)));
        // The list has become shorter and does not know yet.
        assert_eq!(line(500, 28, &s, 5000), Some((450, 50)));
        assert_eq!((position(500, 50, &s, -9), position(500, 50, &s, 225), position(500, 50, &s, 9999)), (0, 450, 900));
        // Very many files: still something to take hold of.
        assert_eq!(line(500, 28, &SCROLLINFO { nMax: i32::MAX - 1, nPage: 500, ..s }, 0), Some((0, 28)));
        // All of it can be seen, or there is no room for a line.
        assert_eq!(line(500, 28, &SCROLLINFO { nPage: 1000, ..s }, 0), None);
        assert_eq!(line(20, 28, &s, 0), None);
    }
}
