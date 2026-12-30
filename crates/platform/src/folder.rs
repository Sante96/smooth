//! The file list of Windows, inside a window of ours. Only Windows touches the files.
use crate::carry;
use crate::known::{self, Listed};
use crate::marks::Said;
use crate::menus::Native;
use crate::slide::{paper, Morph, Shot, Slide, Still, Way};
use crate::util::{hwnd, id, take};
use crate::wheel::Beat;
use smooth_core::color::{rgb, Color};
use smooth_core::files::{extra, fits, on_disk, typed, unused, Asked, By, Deed, Extra, Group, Look, Order, Target, BIN, NO_FILE};
use smooth_core::i18n::tr;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicI32, Ordering::Acquire, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::{PKEY_DateModified, PKEY_ItemFolderPathDisplayNarrow, PKEY_ItemNameDisplay, PKEY_ItemTypeText, PKEY_Size};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::Storage::Xps::{PrintWindow, PW_CLIENTONLY};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{IOleWindow, OleFlushClipboard, OleGetClipboard};
use windows::Win32::System::SystemServices::{SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_LINK, SFGAO_STREAM};
use windows::Win32::System::Variant::{VARIANT, VT_UI8};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Move {
    #[default]
    Still,
    /// The old list, or a picture of it, is still on the screen: the new one is not ready.
    Leaving,
    /// Pictures of the new one move, then it is seen.
    Coming,
}
#[derive(Debug, PartialEq)]
pub enum News {
    /// Another folder.
    Moved,
    /// Other contents, or another selection.
    Changed,
    /// What is under the pointer: left, top, right, bottom, in pixels of our window. And whether files would be dropped into it.
    Over(Option<[i32; 4]>, bool),
    /// The pointer moved over it, to there.
    At([i32; 2]),
    /// Somebody chose how this folder looks, in a menu of the list or with the wheel.
    Look(Look),
    /// Or sorted it.
    Order(Order),
    /// Or had the files put together in other groups.
    Group(Group),
    /// The pointer rests on a file, there in our window: its name, and what Windows has to say about it. Or it does not any more.
    Tip(Option<(String, String, [i32; 2])>),
    /// A menu is wanted, there on the screen: for the files that are selected, or for the folder.
    Menu([i32; 2], bool),
    /// A file was chosen, where one is.
    Chosen,
}
/// A place on the way to a folder. `path` is what Windows can open again: `C:\Users`, but also `::{…}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub name: String,
    pub path: String,
}

/// One list, and what it has to say. It belongs to the thread that made it, which needs `OleInitialize`.
pub struct Folder {
    s: Rc<Shared>,
    events: u32,
}
/// The list of what is found, the folder it was looked for in, and the words.
struct Search {
    all: IShellItem,
    base: IShellItem,
    what: Asked,
}
type Looks = dyn Fn(&str) -> (Look, Option<Order>, Group);
/// Windows calls back in the middle of our calls, so nothing here stays borrowed during one.
struct Shared {
    eb: IExplorerBrowser,
    /// A window that is never seen, for messages to ourselves.
    ears: Cell<HWND>,
    tell: Box<dyn Fn(News)>,
    dark: bool,
    covered: Cell<bool>,
    /// Another list is seen in its place.
    hidden: Cell<bool>,
    /// Of the corners, in pixels.
    round: Cell<i32>,
    /// Whether all that is in the folder has been found.
    whole: Cell<bool>,
    /// Pictures of the list, from when we leave until the new one has come, and where we go.
    slide: RefCell<Option<Slide>>,
    /// The window before the list that shows them.
    curtain: Cell<HWND>,
    /// The list on its way to another size.
    morph: RefCell<Option<Morph>>,
    /// It is there because the window becomes larger.
    braced: Cell<bool>,
    way: Cell<Way>,
    /// It was hidden when it was sent away: there is nothing that the new one takes the place of.
    blank: Cell<bool>,
    step: Cell<Move>,
    /// How long pictures of a new list move before it is seen.
    rest: Cell<Duration>,
    /// Files are only chosen here, those with such names. Windows may ask on any thread.
    sieve: RefCell<Option<Arc<Mutex<Vec<String>>>>>,
    /// Only one thing can be selected at a time.
    single: Cell<bool>,
    /// Of the marks in the list.
    accent: Rc<Cell<Color>>,
    /// How a folder is to look, by its path.
    looks: RefCell<Rc<Looks>>,
    /// The look is being changed by us.
    dressing: Cell<bool>,
    /// The way the list was sorted when it was last heard of.
    order: Cell<Option<Order>>,
    group: Cell<Group>,
    /// Something new that is to be named as soon as the list has it, and how often that was looked for.
    fresh: RefCell<Option<(String, u32)>>,
    /// Goes up with every file the pointer rests on.
    tip: Cell<u32>,
    here: RefCell<Option<IShellItem>>,
    /// All that was searched for: one can go back to it, and an older one may still come after the next was begun.
    searches: RefCell<Vec<Rc<Search>>>,
    /// The one that is shown, or about to be. `here` is the folder it was made in.
    finding: RefCell<Option<Rc<Search>>>,
    /// Where we were sent, until we are there, and what to select then.
    aim: RefCell<Option<(IShellItem, Option<IShellItem>)>>,
    /// Goes up with every new place. What was looked up for an earlier one comes too late.
    turn: Cell<u32>,
    /// Whether the place to go to is still being looked up.
    sought: Cell<bool>,
    /// How often in a row Windows was too busy to go there.
    busy: Cell<u32>,
    /// The connection to the view in use.
    link: RefCell<Option<(IConnectionPoint, u32)>>,
    /// What is heard about the folders above this one.
    watch: Cell<u32>,
    known: Listed,
}

fn name(i: &IShellItem, how: SIGDN) -> String {
    unsafe { i.GetDisplayName(how) }.map(take).unwrap_or_default()
}
fn path(i: &IShellItem) -> String {
    name(i, SIGDN_DESKTOPABSOLUTEPARSING)
}
/// Fails if there is no such thing.
fn parse(path: &Path) -> Option<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }.ok()
}
fn this_pc() -> Option<IShellItem> {
    unsafe { SHGetKnownFolderItem(&FOLDERID_ComputerFolder, KF_FLAG_DEFAULT, None) }.ok()
}
fn same(a: &IShellItem, b: &IShellItem) -> bool {
    unsafe { a.Compare(b, SICHINT_CANONICAL.0 as u32) }.is_ok_and(|n| n == 0)
}
/// The thing itself and all that is above it, up to the desktop.
fn upwards(i: &IShellItem) -> impl Iterator<Item = IShellItem> {
    std::iter::successors(Some(i.clone()), |i| unsafe { i.GetParent() }.ok())
}
/// What to do if the very thing that was looked up is there. If not, the first folder above it is opened.
#[derive(Clone, Copy, PartialEq)]
enum Seek {
    Open,
    Select,
    Stay,
}
/// The first path that exists, by its number.
struct Found {
    how: Seek,
    turn: u32,
    first: Option<(usize, *mut ITEMIDLIST)>,
}
impl Drop for Found {
    fn drop(&mut self) {
        if let Some((_, p)) = self.first {
            unsafe { ILFree(Some(p)) };
        }
    }
}
/// The paths from here to the top. The desktop, which is above everything, is left out.
fn way(i: &IShellItem) -> Vec<String> {
    let mut v: Vec<_> = upwards(i).map(|i| path(&i)).collect();
    if v.len() > 1 {
        v.pop();
    }
    v
}
fn rect([x, y, w, h]: [i32; 4]) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

