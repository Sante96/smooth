//! The marks in a list of Windows, drawn by us: what is selected is painted into the list itself, so that it scrolls with the files;
//! what lies under the pointer, or under files that are dragged, is only told, for a mark that glides. Where the files are, the list says to screen readers, and to us.
use crate::subclass::*;
use crate::titles;
use smooth_core::color::Color;
use std::cell::{Cell, OnceCell};
use std::rc::{Rc, Weak};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{IDataObject, IDispatch, IServiceProvider};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{BHID_SFUIObject, IFolderView2, IShellItem, SIGDN_NORMALDISPLAY};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Where the thing under the pointer is: left, top, right, bottom, in pixels of the window all this is in.
/// Whether files would be dropped into it comes second.
pub(crate) type Tell = Box<dyn Fn(Option<[i32; 4]>, bool)>;

/// A group is about to be opened or closed; then with where it begins in the list and by how much all below it moves, down if positive.
pub(crate) type Fold = Box<dyn Fn(Option<(i32, i32)>)>;

/// What can be marked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mark {
    File,
    /// One that takes the files that are dragged over it.
    Goal,
    /// The name of a column.
    Column,
    /// The name of a group.
    Group,
}

struct Eye {
    dark: bool,
    accent: Rc<Cell<Color>>,
    tell: Tell,
    folds: Fold,
    view: Option<IFolderView2>,
    list: OnceCell<IAccessible>,
    /// The one under the pointer, on the screen.
    on: Cell<Option<(RECT, Mark)>>,
    /// Files are being dragged over the list.
    dragged: Cell<bool>,
    /// Whether the last file they were over takes them.
    takes: Cell<(i32, bool)>,
    /// Whether we hear about that.
    drops: Cell<bool>,
    tracked: Cell<bool>,
    /// There may be scroll bars that are not ours yet.
    bars: Cell<bool>,
}
const LOOK: usize = 0x5303;

/// Mark the files of this list. Doing it twice changes nothing.
pub(crate) fn watch(h: HWND, dark: bool, accent: Rc<Cell<Color>>, view: Option<IFolderView2>, tell: Tell, folds: Fold) {
    unsafe {
        if subclass_get(h, Some(proc), 1, std::ptr::null_mut()).as_bool() {
            return;
        }
        let e = Eye {
            dark,
            accent,
            tell,
            folds,
            view,
            list: OnceCell::new(),
            on: Cell::new(None),
            dragged: Cell::new(false),
            takes: Cell::new((-1, false)),
            drops: Cell::new(false),
            tracked: Cell::new(false),
            bars: Cell::new(false),
        };
        let p = Rc::into_raw(Rc::new(e));
        if !subclass_set(h, Some(proc), 1, p as usize).as_bool() {
            drop(Rc::from_raw(p));
        }
    }
}

