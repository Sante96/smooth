//! The marks in a list of Windows, drawn by us: what is selected is painted into the list itself, so that it scrolls with the files;
//! what lies under the pointer, or under files that are dragged, is only told, for a mark that glides. Where the files are, the list says to screen readers, and to us.
use crate::pull::{pulled, Kept};
use crate::rubber::{frame, pieces, Band};
use crate::slide::{paper, soften, Edge, Shot};
use crate::subclass::*;
use crate::titles;
use crate::wheel::{self, Wheel};
use smooth_core::color::Color;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{IDataObject, IDispatch, IServiceProvider};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{BHID_SFUIObject, IFolderView2, ILFree, IPersistFolder2, IShellItem, SHCreateItemFromIDList, SIGDN_NORMALDISPLAY};
use windows::Win32::UI::WindowsAndMessaging::*;

pub(crate) enum Said {
    /// Where the thing under the pointer is: left, top, right, bottom, in pixels of the window all this is in.
    /// Whether files would be dropped into it comes second.
    Over(Option<[i32; 4]>, bool),
    /// The pointer moved over it, to there in that window.
    At(POINT),
    /// A group is about to be opened or closed; then with where it begins in the list and by how much all below it moves, down if positive.
    Fold(Option<(i32, i32)>),
    /// The pointer rests on this file, there in that window; or not any more.
    Rest(Option<(IShellItem, POINT)>),
    /// The wheel was turned with Ctrl. Whether things are to become larger.
    Zoom(bool),
    /// A menu is wanted, there on the screen, for files or for the folder.
    Menu(POINT, bool),
}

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
    tell: Box<dyn Fn(Said)>,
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
    /// The last thing that happened was a key.
    keys: Cell<bool>,
    /// The pointer when it was last heard of, in the list.
    at: Cell<POINT>,
    /// Something was said about the file it rests on.
    told: Cell<bool>,
    /// What the wheel was turned by with Ctrl and is not used up.
    turned: Cell<i32>,
    band: Band,
    wheel: Wheel,
    /// A place in the first row that is seen, on the screen, if the wheel moves rows.
    top: Cell<Option<POINT>>,
    /// Where the names of the columns ended when they were last painted.
    head: Cell<i32>,
    /// Where the files faded out then.
    edge: Cell<Edge>,
    /// It is painted for a picture that will move, and whoever moves that lets it fade out.
    plain: Cell<bool>,
    /// The left button went down on the names of the columns; then the list as it was painted since.
    pull: RefCell<Option<Option<Kept>>>,
    /// Where the names of groups were painted last, and what is selected.
    lines: RefCell<Vec<[i32; 2]>>,
    picked: RefCell<Vec<[i32; 4]>>,
}
const LOOK: usize = 0x5303;
const REST: usize = 0x5304;

/// Mark the files of this list. Doing it twice changes nothing.
pub(crate) fn watch(h: HWND, dark: bool, accent: Rc<Cell<Color>>, view: Option<IFolderView2>, tell: Box<dyn Fn(Said)>) {
    unsafe {
        if subclass_get(h, Some(proc), 1, std::ptr::null_mut()).as_bool() {
            return;
        }
        let e = Eye {
            dark,
            accent,
            tell,
            view,
            list: OnceCell::new(),
            on: Cell::new(None),
            dragged: Cell::new(false),
            takes: Cell::new((-1, false)),
            drops: Cell::new(false),
            tracked: Cell::new(false),
            bars: Cell::new(false),
            keys: Default::default(),
            at: Default::default(),
            told: Cell::new(false),
            turned: Cell::new(0),
            band: Default::default(),
            wheel: Default::default(),
            top: Default::default(),
            head: Default::default(),
            edge: Default::default(),
            plain: Default::default(),
            pull: Default::default(),
            lines: Default::default(),
            picked: Default::default(),
        };
        let p = Rc::into_raw(Rc::new(e));
        if !subclass_set(h, Some(proc), 1, p as usize).as_bool() {
            drop(Rc::from_raw(p));
        }
    }
}

/// Where the first selected file is, in pixels of the list; nothing if it is not seen.
pub(crate) fn chosen(h: HWND) -> Option<[i32; 4]> {
    let mut p = 0;
    if !unsafe { subclass_get(h, Some(proc), 1, &mut p) }.as_bool() {
        return None;
    }
    let p = p as *const Eye;
    let e = unsafe {
        Rc::increment_strong_count(p);
        Rc::from_raw(p)
    };
    let z = on_screen(h);
    let all = selected(&unsafe { e.list(h, &z)?.accSelection() }.ok()?);
    let r = all.iter().filter_map(place).find(|r| r.bottom > z.top && r.top < z.bottom)?;
    Some([r.left - z.left, r.top - z.top, r.right - r.left, r.bottom - r.top])
}