impl Shared {
    fn limit(&self, v: &IFolderView2) {
        let _ = unsafe { v.SetCurrentFolderFlags(FWF_SINGLESEL.0 as u32, if self.single.get() { FWF_SINGLESEL.0 as u32 } else { 0 }) };
    }
    /// Scroll bars and marks that look like ours.
    fn dress(self: &Rc<Self>, v: &IShellView) {
        unsafe extern "system" fn each(h: HWND, all: LPARAM) -> BOOL {
            (*(all.0 as *mut Vec<HWND>)).push(h);
            true.into()
        }
        let mut all: Vec<HWND> = vec![];
        if let Ok(h) = unsafe { v.GetWindow() } {
            all.push(h);
            let _ = unsafe { EnumChildWindows(Some(h), Some(each), LPARAM(&mut all as *mut _ as isize)) };
        }
        // Light text on black, which the glass behind shows through. Black behind dark text could not be read.
        if let Some(p) = v.cast::<IVisualProperties>().ok().filter(|_| self.dark) {
            if unsafe { p.SetColor(VPCF_TEXT, COLORREF(0xf6f6f6)) }.is_ok() {
                let _ = unsafe { p.SetColor(VPCF_BACKGROUND, COLORREF(0)) };
            }
        }
        for h in all {
            crate::backdrop::plain(h, self.dark);
            match crate::wins::class(h).as_str() {
                "ScrollBar" => crate::scrollbar::dress(h, self.dark),
                "DirectUIHWND" => {
                    let me = Rc::downgrade(self);
                    crate::marks::watch(
                        h,
                        self.dark,
                        self.accent.clone(),
                        v.cast().ok(),
                        Box::new(move |what| {
                            let Some(s) = me.upgrade() else { return };
                            match what {
                                Said::Over(r, goal) => s.say(News::Over(r, goal)),
                                Said::Fold(done) => s.fold(done),
                                Said::At(p) => s.say(News::At([p.x, p.y])),
                                Said::Rest(on) => s.rest_on(on),
                                Said::Zoom(larger) => s.zoom(larger),
                                Said::Menu(p, files) => s.say(News::Menu([p.x, p.y], files)),
                            }
                        }),
                    );
                }
                _ => {}
            }
        }
    }
    /// Before the first files there are only a sheet and some words, which nobody should see. Only cut away: it may have the keyboard.
    fn cover(&self, on: bool) {
        if self.covered.replace(on) == on {
            return;
        }
        self.shape();
        if let (false, Some(h)) = (on, self.window()) {
            unsafe {
                // Where the window got another size while this list was being made, the list did not hear of it.
                if let Some(Ok(v)) = self.view::<IShellView>().map(|v| v.GetWindow()) {
                    let (mut to, mut is) = (RECT::default(), RECT::default());
                    if GetClientRect(h, &mut to).is_ok() && GetClientRect(v, &mut is).is_ok() && to != is {
                        let _ = SetWindowPos(v, None, 0, 0, to.right, to.bottom, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER);
                    }
                }
                // At once, or a light list is black for a moment.
                let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
            }
        }
        if !on {
            let _ = unsafe { KillTimer(Some(self.ears.get()), SHOW) };
        }
    }
    /// The window around the list. It stays the same in every folder.
    fn window(&self) -> Option<HWND> {
        unsafe { self.eb.cast::<IOleWindow>().ok()?.GetWindow().ok() }
    }
    /// Where it is in the window around it.
    fn at(&self) -> Option<[i32; 4]> {
        let h = self.window()?;
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).ok()?;
            let mut at = [POINT { x: r.left, y: r.top }];
            MapWindowPoints(None, GetParent(h).ok(), &mut at);
            Some([at[0].x, at[0].y, r.right - r.left, r.bottom - r.top])
        }
    }
    /// Cut off what is not to be seen: the corners, or everything.
    fn trim(&self, h: HWND, all: bool) {
        unsafe {
            let (mut r, d) = (RECT::default(), 2 * self.round.get());
            let _ = GetClientRect(h, &mut r);
            let part = match d {
                _ if all => Some(CreateRectRgn(0, 0, 0, 0)),
                0 => None,
                _ => Some(CreateRoundRectRgn(0, 0, r.right + 1, r.bottom + 1, d, d)),
            };
            SetWindowRgn(h, part, true);
        }
    }
    fn shape(&self) {
        if let Some(h) = self.window() {
            self.trim(h, self.covered.get());
        }
    }
    fn later(&self, t: Duration) {
        unsafe { SetTimer(Some(self.ears.get()), SHOW, t.as_millis() as u32, None) };
    }
    /// What the list looks like, also when it is hidden.
    fn shot(&self) -> Option<Still> {
        unsafe {
            let h = self.view::<IShellView>()?.GetWindow().ok()?;
            let mut r = RECT::default();
            GetClientRect(h, &mut r).ok()?;
            let shot = Shot::new(r.right, r.bottom)?;
            let list = FindWindowExW(Some(h), None, w!("DirectUIHWND"), None).ok()?;
            let mem = CreateCompatibleDC(None);
            let old = SelectObject(mem, shot.pic.into());
            let mut done = false;
            let edge = crate::marks::plain(list, || done = PrintWindow(h, mem, PW_CLIENTONLY).as_bool());
            let _ = GdiFlush();
            SelectObject(mem, old);
            let _ = DeleteDC(mem);
            done.then_some(Still { shot, edge })
        }
    }
    /// A picture of the list as it is.
    fn still(&self) -> Option<Slide> {
        let k = unsafe { GetDpiForWindow(self.window()?) } as f32 / 96.0;
        self.shot().and_then(|old| Slide::new(old, self.dark, k))
    }
    /// Put a picture before the list. It is not painted yet.
    fn hang(&self, s: Slide) -> bool {
        let Some(h) = self.window() else { return false };
        unsafe {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            let mut at = [POINT { x: r.left, y: r.top }];
            let up = GetParent(h).unwrap_or_default();
            MapWindowPoints(None, Some(up), &mut at);
            let c = self.curtain.get();
            let _ = SetWindowPos(c, Some(HWND_TOP), at[0].x, at[0].y, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOREDRAW);
            self.trim(c, false);
            let _ = SetWindowPos(c, None, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOREDRAW | SWP_SHOWWINDOW);
            SetWindowLongPtrW(c, GWLP_USERDATA, s.board.pic.0 as isize);
        }
        self.slide.replace(Some(s));
        true
    }
    /// A picture of the list goes before it, on a sheet that is large enough for the list at this place too. The list itself is cut away.
    fn lift(&self, r: [i32; 4]) {
        self.land();
        if self.hidden.get() || self.covered.get() || self.step.get() != Move::Still {
            return;
        }
        let Some((h, m)) = self.window().and_then(|h| Some((h, Morph::new(self.shot()?, (r[2], r[3]), self.dark)?))) else { return };
        unsafe {
            let mut b = RECT::default();
            let _ = GetWindowRect(h, &mut b);
            let mut at = [POINT { x: b.left, y: b.top }];
            MapWindowPoints(None, GetParent(h).ok(), &mut at);
            SetWindowLongPtrW(self.curtain.get(), GWLP_USERDATA, m.board.pic.0 as isize);
            self.morph.replace(Some(m));
            self.glide([at[0].x, at[0].y, b.right - b.left, b.bottom - b.top], 0.0);
            self.trim(h, true);
        }
    }
    /// The list gets its place. That takes a while, and the picture is still seen.
    fn settle(&self, r: [i32; 4], round: i32) {
        self.round.set(round);
        let _ = unsafe { self.eb.SetRect(None, rect(r)) };
        if self.morph.borrow().is_none() {
            return self.shape();
        }
        let new = self.shot();
        if let (Some(m), Some(n)) = (self.morph.borrow_mut().as_mut(), new) {
            m.to(n, self.dark);
        }
    }
    /// The picture at this place, with so much of the new arrangement.
    fn glide(&self, r: [i32; 4], done: f32) {
        if let Ok(mut m) = self.morph.try_borrow_mut() {
            let Some(m) = m.as_mut() else { return };
            m.mix(done);
        }
        let c = self.curtain.get();
        unsafe {
            let _ = SetWindowPos(c, Some(HWND_TOP), r[0], r[1], r[2], r[3], SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOCOPYBITS | SWP_SHOWWINDOW);
            self.trim(c, false);
            let _ = RedrawWindow(Some(c), None, None, RDW_INVALIDATE | RDW_UPDATENOW);
        }
    }
    /// The list itself again.
    fn land(&self) {
        if self.morph.borrow().is_none() {
            return;
        }
        self.shape();
        unsafe {
            let _ = RedrawWindow(self.window(), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
            let _ = ShowWindow(self.curtain.get(), SW_HIDE);
            let _ = RedrawWindow(self.window(), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW);
        }
        self.morph.take();
    }
    /// The list is about to go elsewhere. A picture of it stands before it until the new one is ready.
    fn leave(&self, way: Way) {
        self.land();
        if self.hidden.get() {
            // It may be seen before the new one has anything to show.
            self.cover(true);
            self.blank.set(true);
            return self.later(WAIT);
        }
        if self.rest.get().is_zero() || self.step.get() == Move::Still && self.covered.get() {
            return;
        }
        if self.step.get() == Move::Coming {
            // The last one had hardly come.
            self.seen();
        }
        self.way.set(way);
        if self.step.get() == Move::Still {
            if !self.still().is_some_and(|s| self.hang(s)) {
                return;
            }
            let _ = unsafe { RedrawWindow(Some(self.curtain.get()), None, None, RDW_INVALIDATE | RDW_UPDATENOW) };
            self.step.set(Move::Leaving);
        }
        // A slow folder says that it is at work.
        self.later(WAIT);
    }
    /// The list stays, but a group in it is about to be opened or closed; then with what became of it.
    fn fold(&self, done: Option<(i32, i32)>) {
        // What is to move, we move. Only now: with this all the time, new files sometimes do not come up in the list.
        let still = if done.is_none() { FVO_NOANIMATIONS } else { FVO_DEFAULT };
        let _ = unsafe { self.eb.cast::<IFolderViewOptions>().and_then(|o| o.SetFolderViewOptions(FVO_NOANIMATIONS, still)) };
        match done {
            None => self.leave(Way::Elsewhere),
            Some((y, by)) => {
                self.way.set(Way::Fold(y, by));
                // The scroll bar hears of it only after this.
                let _ = unsafe { PostMessageW(Some(self.ears.get()), CAME, WPARAM(0), LPARAM(0)) };
            }
        }
    }
    /// The new one has something to show, or even all.
    fn enter(&self, whole: bool) {
        match self.step.get() {
            Move::Still if self.blank.get() && self.covered.get() && !self.hidden.get() && !self.rest.get().is_zero() => {
                if whole {
                    self.arise();
                }
            }
            Move::Still => self.cover(false),
            Move::Leaving if whole => {
                let (new, time) = (self.shot(), self.rest.get());
                let begun = new.is_some_and(|n| self.slide.borrow_mut().as_mut().is_some_and(|s| s.begin(n, self.way.get(), time, Beat::new(self.ears.get(), BEAT))));
                if begun {
                    self.step.set(Move::Coming);
                    self.later(time);
                } else {
                    self.seen();
                }
            }
            _ => {}
        }
    }
    /// It comes in where there was no list before.
    fn arise(&self) {
        self.blank.set(false);
        let (new, k) = (self.shot(), self.window().map_or(1.0, |h| unsafe { GetDpiForWindow(h) } as f32 / 96.0));
        let from = new.and_then(|n| {
            let mut none = Shot::new(n.shot.w, n.shot.h)?;
            none.px_mut().fill(paper(self.dark));
            Some((Slide::new(Still { shot: none, edge: n.edge }, self.dark, k)?, n))
        });
        if let Some((mut s, new)) = from {
            let time = self.rest.get();
            if s.begin(new, Way::In, time, Beat::new(self.ears.get(), BEAT)) && self.hang(s) {
                let _ = unsafe { RedrawWindow(Some(self.curtain.get()), None, None, RDW_INVALIDATE | RDW_UPDATENOW) };
                self.cover(false);
                self.step.set(Move::Coming);
                return self.later(time);
            }
        }
        self.cover(false);
    }
    /// One picture further.
    fn slide(&self) {
        if self.slide.borrow_mut().as_mut().is_some_and(|s| s.go_on()) {
            let _ = unsafe { RedrawWindow(Some(self.curtain.get()), None, None, RDW_INVALIDATE | RDW_UPDATENOW) };
        }
    }
    /// From here on the list is on the screen, as it is.
    fn seen(&self) {
        if self.step.replace(Move::Still) != Move::Still {
            unsafe {
                let _ = ShowWindow(self.curtain.get(), SW_HIDE);
                let _ = RedrawWindow(self.window(), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
            }
            self.slide.take();
        }
        self.blank.set(false);
        self.cover(false);
    }
    fn view<T: Interface>(&self) -> Option<T> {
        unsafe { self.eb.GetCurrentView() }.ok()
    }
    /// Go there, or to the first folder above that opens. Every try is further up, so it comes to an end.
    fn open(&self, i: IShellItem, pick: Option<IShellItem>) {
        self.forget();
        // One does not go back to a search, but to where it was made.
        let here = self.here.borrow().clone();
        self.log(self.finds(&i).is_none() && !here.is_some_and(|h| same(&h, &i)));
        self.aim.replace(Some((i.clone(), pick)));
        // An empty list fails here, one that shows something says so later.
        match unsafe { self.eb.BrowseToObject(&i, SBSP_ABSOLUTE) } {
            Ok(()) => self.busy.set(0),
            // It goes nowhere while it is still on the way, or in the middle of telling us something.
            Err(e) if e.code() == HRESULT::from_win32(ERROR_BUSY.0) && self.view::<IShellView>().is_some() => {
                self.busy.set(self.busy.get() + 1);
                // After five seconds the list stays where it is.
                if self.busy.get() < 100 {
                    self.soon(RETRY);
                } else {
                    self.busy.set(0);
                }
            }
            Err(_) => self.climb(&i),
        }
    }
    fn searching(&self) -> bool {
        self.finding.borrow().is_some()
    }
    /// The one folder that is selected, or that a link leads to.
    fn way(&self) -> Option<IShellItem> {
        unsafe {
            let all = self.view::<IFolderView2>()?.GetSelection(false).ok()?;
            let i = (all.GetCount().ok()? == 1).then(|| all.GetItemAt(0).ok())??;
            let is = i.GetAttributes(SFGAO_FLAGS(SFGAO_FOLDER.0 | SFGAO_STREAM.0 | SFGAO_LINK.0)).ok()?;
            let folder = is.contains(SFGAO_FOLDER) && !is.contains(SFGAO_STREAM);
            if folder && !self.searching() {
                // What lies in the bin has to be put back first.
                let here = self.here.borrow().as_ref().map(path);
                here.is_none_or(|h| !h.eq_ignore_ascii_case(BIN)).then_some(i)
            } else if folder {
                parse(&carry::real_folder(&i)?)
            } else {
                let to = is.contains(SFGAO_LINK).then(|| i.BindToHandler::<_, IShellItem>(None, &BHID_LinkTargetItem).ok())??;
                parse(&carry::real_folder(&to)?)
            }
        }
    }
    /// Go into it. Where folders of other programs come to us, the list would have it opened as if it were one of those, in one
    /// more window.
    fn step_in(&self) -> bool {
        let to = known::KNOWN.load(Relaxed).then(|| self.way()).flatten();
        to.map(|i| self.open(i, None)).is_some()
    }
    /// The search that these are the results of.
    fn finds(&self, i: &IShellItem) -> Option<Rc<Search>> {
        let all = self.searches.borrow().clone();
        all.into_iter().rev().find(|s| same(&s.all, i))
    }
    /// Whether the places one goes to are remembered from now on.
    fn log(&self, on: bool) {
        let _ = unsafe { self.eb.SetOptions(OPTIONS | if on { EBO_NONE } else { EBO_NOTRAVELLOG }) };
    }
    /// Back to the folder that was searched. `false` if none was.
    fn found_enough(&self) -> bool {
        let here = self.here.borrow().clone().filter(|_| self.searching());
        here.map(|h| self.open(h, None)).is_some() && self.finding.take().is_some()
    }
    /// There is nothing above "This PC".
    fn climb(&self, i: &IShellItem) {
        if self.finds(i).is_some() {
            self.finding.take();
            return self.say(News::Changed);
        }
        if this_pc().is_some_and(|pc| !same(&pc, i)) {
            self.seek(way(i).into_iter().skip(1).collect(), Seek::Open);
        }
    }
    /// What is being looked up is not wanted any more.
    fn turn(&self) {
        self.turn.set(self.turn.get().wrapping_add(1));
        self.sought.set(false);
    }
    /// Nor is the place we were on the way to.
    fn forget(&self) {
        self.turn();
        self.aim.take();
        self.fresh.take();
        let _ = unsafe { KillTimer(Some(self.ears.get()), RETRY) };
    }
    /// Look for the first of these that exists. That can take seconds, so the answer comes as a message.
    fn seek(&self, paths: Vec<String>, how: Seek) {
        self.sought.set(how != Seek::Stay);
        let (turn, to) = (self.turn.get(), id(self.ears.get()));
        crate::util::thread("folder", move || unsafe {
            let first = paths.iter().enumerate().find_map(|(n, p)| Some((n, SHGetIDListFromObject(&parse(p.as_ref())?).ok()?)));
            let found = Box::into_raw(Box::new(Found { how, turn, first }));
            if PostMessageW(Some(hwnd(to)), FOUND, WPARAM(0), LPARAM(found as isize)).is_err() {
                drop(Box::from_raw(found));
            }
        });
    }
    fn found(&self, f: &Found) {
        if f.turn != self.turn.get() {
            return;
        }
        let first = f.first.and_then(|(n, p)| Some((n, unsafe { SHCreateItemFromIDList::<IShellItem>(p) }.ok()?)));
        match (first, f.how) {
            (Some((0, _)), Seek::Stay) => {}
            (Some((0, i)), Seek::Select) => match unsafe { i.GetParent() } {
                Ok(up) => self.open(up, Some(i)),
                Err(_) => self.open(i, None),
            },
            (Some((_, i)), _) => self.open(i, None),
            (None, _) => {
                if let Some(pc) = this_pc() {
                    self.open(pc, None);
                }
            }
        }
    }
    fn retry(&self) {
        let aim = self.aim.take();
        if let Some((i, pick)) = aim {
            self.open(i, pick);
        }
    }
    fn aims_at(&self, i: &IShellItem) -> bool {
        let aim = self.aim.borrow().as_ref().map(|a| a.0.clone());
        aim.is_some_and(|a| same(&a, i))
    }
    fn arrived(&self, i: IShellItem) {
        let pick = if self.aims_at(&i) { self.aim.take().and_then(|a| a.1) } else { None };
        let found = self.finds(&i);
        let was = self.here.replace(Some(found.as_ref().map_or(&i, |s| &s.base).clone()));
        if was.is_none() {
            self.later(WAIT);
        }
        // What was typed since is on its way.
        if found.is_none() || self.aim.borrow().is_none() {
            self.finding.replace(found.clone());
        }
        if !self.sought.get() {
            // Whether the last folder is still there does not matter any more.
            self.turn();
        }
        // Windows has a view of its own for every folder.
        if found.is_some() {
            self.group.set(Group::Usual);
            self.dress_up(Look::Details);
            self.widen();
            self.order.set(self.order());
        } else {
            self.show();
        }
        if let Some(v) = self.view::<IFolderView2>() {
            // We have words of our own for that.
            let _ = unsafe { v.SetText(FVST_EMPTYTEXT, w!(" ")) };
        }
        if let Some(p) = pick {
            self.select(&p);
        }
        self.stand();
        let stayed = found.zip(was).is_some_and(|(s, w)| same(&s.base, &w));
        self.say(if stayed { News::Changed } else { News::Moved });
    }
    /// Only a list that is seen is in the list of Windows: whoever finds it there counts on that.
    fn stand(&self) {
        let here = self.here.borrow().clone().filter(|_| !self.hidden.get() && !self.searching());
        match self.window().zip(here) {
            Some((h, i)) => self.known.at(&self.eb, id(unsafe { GetAncestor(h, GA_ROOT) }), &i),
            None => self.known.gone(),
        }
    }
    fn failed(&self, i: IShellItem) {
        // Without a view `open` is still trying. And a folder that was opened in the list itself leaves things as they are.
        if self.view::<IShellView>().is_some() && self.aims_at(&i) {
            self.aim.take();
            self.climb(&i);
        }
    }
    fn select(&self, i: &IShellItem) {
        let Some(v) = self.view::<IShellView>() else { return };
        unsafe {
            let Ok(p) = SHGetIDListFromObject(i) else { return };
            // One that has gone since is not worth a word.
            let _ = v.SelectItem(ILFindLastID(p), (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0 | SVSI_ENSUREVISIBLE.0) as u32);
            ILFree(Some(p));
        }
    }
    /// The way it looked last time.
    fn show(&self) {
        let here = self.here.borrow().as_ref().map(path);
        let looks = self.looks.borrow().clone();
        if let Some((look, order, group)) = here.map(|p| looks(&p)) {
            self.dress_up(look);
            self.group.set(group);
            if let Some(o) = order {
                self.sort(o);
            } else if group != Group::Usual {
                self.group(group);
            }
            self.order.set(self.order());
        }
    }
    fn dress_up(&self, l: Look) {
        let (mode, size) = match l {
            Look::Icons(n) => (FVM_ICON, n as i32),
            Look::Small => (FVM_SMALLICON, 16),
            Look::List => (FVM_LIST, 16),
            Look::Details => (FVM_DETAILS, 16),
            Look::Tiles => (FVM_TILE, 48),
            Look::Content => (FVM_CONTENT, 32),
        };
        if let Some(v) = self.view::<IFolderView2>() {
            self.dressing.set(true);
            // Some places have one view only.
            let _ = unsafe { v.SetViewModeAndIconSize(mode, size) };
            self.dressing.set(false);
        }
    }
    /// Where something was found is long.
    fn widen(&self) {
        let (Some(c), Some(h)) = (self.view::<IFolderView2>().and_then(|v| v.cast::<IColumnManager>().ok()), self.window()) else { return };
        let k = unsafe { GetDpiForWindow(h) };
        for (what, w) in [(PKEY_ItemNameDisplay, 260), (PKEY_ItemFolderPathDisplayNarrow, 360)] {
            let info = CM_COLUMNINFO { cbSize: size_of::<CM_COLUMNINFO>() as u32, dwMask: CM_MASK_WIDTH.0 as u32, uWidth: w * k / 96, ..Default::default() };
            let _ = unsafe { c.SetColumnInfo(&what, &info) };
        }
    }
    fn sort(&self, o: Order) {
        self.regroup(o);
        self.line_up(o);
    }
    fn line_up(&self, o: Order) {
        let column = SORTCOLUMN { propkey: key(o.by), direction: if o.down { SORT_DESCENDING } else { SORT_ASCENDING } };
        if let Some(v) = self.view::<IFolderView2>() {
            // Some places cannot be sorted like this.
            let _ = unsafe { v.SetSortColumns(&[column]) };
        }
    }
    fn group(&self, g: Group) {
        self.group.set(g);
        self.regroup(self.order().unwrap_or(Order { by: By::Name, down: false }));
    }
    /// What the groups are made of now.
    fn grouped(&self) -> Option<PROPERTYKEY> {
        let mut by = PROPERTYKEY::default();
        unsafe { self.view::<IFolderView2>()?.GetGroupBy(&mut by, None) }.ok()?;
        Some(by).filter(|b| *b != PROPERTYKEY::default())
    }
    /// Unless something else was chosen, groups are made of what the files are sorted by, where there are any.
    fn regroup(&self, o: Order) {
        let Some(v) = self.view::<IFolderView2>() else { return };
        let (mut by, mut up) = (PROPERTYKEY::default(), BOOL(0));
        let known = unsafe { v.GetGroupBy(&mut by, Some(&mut up)) }.is_ok();
        let (now, want) = (by != PROPERTYKEY::default(), self.group.get().by(by != PROPERTYKEY::default(), o.by));
        // Groups that do not follow the order begin with A, or with today.
        let to = want.map(|b| (key(b), if b == o.by { !o.down } else { b != By::Date }));
        if !known || to == now.then_some((by, up.as_bool())) {
            return;
        }
        let (by, up) = to.unwrap_or_default();
        let new = unsafe { v.SetGroupBy(&by, up) }.is_ok();
        if new && self.order() == Some(o) {
            // The files only go to their new groups when they are sorted, and not by the order they have already.
            let other = Order { down: !o.down, ..o };
            self.order.set(Some(other));
            self.line_up(other);
            self.order.set(Some(o));
            self.line_up(o);
        }
    }
    /// `None` if it is sorted by something else.
    fn order(&self) -> Option<Order> {
        let mut all = [SORTCOLUMN::default()];
        unsafe { self.view::<IFolderView2>()?.GetSortColumns(&mut all) }.ok()?;
        let by = [By::Name, By::Date, By::Size, By::Kind].into_iter().find(|b| key(*b) == all[0].propkey)?;
        Some(Order { by, down: all[0].direction == SORT_DESCENDING })
    }
    /// Somebody may have clicked the name of a column, or chosen it in a menu.
    fn sorted(&self) {
        let now = self.order();
        if let (Some(o), true) = (now, self.step.get() == Move::Still && now != self.order.get()) {
            self.order.set(now);
            self.regroup(o);
            self.say(News::Order(o));
        }
    }
    /// Make something new here, which is then to be named.
    fn create(&self, folder: bool) -> Result<()> {
        let Some(here) = self.here.borrow().clone().filter(|_| !self.searching()) else { return Ok(()) };
        let dir = path(&here);
        if !on_disk(&dir) {
            return Ok(());
        }
        let (name, end, what) = if folder { (tr("New folder"), "", FILE_ATTRIBUTE_DIRECTORY) } else { (tr("New text document"), ".txt", FILE_ATTRIBUTE_NORMAL) };
        let name = unused(name, end, |n| Path::new(&dir).join(n).symlink_metadata().is_ok());
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            if let Some(h) = self.window() {
                op.SetOwnerWindow(h)?;
            }
            // With this Ctrl+Z takes it away again.
            op.SetOperationFlags(FOF_ALLOWUNDO | FOFX_ADDUNDORECORD)?;
            op.NewItem(&here, what.0, &HSTRING::from(name.as_str()), None, None)?;
            op.PerformOperations()?;
        }
        self.fresh.replace(Some((Path::new(&dir).join(name).to_string_lossy().into_owned(), 0)));
        self.soon(FRESH);
        Ok(())
    }
    /// The first of what is selected.
    fn chosen(&self) -> Option<IShellItem> {
        unsafe { self.view::<IFolderView2>()?.GetSelection(false).ok()?.GetItemAt(0).ok() }
    }
    /// The list hears of what is new a little later.
    fn name_it(&self) {
        let Some((p, tries)) = self.fresh.take() else { return };
        let chosen = || self.chosen().map(|i| path(&i));
        if let Some(i) = parse(p.as_ref()) {
            self.select(&i);
        }
        if chosen().is_some_and(|c| c.eq_ignore_ascii_case(&p)) {
            if let Some(v) = self.view::<IFolderView2>() {
                let _ = unsafe { v.DoRename() };
            }
        } else if tries < 60 {
            self.fresh.replace(Some((p, tries + 1)));
            self.soon(FRESH);
        }
    }
    fn look(&self) -> Option<Look> {
        let (mut mode, mut size) = (FOLDERVIEWMODE::default(), 0);
        unsafe { self.view::<IFolderView2>()?.GetViewModeAndIconSize(&mut mode, &mut size) }.ok()?;
        Some(match mode {
            FVM_SMALLICON => Look::Small,
            FVM_LIST => Look::List,
            FVM_DETAILS => Look::Details,
            FVM_TILE => Look::Tiles,
            FVM_CONTENT => Look::Content,
            _ if size < 32 => Look::Small,
            _ => Look::Icons(size as u32),
        })
    }
    fn zoom(&self, larger: bool) {
        let Some(old) = self.look() else { return };
        let new = old.step(larger);
        if new != old {
            // A picture of the list has the old look.
            if self.step.get() != Move::Still {
                self.seen();
            }
            self.dress_up(new);
            self.say(News::Look(new));
        }
    }
    /// Ask Windows what it knows about a file. It may have to read it, and the disk may be far away.
    fn rest_on(&self, on: Option<(IShellItem, POINT)>) {
        let turn = self.tip.get().wrapping_add(1);
        self.tip.set(turn);
        let Some((i, at)) = on else { return self.say(News::Tip(None)) };
        let Ok(p) = (unsafe { SHGetIDListFromObject(&i) }) else { return };
        let (p, to, title) = (p as usize, id(self.ears.get()), name(&i, SIGDN_NORMALDISPLAY));
        crate::util::thread("tip", move || unsafe {
            let p = p as *mut ITEMIDLIST;
            let info = SHCreateItemFromIDList::<IShellItem>(p).and_then(|i| i.BindToHandler::<_, IQueryInfo>(None, &BHID_SFUIObject));
            let text = info.and_then(|q| q.GetInfoTip(QITIPF_DEFAULT)).map(take).unwrap_or_default();
            ILFree(Some(p));
            let told = Box::into_raw(Box::new((turn, title, text, [at.x, at.y])));
            if PostMessageW(Some(hwnd(to)), KNOWN, WPARAM(0), LPARAM(told as isize)).is_err() {
                drop(Box::from_raw(told));
            }
        });
    }
    fn say(&self, n: News) {
        // How results look and are sorted is not for the folder.
        if matches!(n, News::Look(_) | News::Order(_) | News::Group(_)) && self.searching() {
            return;
        }
        // A panic cannot cross Windows: the program would end, and a copy with it.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (self.tell)(n)));
    }
    /// Something happened to a folder. If it was this one, or one above it, this one may be gone.
    fn heard(&self, what: &IShellItem) {
        let here = self.here.borrow().clone();
        if here.is_some_and(|h| Path::new(&path(&h)).starts_with(path(what))) {
            // Windows says everything several times over, so look once it has finished.
            self.soon(LOOK);
        }
    }
    fn look_around(&self) {
        let here = self.here.borrow().clone();
        if let Some(h) = here.filter(|_| !self.sought.get()) {
            self.seek(way(&h), Seek::Stay);
        }
    }
    fn soon(&self, what: usize) {
        unsafe { SetTimer(Some(self.ears.get()), what, 50, None) };
    }
    /// Hear about the folders above. Only the one above knows that a folder is gone.
    fn listen(&self, here: &IShellItem) {
        // An archive that is open as a folder is deleted as a file.
        const EVENTS: u32 = SHCNE_DELETE.0 | SHCNE_RMDIR.0 | SHCNE_RENAMEFOLDER.0 | SHCNE_DRIVEREMOVED.0 | SHCNE_MEDIAREMOVED.0 | SHCNE_UPDATEDIR.0;
        self.deafen();
        unsafe {
            let all: Vec<_> = upwards(here).skip(1).filter_map(|i| SHGetIDListFromObject(&i).ok()).map(|pidl| SHChangeNotifyEntry { pidl, fRecursive: false.into() }).collect();
            self.watch.set(SHChangeNotifyRegister(self.ears.get(), SHCNRF_InterruptLevel | SHCNRF_ShellLevel | SHCNRF_NewDelivery, EVENTS as i32, HEARD, all.len() as i32, all.as_ptr()));
            all.iter().for_each(|e| ILFree(Some(e.pidl)));
        }
    }
    fn deafen(&self) {
        let n = self.watch.take();
        if n != 0 {
            let _ = unsafe { SHChangeNotifyDeregister(n) };
        }
    }
    /// Hear what happens in a view.
    fn link(self: &Rc<Self>, v: &IShellView) -> Result<()> {
        self.unlink();
        unsafe {
            let all: IDispatch = v.GetItemObject(SVGIO_BACKGROUND)?;
            let p = all.cast::<IConnectionPointContainer>()?.FindConnectionPoint(&DShellFolderViewEvents::IID)?;
            let sink: DShellFolderViewEvents = Changes(Rc::downgrade(self)).into();
            let n = p.Advise(&sink)?;
            self.link.replace(Some((p, n)));
        }
        Ok(())
    }
    fn unlink(&self) {
        if let Some((p, n)) = self.link.take() {
            // The view may have let go first.
            let _ = unsafe { p.Unadvise(n) };
        }
    }
}