fn number(v: Result<VARIANT>) -> u32 {
    v.ok().and_then(|v| i32::try_from(&v).ok()).unwrap_or(0) as u32
}
pub(crate) fn role(a: &IAccessible) -> u32 {
    number(unsafe { a.get_accRole(&VARIANT::from(CHILDID_SELF as i32)) })
}
pub(crate) fn state(a: &IAccessible) -> u32 {
    number(unsafe { a.get_accState(&VARIANT::from(CHILDID_SELF as i32)) })
}
pub(crate) fn name(a: &IAccessible) -> String {
    unsafe { a.get_accName(&VARIANT::from(CHILDID_SELF as i32)) }.unwrap_or_default().to_string()
}
pub(crate) fn place(a: &IAccessible) -> Option<RECT> {
    let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
    unsafe { a.accLocation(&mut x, &mut y, &mut w, &mut h, &VARIANT::from(CHILDID_SELF as i32)) }.ok()?;
    Some(RECT { left: x, top: y, right: x + w, bottom: y + h })
}
fn up(a: &IAccessible) -> Option<IAccessible> {
    unsafe { a.accParent() }.ok()?.cast().ok()
}
/// Its place among the files.
fn index(a: &IAccessible) -> Option<i32> {
    unsafe {
        let p: IRawElementProviderSimple = a.cast::<IServiceProvider>().ok()?.QueryService::<IAccessibleEx>(&IAccessibleEx::IID).ok()?.cast().ok()?;
        BSTR::try_from(&p.GetPropertyValue(UIA_AutomationIdPropertyId).ok()?).ok()?.to_string().parse().ok()
    }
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
/// Change this part of a picture, pixel by pixel.
unsafe fn retouch(dc: HDC, [x, y, w, h]: [i32; 4], f: impl FnOnce(HDC, &mut [u32])) {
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
        f(mem, std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize));
        let _ = GdiFlush();
        let _ = BitBlt(dc, x, y, w, h, Some(mem), 0, 0, SRCCOPY);
    }
    SelectObject(mem, old);
    let _ = DeleteDC(mem);
    let _ = DeleteObject(pic.into());
}
/// Lay a box in this colour behind what is there. A dark list has no alpha between its files, so their pictures keep their colours.
/// A light one is a white sheet all over, and there the box lies on top.
unsafe fn blend(dc: HDC, at: [i32; 4], round: f32, c: Color, dark: bool) {
    let (w, h) = (at[2], at[3]);
    retouch(dc, at, |_, bits| {
        for (i, p) in bits.iter_mut().enumerate() {
            let a = 0.32 * cover((i as i32 % w) as f32 + 0.5, (i as i32 / w) as f32 + 0.5, w as f32, h as f32, round);
            let was = p.to_le_bytes().map(|v| v as f32);
            let new = [c.b, c.g, c.r, 1.0].map(|v| v * a * 255.0);
            let (keep, add) = if dark { (1.0, 1.0 - was[3] / 255.0) } else { (1.0 - a, 1.0) };
            *p = u32::from_le_bytes(std::array::from_fn(|n| (was[n] * keep + new[n] * add).round().min(255.0) as u8));
        }
    });
}

/// Letters as wide as they were drawn, not fitted to whole pixels.
const CLEARTYPE_NATURAL_QUALITY: FONT_QUALITY = FONT_QUALITY(6);
/// Writes on an empty piece of a list.
pub(crate) struct Ink {
    pub dc: HDC,
    theme: HTHEME,
}
/// Empty this part of the list and draw it anew.
pub(crate) fn strip(dc: HDC, r: RECT, dark: bool, f: impl FnOnce(&Ink)) {
    unsafe {
        retouch(dc, [r.left, r.top, r.right - r.left, r.bottom - r.top], |mem, bits| {
            // What the list has between its files.
            bits.fill(if dark { 0x0019_1919 } else { 0xffff_ffff });
            let ink = Ink { dc: mem, theme: OpenThemeData(None, w!("CompositedWindow::Window")) };
            SetBkMode(mem, TRANSPARENT);
            f(&ink);
            let _ = CloseThemeData(ink.theme);
        });
    }
}
impl Ink {
    /// One line of text. Where it ends, or how wide it is from the left of `r` if it stands on the right.
    pub fn text(&self, s: &str, r: RECT, size: f32, bold: bool, right: bool, c: Color) -> i32 {
        let side = if right { DT_RIGHT } else { DT_LEFT };
        self.write(s, r, (w!("Segoe UI"), size, if bold { 600 } else { 400 }), side, c)
    }
    pub fn icon(&self, s: &str, r: RECT, size: f32, c: Color) {
        self.write(s, r, (w!("Segoe MDL2 Assets"), size, 400), DT_CENTER, c);
    }
    fn write(&self, s: &str, mut r: RECT, (font, size, weight): (PCWSTR, f32, i32), side: DRAW_TEXT_FORMAT, c: Color) -> i32 {
        if r.right <= r.left || s.is_empty() {
            return r.left;
        }
        unsafe {
            let font = CreateFontW(-size.round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_NATURAL_QUALITY, 0, font);
            let old = SelectObject(self.dc, font.into());
            let words: Vec<u16> = s.encode_utf16().collect();
            let mut z = SIZE::default();
            let _ = GetTextExtentPoint32W(self.dc, &words, &mut z);
            let color = COLORREF(u32::from_le_bytes([c.r, c.g, c.b, 0.0].map(|v| (v * 255.0).round() as u8)));
            let o = DTTOPTS { dwSize: size_of::<DTTOPTS>() as u32, dwFlags: DTT_COMPOSITED | DTT_TEXTCOLOR, crText: color, ..Default::default() };
            let (left, wide) = (r.left, r.right - r.left);
            let _ = DrawThemeTextEx(self.theme, self.dc, 0, 0, &words, side | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS, &mut r, Some(&o));
            SelectObject(self.dc, old);
            let _ = DeleteObject(font.into());
            left + z.cx.min(wide)
        }
    }
}
/// A line across, from `x` to `end`.
pub(crate) fn rule(dc: HDC, x: i32, end: i32, y: i32, thick: i32, c: Color) {
    let new = [c.b, c.g, c.r, 1.0].map(|v| v * c.a * 255.0);
    unsafe {
        retouch(dc, [x, y, end - x, thick], |_, bits| {
            for p in bits {
                let was = p.to_le_bytes();
                *p = u32::from_le_bytes(std::array::from_fn(|n| (was[n] as f32 * (1.0 - c.a) + new[n]).round().min(255.0) as u8));
            }
        });
    }
}