/// Take a picture of this list in which nothing fades out, and say what should.
pub(crate) fn plain(h: HWND, mut take: impl FnMut()) -> Edge {
    let mut p = 0;
    if !unsafe { subclass_get(h, Some(proc), 1, &mut p) }.as_bool() {
        take();
        return Edge::default();
    }
    let p = p as *const Eye;
    let e = unsafe {
        Rc::increment_strong_count(p);
        Rc::from_raw(p)
    };
    e.plain.set(true);
    let head = e.head.get();
    take();
    if e.head.get() != head {
        // Only now is it known how far down the bar for scrolling begins; it lies on the names of the columns in that picture.
        take();
    }
    e.plain.set(false);
    e.edge(h)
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
pub(crate) fn up(a: &IAccessible) -> Option<IAccessible> {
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
/// How deep files fade out at an end with so much `left` to scroll, where a `page` of that is `high`: as deep as what is out of sight, but no more than `most`.
/// A list counts a hundred for a row, however high it is.
fn depth(left: i32, page: i32, high: i32, most: f32) -> i32 {
    (left.max(0) as f32 * high.max(0) as f32 / page.max(1) as f32).min(most) as i32
}
/// How much of a pixel with this middle belongs to a box with round corners.
fn cover(x: f32, y: f32, w: f32, h: f32, round: f32) -> f32 {
    let (a, b) = ((x - w / 2.0).abs() - w / 2.0 + round, (y - h / 2.0).abs() - h / 2.0 + round);
    (0.5 + round - a.max(b).min(0.0) - a.max(0.0).hypot(b.max(0.0))).clamp(0.0, 1.0)
}
/// Change this part of a picture, pixel by pixel.
pub(crate) unsafe fn retouch(dc: HDC, [x, y, w, h]: [i32; 4], f: impl FnOnce(HDC, &mut [u32])) {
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
/// A colour that is laid on many pixels, in whole numbers: a list as large as the screen is painted for every step of the wheel.
pub(crate) struct Tint([u32; 4], u32);
impl Tint {
    pub fn new(c: Color) -> Tint {
        Tint([c.b, c.g, c.r, 1.0].map(|v| (v * c.a * 255.0).round() as u32), (c.a * 256.0).round() as u32)
    }
    /// On top of this pixel, so much of 256 of it.
    pub fn over(&self, p: u32, part: u32) -> u32 {
        let (was, keep) = (p.to_le_bytes(), 65536 - self.1 * part);
        u32::from_le_bytes(std::array::from_fn(|n| ((was[n] as u32 * keep + self.0[n] * part * 256 + 32768) >> 16).min(255) as u8))
    }
    /// As light behind it.
    pub fn behind(&self, p: u32, part: u32) -> u32 {
        let was = p.to_le_bytes();
        let room = part * (255 - was[3] as u32);
        u32::from_le_bytes(std::array::from_fn(|n| (was[n] as u32 + (self.0[n] * room + 32640) / 65280).min(255) as u8))
    }
}
/// Lay a box in this colour behind what is there. A dark list has no alpha between its files, so their pictures keep their colours.
/// A light one is a white sheet all over, and there the box lies on top.
pub(crate) unsafe fn blend(dc: HDC, at: [i32; 4], round: f32, c: Color, dark: bool) {
    let (w, h, edge, tint) = (at[2], at[3], round.ceil() as i32, Tint::new(c));
    retouch(dc, at, |_, bits| {
        for (y, row) in bits.chunks_exact_mut(w as usize).enumerate() {
            let y = y as i32;
            let ends = y < edge || y >= h - edge;
            for (x, p) in row.iter_mut().enumerate() {
                let x = x as i32;
                let part = if ends && (x < edge || x >= w - edge) { (cover(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, round) * 256.0) as u32 } else { 256 };
                *p = if dark { tint.behind(*p, part) } else { tint.over(*p, part) };
            }
        }
    });
}
/// Only the edge of such a box.
unsafe fn ring(dc: HDC, at: [i32; 4], round: f32, thick: f32, c: Color, dark: bool) {
    let (w, h, tint) = (at[2] as f32, at[3] as f32, Tint::new(c));
    retouch(dc, at, |_, bits| {
        for (n, p) in bits.iter_mut().enumerate() {
            let (x, y) = ((n as i32 % at[2]) as f32 + 0.5, (n as i32 / at[2]) as f32 + 0.5);
            let part = cover(x, y, w, h, round) - cover(x - thick, y - thick, w - 2.0 * thick, h - 2.0 * thick, round - thick);
            let part = (part.max(0.0) * 256.0) as u32;
            *p = if dark { tint.behind(*p, part) } else { tint.over(*p, part) };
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
            bits.fill(paper(dark));
            let ink = Ink { dc: mem, theme: OpenThemeData(None, w!("CompositedWindow::Window")) };
            SetBkMode(mem, TRANSPARENT);
            f(&ink);
            let _ = CloseThemeData(ink.theme);
        });
    }
}
unsafe fn face(name: PCWSTR, size: f32, weight: i32) -> HFONT {
    CreateFontW(-size.round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_NATURAL_QUALITY, 0, name)
}
impl Ink {
    /// One line of text.
    pub fn text(&self, s: &str, r: RECT, size: f32, bold: bool, right: bool, c: Color) {
        let side = if right { DT_RIGHT } else { DT_LEFT };
        self.write(s, r, (w!("Segoe UI"), size, if bold { 600 } else { 400 }), side, c);
    }
    /// How much room this takes.
    pub fn wide(&self, s: &str, size: f32, bold: bool) -> i32 {
        unsafe {
            let font = face(w!("Segoe UI"), size, if bold { 600 } else { 400 });
            let old = SelectObject(self.dc, font.into());
            let mut z = SIZE::default();
            let _ = GetTextExtentPoint32W(self.dc, &s.encode_utf16().collect::<Vec<u16>>(), &mut z);
            SelectObject(self.dc, old);
            let _ = DeleteObject(font.into());
            z.cx
        }
    }
    pub fn icon(&self, s: &str, r: RECT, size: f32, c: Color) {
        self.write(s, r, (w!("Segoe MDL2 Assets"), size, 400), DT_CENTER, c);
    }
    fn write(&self, s: &str, mut r: RECT, (font, size, weight): (PCWSTR, f32, i32), side: DRAW_TEXT_FORMAT, c: Color) {
        if r.right <= r.left || s.is_empty() {
            return;
        }
        unsafe {
            let font = face(font, size, weight);
            let old = SelectObject(self.dc, font.into());
            let words: Vec<u16> = s.encode_utf16().collect();
            let color = COLORREF(u32::from_le_bytes([c.r, c.g, c.b, 0.0].map(|v| (v * 255.0).round() as u8)));
            let o = DTTOPTS { dwSize: size_of::<DTTOPTS>() as u32, dwFlags: DTT_COMPOSITED | DTT_TEXTCOLOR, crText: color, ..Default::default() };
            let _ = DrawThemeTextEx(self.theme, self.dc, 0, 0, &words, side | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS, &mut r, Some(&o));
            SelectObject(self.dc, old);
            let _ = DeleteObject(font.into());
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
        let (a, mut r) = self.find(h, p, |a, _| matches!(role(a), ROLE_SYSTEM_LISTITEM | ROLE_SYSTEM_SPLITBUTTON) || title(a))?;
        let mut m = match role(&a) {
            ROLE_SYSTEM_SPLITBUTTON => return Some((titles::cell(r, scale(h)), Mark::Column)),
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
                self.takes.set((n, self.takes(&a)));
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
    fn takes(&self, a: &IAccessible) -> bool {
        self.file(a).is_some_and(|i| unsafe { i.BindToHandler::<_, IDropTarget>(None, &BHID_SFUIObject) }.is_ok())
    }
    fn file(&self, a: &IAccessible) -> Option<IShellItem> {
        let i: IShellItem = unsafe { self.view.as_ref()?.GetItem(index(a)?) }.ok()?;
        // The number is not documented to be the one of the view.
        let known = unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY) }.map(crate::util::take).is_ok_and(|n| n == name(a));
        known.then_some(i)
    }
    /// The pointer has rested on a file for a while.
    fn rest(&self, h: HWND) {
        let mut p = self.at.get();
        let _ = unsafe { ClientToScreen(h, &mut p) };
        let Some((a, _)) = self.find(h, p, |a, _| role(a) == ROLE_SYSTEM_LISTITEM) else { return };
        if let Some(i) = self.file(&a) {
            let _ = unsafe { ScreenToClient(GetAncestor(h, GA_ROOT), &mut p) };
            self.told.set(true);
            (self.tell)(Said::Rest(Some((i, p))));
        }
    }
    /// Say no more about it.
    fn hush(&self, h: HWND) {
        let _ = unsafe { KillTimer(Some(h), REST) };
        if self.told.take() {
            (self.tell)(Said::Rest(None));
        }
    }
    fn set(&self, h: HWND, r: Option<(RECT, Mark)>) {
        let was = self.on.replace(r);
        if was == r {
            return;
        }
        self.hush(h);
        if r.is_some_and(|r| r.1 == Mark::File) {
            unsafe {
                // Those of Windows look different, and would come as well.
                let _ = EnumThreadWindows(GetCurrentThreadId(), Some(quiet), LPARAM(0));
                SetTimer(Some(h), REST, 550, None);
            }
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
        (self.tell)(Said::Over(r.map(|r| here(r.0, unsafe { GetAncestor(h, GA_ROOT) })), r.is_some_and(|r| r.1 == Mark::Goal)));
    }
    /// Open or close the group whose name is there.
    fn fold(&self, h: HWND, p: POINT) -> bool {
        let Some((_, Mark::Group)) = self.item(h, p) else { return false };
        let Some((a, _)) = self.find(h, p, |a, _| role(a) == ROLE_SYSTEM_GROUPING) else { return false };
        let ends = || Some((place(&a)?, place(&up(&a)?)?.bottom));
        let was = ends();
        (self.tell)(Said::Fold(None));
        let done = unsafe { a.accDoDefaultAction(&VARIANT::from(CHILDID_SELF as i32)) }.is_ok();
        let mut z = RECT::default();
        let _ = unsafe { GetWindowRect(h, &mut z) };
        // If the list had to scroll as well, there is no simple way from one to the other.
        let by = was.zip(ends()).filter(|(a, b)| a.0 == b.0).map_or((0, 0), |(a, b)| (a.0.bottom - z.top, b.1 - a.1));
        (self.tell)(Said::Fold(Some(by)));
        done
    }
    /// Let the list glide. False if there is nothing to scroll.
    fn wheel(&self, h: HWND, turn: i32) -> bool {
        let all = bars(h);
        let pick = |across: bool| all.iter().copied().find(|b| unsafe { IsWindowVisible(*b).as_bool() && (GetWindowLongW(*b, GWL_STYLE) & SBS_VERT == 0) == across }).unwrap_or_default();
        let bars = [pick(false), pick(true)];
        // Some lists only go across.
        let Some(n) = (0..2).find(|&n| !bars[n].is_invalid() && crate::scrollbar::numbers(bars[n]).is_some()) else { return false };
        self.wheel.turn(h, bars[n], turn, scale(h), || {
            let (z, below) = (on_screen(h), on_screen(bars[1]));
            if n == 1 {
                self.top.set(None);
                return (z.right - z.left) as f32;
            }
            let p = POINT { x: z.left + (40.0 * scale(h)) as i32, y: z.top };
            let y = self.head(h, p.x, &z).unwrap_or(z.top);
            self.top.set(Some(POINT { y, ..p }));
            (z.bottom - y - (below.bottom - below.top)) as f32
        })
    }
    /// How high the row is that lies this many pixels below the names of the columns.
    fn row(&self, h: HWND, y: f32) -> Option<f32> {
        let p = self.top.get()?;
        let r = self.find(h, POINT { y: p.y + y as i32 + 2, ..p }, |a, _| role(a) == ROLE_SYSTEM_LISTITEM || title(a))?.1;
        Some((r.bottom - r.top) as f32)
    }
    fn list(&self, h: HWND, z: &RECT) -> Option<&IAccessible> {
        if self.list.get().is_none() {
            // Whatever is in the middle, the list is around it.
            let l = self.find(h, POINT { x: (z.left + z.right) / 2, y: (z.top + z.bottom) / 2 }, |a, r| role(a) == ROLE_SYSTEM_LIST && r == z)?.0;
            let _ = self.list.set(l);
        }
        self.list.get()
    }
    /// Where the files begin and end, and how far they fade out there instead of being cut off.
    fn edge(&self, h: HWND) -> Edge {
        let mut all = RECT::default();
        let _ = unsafe { GetClientRect(h, &mut all) };
        let bars = bars(h);
        let pick = |upright: bool| bars.iter().copied().find(|b| unsafe { IsWindowVisible(*b).as_bool() && (GetWindowLongW(*b, GWL_STYLE) & SBS_VERT != 0) == upright });
        let head = self.head.get();
        // A bar for going across lies below the files.
        let end = pick(false).map_or(all.bottom, |b| on_screen(b).top - on_screen(h).top);
        let soft = pick(true).and_then(crate::scrollbar::numbers).map_or([0; 2], |s| {
            let done = s.nPos - s.nMin;
            [done, crate::scrollbar::way(&s) - done].map(|left| depth(left, s.nPage as i32, end - head, 26.0 * scale(h)))
        });
        Edge { head, end, soft }
    }
    unsafe fn melt(&self, h: HWND, dc: HDC) {
        let z = on_screen(h);
        let w = z.right - z.left;
        for (y, high, down) in self.edge(h).strips() {
            retouch(dc, [0, y, w, high], |_, bits| soften(bits, w as usize, w as usize, down, paper(self.dark)));
        }
    }
    unsafe fn pick(&self, h: HWND, dc: HDC, all: &[[i32; 4]]) {
        all.iter().for_each(|r| blend(dc, *r, 6.0 * scale(h), self.accent.get().alpha(0.32), self.dark));
    }
    /// Windows draws a white frame around the file that the keys start from. Take it away, and say where it was.
    unsafe fn unframe(&self, dc: HDC, list: &IAccessible, z: &RECT) -> Option<[i32; 4]> {
        let on = selected(&list.accFocus().ok()?).pop().filter(|a| role(a) != ROLE_SYSTEM_GROUPING)?;
        let r = place(&on).filter(|r| r.bottom > z.top && r.top < z.bottom)?;
        let (x, y, w, h) = (r.left - z.left, r.top - z.top, r.right - r.left, r.bottom - r.top);
        for side in [[x, y, w, 1], [x, y + h - 1, w, 1], [x, y, 1, h], [x + w - 1, y, 1, h]] {
            retouch(dc, side, |_, bits| bits.fill(paper(self.dark)));
        }
        Some([x, y, w, h])
    }
    /// What the picture of a list that is pulled at depends on, but for its columns.
    fn same(&self, h: HWND) -> Vec<i32> {
        let (z, e) = (on_screen(h), self.edge(h));
        let bars = bars(h).into_iter().map(|b| crate::scrollbar::numbers(b).map_or(0, |s| s.nPos));
        [z.right - z.left, z.bottom - z.top, e.head, e.end].into_iter().chain(bars).collect()
    }
    /// Keep what was painted here.
    unsafe fn keep(&self, h: HWND, dc: HDC) {
        let z = on_screen(h);
        let kept = self.list.get().zip(Shot::new(z.right - z.left, z.bottom - z.top)).map(|(list, shot)| {
            let mem = Mem::new(&shot);
            let _ = BitBlt(mem.0, 0, 0, shot.w, shot.h, Some(dc), 0, 0, SRCCOPY);
            drop(mem);
            Kept { shot, cols: titles::columns_at(list, z.left), lines: self.lines.borrow().clone(), picked: self.picked.borrow().clone(), same: self.same(h) }
        });
        self.pull.replace(Some(kept));
    }
    /// Paint a list in which one column has another width. False if it is not as simple as that.
    unsafe fn pulled(&self, h: HWND, dc: HDC) -> bool {
        let Some(Some(mut kept)) = self.pull.replace(Some(None)) else { return false };
        let Some(list) = self.list.get() else { return false };
        let (z, same) = (on_screen(h), self.same(h));
        let cols = titles::columns_at(list, z.left);
        let Some(by) = pulled(&kept.cols, &cols, kept.shot.w).filter(|_| same == kept.same) else { return false };
        let (left, was, is, [head, end]) = (by[0], by[1], by[2], [same[2], same[3]]);
        kept.shift(by, [head, end], self.dark);
        kept.cols = cols;
        // It ends a little before the last column does.
        for r in kept.picked.iter_mut().filter(|r| r[0] + r[2] > left) {
            r[2] += is - was;
        }
        let mem = Mem::new(&kept.shot);
        SaveDC(mem.0);
        IntersectClipRect(mem.0, left, head, is, end);
        for l in &kept.lines {
            ExcludeClipRect(mem.0, 0, l[0], kept.shot.w, l[1]);
        }
        subclass_next(h, WM_PRINTCLIENT, WPARAM(mem.0 .0 as usize), LPARAM(PRF_CLIENT as isize));
        self.unframe(mem.0, list, &z);
        self.pick(h, mem.0, &kept.picked);
        let _ = RestoreDC(mem.0, -1);
        let all = RECT { right: kept.shot.w, bottom: kept.shot.h, ..Default::default() };
        titles::columns_of(mem.0, list, self.view.as_ref(), [&z, &all], (scale(h), self.dark, self.accent.get()), None);
        let _ = BitBlt(dc, 0, 0, kept.shot.w, kept.shot.h, Some(mem.0), 0, 0, SRCCOPY);
        drop(mem);
        self.pull.replace(Some(Some(kept)));
        true
    }
    /// Paint what is selected and the names, where the list has just painted.
    fn paint(&self, h: HWND, dc: HDC, fresh: &RECT, parts: &[RECT]) -> Option<()> {
        unsafe {
            let band = self.band.lift(h, dc, self.at.get(), parts, self.dark);
            let mut z = RECT::default();
            GetWindowRect(h, &mut z).ok()?;
            let list = self.list(h, &z)?;
            let k = scale(h);
            let picked = selected(&list.accSelection().unwrap_or_default());
            let picked = picked.iter().filter_map(place).filter(|r| r.bottom > z.top && r.top < z.bottom);
            self.picked.replace(picked.map(|r| [r.left - z.left, r.top - z.top, r.right - r.left, r.bottom - r.top]).collect());
            let focus = self.unframe(dc, list, &z);
            self.pick(h, dc, &self.picked.borrow());
            if let Some(r) = focus.filter(|r| self.keys.get() && !self.picked.borrow().contains(r)) {
                ring(dc, r, 6.0 * k, 1.5 * k, self.accent.get(), self.dark);
            }
            let how = (k, self.dark, self.accent.get());
            self.lines.replace(titles::groups(dc, list, [&z, fresh], how));
            let head = titles::columns_of(dc, list, self.view.as_ref(), [&z, fresh], how, self.on.get());
            self.head.set(head);
            bars(h).into_iter().for_each(|b| crate::scrollbar::below(b, head));
            if let Some(r) = band {
                frame(dc, h, r, head, self.accent.get(), self.dark);
            }
        }
        Some(())
    }
}
/// Something to paint on a picture with.
struct Mem(HDC, HGDIOBJ);
impl Mem {
    fn new(s: &Shot) -> Mem {
        unsafe {
            let dc = CreateCompatibleDC(None);
            Mem(dc, SelectObject(dc, s.pic.into()))
        }
    }
}
impl Drop for Mem {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.0, self.1);
            let _ = DeleteDC(self.0);
        }
    }
}
/// Whether this is the line with the name of a group.
fn title(a: &IAccessible) -> bool {
    role(a) == ROLE_SYSTEM_GROUPING && up(a).is_some_and(|b| role(&b) == ROLE_SYSTEM_GROUPING)
}
fn on_screen(h: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(h, &mut r) };
    r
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
    /// The right button asks what to do. And what would become of the files where they were last.
    right: Cell<bool>,
    effect: Cell<DROPEFFECT>,
}
impl Goal {
    /// What dropping them there means, if they are plain files that go into a plain folder.
    fn ours(&self, d: Option<&IDataObject>, at: &POINTL) -> Option<crate::carry::Task> {
        let (e, p) = (self.eye.upgrade()?, POINT { x: at.x, y: at.y });
        if self.right.get() {
            return None;
        }
        let on = e.find(self.h, p, |a, _| role(a) == ROLE_SYSTEM_LISTITEM).map(|f| f.0);
        let to = match on.filter(|a| e.takes(a)) {
            Some(a) => e.file(&a)?,
            None => unsafe {
                let here = e.view.as_ref()?.GetFolder::<IPersistFolder2>().ok()?.GetCurFolder().ok()?;
                let i = SHCreateItemFromIDList(here);
                ILFree(Some(here));
                i.ok()?
            },
        };
        crate::carry::dropped(d?, crate::carry::real_folder(&to)?, self.effect.get())
    }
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
        self.effect.set(if none { DROPEFFECT_NONE } else { *what });
        r
    }
}
impl IDropTarget_Impl for Goal_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, what: *mut DROPEFFECT) -> Result<()> {
        self.right.set(keys.contains(MK_RBUTTON));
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
        unsafe {
            if crate::carry::give(|| self.ours(d.as_ref(), at)) {
                *what = crate::carry::done(self.effect.get());
                return self.under.DragLeave();
            }
            self.under.Drop(d.as_ref(), keys, *at, what)
        }
    }
}
/// Step in front of the list where files are dropped. The name of the property is not documented: without it there is no mark, no more.
unsafe fn stand_in(h: HWND, eye: Weak<Eye>) {
    let p = GetPropW(h, w!("OleDropTargetInterface")).0;
    let Some(under) = IDropTarget::from_raw_borrowed(&p).cloned() else { return };
    if RevokeDragDrop(h).is_ok() {
        let new: IDropTarget = Goal { under: under.clone(), h, eye, right: Default::default(), effect: Default::default() }.into();
        if RegisterDragDrop(h, &new).is_err() {
            let _ = RegisterDragDrop(h, &under);
        }
    }
}