impl Folder {
    /// An empty list in a window of ours. `r` is x, y, width and height, in pixels of that window. It is dark only after `dark_lists(true)`.
    pub fn new(parent: isize, r: [i32; 4], dark: bool, tell: impl Fn(News) + 'static) -> Result<Folder> {
        unsafe {
            let eb: IExplorerBrowser = CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER)?;
            // How a folder looks here is not to change how it looks in Explorer.
            eb.SetOptions(OPTIONS)?;
            let look = FOLDERSETTINGS { ViewMode: FVM_ICON.0 as u32, fFlags: (FWF_NOCLIENTEDGE.0 | FWF_NOHEADERINALLVIEWS.0) as u32 };
            // Out of sight: it is an empty white sheet at first.
            eb.Initialize(hwnd(parent), &rect([-r[2] - 100, r[1], r[2], r[3]]), Some(&look))?;
            let s = Shared {
                eb,
                ears: Default::default(),
                tell: Box::new(tell),
                dark,
                covered: Default::default(),
                hidden: Default::default(),
                round: Default::default(),
                whole: Default::default(),
                slide: Default::default(),
                curtain: Default::default(),
                morph: Default::default(),
                braced: Default::default(),
                blank: Default::default(),
                way: Default::default(),
                step: Default::default(),
                rest: Default::default(),
                sieve: Default::default(),
                single: Default::default(),
                accent: Rc::new(Cell::new(rgb(0x808080))),
                looks: RefCell::new(Rc::new(|_| Default::default())),
                dressing: Default::default(),
                order: Default::default(),
                group: Default::default(),
                fresh: Default::default(),
                tip: Default::default(),
                here: Default::default(),
                searches: Default::default(),
                finding: Default::default(),
                aim: Default::default(),
                turn: Default::default(),
                sought: Default::default(),
                busy: Default::default(),
                link: Default::default(),
                watch: Default::default(),
                known: Default::default(),
            };
            // From here on, leaving takes everything apart.
            let mut f = Folder { s: Rc::new(s), events: 0 };
            let hi = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ears), hInstance: hi.into(), lpszClassName: EARS, ..Default::default() });
            let h = CreateWindowExW(Default::default(), EARS, None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi.into()), None)?;
            f.s.ears.set(h);
            SetWindowLongPtrW(h, GWLP_USERDATA, Rc::as_ptr(&f.s) as isize);
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(curtain), hInstance: hi.into(), lpszClassName: CURTAIN, ..Default::default() });
            f.s.curtain.set(CreateWindowExW(Default::default(), CURTAIN, None, WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 0, 0, Some(hwnd(parent)), None, Some(hi.into()), None)?);
            if let Some(h) = f.s.window() {
                // What stands before the list is not painted over.
                SetWindowLongPtrW(h, GWL_STYLE, GetWindowLongPtrW(h, GWL_STYLE) | WS_CLIPSIBLINGS.0 as isize);
            }
            let on: IExplorerBrowserEvents = Events(Rc::downgrade(&f.s)).into();
            f.events = f.s.eb.Advise(&on)?;
            f.s.cover(true);
            f.s.eb.SetRect(None, rect(r))?;
            Ok(f)
        }
    }
    /// Nothing is opened in it from now on but folders, and only files with these names are seen; see `smooth_core::files::patterns`.
    pub fn choose(&self, names: Vec<String>) {
        let was = self.s.sieve.borrow().clone();
        match was {
            Some(s) => {
                *s.lock().unwrap() = names;
                self.refresh();
            }
            None => {
                let s = Arc::new(Mutex::new(names));
                self.s.sieve.replace(Some(s.clone()));
                let site: IServiceProvider = Sieve(s).into();
                // Without it all files are seen, no more.
                let _ = unsafe { IUnknown_SetSite(&self.s.eb, &site) };
            }
        }
    }
    /// Whether only one thing can be selected at a time.
    pub fn single(&self, on: bool) {
        self.s.single.set(on);
        self.s.view::<IFolderView2>().iter().for_each(|v| self.s.limit(v));
    }
    /// What is selected, by its path, and whether that is a folder.
    pub fn taken(&self) -> Vec<(String, bool)> {
        self.all_chosen(usize::MAX).unwrap_or_default().iter().map(|i| (path(i), size(i).is_none())).collect()
    }
    /// What does not exist or does not open is replaced by the first folder above that does, and at last by "This PC".
    pub fn go(&self, t: &Target) {
        self.s.forget();
        let (p, how) = match t {
            Target::Folder(p) => (p.as_str(), Seek::Open),
            Target::Select(p) => (p.as_str(), Seek::Select),
            Target::ThisPc => ("", Seek::Open),
        };
        self.s.seek(Path::new(p).ancestors().filter_map(|p| p.to_str()).filter(|p| !p.is_empty()).map(String::from).collect(), how);
    }
    pub fn go_to(&self, path: &str) {
        self.go(&Target::Folder(path.into()));
    }
    /// Show what fits this, here and in the folders below. From there, back and up lead here again, and back from further on
    /// leads there.
    pub fn find(&self, what: &Asked) -> Result<()> {
        let Some(here) = self.s.here.borrow().clone() else { return Ok(()) };
        let all = crate::find::results(&here, what)?;
        let s = Rc::new(Search { all: all.clone(), base: here, what: what.clone() });
        self.s.searches.borrow_mut().push(s.clone());
        self.s.finding.replace(Some(s));
        self.s.open(all, None);
        Ok(())
    }
    /// What was asked for, if its results are shown or about to be.
    pub fn finding(&self) -> Option<Asked> {
        self.s.finding.borrow().as_ref().map(|s| s.what.clone())
    }
    pub fn found_enough(&self) {
        self.s.found_enough();
    }
    /// Whether all that is in the list has been found.
    pub fn whole(&self) -> bool {
        self.s.whole.get()
    }
    pub fn back(&self) {
        if !self.s.found_enough() {
            self.step(SBSP_NAVIGATEBACK);
        }
    }
    pub fn forward(&self) {
        self.step(SBSP_NAVIGATEFORWARD);
    }
    /// The folder that was left is selected.
    pub fn up(&self) {
        if !self.s.found_enough() {
            self.step(SBSP_PARENT);
        }
    }
    fn step(&self, how: u32) {
        // Fails where there is nothing in that direction.
        let _ = unsafe { self.s.eb.BrowseToIDList(std::ptr::null(), how) };
    }
    /// From the top down to the open folder. The desktop, which is above everything, is left out.
    pub fn trail(&self) -> Vec<Step> {
        let here = self.s.here.borrow().clone();
        let mut v: Vec<_> = here.iter().flat_map(upwards).map(|i| Step { name: name(&i, SIGDN_NORMALDISPLAY), path: path(&i) }).collect();
        if v.len() > 1 {
            v.pop();
        }
        v.reverse();
        v
    }
    /// The one folder that is selected, or that a link leads to.
    pub fn way(&self) -> Option<String> {
        self.s.way().map(|i| path(&i))
    }
    /// The first of what is selected: its name, and what Windows can find it by.
    pub fn chosen(&self) -> Option<(String, String)> {
        self.s.chosen().map(|i| (name(&i, SIGDN_NORMALDISPLAY), path(&i)))
    }
    /// Where the first of what is selected is on the screen, x, y, width, height; nothing if it is not seen.
    pub fn spot(&self) -> Option<[i32; 4]> {
        unsafe {
            let list = FindWindowExW(Some(self.s.view::<IShellView>()?.GetWindow().ok()?), None, w!("DirectUIHWND"), None).ok()?;
            let [x, y, w, h] = crate::marks::chosen(list)?;
            let mut at = POINT { x, y };
            let _ = ClientToScreen(list, &mut at);
            Some([at.x, at.y, w, h])
        }
    }
    /// Which one of how many the first of what is selected is, beginning with 0.
    pub fn rank(&self) -> Option<(i32, i32)> {
        let v = self.s.view::<IFolderView2>()?;
        unsafe { Some((v.GetSelectedItem(-1).ok().filter(|i| *i >= 0)?, v.ItemCount(SVGIO_ALLVIEW).ok()?)) }
    }
    /// Select the one that is so many further on, if there is one.
    pub fn pass(&self, by: i32) {
        let Some(((at, n), v)) = self.rank().zip(self.s.view::<IFolderView2>()) else { return };
        if (0..n).contains(&(at + by)) {
            let how = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0 | SVSI_ENSUREVISIBLE.0 | SVSI_SELECTIONMARK.0;
            let _ = unsafe { v.SelectItem(at + by, how as u32) };
        }
    }
    /// Open what is selected, as with the Enter key.
    pub fn enter(&self) {
        if self.s.step_in() {
            return;
        }
        if let Some(v) = self.s.view::<IFolderView2>() {
            let _ = unsafe { v.InvokeVerbOnSelection(PCSTR::null()) };
        }
    }
    /// How many things there are, and how many of them are selected.
    pub fn counts(&self) -> (u32, u32) {
        let Some(v) = self.s.view::<IFolderView2>() else { return (0, 0) };
        let n = |which| unsafe { v.ItemCount(which) }.unwrap_or(0) as u32;
        (n(SVGIO_ALLVIEW), n(SVGIO_SELECTION))
    }
    /// How large the selected files are together, if Windows knows that without looking: not if there is a folder among them. And what else can
    /// be done with them.
    pub fn picked(&self) -> (Option<u64>, Option<Extra>) {
        // shortcut: of more than these nothing is said, it would hold up the window. Counting them on a thread would do for all.
        const MOST: usize = 5000;
        let Some(all) = self.all_chosen(MOST + 1).filter(|a| (1..=MOST).contains(&a.len())) else { return (None, None) };
        let names: Vec<String> = all.iter().map(|i| name(i, SIGDN_PARENTRELATIVEPARSING)).collect();
        (all.iter().map(size).sum(), extra(names.iter().map(String::as_str)))
    }
    fn all_chosen(&self, most: usize) -> Option<Vec<IShellItem>> {
        unsafe {
            let all = self.s.view::<IFolderView2>()?.GetSelection(false).ok()?;
            let n = all.GetCount().ok()?;
            Some((0..n).take(most).filter_map(|i| all.GetItemAt(i).ok()).collect())
        }
    }
    /// What the groups are made of: `None` without any, `Some(None)` for something we have no name for.
    pub fn grouped(&self) -> Option<Option<By>> {
        let by = self.s.grouped()?;
        Some([By::Name, By::Date, By::Size, By::Kind].into_iter().find(|b| key(*b) == by))
    }
    /// This folder, from now on.
    pub fn group(&self, g: Group) {
        self.s.group(g);
        self.s.say(News::Group(g));
    }
    /// Select everything, or what is not selected now.
    fn mark(&self, others: bool) -> Result<()> {
        let Some((v, h)) = self.s.view::<IFolderView2>().zip(self.s.view::<IShellView>().and_then(|v| unsafe { v.GetWindow() }.ok())) else { return Ok(()) };
        unsafe {
            let n = v.ItemCount(SVGIO_ALLVIEW)?;
            let mut on = vec![false; n as usize];
            let mut at = -1;
            while let Some(i) = v.GetSelectedItem(at).ok().filter(|i| others && *i > at && *i < n) {
                on[i as usize] = true;
                at = i;
            }
            SendMessageW(h, WM_SETREDRAW, Some(WPARAM(0)), None);
            let done = (0..n).try_for_each(|i| v.SelectItem(i, if on[i as usize] { 0 } else { SVSI_SELECT.0 as u32 }));
            SendMessageW(h, WM_SETREDRAW, Some(WPARAM(1)), None);
            let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
            done
        }
    }
    /// Whether it is certain that there is nothing in the folder.
    pub fn empty(&self) -> bool {
        self.s.whole.get() && self.counts().0 == 0
    }
    /// Let pictures of the list move for this long when it goes to another folder.
    pub fn rest(&self, t: Duration) {
        self.s.rest.set(t);
    }
    /// `round` is the radius of the corners.
    pub fn place(&self, r: [i32; 4], round: i32) {
        let _ = unsafe { self.s.eb.SetRect(None, rect(r)) };
        // A picture of the list has the old size.
        if self.s.step.get() != Move::Still {
            self.s.seen();
        }
        self.s.round.set(round);
        self.s.shape();
    }
    /// The same while somebody pulls at the edge of the window. That gives nobody else time to paint, and what fades out would trail behind.
    pub fn follow(&self, r: [i32; 4], round: i32) {
        if self.s.at() == Some(r) && self.s.round.get() == round {
            return;
        }
        self.place(r, round);
        if !self.s.hidden.get() && !self.s.covered.get() {
            let _ = unsafe { RedrawWindow(self.s.window(), None, None, RDW_ALLCHILDREN | RDW_UPDATENOW) };
        }
    }
    /// The window is about to grow or shrink until the list has this place. Until `land` pictures of it are seen, as large as `glide` says.
    pub fn lift(&self, r: [i32; 4]) {
        self.s.lift(r);
    }
    /// The list gets its place now. From here on `glide` can go over to the new arrangement of its files.
    pub fn settle(&self, r: [i32; 4], round: i32) {
        self.s.settle(r, round);
    }
    pub fn glide(&self, r: [i32; 4], done: f32) {
        self.s.glide(r, done);
    }
    pub fn land(&self) {
        self.s.land();
    }
    /// The window will have room for this in a moment. The list needs longer to be painted than one picture on the screen lasts, so there is
    /// one of it already.
    pub fn brace(&self, r: [i32; 4], round: i32) {
        self.place(r, round);
        self.s.braced.set(!self.s.hidden.get() && !self.s.covered.get() && self.s.still().is_some_and(|s| self.s.hang(s)));
    }
    pub fn braced(&self) -> bool {
        self.s.braced.get()
    }
    /// It has. Before anything else: the part of the picture that had no room.
    pub fn wide(&self) {
        if self.s.braced.get() {
            let _ = unsafe { RedrawWindow(Some(self.s.curtain.get()), None, None, RDW_INVALIDATE | RDW_UPDATENOW) };
        }
    }
    /// And in the end the list itself.
    pub fn stand(&self) {
        if self.s.braced.take() && self.s.step.get() == Move::Still {
            unsafe {
                let c = self.s.curtain.get();
                // What it has painted stays until the list has painted over it.
                let _ = ShowWindow(c, SW_HIDE);
                let _ = RedrawWindow(self.s.window(), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
            }
            self.s.slide.take();
        }
    }
    pub fn accent(&self, c: Color) {
        if self.s.accent.replace(c) != c {
            if let Some(Ok(h)) = self.s.view::<IShellView>().map(|v| unsafe { v.GetWindow() }) {
                let _ = unsafe { RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN) };
            }
        }
    }
    /// This folder, from now on.
    pub fn view(&self, l: Look) {
        self.s.dress_up(l);
        self.s.say(News::Look(l));
    }
    /// What can be done with the files that are selected, or with the folder.
    pub fn menu(&self, files: bool) -> Result<Native> {
        let Some(v) = self.s.view::<IShellView>() else { return Err(E_FAIL.into()) };
        unsafe {
            let of = if files {
                SVGIO_SELECTION
            } else {
                let _ = v.SelectItem(std::ptr::null(), SVSI_DESELECTOTHERS.0 as u32);
                SVGIO_BACKGROUND
            };
            Native::new(v.GetWindow()?, v.GetItemObject(of)?, CMF_NORMAL | CMF_CANRENAME)
        }
    }
    /// Asked for every folder that is opened.
    pub fn looks(&self, f: impl Fn(&str) -> (Look, Option<Order>, Group) + 'static) {
        self.s.looks.replace(Rc::new(f));
    }
    pub fn order(&self) -> Option<Order> {
        self.s.order()
    }
    pub fn look(&self) -> Option<Look> {
        self.s.look()
    }
    /// Read the folder again.
    pub fn refresh(&self) {
        if let Some(v) = self.s.view::<IShellView>() {
            let _ = unsafe { v.Refresh() };
        }
    }
    /// This folder, from now on.
    pub fn sort(&self, o: Order) {
        self.s.sort(o);
        self.s.sorted();
    }
    /// Do this to what is selected, or here. What goes wrong is said by Windows.
    pub fn act(&self, d: Deed) {
        if d == Deed::Paste && self.s.searching() {
            return;
        }
        let Some((view, list)) = self.s.view::<IShellView>().zip(self.s.view::<IFolderView2>()) else { return };
        let menu = |on, verb| unsafe { order(&view.GetItemObject(on)?, view.GetWindow()?, verb) };
        let _ = match d {
            Deed::Copy => menu(SVGIO_SELECTION, s!("copy")),
            Deed::Cut => menu(SVGIO_SELECTION, s!("cut")),
            Deed::Delete if self.erase(false) => Ok(()),
            Deed::Delete => menu(SVGIO_SELECTION, s!("delete")),
            Deed::Rename => unsafe { list.DoRename() },
            Deed::NewFolder => self.s.create(true),
            Deed::NewText => self.s.create(false),
            Deed::Empty if carry::give(|| Some(carry::Task::Empty)) => Ok(()),
            // Asked about, done and shown by Windows.
            Deed::Empty => {
                let h = id(unsafe { GetAncestor(view.GetWindow().unwrap_or_default(), GA_ROOT) });
                crate::util::thread("empty", move || drop(unsafe { SHEmptyRecycleBinW(Some(hwnd(h)), None, 0) }));
                Ok(())
            }
            Deed::Restore => menu(if self.counts().1 > 0 { SVGIO_SELECTION } else { SVGIO_ALLVIEW }, s!("undelete")),
            Deed::Paste if self.put_here() => Ok(()),
            Deed::Paste if unsafe { view.GetWindow() }.is_ok_and(|h| self.paste_aside(h)) => Ok(()),
            Deed::Paste => menu(SVGIO_BACKGROUND, s!("paste")),
            Deed::All => self.mark(false),
            Deed::Others => self.mark(true),
            Deed::Unpack => unsafe { list.GetSelection(false).and_then(|all| carry::unpack(&all, id(GetAncestor(view.GetWindow()?, GA_ROOT)))) },
            Deed::Left => menu(SVGIO_SELECTION, s!("rotate270")),
            Deed::Right => menu(SVGIO_SELECTION, s!("rotate90")),
            Deed::Wallpaper => menu(SVGIO_SELECTION, s!("setdesktopwallpaper")),
        };
    }
    /// Of several lists in the same place only one is seen.
    pub fn show(&self, on: bool) {
        if self.s.hidden.replace(!on) != on {
            return;
        }
        self.s.stand();
        if let Some(h) = self.s.window() {
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
            unsafe {
                if on {
                    let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, flags | SWP_SHOWWINDOW);
                    // Now, before the other one goes.
                    let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
                } else {
                    // At once with what stands before it, or one of them is seen alone.
                    let away = |all, h| DeferWindowPos(all, h, None, 0, 0, 0, 0, flags | SWP_NOZORDER | SWP_HIDEWINDOW);
                    let _ = BeginDeferWindowPos(2).and_then(|all| away(all, h)).and_then(|all| away(all, self.s.curtain.get())).and_then(|all| EndDeferWindowPos(all));
                    // What they had drawn stays on the glass until something else is.
                    let _ = RedrawWindow(GetParent(h).ok(), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW);
                }
            }
        }
        if !on && self.s.step.get() != Move::Still {
            self.s.seen();
        }
    }
    /// Give the list the keyboard.
    pub fn focus(&self) {
        if let Some(v) = self.s.view::<IShellView>() {
            let _ = unsafe { v.UIActivate(SVUIA_ACTIVATE_FOCUS.0 as u32) };
        }
    }
    /// Whether the list used a key. If not, it is for whoever asks.
    pub fn key(&self, m: &MSG) -> bool {
        if !(WM_KEYFIRST..=WM_KEYLAST).contains(&m.message) {
            return false;
        }
        // The list would take keys that are typed elsewhere for its own, and rename or delete what is selected.
        let Some(Ok(view)) = self.s.view::<IShellView>().map(|v| unsafe { v.GetWindow() }) else { return false };
        if m.hwnd != view && !unsafe { IsChild(view, m.hwnd) }.as_bool() {
            return false;
        }
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let paste = m.message == WM_KEYDOWN && m.wParam.0 == VK_V.0 as usize && down(VK_CONTROL) && !down(VK_SHIFT) && !down(VK_MENU);
        if crate::wins::class(m.hwnd) != "Edit" {
            // Windows would go to where a search has its place, which is the desktop.
            let (k, alt) = (VIRTUAL_KEY(m.wParam.0 as u16), m.message == WM_SYSKEYDOWN);
            if self.s.searching() && (m.message == WM_KEYDOWN && matches!(k, VK_BACK | VK_ESCAPE) || alt && matches!(k, VK_LEFT | VK_UP)) {
                return self.s.found_enough();
            }
            // While a name is typed, it is text that is pasted.
            if paste && !self.s.searching() && (self.put_here() || self.paste_aside(view)) {
                return true;
            }
            let delete = m.message == WM_KEYDOWN && (k == VK_DELETE || k == VK_D && down(VK_CONTROL)) && !down(VK_MENU);
            // A key that is held down does it once.
            if delete && (m.lParam.0 >> 30 & 1 == 1 || self.erase(down(VK_SHIFT))) {
                return true;
            }
        }
        let Ok(list) = self.s.eb.cast::<IInputObject>() else { return false };
        // Not through the wrapper, which takes the `S_FALSE` of a key that was not used for a success.
        unsafe { (list.vtable().TranslateAcceleratorIO)(list.as_raw(), m) == S_OK }
    }
    /// What is on the clipboard goes here, if somebody shows how.
    fn put_here(&self) -> bool {
        let here = self.s.here.borrow().clone().filter(|_| !self.s.searching());
        carry::give(|| carry::pasted(carry::real_folder(&here?)?))
    }
    /// What is selected goes into the bin, or for ever. What is in the bin can only do the latter.
    fn erase(&self, ever: bool) -> bool {
        carry::give(|| unsafe {
            let all = self.s.view::<IFolderView2>()?.GetSelection(false).ok()?;
            let bin = self.s.here.borrow().as_ref().is_some_and(|h| path(h).eq_ignore_ascii_case(BIN)) && !self.s.searching();
            carry::erased(&all, ever, bin)
        })
    }
    /// Files whose program does not allow for it (Explorer does) are pasted by Windows on the thread that asks, and until the
    /// last one is there nothing else happens on it. So a thread of their own asks for them. It is in the count of `Work`.
    fn paste_aside(&self, view: HWND) -> bool {
        unsafe {
            let from = OleGetClipboard().and_then(|d| d.cast::<IDataObjectAsyncCapability>());
            if from.and_then(|d| d.GetAsyncMode()).is_ok_and(|on| on.as_bool()) {
                return false;
            }
            let Some(here) = self.s.here.borrow().clone() else { return false };
            let what = Box::into_raw(Box::new((path(&here), id(view))));
            let begun = SHCreateThread(Some(paste), Some(what as _), (CTF_OLEINITIALIZE | CTF_THREAD_REF) as u32, None).is_ok();
            if !begun {
                drop(Box::from_raw(what));
            }
            begun
        }
    }
    /// The same as dropping it.
    pub fn close(self) {}
}
impl Drop for Folder {
    fn drop(&mut self) {
        self.s.known.gone();
        self.s.unlink();
        self.s.deafen();
        unsafe {
            // Nothing can be done about any of these any more.
            let _ = self.s.eb.Unadvise(self.events);
            let _ = self.s.eb.Destroy();
            let _ = DestroyWindow(self.s.curtain.get());
            let _ = DestroyWindow(self.s.ears.get());
        }
    }
}