impl Eye {
    /// The smallest thing at this place on the screen that is wanted, and where it is.
    fn find(&self, h: HWND, p: POINT, wanted: impl Fn(&IAccessible, &RECT) -> bool) -> Option<(IAccessible, RECT)> {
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
                if let Some(r) = place(&a).filter(|r| wanted(&a, r)) {
                    return Some((a, r));
                }
                a = up(&a)?;
            }
            None
        }
    }
    /// Where the names of the columns end. They are a list of their own, on top of what is scrolled halfway out.
    fn head(&self, h: HWND, x: i32, all: &RECT) -> Option<i32> {
        let (y, half) = (all.top + 4, (all.bottom - all.top) / 2);
        self.find(h, POINT { x, y }, |a, r| role(a) == ROLE_SYSTEM_LIST && r.top == all.top && r.bottom - r.top < half).map(|f| f.1.bottom)
    }
    fn item(&self, h: HWND, p: POINT) -> Option<(RECT, Mark)> {
        let title = |a: &IAccessible| role(a) == ROLE_SYSTEM_GROUPING && up(a).is_some_and(|b| role(&b) == ROLE_SYSTEM_GROUPING);
        let (a, mut r) = self.find(h, p, |a, _| matches!(role(a), ROLE_SYSTEM_LISTITEM | ROLE_SYSTEM_SPLITBUTTON) || title(a))?;
        let mut m = match role(&a) {
            ROLE_SYSTEM_SPLITBUTTON => return Some((r, Mark::Column)),
            ROLE_SYSTEM_LISTITEM => Mark::File,
            _ => {
                r = titles::group(&a, scale(h))?.1;
                if self.dragged.get() || !unsafe { PtInRect(&r, p) }.as_bool() {
                    return None;
                }
                Mark::Group
            }
        };
        if self.dragged.get() {
            let n = index(&a)?;
            if self.takes.get().0 != n {
                self.takes.set((n, self.takes(n, &name(&a))));
            }
            if !self.takes.get().1 {
                return None;
            }
            m = Mark::Goal;
        }
        let mut all = RECT::default();
        unsafe { GetWindowRect(h, &mut all) }.ok()?;
        r.top = r.top.max(self.head(h, p.x, &all).unwrap_or(r.top));
        Some((r, m))
    }
    /// Windows says of every file that it does, but only some have something to do it with.
    fn takes(&self, n: i32, name: &str) -> bool {
        let Some(i) = self.view.as_ref().and_then(|v| unsafe { v.GetItem::<IShellItem>(n) }.ok()) else { return false };
        // The number is not documented to be the one of the view.
        let known = unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY) }.map(crate::util::take).is_ok_and(|n| n == name);
        known && unsafe { i.BindToHandler::<_, IDropTarget>(None, &BHID_SFUIObject) }.is_ok()
    }
    fn set(&self, h: HWND, r: Option<(RECT, Mark)>) {
        let was = self.on.replace(r);
        if was == r {
            return;
        }
        let here = |r: RECT, to: HWND| {
            let mut p = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
            unsafe { MapWindowPoints(None, Some(to), &mut p) };
            [p[0].x, p[0].y, p[1].x, p[1].y]
        };
        // The name of a column shows that it has a menu.
        for (r, _) in [was, r].into_iter().flatten().filter(|r| r.1 == Mark::Column) {
            let [left, top, right, bottom] = here(r, h);
            let _ = unsafe { InvalidateRect(Some(h), Some(&RECT { left, top, right, bottom }), false) };
        }
        (self.tell)(r.map(|r| here(r.0, unsafe { GetAncestor(h, GA_ROOT) })), r.is_some_and(|r| r.1 == Mark::Goal));
    }
    /// Open or close the group whose name is there.
    fn fold(&self, h: HWND, p: POINT) -> bool {
        let Some((_, Mark::Group)) = self.item(h, p) else { return false };
        let Some((a, _)) = self.find(h, p, |a, _| role(a) == ROLE_SYSTEM_GROUPING) else { return false };
        let ends = || Some((place(&a)?, place(&up(&a)?)?.bottom));
        let was = ends();
        (self.folds)(None);
        let done = unsafe { a.accDoDefaultAction(&VARIANT::from(CHILDID_SELF as i32)) }.is_ok();
        let mut z = RECT::default();
        let _ = unsafe { GetWindowRect(h, &mut z) };
        // If the list had to scroll as well, there is no simple way from one to the other.
        let by = was.zip(ends()).filter(|(a, b)| a.0 == b.0).map_or((0, 0), |(a, b)| (a.0.bottom - z.top, b.1 - a.1));
        (self.folds)(Some(by));
        done
    }
    fn list(&self, h: HWND, z: &RECT) -> Option<&IAccessible> {
        if self.list.get().is_none() {
            // Whatever is in the middle, the list is around it.
            let l = self.find(h, POINT { x: (z.left + z.right) / 2, y: (z.top + z.bottom) / 2 }, |a, r| role(a) == ROLE_SYSTEM_LIST && r == z)?.0;
            let _ = self.list.set(l);
        }
        self.list.get()
    }
    /// Paint what is selected and the names, where the list has just painted.
    fn paint(&self, h: HWND, dc: HDC, fresh: &RECT) -> Option<()> {
        unsafe {
            let mut z = RECT::default();
            GetWindowRect(h, &mut z).ok()?;
            let list = self.list(h, &z)?;
            let k = scale(h);
            for r in selected(&list.accSelection().unwrap_or_default()).iter().filter_map(place).filter(|r| r.bottom > z.top && r.top < z.bottom) {
                blend(dc, [r.left - z.left, r.top - z.top, r.right - r.left, r.bottom - r.top], 6.0 * k, self.accent.get(), self.dark);
            }
            titles::draw(dc, list, self.view.as_ref(), [&z, fresh], (k, self.dark, self.accent.get()), self.on.get());
        }
        Some(())
    }
}
fn scale(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h) as f32 / 96.0 }
}