unsafe extern "system" fn quiet(h: HWND, _: LPARAM) -> BOOL {
    if crate::wins::class(h) == "tooltips_class32" {
        SendMessageW(h, TTM_ACTIVATE, Some(WPARAM(0)), None);
    }
    true.into()
}
/// The scroll bars of this list.
fn bars(h: HWND) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> BOOL {
        if crate::wins::class(h) == "ScrollBar" {
            (*(to.0 as *mut Vec<HWND>)).push(h);
        }
        true.into()
    }
    let mut all = vec![];
    let _ = unsafe { EnumChildWindows(Some(h), Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, data: usize) -> LRESULT {
    let p = data as *const Eye;
    // The list may go while it is being asked.
    Rc::increment_strong_count(p);
    let e = Rc::from_raw(p);
    let here = || POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
    // They are shown long before the list paints itself.
    if e.bars.get() && m != WM_PARENTNOTIFY {
        for b in bars(h) {
            crate::scrollbar::dress(b, e.dark);
            crate::scrollbar::below(b, e.head.get());
        }
    }
    if matches!(m, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
        if here().y >= e.head.get() {
            e.band.begin(h, here());
        } else if m == WM_LBUTTONDOWN {
            e.pull.replace(Some(None));
        }
    }
    if matches!(m, WM_LBUTTONUP | WM_CAPTURECHANGED) && e.pull.take().is_some() {
        // Something else may have changed meanwhile.
        let _ = InvalidateRect(Some(h), None, false);
    }
    if matches!(m, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_KEYDOWN) {
        if e.keys.replace(m == WM_KEYDOWN) != (m == WM_KEYDOWN) {
            let _ = InvalidateRect(Some(h), None, false);
        }
        e.wheel.stop();
    }
    if matches!(m, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_KEYDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
        e.hush(h);
    }
    match m {
        WM_MOUSEMOVE => {
            e.at.set(here());
            if !e.tracked.replace(true) {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            let mut p = here();
            let _ = ClientToScreen(h, &mut p);
            e.dragged.set(false);
            if w.0 as u32 & (MK_LBUTTON.0 | MK_RBUTTON.0 | MK_MBUTTON.0) != 0 {
                // Something is being dragged, or a frame drawn around files.
                e.set(h, None);
            } else {
                // Whoever drags files lets go of them without a word to the list.
                if GetCapture() != h {
                    e.band.end();
                }
                if !e.on.get().is_some_and(|r| PtInRect(&r.0, p).as_bool()) {
                    e.set(h, e.item(h, p));
                }
                if e.on.get().is_some() {
                    let _ = ScreenToClient(GetAncestor(h, GA_ROOT), &mut p);
                    (e.tell)(Said::At(p));
                }
            }
        }
        WM_MOUSELEAVE => {
            e.tracked.set(false);
            if !e.dragged.get() {
                e.set(h, None);
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if e.on.get().is_some_and(|r| r.1 == Mark::Group) => {
            let mut p = here();
            let _ = ClientToScreen(h, &mut p);
            if e.fold(h, p) {
                return LRESULT(0);
            }
        }
        WM_LBUTTONUP | WM_RBUTTONUP => e.band.end(),
        // The names of the columns have one that is of the list itself.
        WM_CONTEXTMENU => {
            let mut p = here();
            let files = if l.0 as i32 == -1 {
                // With a key: below what is selected.
                let on = e.picked.borrow().first().copied();
                p = on.map_or(POINT { x: 24, y: e.head.get() + 24 }, |r| POINT { x: r[0] + 24, y: r[1] + r[3].min(48) });
                let _ = ClientToScreen(h, &mut p);
                on.is_some()
            } else {
                match e.item(h, p) {
                    Some((_, Mark::Column)) => return subclass_next(h, m, w, l),
                    on => on.is_some_and(|i| i.1 == Mark::File),
                }
            };
            e.set(h, None);
            (e.tell)(Said::Menu(p, files));
            return LRESULT(0);
        }
        WM_MOUSEWHEEL if w.0 as u32 & MK_CONTROL.0 != 0 => {
            // A wheel without notches turns by less than one.
            let all = e.turned.get() + (w.0 >> 16) as i16 as i32;
            e.turned.set(all % 120);
            e.set(h, None);
            for _ in 0..(all / 120).abs() {
                (e.tell)(Said::Zoom(all > 0));
            }
            return LRESULT(0);
        }
        WM_MOUSEWHEEL if w.0 as u32 & (MK_SHIFT.0 | MK_LBUTTON.0) == 0 && e.wheel(h, (w.0 >> 16) as i16 as i32) => {
            e.set(h, None);
            return LRESULT(0);
        }
        m if m == wheel::step() => {
            if e.wheel.go_on(|y| e.row(h, y)) {
                SetTimer(Some(h), LOOK, 60, None);
            }
            return LRESULT(0);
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
            e.bars.set(false);
            if !e.drops.replace(true) {
                stand_in(h, Rc::downgrade(&e));
            }
            let edge = e.edge(h);
            let pulls = e.pull.borrow().is_some() && GetCapture() == h && !e.plain.get();
            let was = e.edge.replace(edge);
            if e.band.is_on() || pulls {
                // The frame around files is found by its edges, so all of them have to be there.
                let _ = InvalidateRect(Some(h), None, false);
            } else if was != edge {
                let w = on_screen(h).right - on_screen(h).left;
                for (y, high, _) in was.strips().into_iter().chain(edge.strips()) {
                    let _ = InvalidateRect(Some(h), Some(&RECT { left: 0, top: y, right: w, bottom: y + high }), false);
                }
            }
            let fresh = CreateRectRgn(0, 0, 0, 0);
            GetUpdateRgn(h, fresh, false);
            let parts = pieces(fresh);
            let _ = DeleteObject(fresh.into());
            if !parts.is_empty() {
                // All of it is put together elsewhere, or what Windows draws would be seen for a moment before ours.
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let mut mem = HDC::default();
                let b = BeginBufferedPaint(dc, &p.rcPaint, BPBF_TOPDOWNDIB, None, &mut mem);
                let to = if b == 0 { dc } else { mem };
                if pulls && b != 0 {
                    // What lies below the bar for scrolling is left out otherwise, and comes into sight when it is moved.
                    SelectClipRgn(mem, None);
                }
                if !pulls || !e.pulled(h, to) {
                    subclass_next(h, WM_PRINTCLIENT, WPARAM(to.0 as usize), LPARAM(PRF_CLIENT as isize));
                    e.paint(h, to, &p.rcPaint, &parts);
                    if pulls && b != 0 {
                        e.keep(h, to);
                    }
                }
                if !e.plain.get() {
                    e.melt(h, to);
                }
                if b != 0 {
                    let _ = EndBufferedPaint(b, true);
                }
                let _ = EndPaint(h, &p);
            }
            // Windows does more than paint then, so it hears of it as well, unless there is something new that it would draw.
            if GetUpdateRect(h, None, false).as_bool() {
                return LRESULT(0);
            }
        }
        // For a picture of the list.
        WM_PRINTCLIENT => {
            let r = subclass_next(h, m, w, l);
            let mut all = RECT::default();
            let _ = GetClientRect(h, &mut all);
            e.paint(h, HDC(w.0 as _), &all, &[all]);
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
        WM_TIMER if w.0 == REST => {
            let _ = KillTimer(Some(h), REST);
            e.rest(h);
            return LRESULT(0);
        }
        // With another order or another look the list makes new scroll bars. They must not be seen before they are ours.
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
    fn a_tint_is_mixed_in() {
        let t = Tint::new(Color { r: 1.0, g: 0.5, b: 0.0, a: 0.5 });
        assert_eq!((t.over(0xffff_ffff, 256), t.over(0xffff_ffff, 0), t.over(0, 256)), (0xffff_c080, 0xffff_ffff, 0x8080_4000));
        // Nothing shines through what is solid.
        assert_eq!((t.behind(0xff12_3456, 256), t.behind(0x0019_1919, 256)), (0xff12_3456, 0x8099_5919));
    }
    #[test]
    fn files_fade_out_as_deep_as_they_are_cut() {
        // Rows of 200 pixels, then of 22.
        let (big, small) = (|left| depth(left, 400, 800, 26.0), |left| depth(left, 3600, 800, 26.0));
        assert_eq!([0, 5, 10, 13, 100].map(big), [0, 10, 20, 26, 26]);
        assert_eq!([0, 50, 100, 200].map(small), [0, 11, 22, 26]);
        assert_eq!((depth(-3, 400, 800, 26.0), depth(5, 0, -1, 26.0)), (0, 0));
    }
    #[test]
    fn a_box_has_round_corners() {
        let at = |x, y| cover(x, y, 80.0, 40.0, 6.0);
        assert_eq!((at(40.5, 20.5), at(0.5, 20.5), at(0.5, 0.5)), (1.0, 1.0, 0.0));
    }
}