/// Whether Windows shows how the names of files end, and hidden files.
pub fn shown() -> (bool, bool) {
    let mut s = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut s), SSF_SHOWEXTENSIONS | SSF_SHOWALLOBJECTS, false) };
    let bits = s._bitfield1;
    (bits & ENDINGS != 0, bits & HIDDEN != 0)
}
/// The same switches as in File Explorer: they count for all of its windows and the desktop.
pub fn show(endings: bool, hidden: bool) {
    let mut s = SHELLSTATEA { _bitfield1: if endings { ENDINGS } else { 0 } | if hidden { HIDDEN } else { 0 }, ..Default::default() };
    unsafe {
        SHGetSetSettings(Some(&mut s), SSF_SHOWEXTENSIONS | SSF_SHOWALLOBJECTS, true);
    }
    // What File Explorer says when its options change. Some windows take long to answer.
    crate::util::thread("options", || unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ShellState").0 as isize), SMTO_ABORTIFHUNG, 1000, None);
    });
}
/// `fShowAllObjects` and `fShowExtensions` in `SHELLSTATE`.
const HIDDEN: i32 = 1;
const ENDINGS: i32 = 2;

/// As the folder has it, without looking at the file.
fn size(i: &IShellItem) -> Option<u64> {
    unsafe {
        let (mut folder, mut child) = (None, std::ptr::null_mut());
        i.cast::<IParentAndItem>().ok()?.GetParentAndItem(None, Some(&mut folder), Some(&mut child)).ok()?;
        let v = folder.and_then(|f| f.cast::<IShellFolder2>().ok()).and_then(|f| f.GetDetailsEx(child, &PKEY_Size).ok());
        ILFree(Some(child));
        v.filter(|v| v.vt() == VT_UI8).and_then(|v| u64::try_from(&v).ok())
    }
}
fn key(by: By) -> PROPERTYKEY {
    match by {
        By::Name => PKEY_ItemNameDisplay,
        By::Date => PKEY_DateModified,
        By::Size => PKEY_Size,
        By::Kind => PKEY_ItemTypeText,
    }
}
/// Where a path leads that somebody typed, or why nowhere, in the words of Windows. That can take seconds.
pub fn way_to(text: &str) -> std::result::Result<Target, String> {
    let mut full = vec![0; 0x8000];
    let n = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(text), Some(&mut full)) };
    let to = typed(&if n == 0 { text.into() } else { crate::util::text(&full) });
    let Target::Folder(p) = &to else { return Ok(to) };
    let folder = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None).and_then(|i| i.GetAttributes(SFGAO_FOLDER)) };
    match folder {
        Ok(a) if a.contains(SFGAO_FOLDER) => Ok(to),
        Ok(_) if on_disk(p) => Ok(Target::Select(p.clone())),
        // An address of a page, for one.
        Ok(_) => Err(Error::from_hresult(HRESULT::from_win32(ERROR_PATH_NOT_FOUND.0)).message()),
        Err(e) => Err(e.message()),
    }
}
/// Whether there are files to paste.
pub fn can_paste() -> bool {
    const HDROP: u32 = 15;
    // Files that are only inside something else, an archive for one, have no path.
    let named = |n| unsafe { RegisterClipboardFormatW(n) };
    [HDROP, named(CFSTR_SHELLIDLIST), named(CFSTR_FILEDESCRIPTORW)].into_iter().any(|f| unsafe { IsClipboardFormatAvailable(f) }.is_ok())
}