/// Where files are dropped on the list: Windows does it, we only look on.
#[implement(IDropTarget)]
struct Goal {
    under: IDropTarget,
    h: HWND,
    eye: Weak<Eye>,
}
impl Goal {
    fn look(&self, at: Option<&POINTL>) {
        let Some(e) = self.eye.upgrade() else { return };
        e.dragged.set(at.is_some());
        if at.is_none() {
            e.takes.set((-1, false));
        }
        e.set(self.h, at.and_then(|p| e.item(self.h, POINT { x: p.x, y: p.y })));
    }
    unsafe fn then(&self, r: Result<()>, at: &POINTL, what: *mut DROPEFFECT) -> Result<()> {
        // Nothing would happen there.
        let none = r.is_err() || what.is_null() || (*what).0 & 7 == 0;
        self.look((!none).then_some(at));
        r
    }
}
impl IDropTarget_Impl for Goal_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, what: *mut DROPEFFECT) -> Result<()> {
        unsafe { self.then(self.under.DragEnter(d.as_ref(), keys, *at, what), at, what) }
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, what: *mut DROPEFFECT) -> Result<()> {
        unsafe { self.then(self.under.DragOver(keys, *at, what), at, what) }
    }
    fn DragLeave(&self) -> Result<()> {
        self.look(None);
        unsafe { self.under.DragLeave() }
    }
    fn Drop(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, what: *mut DROPEFFECT) -> Result<()> {
        self.look(None);
        unsafe { self.under.Drop(d.as_ref(), keys, *at, what) }
    }
}
/// Step in front of the list where files are dropped. The name of the property is not documented: without it there is no mark, no more.
unsafe fn stand_in(h: HWND, eye: Weak<Eye>) {
    let p = GetPropW(h, w!("OleDropTargetInterface")).0;
    let Some(under) = IDropTarget::from_raw_borrowed(&p).cloned() else { return };
    if RevokeDragDrop(h).is_ok() {
        let new: IDropTarget = Goal { under: under.clone(), h, eye }.into();
        if RegisterDragDrop(h, &new).is_err() {
            let _ = RegisterDragDrop(h, &under);
        }
    }
}