/// Into this folder, on behalf of this window.
unsafe extern "system" fn paste(what: *mut c_void) -> u32 {
    unsafe {
        let (to, h) = *Box::from_raw(what as *mut (String, isize));
        let menu = parse(to.as_ref()).and_then(|i| i.BindToHandler::<_, IShellFolder>(None, &BHID_SFObject).ok()).and_then(|f| f.CreateViewObject(hwnd(h)).ok());
        if let Some(menu) = menu {
            // What goes wrong is said by Windows.
            let _ = order(&menu, hwnd(h), s!("paste"));
        }
    }
    0
}
/// What a click in a menu of Windows does.
pub(crate) fn order(menu: &IContextMenu, h: HWND, verb: PCSTR) -> Result<()> {
    unsafe {
        let m = CreatePopupMenu()?;
        let what = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: h, lpVerb: verb, nShow: SW_SHOWNORMAL.0, ..Default::default() };
        // The commands are there only once the menu is filled.
        let done = menu.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL).ok().and_then(|_| menu.InvokeCommand(&what));
        let _ = DestroyMenu(m);
        done
    }
}

/// How a folder looks here is not to change how it looks in Explorer.
const OPTIONS: EXPLORER_BROWSER_OPTIONS = EXPLORER_BROWSER_OPTIONS(EBO_NOBORDER.0 | EBO_NOPERSISTVIEWSTATE.0);
const CURTAIN: PCWSTR = w!("Smooth.Curtain");
unsafe extern "system" fn curtain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            // Whoever clicks means the list behind it.
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let mem = CreateCompatibleDC(Some(dc));
                let old = SelectObject(mem, HGDIOBJ(GetWindowLongPtrW(h, GWLP_USERDATA) as _));
                let r = p.rcPaint;
                let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(mem), r.left, r.top, SRCCOPY);
                SelectObject(mem, old);
                let _ = DeleteDC(mem);
                let _ = EndPaint(h, &p);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

const EARS: PCWSTR = w!("Smooth.Folder");
const HEARD: u32 = WM_APP;
/// The answer to `seek`.
const FOUND: u32 = WM_APP + 1;
/// What there is to say about a file: a `Known`.
const KNOWN: u32 = WM_APP + 2;
/// The screen shows the next picture.
const BEAT: u32 = WM_APP + 3;
/// A group has been opened or closed.
const CAME: u32 = WM_APP + 4;
/// The files have been sorted. Within the event itself they cannot be sorted again.
const LINED: u32 = WM_APP + 5;
type Known = (u32, String, String, [i32; 2]);
const RETRY: usize = 1;
const LOOK: usize = 2;
const SHOW: usize = 3;
const FRESH: usize = 4;
/// How long an empty place may be seen before the list says why.
const WAIT: Duration = Duration::from_millis(300);
/// Windows can say what happens to folders only to a window.
unsafe extern "system" fn ears(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let s = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Shared;
        if s.is_null() || !matches!(m, HEARD | FOUND | KNOWN | BEAT | CAME | LINED | WM_TIMER) {
            return DefWindowProcW(h, m, w, l);
        }
        // Held, in case the folder is closed meanwhile.
        Rc::increment_strong_count(s);
        let s = Rc::from_raw(s);
        if m == WM_TIMER {
            // Once is enough.
            let _ = KillTimer(Some(h), w.0);
            match w.0 {
                RETRY => s.retry(),
                FRESH => s.name_it(),
                SHOW => s.seen(),
                _ => s.look_around(),
            }
            return LRESULT(0);
        }
        if m == BEAT {
            s.slide();
            return LRESULT(0);
        }
        if m == CAME {
            s.enter(true);
            return LRESULT(0);
        }
        if m == LINED {
            s.sorted();
            return LRESULT(0);
        }
        if m == KNOWN {
            let (turn, title, text, at) = *Box::from_raw(l.0 as *mut Known);
            if turn == s.tip.get() {
                s.say(News::Tip(Some((title, text, at))));
            }
            return LRESULT(0);
        }
        if m == FOUND {
            s.found(&Box::from_raw(l.0 as *mut Found));
            return LRESULT(0);
        }
        let mut what: *mut *mut ITEMIDLIST = std::ptr::null_mut();
        let lock = SHChangeNotification_Lock(HANDLE(w.0 as _), l.0 as u32, Some(&mut what), None);
        if !lock.is_invalid() {
            let i = if (*what).is_null() { None } else { SHCreateItemFromIDList::<IShellItem>(*what).ok() };
            let _ = SHChangeNotification_Unlock(lock);
            if let Some(i) = i {
                s.heard(&i);
            }
        }
        LRESULT(0)
    }
}

#[implement(IExplorerBrowserEvents)]
struct Events(Weak<Shared>);
impl IExplorerBrowserEvents_Impl for Events_Impl {
    fn OnNavigationPending(&self, p: *const ITEMIDLIST) -> Result<()> {
        let i: IShellItem = unsafe { SHCreateItemFromIDList(p) }?;
        let Some(s) = self.0.upgrade() else { return Ok(()) };
        // To Windows a folder opened from the results lies in the search, and nothing above it could be told. So we go there ourselves.
        let real = path(&i);
        if s.searching() && !s.aims_at(&i) && s.finds(&i).is_none() && on_disk(&real) {
            s.forget();
            s.seek(vec![real], Seek::Open);
            return Err(E_ABORT.into());
        }
        // Back, up, or a folder opened in the list. A search may set out only after it was left again.
        if !s.aims_at(&i) && s.finds(&i).is_none() {
            s.forget();
            s.log(true);
        }
        let here = s.here.borrow().clone();
        if let Some(h) = here {
            let above = |a: &IShellItem, b: &IShellItem| upwards(b).skip(1).any(|u| same(&u, a));
            s.leave(match () {
                _ if s.finds(&i).is_some() => Way::Elsewhere,
                _ if above(&h, &i) => Way::In,
                _ if above(&i, &h) => Way::Out,
                _ => Way::Elsewhere,
            });
        }
        Ok(())
    }
    fn OnViewCreated(&self, v: Ref<IShellView>) -> Result<()> {
        let Some((s, v)) = self.0.upgrade().zip(v.as_ref()) else { return Ok(()) };
        s.whole.set(false);
        if !crate::places::high_contrast() {
            s.dress(v);
        }
        if s.single.get() {
            v.cast::<IFolderView2>().iter().for_each(|v| s.limit(v));
        }
        // Not every place has a view that says what happens in it.
        let _ = s.link(v);
        Ok(())
    }
    fn OnNavigationComplete(&self, p: *const ITEMIDLIST) -> Result<()> {
        let i: IShellItem = unsafe { SHCreateItemFromIDList(p) }?;
        if let Some(s) = self.0.upgrade() {
            s.listen(s.finds(&i).as_ref().map_or(&i, |s| &s.base));
            s.arrived(i);
        }
        Ok(())
    }
    fn OnNavigationFailed(&self, p: *const ITEMIDLIST) -> Result<()> {
        let i: IShellItem = unsafe { SHCreateItemFromIDList(p) }?;
        if let Some(s) = self.0.upgrade() {
            if s.step.get() == Move::Leaving {
                s.seen();
            }
            s.failed(i);
        }
        Ok(())
    }
}
/// Which files are seen where one is chosen: Windows asks whoever stands around the list.
#[implement(IServiceProvider, ICommDlgBrowser)]
struct Sieve(Arc<Mutex<Vec<String>>>);
impl IServiceProvider_Impl for Sieve_Impl {
    fn QueryService(&self, _: *const GUID, what: *const GUID, out: *mut *mut c_void) -> Result<()> {
        unsafe {
            *out = std::ptr::null_mut();
            if *what == ICommDlgBrowser::IID {
                *out = self.to_interface::<ICommDlgBrowser>().into_raw();
                return Ok(());
            }
        }
        Err(E_NOINTERFACE.into())
    }
}
impl ICommDlgBrowser_Impl for Sieve_Impl {
    fn OnDefaultCommand(&self, _: Ref<IShellView>) -> Result<()> {
        // The list says so itself.
        Err(S_FALSE.into())
    }
    fn OnStateChange(&self, _: Ref<IShellView>, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn IncludeObject(&self, v: Ref<IShellView>, i: *const ITEMIDLIST) -> Result<()> {
        let all = self.0.lock().map(|a| a.clone()).unwrap_or_default();
        let fits = || unsafe {
            let f: IShellFolder = v.ok()?.cast::<IFolderView>()?.GetFolder()?;
            let mut is = (SFGAO_FOLDER | SFGAO_STREAM | SFGAO_LINK).0;
            f.GetAttributesOf(&[i], &mut is)?;
            let is = SFGAO_FLAGS(is);
            if is.contains(SFGAO_LINK) && !all.iter().any(|p| p == NO_FILE) || is.contains(SFGAO_FOLDER) && !is.contains(SFGAO_STREAM) {
                return Ok(true);
            }
            let (mut s, mut b) = (STRRET::default(), [0u16; 1024]);
            f.GetDisplayNameOf(i, SHGDNF(SHGDN_INFOLDER.0 | SHGDN_FORPARSING.0), &mut s)?;
            StrRetToBufW(&mut s, Some(i), &mut b)?;
            Ok::<_, Error>(fits(&all, &crate::util::text(&b)))
        };
        // What cannot be told is seen.
        if all.is_empty() || fits().unwrap_or(true) {
            Ok(())
        } else {
            Err(S_FALSE.into())
        }
    }
}
#[implement(DShellFolderViewEvents)]
struct Changes(Weak<Shared>);
impl DShellFolderViewEvents_Impl for Changes_Impl {}
impl IDispatch_Impl for Changes_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Invoke(&self, id: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, out: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> {
        if let (DISPID_VIEWMODECHANGED | DISPID_ICONSIZECHANGED, Some(s)) = (id as u32, self.0.upgrade()) {
            // A new list has not been told yet how to look.
            if let (false, Move::Still, Some(l)) = (s.dressing.get(), s.step.get(), s.look()) {
                s.say(News::Look(l));
            }
        }
        let picks = self.0.upgrade().filter(|s| id as u32 == DISPID_DEFAULTVERBINVOKED && s.sieve.borrow().is_some());
        if let Some(s) = picks {
            match s.way() {
                Some(i) => s.open(i, None),
                None => s.say(News::Chosen),
            }
            if !out.is_null() {
                unsafe { out.write(false.into()) };
            }
            return Ok(());
        }
        // With Ctrl one asks for another window.
        let here = id as u32 == DISPID_DEFAULTVERBINVOKED && unsafe { GetKeyState(VK_CONTROL.0 as i32) } >= 0;
        if here && !out.is_null() && self.0.upgrade().is_some_and(|s| s.step_in()) {
            // It is done.
            unsafe { out.write(false.into()) };
        }
        if let (DISPID_SORTDONE, Some(s)) = (id as u32, self.0.upgrade()) {
            let _ = unsafe { PostMessageW(Some(s.ears.get()), LINED, WPARAM(0), LPARAM(0)) };
        }
        if let (DISPID_SELECTIONCHANGED | DISPID_FILELISTENUMDONE | DISPID_CONTENTSCHANGED, Some(s)) = (id as u32, self.0.upgrade()) {
            let whole = id as u32 == DISPID_FILELISTENUMDONE;
            if whole {
                s.whole.set(true);
            }
            s.say(News::Changed);
            s.enter(whole);
        }
        Ok(())
    }
}

/// The operations on files that this process has begun. A copy lives in threads of ours and would end with them, halfway.
pub struct Work(&'static AtomicI32);
impl Work {
    /// To be called once, on the thread of the lists and before the first of them.
    pub fn watch() -> Work {
        // Neither the count nor the object is ever freed: Windows may reach for them until the very end.
        let count: &AtomicI32 = Box::leak(Default::default());
        let mut o: Option<IUnknown> = None;
        unsafe {
            // Fails only without memory, and then nothing is counted.
            let _ = SHCreateThreadRef(count.as_ptr(), &mut o);
            SHSetInstanceExplorer(o.as_ref());
            // With this one, what was copied here is pasted by threads of its own.
            let _ = SHSetThreadRef(o.as_ref());
        }
        std::mem::forget(o);
        Work(count)
    }
    /// Comes back when all of them have ended. No window of ours may be left on the screen: it would pass for a question.
    /// They may need the messages of this thread. Not to be called from a window procedure: there may be a paste further down on
    /// the same thread, which would never go on.
    pub fn wait(self) {
        let mut m = MSG::default();
        let (mut flushed, mut last) = (false, Instant::now());
        let (mut held, mut quiet) = (Duration::ZERO, Duration::ZERO);
        loop {
            // What was copied here can still be pasted elsewhere. It also makes the clipboard let go of our data, which is in the
            // count: from then on only a paste that is still at work holds it, from the command until the last file. It fails
            // while another program has the clipboard open.
            flushed = flushed || unsafe { OleFlushClipboard() }.is_ok();
            // Nobody works while the computer sleeps, so that time does not count.
            let step = last.elapsed().min(Duration::from_secs(1));
            last = Instant::now();
            if operating() {
                (held, quiet) = Default::default();
            } else if self.0.load(Acquire) > 1 && held < LEAK {
                held += step;
                quiet = Duration::ZERO;
            } else if quiet < QUIET {
                quiet += step;
            } else {
                break;
            }
            unsafe {
                // Nobody says when they end.
                MsgWaitForMultipleObjectsEx(None, 100, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        }
    }
}
/// What was copied here is in the count from the start. What was copied in Explorer is not, nor may be deleting or undoing: this is
/// the time their window has to appear. It took half a second with 10000 files.
const QUIET: Duration = Duration::from_secs(10);
/// Another program may keep our data without working on it, for as long as it runs, and the process must end some day: a count
/// without a window is believed for this long. A copy of many files is the slowest to show one, about a second for every 1000.
const LEAK: Duration = Duration::from_secs(600);

/// Whether this process has a window with the progress of an operation, seen or not, or asks for something. The name of the
/// first is not documented.
fn operating() -> bool {
    let (mut h, mut pid) = (None, 0);
    unsafe {
        while let Ok(w) = FindWindowExW(None, h, None, None) {
            GetWindowThreadProcessId(w, Some(&mut pid));
            if pid == std::process::id() && (IsWindowVisible(w).as_bool() || crate::wins::class(w) == "OperationStatusWindow") {
                return true;
            }
            h = Some(w);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{self, Clip};
    use crate::util::monitors;
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::path::PathBuf;
    use std::sync::{Mutex, MutexGuard};
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::Win32::System::DataExchange::{CloseClipboard, CountClipboardFormats, OpenClipboard};
    use windows::Win32::System::Ole::{OleInitialize, OleSetClipboard};

    /// A folder of our own, gone at the end however the test ends.
    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Temp {
            let p = std::env::temp_dir().join(format!("smooth-{name}-{}", std::process::id()));
            std::fs::create_dir(&p).unwrap();
            Temp(p)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            // A copy that a failed test left behind still holds its file.
            let t = Instant::now();
            while std::fs::remove_dir_all(&self.0).is_err() && self.0.exists() && t.elapsed() < Duration::from_secs(60) {
                pump();
            }
        }
    }

    /// A window nobody sees, on the second screen if there is one.
    struct Host(isize);
    impl Host {
        fn new() -> Host {
            unsafe { OleInitialize(None).unwrap() };
            let m = monitors();
            let m = m.get(1).unwrap_or(&m[0]);
            Host(id(unsafe { CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("Static"), None, WS_POPUP, m.x + 100, m.y + 100, 900, 600, None, None, None, None) }.unwrap()))
        }
    }
    impl Drop for Host {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(hwnd(self.0)) };
        }
    }

    fn pump() {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    fn until(what: &str, done: impl Fn() -> bool) {
        let t = Instant::now();
        while !done() {
            assert!(t.elapsed() < Duration::from_secs(5), "{what}");
            pump();
        }
    }
    fn text(p: &Path) -> String {
        p.to_str().unwrap().into()
    }
    fn at(f: &Folder) -> String {
        f.trail().pop().map(|s| s.path).unwrap_or_default()
    }
    const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

    /// What a click in the menu of the list does.
    fn choose(f: &Folder, on: _SVGIO, verb: PCSTR) {
        let v = f.s.view::<IShellView>().unwrap();
        unsafe { order(&v.GetItemObject(on).unwrap(), v.GetWindow().unwrap(), verb) }.unwrap();
    }
    /// Whether the list takes a key pressed in the window that has the keyboard.
    fn press(f: &Folder, k: VIRTUAL_KEY) -> bool {
        f.key(&MSG { hwnd: unsafe { GetFocus() }, message: WM_KEYDOWN, wParam: WPARAM(k.0 as usize), lParam: LPARAM(1), ..Default::default() })
    }
    fn focused() -> (String, String) {
        let (mut class, mut words) = ([0; 64], [0; 64]);
        unsafe {
            let h = GetFocus();
            GetClassNameW(h, &mut class);
            SendMessageW(h, WM_GETTEXT, Some(WPARAM(words.len())), Some(LPARAM(words.as_mut_ptr() as isize)));
        }
        (crate::util::text(&class), crate::util::text(&words))
    }

    /// What the user had copied, put back at the end. There is only one, so these tests go one at a time.
    struct Clipboard(isize, Option<Clip>, #[allow(dead_code)] MutexGuard<'static, ()>);
    static ONE: Mutex<()> = Mutex::new(());
    impl Clipboard {
        fn keep(owner: isize) -> Clipboard {
            let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            let c = clipboard::read(owner);
            assert!(c.is_some() || unsafe { CountClipboardFormats() } == 0, "what is on the clipboard could not be put back");
            Clipboard(owner, c, one)
        }
    }
    impl Drop for Clipboard {
        fn drop(&mut self) {
            let back = || match &self.1 {
                Some(c) => clipboard::write(self.0, c),
                None => unsafe { OleSetClipboard(None) }.is_ok(),
            };
            let t = Instant::now();
            while !back() && t.elapsed() < Duration::from_secs(5) {
                pump();
            }
        }
    }

    #[test]
    #[ignore = "needs a desktop"]
    fn a_real_folder() {
        let (host, temp) = (Host::new(), Temp::new("folder"));
        let (base, sub) = (temp.0.join("base"), temp.0.join("base").join("sub"));
        let fill = || {
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(base.join("a.txt"), "a").unwrap();
            std::fs::write(base.join("b.txt"), "b").unwrap();
        };
        fill();
        let news = Rc::new(Cell::new((0, 0)));
        let n = news.clone();
        let f = Folder::new(host.0, [0, 0, 800, 500], false, move |x| {
            let (moved, changed) = n.get();
            n.set(if x == News::Moved { (moved + 1, changed) } else { (moved, changed + 1) });
        })
        .unwrap();

        f.go(&Target::Folder(text(&base)));
        until("opens", || f.counts() == (3, 0));
        assert_eq!(f.trail().last().map(|s| (s.name.clone(), s.path.clone())), Some(("base".into(), text(&base))));
        until("says so", || news.get().0 == 1 && news.get().1 > 0);

        f.go(&Target::Select(text(&base.join("a.txt"))));
        until("selects", || f.counts() == (3, 1));

        // What others do to the folder is announced, and so is a selection.
        let before = news.get().1;
        std::fs::write(base.join("c.txt"), "c").unwrap();
        until("grows", || f.counts() == (4, 1) && news.get().1 > before);
        std::fs::remove_file(base.join("c.txt")).unwrap();
        until("shrinks", || f.counts().0 == 3);

        f.go_to(&text(&sub));
        until("goes in", || at(&f) == text(&sub));
        f.back();
        until("goes back", || at(&f) == text(&base) && f.counts().0 == 3);
        f.forward();
        until("goes forward", || at(&f) == text(&sub));
        f.go(&Target::Select(text(&base.join("a.txt"))));
        until("selects on arrival", || at(&f) == text(&base) && f.counts() == (3, 1));
        f.up();
        until("goes up", || at(&f) == text(&temp.0));

        // The folder goes away while it is open, by itself and with the one above.
        f.go_to(&text(&base));
        until("is back", || at(&f) == text(&base) && f.counts().0 == 3);
        std::fs::remove_dir_all(&base).unwrap();
        until("leaves a folder that is gone", || at(&f) == text(&temp.0) && f.counts().0 == 0);
        // The smallest archive there is, and it is empty.
        let zip = temp.0.join("a.zip");
        std::fs::write(&zip, [&b"PK\x05\x06"[..], &[0; 18]].concat()).unwrap();
        f.go_to(&text(&zip));
        until("goes into an archive", || at(&f) == text(&zip));
        std::fs::remove_file(&zip).unwrap();
        until("leaves an archive that is gone", || at(&f) == text(&temp.0));
        fill();
        f.go_to(&text(&base));
        until("is back again", || at(&f) == text(&base));
        std::fs::rename(&base, temp.0.join("other")).unwrap();
        until("leaves a folder that has another name", || at(&f) == text(&temp.0));
        fill();
        f.go_to(&text(&sub));
        until("is in the inner one", || at(&f) == text(&sub));
        std::fs::remove_dir_all(&base).unwrap();
        until("leaves both", || at(&f) == text(&temp.0));

        // What cannot be opened leads to the folder above, from a list that shows something and from an empty one.
        fill();
        for t in [Target::Folder(text(&base.join("a.txt"))), Target::Select(text(&base.join("none.txt"))), Target::Folder(text(&base.join("no").join("way")))] {
            f.go_to(&text(&sub));
            until("is inside", || at(&f) == text(&sub));
            f.go(&t);
            until("goes above", || at(&f) == text(&base));
            let new = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
            new.go(&t);
            until("goes above at once", || at(&new) == text(&base) && new.counts().0 == 3);
        }

        // Places that are not on a disk.
        for place in ["::{645FF040-5081-101B-9F08-00AA002F954E}", THIS_PC] {
            f.go_to(place);
            until(place, || at(&f) == place);
            f.go_to(&text(&temp.0));
            until("leaves it", || at(&f) == text(&temp.0));
            f.back();
            until("goes back to it", || at(&f) == place);
        }
        f.close();

        let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
        f.go(&Target::Folder(r"Z:\non-esiste".into()));
        until("falls back", || at(&f) == THIS_PC && f.counts().0 > 0);
    }

    #[test]
    #[ignore = "needs a desktop"]
    fn groups_go_with_the_order() {
        let (host, temp) = (Host::new(), Temp::new("groups"));
        std::fs::write(temp.0.join("a.txt"), "a").unwrap();
        let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
        f.go_to(&text(&temp.0));
        until("opens", || f.counts().0 == 1);
        let v = f.s.view::<IFolderView2>().unwrap();
        let groups = || {
            let (mut by, mut up) = (PROPERTYKEY::default(), BOOL(0));
            unsafe { v.GetGroupBy(&mut by, Some(&mut up)) }.unwrap();
            (by, up.as_bool())
        };
        f.sort(Order { by: By::Kind, down: false });
        assert_eq!(groups().0, PROPERTYKEY::default(), "there were none");
        unsafe { v.SetGroupBy(&key(By::Date), false) }.unwrap();
        f.sort(Order { by: By::Size, down: true });
        assert_eq!(groups(), (key(By::Size), false));
        // A click on the name of a column.
        unsafe { v.SetSortColumns(&[SORTCOLUMN { propkey: key(By::Name), direction: SORT_ASCENDING }]) }.unwrap();
        f.s.sorted();
        assert_eq!(groups(), (key(By::Name), true));
        // Groups that stay whatever the order is, and none.
        f.group(Group::By(By::Date));
        f.sort(Order { by: By::Kind, down: true });
        assert_eq!((groups(), f.grouped()), ((key(By::Date), false), Some(Some(By::Date))));
        f.group(Group::Off);
        f.sort(Order { by: By::Date, down: true });
        assert_eq!(f.grouped(), None);
        f.group(Group::Same);
        assert_eq!(groups(), (key(By::Date), false));

        std::fs::write(temp.0.join("b.zip"), "bbb").unwrap();
        std::fs::create_dir(temp.0.join("c")).unwrap();
        until("has all", || f.counts().0 == 3);
        assert_eq!(f.picked(), (None, None));
        f.act(Deed::All);
        assert_eq!((f.counts().1, f.picked()), (3, (None, None)), "a folder has no size");
        f.go(&Target::Select(text(&temp.0.join("b.zip"))));
        until("selects it", || f.counts().1 == 1 && f.chosen().is_some_and(|c| c.1.ends_with("b.zip")));
        assert_eq!(f.picked(), (Some(3), Some(Extra::Archive)));
        f.act(Deed::Others);
        assert!(f.counts().1 == 2 && f.chosen().is_some_and(|c| !c.1.ends_with("b.zip")));
        f.close();
    }

    #[test]
    #[ignore = "needs a desktop"]
    fn a_folder_that_files_are_dragged_over_is_marked() {
        use windows::Win32::System::Ole::{IDropTarget, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE};
        use windows::Win32::System::SystemServices::MK_LBUTTON;
        let (host, temp) = (Host::new(), Temp::new("drag"));
        let (here, other) = (temp.0.join("here"), temp.0.join("other.txt"));
        std::fs::create_dir_all(here.join("goal")).unwrap();
        std::fs::write(here.join("file.txt"), "1").unwrap();
        std::fs::write(&other, "2").unwrap();
        let _ = unsafe { ShowWindow(hwnd(host.0), SW_SHOWNOACTIVATE) };
        let goals: Rc<RefCell<Vec<Option<[i32; 4]>>>> = Default::default();
        let g = goals.clone();
        let f = Folder::new(host.0, [0, 0, 800, 500], false, move |n| {
            if let News::Over(r, goal) = n {
                assert!(r.is_none() || goal, "only what takes files is marked");
                g.borrow_mut().push(r);
            }
        })
        .unwrap();
        f.go_to(&text(&here));
        until("opens", || f.counts().0 == 2 && !f.s.covered.get());
        let t = Instant::now();
        until("is drawn", || t.elapsed() > Duration::from_millis(500));
        unsafe {
            let view = f.s.view::<IShellView>().unwrap().GetWindow().unwrap();
            let list = FindWindowExW(Some(view), None, w!("DirectUIHWND"), None).unwrap();
            let p = GetPropW(list, w!("OleDropTargetInterface")).0;
            let to = IDropTarget::from_raw_borrowed(&p).unwrap().clone();
            let data: IDataObject = parse(&other).unwrap().BindToHandler(None, &BHID_DataObject).unwrap();
            let mut r = RECT::default();
            GetWindowRect(list, &mut r).unwrap();
            let all = || DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0);
            to.DragEnter(&data, MK_LBUTTON, POINTL { x: r.left + 700, y: r.top + 400 }, &mut all()).unwrap();
            for x in (r.left + 10..r.left + 400).step_by(10) {
                to.DragOver(MK_LBUTTON, POINTL { x, y: r.top + 50 }, &mut all()).unwrap();
            }
            to.DragLeave().unwrap();
        }
        // The folder, and nothing before or after it.
        let g = goals.borrow();
        assert!(matches!(g[..], [Some([a, _, b, _]), None] if b > a), "{g:?}");
        assert!(other.exists() && !here.join("goal").join("other.txt").exists());
    }

    #[test]
    #[ignore = "needs a desktop"]
    fn a_server_that_is_not_there() {
        let (host, temp) = (Host::new(), Temp::new("server"));
        let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
        let wait = |done: &dyn Fn() -> bool| {
            let t = Instant::now();
            while !done() && t.elapsed() < Duration::from_secs(20) {
                let t = Instant::now();
                pump();
                assert!(t.elapsed() < Duration::from_secs(1), "the window stood still");
            }
        };
        f.go_to(r"\\smooth-nobody-1\a\b");
        wait(&|| at(&f) == THIS_PC);
        assert_eq!(at(&f), THIS_PC);
        // The answer comes when it is not wanted any more.
        f.go_to(r"\\smooth-nobody-2\a\b");
        f.go_to(&text(&temp.0));
        until("opens", || at(&f) == text(&temp.0));
        let t = Instant::now();
        wait(&|| t.elapsed() > Duration::from_secs(8));
        assert_eq!(at(&f), text(&temp.0));
    }

    #[test]
    #[ignore = "needs a desktop"]
    fn a_name_is_typed_in_the_list() {
        let (host, temp) = (Host::new(), Temp::new("name"));
        std::fs::write(temp.0.join("one.txt"), "1").unwrap();
        // A name can only be typed where it is seen.
        let _ = unsafe { ShowWindow(hwnd(host.0), SW_SHOWNOACTIVATE) };
        let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
        f.go(&Target::Select(text(&temp.0.join("one.txt"))));
        until("selects", || f.counts() == (1, 1) && focused().0 == "DirectUIHWND");
        assert!(!press(&f, VK_SPACE), "a key that means nothing to the list is not taken");
        // What is typed elsewhere in the window is not for the list.
        unsafe {
            let list = GetFocus();
            let field = CreateWindowExW(Default::default(), w!("Edit"), None, WS_CHILD | WS_VISIBLE, 0, 550, 100, 20, Some(hwnd(host.0)), None, None, None).unwrap();
            SetFocus(Some(field)).unwrap();
            assert!(!press(&f, VK_F2) && GetFocus() == field);
            SetFocus(Some(list)).unwrap();
        }

        unsafe { f.s.view::<IFolderView2>().unwrap().DoRename() }.unwrap();
        until("asks for a name", || focused() == ("Edit".into(), "one.txt".into()));
        assert!(press(&f, VK_BACK));
        until("loses the marked part", || focused() == ("Edit".into(), ".txt".into()));
        assert!(press(&f, VK_LEFT) && at(&f) == text(&temp.0));
        assert!(press(&f, VK_ESCAPE));
        until("leaves the name", || focused().0 == "DirectUIHWND");
        assert!(temp.0.join("one.txt").exists());
        assert!(press(&f, VK_BACK));
        until("goes up", || at(&f) == text(temp.0.parent().unwrap()));
    }

    /// What Windows would ask in boxes of its own is heard instead, and answered: nobody sees one.
    #[test]
    #[ignore = "needs a desktop"]
    fn boxes_of_windows_are_answered() {
        use crate::boxes::Say;
        use crate::carry::{Question, Reply, Stage};
        use std::os::windows::fs::OpenOptionsExt;
        let (tx, said) = std::sync::mpsc::channel::<Say>();
        let yes = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let agree = yes.clone();
        crate::boxes::watch(move |job| {
            let Stage::Asking(Question::Box(say)) = job.seen().stage else { panic!() };
            let i = if agree.load(std::sync::atomic::Ordering::SeqCst) { 0 } else { say.buttons.len() - 1 };
            let _ = tx.send(say);
            // As somebody would, a little later.
            crate::util::thread("answer", move || {
                std::thread::sleep(Duration::from_millis(80));
                job.answer(Reply::Press(i, false));
            });
            true
        });
        let (host, temp) = (Host::new(), Temp::new("box"));
        for n in ["one.txt", "two.txt", "held.txt"] {
            std::fs::write(temp.0.join(n), "1").unwrap();
        }
        let _ = unsafe { ShowWindow(hwnd(host.0), SW_SHOWNOACTIVATE) };
        let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(temp.0.join("held.txt")).unwrap();
        let there = |n: &str| temp.0.join(n).exists();
        for (n, to, ok) in [("one.txt", "one.jpg", false), ("one.txt", "two.txt", false), ("held.txt", "free.txt", false), ("one.txt", "one.jpg", true)] {
            yes.store(ok, std::sync::atomic::Ordering::SeqCst);
            f.go(&Target::Select(text(&temp.0.join(n))));
            // A list that is just being opened gives the name up again.
            let t = Instant::now();
            until("selects", || f.counts().1 == 1 && focused().0 == "DirectUIHWND" && t.elapsed() > Duration::from_millis(500));
            unsafe { f.s.view::<IFolderView2>().unwrap().DoRename() }.unwrap();
            until("asks for a name", || focused() == ("Edit".into(), n.into()));
            unsafe {
                let field = GetFocus();
                let new = HSTRING::from(to);
                SendMessageW(field, windows::Win32::UI::Controls::EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                SendMessageW(field, windows::Win32::UI::Controls::EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(new.as_ptr() as isize)));
            }
            press(&f, VK_RETURN);
            let say = RefCell::new(None);
            until("is asked", || say.borrow_mut().is_some() || said.try_recv().is_ok_and(|s| say.replace(Some(s)).is_none()));
            let say = say.take().unwrap();
            assert!(!say.title.is_empty() && !say.text.is_empty() && say.usual < say.buttons.len(), "{say:?}");
            until("is answered", || focused().0 != "#32770" && !ok || there(to));
            assert_eq!((there("one.txt"), there("two.txt"), there("held.txt")), (!ok, true, true), "{to}");
        }
        drop(held);
    }
    #[test]
    #[ignore = "needs a desktop"]
    fn a_new_folder_waits_for_its_name() {
        let (host, temp) = (Host::new(), Temp::new("new"));
        std::fs::write(temp.0.join("one.txt"), "1").unwrap();
        std::fs::write(temp.0.join("two.txt"), "22").unwrap();
        let _ = unsafe { ShowWindow(hwnd(host.0), SW_SHOWNOACTIVATE) };
        let said = Rc::new(RefCell::new(vec![]));
        let to = said.clone();
        let f = Folder::new(host.0, [0, 0, 800, 500], false, move |n| {
            if let News::Order(o) = n {
                to.borrow_mut().push(o);
            }
        })
        .unwrap();
        let big = Order { by: By::Size, down: true };
        f.looks(move |p| (Look::Details, p.ends_with("(2)").then_some(big), Group::Usual));
        f.go_to(&text(&temp.0));
        until("opens", || f.counts().0 == 2);
        f.focus();
        for (n, (deed, name)) in [(Deed::NewFolder, "New folder"), (Deed::NewFolder, "New folder (2)"), (Deed::NewText, "New text document.txt")].into_iter().enumerate() {
            f.act(deed);
            until("asks for its name", || focused().0 == "Edit" && focused().1 == name);
            assert!(press(&f, VK_ESCAPE));
            until("leaves the name", || focused().0 == "DirectUIHWND" && f.counts() == (n as u32 + 3, 1));
        }
        assert!(temp.0.join("New folder (2)").is_dir() && temp.0.join("New text document.txt").metadata().unwrap().len() == 0);

        assert!(said.borrow().is_empty(), "nobody has sorted anything: {:?}", said.borrow());
        f.sort(big);
        until("sorts", || f.order() == Some(big));
        assert_eq!(*said.borrow(), [big]);
        f.go_to(&text(&temp.0.join("New folder (2)")));
        until("remembers", || at(&f).ends_with("(2)") && f.order() == Some(big));
        assert_eq!(said.borrow().len(), 1);
    }
    #[test]
    #[ignore = "needs a desktop"]
    fn what_was_copied_is_pasted_here() {
        let (host, temp) = (Host::new(), Temp::new("paste"));
        let _was = Clipboard::keep(host.0);
        std::fs::create_dir(temp.0.join("sub")).unwrap();
        std::fs::write(temp.0.join("one.txt"), "1").unwrap();
        let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
        for (deed, stays) in [(Deed::Copy, true), (Deed::Cut, false)] {
            f.go(&Target::Select(text(&temp.0.join("one.txt"))));
            until("selects", || at(&f) == text(&temp.0) && f.counts().1 == 1);
            f.act(deed);
            until("has it", can_paste);
            f.go_to(&text(&temp.0.join("sub")));
            until("goes in", || at(&f).ends_with("sub"));
            f.act(Deed::Paste);
            until("is there", || temp.0.join("sub").join("one.txt").exists() && temp.0.join("one.txt").exists() == stays);
            if stays {
                std::fs::remove_file(temp.0.join("sub").join("one.txt")).unwrap();
            }
        }
    }

    #[test]
    fn a_typed_path_leads_somewhere() {
        let _ = unsafe { OleInitialize(None) };
        let win = std::env::var("windir").unwrap();
        assert_eq!(way_to("%windir%"), Ok(Target::Folder(win.clone())));
        assert_eq!(way_to(r#""%WINDIR%/explorer.exe""#), Ok(Target::Select(format!(r"{win}\explorer.exe"))));
        assert!(matches!(way_to(THIS_PC), Ok(Target::Folder(_))));
        for no in [r"C:\nobody\has\this", "https://example.com", "nobody has this"] {
            assert!(way_to(no).is_err_and(|e| !e.is_empty()), "{no}");
        }
    }
    /// As a browser does it that shows what was downloaded.
    #[test]
    #[ignore = "needs a desktop"]
    fn another_program_shows_a_file_in_it() {
        let (host, temp) = (Host::new(), Temp::new("known"));
        for f in ["one.txt", "two.txt"] {
            std::fs::write(temp.0.join(f), "1").unwrap();
        }
        std::fs::create_dir_all(temp.0.join("in/deep")).unwrap();
        crate::apps::write_link(&temp.0.join("in/way.lnk"), &text(&temp.0.join("in").join("deep")), "", "", None).unwrap();
        known::KNOWN.store(true, Relaxed);
        let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
        f.go_to(&text(&temp.0));
        until("opens", || at(&f) == text(&temp.0) && f.whole() && f.counts().0 == 3);
        let (p, done) = (temp.0.clone(), std::sync::Arc::new(std::sync::Mutex::new(None)));
        let end = done.clone();
        std::thread::spawn(move || unsafe {
            OleInitialize(None).unwrap();
            let (dir, file) = (parse(&p).unwrap(), parse(&p.join("two.txt")).unwrap());
            let (dir, file) = (SHGetIDListFromObject(&dir).unwrap(), SHGetIDListFromObject(&file).unwrap());
            let r = SHOpenFolderAndSelectItems(dir, Some(&[file as *const _]), 0);
            end.lock().unwrap().replace(r);
        });
        until("is shown", || done.lock().unwrap().is_some());
        done.lock().unwrap().take().unwrap().unwrap();
        until("is selected", || f.counts().1 == 1);
        // As a tab that is not seen it cannot be found.
        let there = || unsafe { CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL).unwrap().Count().unwrap() };
        let n = there();
        f.show(false);
        assert_eq!(there(), n - 1);
        f.show(true);
        assert_eq!(there(), n);
        // Folders and links to them open here, although Windows has been told that they are opened elsewhere.
        for (what, to) in [("in", "in"), ("in/way.lnk", "in/deep")] {
            let (what, to) = (text(&temp.0.join(what)).replace('/', "\\"), text(&temp.0.join(to)).replace('/', "\\"));
            f.go(&Target::Select(what));
            until("selects it", || f.s.step_in());
            until("goes in", || at(&f) == to);
        }
        drop(f);
        assert_eq!(there(), n - 1);
    }
    #[test]
    #[ignore = "needs a desktop"]
    fn what_is_below_is_found() {
        let (host, temp) = (Host::new(), Temp::new("find"));
        let (a, b) = (temp.0.join("a"), temp.0.join("a").join("stall"));
        std::fs::create_dir_all(&b).unwrap();
        for f in ["zebra one.txt", "horse.txt"] {
            std::fs::write(a.join(f), "1").unwrap();
        }
        std::fs::write(b.join("zebra two.txt"), "1").unwrap();
        let said = Rc::new(RefCell::new(vec![]));
        let to = said.clone();
        let f = Folder::new(host.0, [0, 0, 800, 500], false, move |n| {
            if matches!(n, News::Look(_) | News::Order(_) | News::Moved) {
                to.borrow_mut().push(n);
            }
        })
        .unwrap();
        for p in [&temp.0, &a] {
            f.go_to(&text(p));
            until("opens", || at(&f) == text(p) && f.whole());
        }
        said.borrow_mut().clear();
        let words = |w: &str| Asked { words: w.into(), ..Default::default() };
        // As fast as one types.
        for w in ["z", "ze", "zebra"] {
            f.find(&words(w)).unwrap();
        }
        until("finds both", || f.counts().0 == 2 && f.whole() && f.s.aim.borrow().is_none());
        assert_eq!((f.finding(), at(&f), f.look()), (Some(words("zebra")), text(&a), Some(Look::Details)));
        f.sort(Order { by: By::Size, down: true });
        f.act(Deed::NewFolder);
        f.act(Deed::Paste);
        f.find(&words("nobody-has-this")).unwrap();
        until("finds nothing", || f.empty());
        assert!(said.borrow().is_empty(), "{:?}", said.borrow());
        f.up();
        until("is where it was", || f.finding().is_none() && at(&f) == text(&a) && f.counts().0 == 3);

        // From the results into a folder, and all the way back.
        for (w, n) in [("*.txt", 3), ("ebra tw", 1), ("size:>1mb", 0)] {
            f.find(&words(w)).unwrap();
            until(w, || f.whole() && f.counts().0 == n && f.s.aim.borrow().is_none());
        }
        // With and without words: the kind, the day and the size.
        std::fs::write(b.join("big.zip"), vec![1; 2 << 20]).unwrap();
        std::fs::write(b.join("zebra.jpg"), "1").unwrap();
        let aged = |n: &str, secs| std::fs::File::create(b.join(n)).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(secs)).unwrap();
        aged("old.mp3", 800 * 86400);
        // Midnight is the one of this place.
        let day = crate::util::local_now().rem_euclid(86400) as u64;
        aged("early.avi", day.saturating_sub(600));
        aged("late.avi", day + 600);
        use smooth_core::files::{Age, Bulk, Genre, Sift};
        let none = Sift::default();
        for (w, sift, n) in [
            ("", Sift { genre: Some(Genre::Archive), ..none }, 1),
            ("zebra", Sift { genre: Some(Genre::Picture), ..none }, 1),
            ("zebra", Sift { genre: Some(Genre::Document), ..none }, 2),
            ("", Sift { genre: Some(Genre::Folder), ..none }, 1),
            ("", Sift { genre: Some(Genre::Music), age: Some(Age::Older), bulk: None }, 1),
            ("", Sift { age: Some(Age::Month), genre: Some(Genre::Music), bulk: None }, 0),
            ("", Sift { age: Some(Age::Older), ..none }, 1),
            ("", Sift { age: Some(Age::Today), genre: Some(Genre::Picture), bulk: None }, 1),
            ("", Sift { age: Some(Age::Today), genre: Some(Genre::Video), bulk: None }, 1),
            ("", Sift { age: Some(Age::Week), genre: Some(Genre::Video), bulk: None }, 2),
            ("", Sift { bulk: Some(Bulk::Medium), ..none }, 1),
            ("", Sift { bulk: Some(Bulk::Small), ..none }, 7),
        ] {
            f.find(&Asked { words: w.into(), sift }).unwrap();
            let t = Instant::now();
            while !(f.whole() && f.counts().0 == n && f.s.aim.borrow().is_none()) {
                assert!(t.elapsed() < Duration::from_secs(5), "{w} {sift:?}: {} instead of {n}", f.counts().0);
                pump();
            }
        }
        for n in ["big.zip", "zebra.jpg", "old.mp3", "early.avi", "late.avi"] {
            std::fs::remove_file(b.join(n)).unwrap();
        }
        // Not the files in it.
        f.find(&words("stall")).unwrap();
        until("finds the folder", || f.whole() && f.counts().0 == 1 && f.s.aim.borrow().is_none());
        // As a double click does it.
        let _ = unsafe { f.s.eb.BrowseToObject(&f.s.view::<IFolderView2>().unwrap().GetItem::<IShellItem>(0).unwrap(), SBSP_ABSOLUTE) };
        until("goes in", || f.finding().is_none() && at(&f) == text(&b));
        assert!(f.trail().len() > 3, "{:?}", f.trail());
        f.back();
        until("goes back to what was found", || f.finding().is_some() && at(&f) == text(&a) && f.counts().0 == 1);
        f.back();
        until("goes back to where it was searched", || f.finding().is_none() && at(&f) == text(&a) && f.counts().0 == 3);
        f.back();
        until("goes back further", || at(&f) == text(&temp.0));
        assert!(!a.join("New folder").exists());
    }

    /// Windows gives a copy its full size at once, so the end has to be told from nothing.
    fn big(p: &Path) {
        let mut f = std::fs::File::create(p).unwrap();
        f.seek(SeekFrom::Start((2 << 30) - 4)).unwrap();
        f.write_all(b"last").unwrap();
    }
    fn whole(p: &Path) -> bool {
        let mut end = [0; 4];
        std::fs::File::open(p).and_then(|mut f| f.seek(SeekFrom::End(-4)).and_then(|_| f.read_exact(&mut end))).is_ok_and(|_| &end == b"last")
    }
    fn room(p: &Path) {
        let mut free = 0;
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(p), Some(&mut free), None, None) }.unwrap();
        assert!(free > 6 << 30, "not enough room");
    }
    /// A list where this file is copied or cut.
    fn picked(host: &Host, p: &Path, verb: PCSTR) -> Folder {
        let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
        f.go(&Target::Select(text(p)));
        until("selects", || f.counts().1 == 1);
        choose(&f, SVGIO_SELECTION, verb);
        f
    }

    #[test]
    #[ignore = "needs a desktop and 4 GB, and uses the clipboard"]
    fn a_copy_outlives_its_window() {
        let (host, temp) = (Host::new(), Temp::new("copy"));
        let _clipboard = Clipboard::keep(host.0);
        room(&temp.0);
        let (from, to) = (temp.0.join("from").join("big.bin"), temp.0.join("from").join("to"));
        std::fs::create_dir_all(&to).unwrap();
        big(&from);
        // With nothing at work the end comes soon, even with files of ours on the clipboard.
        let work = Work::watch();
        picked(&host, &from, s!("copy")).close();
        // Another program has the clipboard open when we want to leave our files there.
        let (open, opened) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || unsafe {
            OpenClipboard(None).unwrap();
            open.send(()).unwrap();
            std::thread::sleep(Duration::from_secs(1));
            CloseClipboard().unwrap();
        });
        opened.recv().unwrap();
        let t = Instant::now();
        work.wait();
        assert!(t.elapsed() < QUIET + Duration::from_secs(3), "{:?}", t.elapsed());
        reader.join().unwrap();
        assert!(clipboard::read(host.0) == Some(Clip::Files(vec![text(&from)])));

        let work = Work::watch();
        let f = picked(&host, &from, s!("copy"));
        f.go_to(&text(&to));
        until("opens", || at(&f) == text(&to));
        // Windows has only just begun when the window goes.
        choose(&f, SVGIO_BACKGROUND, s!("paste"));
        f.close();
        assert!(!whole(&to.join("big.bin")), "the copy was over before the window closed");
        assert!(work.0.load(Acquire) > 1, "nothing holds the count");
        work.wait();
        assert_eq!(std::fs::metadata(to.join("big.bin")).unwrap().len(), 2 << 30);
        assert!(whole(&to.join("big.bin")));
    }