unsafe extern "system" fn bar(h: HWND, dark: LPARAM) -> BOOL {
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
            e.dragged.set(false);
            if w.0 as u32 & (MK_LBUTTON.0 | MK_RBUTTON.0 | MK_MBUTTON.0) != 0 {
                // Something is being dragged, or a frame drawn around files.
                e.set(h, None);
            } else if !e.on.get().is_some_and(|r| PtInRect(&r.0, p).as_bool()) {
                e.set(h, e.item(h, p));
            }
        }
        WM_MOUSELEAVE => {
            e.tracked.set(false);
            if !e.dragged.get() {
                e.set(h, None);
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if e.on.get().is_some_and(|r| r.1 == Mark::Group) => {
            let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            let _ = ClientToScreen(h, &mut p);
            if e.fold(h, p) {
                return LRESULT(0);
            }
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
            if !e.drops.replace(true) {
                stand_in(h, Rc::downgrade(&e));
            }
            let fresh = CreateRectRgn(0, 0, 0, 0);
            GetUpdateRgn(h, fresh, false);
            let r = subclass_next(h, m, w, l);
            let mut all = RECT::default();
            GetRgnBox(fresh, &mut all);
            let dc = GetDC(Some(h));
            SelectClipRgn(dc, Some(fresh));
            e.paint(h, dc, &all);
            ReleaseDC(Some(h), dc);
            let _ = DeleteObject(fresh.into());
            return r;
        }
        // For a picture of the list.
        WM_PRINTCLIENT => {
            let r = subclass_next(h, m, w, l);
            let mut all = RECT::default();
            let _ = GetClientRect(h, &mut all);
            e.paint(h, HDC(w.0 as _), &all);
            return r;
        }
        WM_TIMER if w.0 == LOOK => {
            let _ = KillTimer(Some(h), LOOK);
            let mut p = POINT::default();
            if e.tracked.get() && !e.dragged.get() && GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == h {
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