    /// Another program, gone at the end.
    struct Other(std::process::Child);
    impl Drop for Other {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    #[ignore = "needs a desktop and 4 GB, and uses the clipboard"]
    fn files_of_another_program_are_pasted() {
        const ROLE: &str = "SMOOTH_TEST_COPIES";
        if let Ok(how) = std::env::var(ROLE) {
            let (verb, file) = how.split_once(' ').unwrap();
            // Explorer has threads for the files it gives away, other programs do not.
            let _work = (verb == "explorer").then(Work::watch);
            let host = Host::new();
            let _f = picked(&host, file.as_ref(), if verb == "cut" { s!("cut") } else { s!("copy") });
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(60) {
                pump();
            }
            return;
        }
        let (host, temp) = (Host::new(), Temp::new("paste"));
        let _clipboard = Clipboard::keep(host.0);
        room(&temp.0);
        for how in ["copy", "cut", "explorer"] {
            let (from, to) = (temp.0.join(how).join("big.bin"), temp.0.join(how).join("to"));
            std::fs::create_dir_all(&to).unwrap();
            big(&from);
            let me = std::env::current_exe().unwrap();
            let other = std::process::Command::new(me).args(["files_of_another_program", "--ignored"]).env(ROLE, format!("{how} {}", text(&from))).spawn();
            let other = Other(other.unwrap());
            // Looking inside all the time would keep the other one from writing.
            until("is copied elsewhere", || crate::wins::pid(hwnd(clipboard::owner())) == other.0.id() && clipboard::read(host.0) == Some(Clip::Files(vec![text(&from)])));

            let work = Work::watch();
            let f = Folder::new(host.0, [0, 0, 800, 500], false, |_| ()).unwrap();
            f.go_to(&text(&to));
            until("opens", || at(&f) == text(&to));
            unsafe { f.s.eb.cast::<IInputObject>().unwrap().UIActivateIO(true, std::ptr::null()) }.unwrap();
            until("has the keyboard", || focused().0 == "DirectUIHWND");
            let mut keys = [0; 256];
            keys[VK_CONTROL.0 as usize] = 0x80;
            unsafe { SetKeyboardState(&keys) }.unwrap();
            let t = Instant::now();
            assert!(press(&f, VK_V));
            let took = t.elapsed();
            unsafe { SetKeyboardState(&[0; 256]) }.unwrap();
            let to = to.join("big.bin");
            assert!(took < Duration::from_millis(500) && (how == "cut" || !whole(&to)), "{how}: the window stood still for {took:?}");
            f.close();
            assert!(how == "explorer" || work.0.load(Acquire) > 1, "{how}: nothing holds the count");
            work.wait();
            assert!(whole(&to), "{how}: not all is there");
            assert_eq!(from.exists(), how != "cut");
        }
    }
}
