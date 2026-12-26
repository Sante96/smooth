//! The window for folders. Every one is a process of its own: what is copied there goes on whatever becomes of the bar, and what
//! breaks there breaks alone. The other half of this file is how the bar speaks to these windows.
use crate::app::file;
use crate::input::field_key;
use crate::stage::{self, Stage};
use crate::state::{Act, Field, FilesAct, FilesMenu, State, What};
use crate::surface::{Cx, Place, Surface};
use crate::ui::{g, Ctx};
use crate::views::files::{self as view, Nothing, HEAD};
use crate::views::topic;
use crate::win;
use smooth_compose::parts::Lens;
use smooth_compose::{Backdrop, Gfx, GlassStyle, Shape};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Config, Glass};
use smooth_core::edit::TextBox;
use smooth_core::files::{parts, placed, target, Deed, Look, Order, Prefs, Target, LIST_ROUND};
use smooth_core::i18n::tr;
use smooth_core::{rect, store, Rect};
use smooth_motion::Motion;
use smooth_platform::folder::{can_paste, way_to, Folder, News, Step, Work};
use smooth_platform::util::{self, hwnd, id};
use smooth_platform::{backdrop, clipboard, places, stats, wallpaper, wins};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

const CLASS: PCWSTR = w!("SmoothFiles");
/// Whose window it is: a copy with other data is another program.
const HOME: PCWSTR = w!("SmoothHome");
/// The list has something to say.
const NEWS: u32 = WM_APP + 1;
/// A thread has.
const LATE: u32 = WM_APP + 2;
/// Timers.
const TICK: usize = 1;
const LOOK: usize = 2;
const HINT: usize = 3;
/// Nothing was typed for a while: search.
const FIND: usize = 4;
/// What Windows calls "This PC".
const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// What was found out on other threads.
enum Late {
    Places(Vec<Option<(String, String)>>),
    Drives(Vec<stats::Disk>, Vec<char>),
    Accent(Color),
    /// Where a path leads that was typed, or why nowhere.
    Way(String, std::result::Result<Target, String>),
}
#[derive(Clone)]
struct Mail {
    tx: Sender<Late>,
    /// The window, once there is one.
    to: Arc<AtomicIsize>,
}
impl Mail {
    fn send(&self, l: Late) {
        let _ = self.tx.send(l);
        post(self.to.load(SeqCst), LATE);
    }
    /// How much room there is may take a sleeping disk seconds.
    fn drives(&self) {
        let me = self.clone();
        util::thread("drives", move || me.send(Late::Drives(stats::disks(), places::remote())));
    }
}
fn post(h: isize, m: u32) {
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(hwnd(h)), m, WPARAM(0), LPARAM(0)) };
    }
}

/// All that is seen of the window, except for the list.
struct Face {
    gfx: Rc<Gfx>,
    st: State,
    motion: Motion,
    lens: Lens,
    style: GlassStyle,
    surface: Surface,
    scale: f32,
    /// In units of the interface.
    size: (f32, f32),
    /// Without round corners.
    flat: bool,
    /// The pointer, what is under it, and what was pressed there.
    at: Option<(f32, f32)>,
    on: Option<Place>,
    down: Option<(Place, FilesAct)>,
    /// Where the button went down, and the field whose text is being marked since.
    from: (f32, f32),
    marking: Option<Field>,
    /// What is above the list.
    stage: Stage,
    /// The open menu, where it is, and the line that is lit.
    menu: Option<(FilesMenu, Rect, Option<usize>)>,
    _target: DesktopWindowTarget,
}

/// The size of things on the screen the window is on.
fn scale(h: isize, st: &State) -> f32 {
    unsafe { GetDpiForWindow(hwnd(h)) as f32 / 96.0 * st.cfg.general.size.factor() }
}
fn client(h: isize) -> (i32, i32) {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(hwnd(h), &mut r) };
    (r.right, r.bottom)
}
/// Colours and glass. Through a dark list one can see, so then the whole window is glass of Windows; a light one is a sheet that
/// nothing shines through.
fn dress(h: isize, st: &mut State) -> (Motion, Backdrop) {
    let motion = crate::app::look(st);
    if !backdrop::dark_lists(st.pal.dark) && st.pal.dark {
        // A light list in a dark window hurts the eyes.
        st.pal = Palette::new(false, st.pal.accent, st.cfg.look.tint);
    }
    let dark = st.pal.dark;
    let sheer = st.look.transparency && st.cfg.look.glass != Glass::Solid && !places::high_contrast();
    let set = |what, v: i32| {
        let _ = unsafe { DwmSetWindowAttribute(hwnd(h), what, &v as *const _ as _, 4) };
    };
    // Whichever kind of glass is asked for last is the one that is there, so first the other one goes.
    set(DWMWA_USE_HOSTBACKDROPBRUSH, 0);
    let clear = sheer && dark && backdrop::acrylic(h, Some(st.pal.tint.1.alpha(0.784)));
    if !clear {
        backdrop::acrylic(h, None);
        set(DWMWA_USE_HOSTBACKDROPBRUSH, 1);
    }
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32);
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
    st.files.solid = !clear;
    let b = match sheer {
        _ if clear => Backdrop::Behind,
        true if util::win11() => Backdrop::Live,
        _ => Backdrop::Solid,
    };
    (motion, b)
}

impl Face {
    fn new(h: isize, mut st: State) -> Result<Face> {
        let gfx = Gfx::new()?;
        let (motion, b) = dress(h, &mut st);
        let scale = scale(h, &st);
        let (pw, ph) = client(h);
        let size = (pw as f32 / scale, ph as f32 / scale);
        // Below the windows inside this one, so the list lies on top.
        let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(h), false)? };
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (style, lens) = (GlassStyle::new(&gfx, b, scale, 0.0)?, Lens::new(&gfx)?);
        let cx = Cx { gfx: &gfx, st: &st, motion, ctx: Ctx { apps: 0, monitor: 0, w: size.0, h: size.1 }, scale, lens: &lens };
        let surface = Surface::new(&cx, &style, (pw as f32, ph as f32), &What::Files, rect(0.0, 0.0, size.0, size.1), (0.0, 0.0))?;
        root.Children()?.InsertAtTop(&surface.glass.root)?;
        surface.glass.show()?;
        let stage = Stage::new(h, &gfx, st.pal.accent)?;
        Ok(Face { menu: None, stage, gfx, st, motion, lens, style, surface, scale, size, flat: false, at: None, on: None, down: None, from: (0.0, 0.0), marking: None, _target: target })
    }
    /// Move the mark there, in pixels of the window.
    fn mark(&mut self, r: Option<[i32; 4]>, goal: bool) -> Result<()> {
        self.stage.mark(r, goal, self.scale, self.st.pal.accent, &self.motion)
    }
    /// Say something about a thing in the window, there: x, top, bottom.
    fn tip(&mut self, say: Option<(&str, [f32; 3])>) {
        // Without these one only knows less.
        let _ = self.stage.tip(say, self.size, self.scale, &self.st.pal, &self.motion);
    }
    /// The pointer has rested on something of ours for a while.
    fn hint(&mut self) {
        let Some(s) = self.on.filter(|_| self.down.is_none()).and_then(|p| self.surface.page.spot(p)) else { return };
        if let Some(t) = s.tip.clone() {
            let r = s.r;
            self.tip(Some((&t, [r.x, r.y - 6.0, r.bottom() + 6.0])));
        }
    }
    /// Open a menu below this button, or light another line of it.
    fn menu(&mut self, what: FilesMenu, by: Option<Rect>, hot: Option<usize>) {
        let all = view::lines(&self.st.files, what);
        let at = match (by, &self.menu) {
            (Some(b), _) => {
                let (w, h) = view::menu_size(&self.gfx.shared, &all);
                rect(b.x.min(self.size.0 - w - 8.0).max(8.0), (b.bottom() + 6.0).min(self.size.1 - h - 8.0).max(8.0), w, h)
            }
            (None, Some(m)) => m.1,
            _ => return,
        };
        let new = self.menu.replace((what, at, hot)).is_none();
        let pal = self.st.pal;
        let _ = self.stage.menu(at, new, self.scale, &self.motion, |p| view::menu(p, &pal, &all, hot));
    }
    /// The line of the open menu under the pointer.
    fn line(&self) -> Option<usize> {
        let ((what, r, _), (x, y)) = (self.menu?, self.at?);
        view::menu_at(&view::lines(&self.st.files, what), r.w, x - r.x, y - r.y)
    }
    fn light(&mut self, hot: Option<usize>) {
        if let Some((what, _, was)) = self.menu {
            if was != hot {
                self.menu(what, None, hot);
            }
        }
    }
    /// The next line with something to choose.
    fn walk(&mut self, down: bool) {
        let Some((what, _, hot)) = self.menu else { return };
        let all = view::lines(&self.st.files, what);
        let some: Vec<usize> = (0..all.len()).filter(|i| all[*i].is_some()).collect();
        let n = match (hot.and_then(|h| some.iter().position(|i| *i == h)), down) {
            (Some(p), true) => (p + 1) % some.len(),
            (Some(p), false) => (p + some.len() - 1) % some.len(),
            (None, true) => 0,
            (None, false) => some.len() - 1,
        };
        self.light(Some(some[n]));
    }
    /// Close the menu, and say what was lit.
    fn choose(&mut self) -> Option<FilesAct> {
        let (what, _, hot) = self.menu.take()?;
        let _ = self.stage.no_menu(&self.motion);
        view::lines(&self.st.files, what).into_iter().nth(hot?).flatten().map(|l| l.2)
    }
    fn with<R>(&mut self, f: impl FnOnce(&Cx, &mut Surface, &GlassStyle) -> R) -> R {
        let cx = Cx { gfx: &self.gfx, st: &self.st, motion: self.motion, ctx: Ctx { apps: 0, monitor: 0, w: self.size.0, h: self.size.1 }, scale: self.scale, lens: &self.lens };
        f(&cx, &mut self.surface, &self.style)
    }
    fn paint(&mut self) {
        let ((w, h), flat) = (self.size, self.flat);
        let done = self.with(|cx, s, _| {
            s.glass.resize_overlay(w * cx.scale, h * cx.scale)?;
            s.update(cx, &What::Files, rect(0.0, 0.0, w, h), topic::VIEW, None)?;
            let to = s.glass.target();
            s.glass.move_to(Shape { radius: if flat { 0.0 } else { to.radius }, ..to }, None)
        });
        let list = crate::surface::px(parts(w, h).list, self.scale);
        let f = &self.st.files;
        // What is no real folder, the bin for one, takes no new files.
        let empty = f.empty.then_some(match () {
            _ if f.finding => Nothing::Search,
            _ if f.here.starts_with("::") => Nothing::Place,
            _ => Nothing::Folder,
        });
        if done.is_err() || self.stage.place(list, self.scale, &self.st.pal, empty, &self.motion).is_err() {
            self.recover();
        }
        self.hover(true);
    }
    /// The graphics card may have been taken away or replaced.
    fn recover(&mut self) {
        if self.gfx.recover() {
            self.restyle(self.style.backdrop.clone());
        }
    }
    fn restyle(&mut self, b: Backdrop) {
        if let Ok(s) = GlassStyle::new(&self.gfx, b, self.scale, 0.0) {
            self.style = s;
        }
        let _ = self.with(|cx, s, style| s.redo(cx, style));
        let _ = self.stage.color(self.st.pal.accent);
    }
    /// The pointer is there, in pixels of the window.
    fn point(&mut self, at: Option<(i32, i32)>) {
        self.at = at.map(|(x, y)| (x as f32 / self.scale, y as f32 / self.scale));
        self.hover(false);
    }
    fn hover(&mut self, again: bool) {
        let on = self.at.and_then(|(x, y)| self.surface.page.hit(x, y));
        if self.on != on || again && on.is_some() {
            self.on = on;
            let _ = self.with(|cx, s, _| s.page.hover(cx, on));
        }
    }
    fn act(&self, p: Place) -> Option<FilesAct> {
        match &self.surface.page.spot(p)?.act {
            Act::Files(a) => Some(a.clone()),
            _ => None,
        }
    }
    /// Something about what is written there.
    fn complain(&mut self, fd: Field, why: &str) {
        if let Some((r, _)) = self.surface.page.edit(fd) {
            self.tip(Some((why, [r.x, r.y - 6.0, r.bottom() + 6.0])));
        }
    }
    /// Put the caret under the pointer, or mark as far as there.
    fn aim(&mut self, fd: Field, mark: bool) {
        let Some(((r, size), (x, _))) = self.surface.page.edit(fd).zip(self.at) else { return };
        let sh = self.gfx.shared.clone();
        if let Some(t) = self.st.drafts.get_mut(&fd) {
            let was = t.clone();
            t.place(sh.char_at(&t.text, size, 400, x - r.x), mark);
            if *t != was {
                self.paint();
            }
        }
    }
    fn press(&mut self) {
        self.from = self.at.unwrap_or_default();
        self.down = self.on.and_then(|p| Some((p, self.act(p)?)));
        if let Some((p, _)) = self.down {
            let at = self.at;
            let _ = self.with(|cx, s, _| s.page.press(cx, p, at));
        }
    }
    /// What was clicked, if the pointer is still there.
    fn release(&mut self) -> Option<FilesAct> {
        let (p, a) = self.down.take()?;
        let _ = self.with(|cx, s, _| s.page.press(cx, p, None));
        (self.on.and_then(|p| self.act(p)) == Some(a.clone())).then_some(a)
    }
}

struct Win {
    h: isize,
    face: RefCell<Face>,
    folder: RefCell<Option<Rc<Folder>>>,
    /// The folders down to the open one.
    trail: RefCell<Vec<Step>>,
    mail: Mail,
    late: Receiver<Late>,
    /// Whether the list has spoken since it was last asked, and whether it is somewhere else now.
    spoke: Cell<bool>,
    moved: Cell<bool>,
    /// The list has to be made again, in other colours.
    anew: Cell<bool>,
    watched: Cell<bool>,
    closed: Cell<bool>,
    /// How folders look and what they are sorted by.
    prefs: Rc<RefCell<Prefs>>,
    /// The same of the open folder, from now on.
    looked: Cell<Option<Look>>,
    sorted: Cell<Option<Order>>,
    /// The words that were last searched for.
    sought: RefCell<String>,
}
thread_local!(static WIN: RefCell<Option<Rc<Win>>> = const { RefCell::new(None) });
fn win() -> Option<Rc<Win>> {
    WIN.with(|w| w.try_borrow().ok().and_then(|w| w.clone()))
}

// Windows calls the window procedure in the middle of our own calls: nothing may stay borrowed while Windows is asked for something.
impl Win {
    fn folder(&self) -> Option<Rc<Folder>> {
        self.folder.borrow().clone()
    }
    fn here(&self) -> String {
        self.trail.borrow().last().map(|s| s.path.clone()).unwrap_or_default()
    }
    /// The place for the list, in pixels.
    fn room(&self) -> [i32; 4] {
        let f = self.face.borrow();
        let r = crate::surface::px(parts(f.size.0, f.size.1).list, f.scale);
        [r.x, r.y, r.w, r.h].map(|v| v as i32)
    }
    fn put(&self, f: &Folder) {
        let k = self.face.borrow().scale;
        f.place(self.room(), (LIST_ROUND * k).ceil() as i32);
    }
    /// Make the list, and send it there.
    fn fill(self: &Rc<Self>, to: &Target) -> Result<()> {
        drop(self.folder.take());
        let dark = self.face.borrow().st.pal.dark;
        let me = Rc::downgrade(self);
        let f = Rc::new(Folder::new(self.h, self.room(), dark, move |n| {
            if let Some(w) = me.upgrade() {
                w.told(n);
            }
        })?);
        self.folder.replace(Some(f.clone()));
        self.put(&f);
        let prefs = self.prefs.clone();
        f.looks(move |p| prefs.try_borrow().map_or_else(|_| Default::default(), |l| (l.looks.of(p), l.orders.of(p))));
        self.tint();
        f.rest(stage::time(&self.face.borrow().motion));
        f.go(to);
        Ok(())
    }
    /// The colour of the marks in the list.
    fn tint(&self) {
        let c = self.face.borrow().st.pal.accent;
        if let Some(f) = self.folder() {
            f.accent(c);
        }
    }
    /// Said from inside the list, sometimes hundreds of times in a row.
    fn told(&self, n: News) {
        if let (News::Over(..) | News::Tip(_), Ok(mut f)) = (&n, self.face.try_borrow_mut()) {
            let k = f.scale;
            // Without these the list is only less lively.
            let _ = match n {
                News::Over(r, goal) => f.mark(r, goal),
                News::Tip(t) => {
                    match t {
                        Some((title, text, [x, y])) => {
                            let (x, y) = (x as f32 / k, y as f32 / k);
                            let words = format!("{title}\n{}", text.replace('\r', ""));
                            f.tip(Some((&words, [x + 2.0, y - 10.0, y + 22.0])));
                        }
                        None => f.tip(None),
                    }
                    Ok(())
                }
                _ => Ok(()),
            };
            return;
        }
        match n {
            News::Moved => self.moved.set(true),
            News::Changed => {}
            News::Look(l) => self.looked.set(Some(l)),
            News::Order(o) => self.sorted.set(Some(o)),
            _ => return,
        }
        if !self.spoke.replace(true) {
            post(self.h, NEWS);
        }
    }
    fn news(&self) {
        self.spoke.set(false);
        let Some(folder) = self.folder() else { return };
        let moved = self.moved.take();
        let trail = moved.then(|| folder.trail());
        let ((count, selected), empty, order) = (folder.counts(), folder.empty(), folder.order());
        // Of the folder one was in when it was chosen.
        let (looked, sorted) = (self.looked.take(), self.sorted.take());
        if looked.is_some() || sorted.is_some() {
            let here = self.here();
            let path = file("files.json");
            // Other windows write it too.
            let mut p: Prefs = store::load(&path);
            for p in [&mut *self.prefs.borrow_mut(), &mut p] {
                if let Some(l) = looked {
                    p.looks.set(&here, l);
                }
                if sorted.is_some() {
                    p.orders.set(&here, sorted);
                }
            }
            let _ = store::save(&path, &p);
        }
        let found = folder.finding();
        let (finding, busy) = (found.is_some(), found.is_some() && !folder.whole());
        let words = found.unwrap_or_default();
        let was = self.sought.replace(words.clone());
        let kept = self.prefs.borrow().looks.of(&trail.as_ref().and_then(|t| t.last()).map_or_else(|| self.here(), |s| s.path.clone()));
        let look = if finding { folder.look().unwrap_or(kept) } else { kept };
        let mut title = None;
        {
            let mut f = self.face.borrow_mut();
            // One went back to a search, or away from one; unless something else is being typed already.
            let other = was != words && f.st.draft(Field::Find).trim() == was;
            if other {
                f.st.drafts.insert(Field::Find, TextBox::new(&words));
            }
            let v = &mut f.st.files;
            if !moved && !other && (v.count, v.selected, v.empty, v.look, v.order, v.finding, v.busy) == (count, selected, empty, look, order, finding, busy) {
                return;
            }
            (v.count, v.selected, v.empty, v.look, v.order, v.finding, v.busy) = (count, selected, empty, look, order, finding, busy);
            if let Some(t) = trail {
                v.trail = t.iter().map(|s| s.name.clone()).collect();
                v.here = t.last().map(|s| s.path.clone()).unwrap_or_default();
                title = v.trail.last().cloned();
                self.trail.replace(t);
            }
            f.paint();
        }
        if let Some(t) = title {
            let _ = unsafe { SetWindowTextW(hwnd(self.h), &HSTRING::from(t)) };
            // The list that had the keyboard is gone.
            self.focus();
        }
        self.tick();
    }
    /// Give a field the keyboard.
    fn write(&self, fd: Field) {
        let here = self.here();
        {
            let mut f = self.face.borrow_mut();
            let t = f.st.drafts.entry(fd).or_default();
            if fd == Field::Path {
                // What has no path that one could read is left out.
                *t = TextBox::new(if here.starts_with("::") { "" } else { &here });
            }
            t.select_all();
            f.st.field = Some(fd);
            f.tip(None);
        }
        self.ink();
        // This would bring a window to the front that is not there.
        if unsafe { GetForegroundWindow() } == hwnd(self.h) {
            let _ = unsafe { SetFocus(Some(hwnd(self.h))) };
        }
    }
    /// Draw what is written.
    fn ink(&self) {
        let at = {
            let mut f = self.face.borrow_mut();
            f.paint();
            f.surface.page.caret().map(|r| crate::surface::px(r, f.scale))
        };
        if let Some(r) = at {
            win::caret(self.h, r.x as i32, r.y as i32, r.h as i32);
        }
        self.tick();
    }
    /// Nothing is written any more.
    fn unwrite(&self) {
        let Ok(mut f) = self.face.try_borrow_mut() else { return };
        if let Some(fd) = f.st.field.take() {
            if fd == Field::Path {
                f.st.drafts.remove(&fd);
            }
            f.marking = None;
            f.tip(None);
            f.paint();
            drop(f);
            self.tick();
        }
    }
    /// From a field to the list.
    fn leave(&self) {
        self.unwrite();
        self.focus();
    }
    /// Change what is written, and what follows from it. `false` if `how` does nothing.
    fn edit(&self, fd: Field, how: impl FnOnce(&mut TextBox) -> bool) -> bool {
        // On a copy: the clipboard may call back.
        let mut t = self.face.borrow().st.drafts.get(&fd).cloned().unwrap_or_default();
        if !how(&mut t) {
            return false;
        }
        let new = {
            let mut f = self.face.borrow_mut();
            f.tip(None);
            let text = t.text.clone();
            f.st.drafts.insert(fd, t).is_none_or(|o| o.text != text)
        };
        self.ink();
        if new && fd == Field::Find {
            unsafe { SetTimer(Some(hwnd(self.h)), FIND, 300, None) };
        }
        true
    }
    /// Search for what is written, if that is not what is shown.
    fn search(&self) {
        let _ = unsafe { KillTimer(Some(hwnd(self.h)), FIND) };
        let Some(folder) = self.folder() else { return };
        let words = self.face.borrow().st.draft(Field::Find).trim().to_string();
        if self.sought.replace(words.clone()) == words {
            return;
        }
        if words.is_empty() {
            folder.found_enough();
        } else if folder.find(&words).is_err() {
            self.sought.replace(folder.finding().unwrap_or_default());
            self.face.borrow_mut().complain(Field::Find, tr("Windows cannot search here"));
        }
    }
    /// Go where the written path leads.
    fn walk(&self) {
        let (text, mail) = (self.face.borrow().st.draft(Field::Path).to_string(), self.mail.clone());
        util::thread("way", move || {
            let to = way_to(&text);
            mail.send(Late::Way(text, to));
        });
    }
    /// It is known where that is.
    fn known(&self, text: &str, to: std::result::Result<Target, String>) {
        {
            let mut f = self.face.borrow_mut();
            if f.st.field != Some(Field::Path) || f.st.draft(Field::Path) != text {
                return;
            }
            if let Err(why) = &to {
                f.complain(Field::Path, why);
            }
        }
        if let (Ok(to), Some(f)) = (to, self.folder()) {
            f.go(&to);
            self.leave();
        }
    }
    fn focus(&self) {
        if unsafe { GetForegroundWindow() } == hwnd(self.h) {
            if let Some(f) = self.folder() {
                f.focus();
            }
        }
    }
    /// Take in what the threads found. Whether the places were among it.
    fn learn(&self, first: Option<Late>) -> bool {
        let mut had = false;
        let mut f = self.face.borrow_mut();
        let (mut again, mut way) = (false, None);
        for l in first.into_iter().chain(self.late.try_iter()) {
            let st = &mut f.st;
            match l {
                Late::Places(p) => {
                    had = true;
                    let glyphs = [g::DESKTOP, g::DOWNLOAD, g::FILE, g::PICTURE, g::MUSIC, g::VIDEO];
                    st.files.places = p.into_iter().zip(glyphs).filter_map(|(p, g)| p.map(|(name, path)| (name, g, path))).collect();
                }
                Late::Drives(d, r) if d == st.stats.disks && r == st.files.remote && !d.is_empty() => continue,
                Late::Drives(d, r) => (st.stats.disks, st.files.remote) = (d, r),
                Late::Way(text, to) => {
                    way = Some((text, to));
                    continue;
                }
                Late::Accent(a) => {
                    st.accent = a;
                    let (motion, b) = dress(self.h, st);
                    f.motion = motion;
                    f.restyle(b);
                }
            }
            again = true;
        }
        if again {
            f.paint();
        }
        drop(f);
        self.tint();
        if let Some((text, to)) = way {
            self.known(&text, to);
        }
        had
    }
    /// Follow the size of the window.
    fn fit(&self) {
        let (w, h) = client(self.h);
        if w == 0 || h == 0 {
            return;
        }
        let full = unsafe { IsZoomed(hwnd(self.h)) }.as_bool();
        let flat = full || unsafe { IsWindowArranged(hwnd(self.h)) }.as_bool() || !util::win11();
        {
            let mut f = self.face.borrow_mut();
            f.scale = scale(self.h, &f.st);
            f.size = (w as f32 / f.scale, h as f32 / f.scale);
            f.flat = flat;
            f.st.files.full = full;
            f.paint();
        }
        if let Some(f) = self.folder() {
            self.put(&f);
        }
        self.tick();
    }
    /// The settings of Smooth or of Windows are others now.
    fn look(&self, accent: Option<Color>) {
        let (cfg, look) = (Config::load(&file("config.toml")), util::system_look());
        {
            let mut f = self.face.borrow_mut();
            let was = f.st.pal.dark;
            (f.st.cfg, f.st.look) = (cfg, look);
            f.st.accent = accent.unwrap_or(f.st.accent);
            let (motion, b) = dress(self.h, &mut f.st);
            (f.motion, f.scale) = (motion, scale(self.h, &f.st));
            f.restyle(b);
            if f.st.pal.dark != was {
                self.anew.set(true);
            }
        }
        self.tint();
        if let Some(f) = self.folder() {
            f.rest(stage::time(&self.face.borrow().motion));
        }
        self.fit();
    }
    /// When something has to be taken away after its animation.
    fn tick(&self) {
        let now = Instant::now();
        let next = self.face.borrow_mut().surface.tick(now);
        if let Some(t) = next {
            unsafe { SetTimer(Some(hwnd(self.h)), TICK, t.saturating_duration_since(now).as_millis() as u32 + 1, None) };
        }
    }
    fn act(self: &Rc<Self>, a: FilesAct) {
        let h = hwnd(self.h);
        // These must work without a list too.
        match a {
            FilesAct::Min => {
                let _ = unsafe { ShowWindow(h, SW_MINIMIZE) };
                return;
            }
            FilesAct::Close => return post(self.h, WM_CLOSE),
            FilesAct::Max => {
                let _ = unsafe { ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }) };
            }
            _ => {}
        }
        let Some(f) = self.folder() else { return };
        if matches!(a, FilesAct::Back | FilesAct::Forward | FilesAct::Up | FilesAct::Crumb(_) | FilesAct::Place(_)) {
            // What was typed last is not searched for any more, least of all somewhere else.
            let _ = unsafe { KillTimer(Some(h), FIND) };
            let was = TextBox::new(&self.sought.borrow());
            self.face.borrow_mut().st.drafts.insert(Field::Find, was);
        }
        match a {
            FilesAct::Write => return self.write(Field::Path),
            FilesAct::Clear => {
                self.face.borrow_mut().st.drafts.remove(&Field::Find);
                self.search();
                self.unwrite();
                self.ink();
            }
            FilesAct::Back => f.back(),
            FilesAct::Forward => f.forward(),
            FilesAct::Up => f.up(),
            FilesAct::Crumb(i) => {
                let to = self.trail.borrow().get(i).map(|s| s.path.clone());
                if let Some(p) = to {
                    f.go_to(&p);
                }
            }
            FilesAct::Place(p) => f.go_to(&p),
            FilesAct::Look(l) => f.view(l),
            FilesAct::Sort(o) => f.sort(o),
            FilesAct::Menu(m) => {
                let mut f = self.face.borrow_mut();
                let by = f.on.and_then(|p| f.surface.page.spot(p)).map(|s| s.r);
                f.menu(m, by, None);
                drop(f);
                // Until something is chosen, every click is for the menu.
                unsafe { SetCapture(h) };
                return;
            }
            FilesAct::Do(d) => {
                // Before, or the name that is being typed would lose the keyboard.
                self.focus();
                return f.act(d);
            }
            FilesAct::Min | FilesAct::Max | FilesAct::Close => {}
        }
        self.focus();
    }
    /// Close the menu, and do what was chosen there.
    fn chosen(self: &Rc<Self>, yes: bool) {
        let a = self.face.borrow_mut().choose();
        let _ = unsafe { ReleaseCapture() };
        if let Some(a) = a.filter(|_| yes) {
            self.act(a);
        }
    }
    /// Keys, before they go where they were typed. The list comes first.
    fn key(self: &Rc<Self>, m: &MSG) -> bool {
        if self.face.borrow().menu.is_some() && (WM_KEYFIRST..=WM_KEYLAST).contains(&m.message) {
            match VIRTUAL_KEY(m.wParam.0 as u16) {
                _ if m.message != WM_KEYDOWN && m.message != WM_SYSKEYDOWN => {}
                k @ (VK_UP | VK_DOWN) => self.face.borrow_mut().walk(k == VK_DOWN),
                k => self.chosen(k == VK_RETURN),
            }
            return true;
        }
        let h = hwnd(self.h);
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let k = VIRTUAL_KEY(m.wParam.0 as u16);
        let (ctrl, alt) = (held(VK_CONTROL), held(VK_MENU));
        let field = match (m.message, k) {
            (WM_KEYDOWN, VK_L) if ctrl && !alt => Some(Field::Path),
            (WM_KEYDOWN, VK_F4) if !ctrl => Some(Field::Path),
            (WM_SYSKEYDOWN, VK_D) if !ctrl => Some(Field::Path),
            (WM_KEYDOWN, VK_F | VK_E) if ctrl && !alt => Some(Field::Find),
            (WM_KEYDOWN, VK_F3) if !ctrl => Some(Field::Find),
            _ => None,
        };
        // Not while a name is typed, nor in a window that asks something.
        if let Some(fd) = field.filter(|_| (m.hwnd == h || unsafe { IsChild(h, m.hwnd) }.as_bool()) && wins::class(m.hwnd) != "Edit") {
            self.write(fd);
            return true;
        }
        let written = self.face.borrow().st.field;
        if let Some(fd) = written.filter(|_| m.hwnd == h && m.message == WM_KEYDOWN) {
            match k {
                VK_ESCAPE if fd == Field::Find => self.act(FilesAct::Clear),
                VK_RETURN if fd == Field::Path => self.walk(),
                VK_RETURN | VK_DOWN if fd == Field::Find => {
                    self.search();
                    self.leave();
                }
                VK_ESCAPE | VK_TAB => self.leave(),
                _ if alt => return false,
                _ => return self.edit(fd, |t| field_key(t, self.h, false, k, ctrl, held(VK_SHIFT))),
            }
            return true;
        }
        let Some(f) = self.folder() else { return false };
        if f.key(m) {
            return true;
        }
        // Not while a name is typed, nor in a window that asks something.
        if m.hwnd != h && !unsafe { IsChild(h, m.hwnd) }.as_bool() || wins::class(m.hwnd) == "Edit" {
            return false;
        }
        match m.message {
            WM_SYSKEYDOWN if m.lParam.0 >> 29 & 1 == 1 => match k {
                VK_LEFT => f.back(),
                VK_RIGHT => f.forward(),
                VK_UP => f.up(),
                VK_F4 => post(self.h, WM_CLOSE),
                _ => return false,
            },
            WM_KEYDOWN if k == VK_BACK => f.up(),
            WM_KEYDOWN if k == VK_N && held(VK_CONTROL) && held(VK_SHIFT) && !held(VK_MENU) => f.act(Deed::NewFolder),
            WM_KEYDOWN if held(VK_CONTROL) && !held(VK_MENU) && !held(VK_SHIFT) => match k {
                VK_N => drop(spawn(&Target::Folder(self.here()), Some(self.face.borrow().st.accent))),
                VK_W => post(self.h, WM_CLOSE),
                _ => return false,
            },
            _ => return false,
        }
        true
    }
    fn keep(&self) {
        let path = file("files.json");
        let mut p: Prefs = store::load(&path);
        p.full = unsafe { IsZoomed(hwnd(self.h)) }.as_bool();
        p.place = places::normal(self.h).or(p.place);
        let _ = store::save(&path, &p);
    }
    /// The window goes; the process stays until everything that was begun here is done.
    fn close(&self) -> bool {
        // One of its windows is asking something.
        if self.closed.get() || !unsafe { IsWindowEnabled(hwnd(self.h)) }.as_bool() {
            return false;
        }
        self.closed.set(true);
        self.keep();
        unsafe {
            // An open menu would hold everything up.
            let _ = EndMenu();
            let _ = ShowWindow(hwnd(self.h), SW_HIDE);
            PostQuitMessage(0);
        }
        true
    }
    /// Another Smooth asks for something. Come to the front if this window has it.
    fn asked(&self, d: &COPYDATASTRUCT) -> bool {
        if self.closed.get() || d.lpData.is_null() || !matches!(d.dwData, SHOW | SELECT) {
            return false;
        }
        let text = unsafe { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) };
        let Ok(p) = std::str::from_utf8(text) else { return false };
        let plain = |p: &str| p.trim_end_matches('\\').to_lowercase();
        let folder = if d.dwData == SHOW { Some(p.as_ref()) } else { std::path::Path::new(p).parent() };
        if folder.and_then(|f| f.to_str()).is_none_or(|f| plain(f) != plain(&self.here())) {
            return false;
        }
        if d.dwData == SELECT {
            if let Some(f) = self.folder() {
                f.go(&Target::Select(p.into()));
            }
        }
        unsafe {
            if IsIconic(hwnd(self.h)).as_bool() {
                let _ = ShowWindow(hwnd(self.h), SW_RESTORE);
            }
            if !hands_off() {
                let _ = SetForegroundWindow(GetLastActivePopup(hwnd(self.h)));
            }
        }
        true
    }

    fn hear(self: &Rc<Self>, m: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
        let h = hwnd(self.h);
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        match m {
            WM_NCHITTEST => return Some(self.part(x, y) as isize),
            WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => self.fit(),
            WM_DPICHANGED => {
                let r = unsafe { *(l.0 as *const RECT) };
                let _ = unsafe { SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
                self.fit();
            }
            WM_GETMINMAXINFO => {
                let k = self.face.borrow().scale;
                unsafe { (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (640.0 * k) as i32, y: (420.0 * k) as i32 } };
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN if self.face.borrow().menu.is_some() => {
                let line = {
                    let mut f = self.face.borrow_mut();
                    f.at = Some((x as f32 / f.scale, y as f32 / f.scale));
                    let line = f.line();
                    f.light(line);
                    line
                };
                match (m, line) {
                    (WM_MOUSEMOVE, _) => {
                        unsafe { SetCursor(LoadCursorW(None, IDC_ARROW).ok()) };
                    }
                    (WM_LBUTTONUP, Some(_)) => self.chosen(true),
                    (WM_LBUTTONDOWN | WM_RBUTTONDOWN, None) => self.chosen(false),
                    _ => {}
                }
            }
            WM_MOUSEMOVE => {
                if !self.watched.replace(true) {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = unsafe { TrackMouseEvent(&mut t) };
                }
                let mut f = self.face.borrow_mut();
                let was = f.on;
                f.point(Some((x, y)));
                if let Some(fd) = f.marking {
                    f.aim(fd, true);
                }
                let far = f.at.is_some_and(|(x, y)| (x - f.from.0).abs().max((y - f.from.1).abs()) > 4.0);
                if far && matches!(f.down, Some((_, FilesAct::Write))) {
                    // Beside the path the window can be taken too, like by any other title.
                    f.release();
                    drop(f);
                    let _ = unsafe { ReleaseCapture() };
                    let mut p = POINT { x, y };
                    let _ = unsafe { ClientToScreen(h, &mut p) };
                    unsafe { SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM((p.y << 16 | p.x & 0xffff) as isize))) };
                    return Some(0);
                }
                if f.on != was {
                    f.tip(None);
                    unsafe { SetTimer(Some(h), HINT, 550, None) };
                }
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                self.watched.set(false);
                let mut f = self.face.borrow_mut();
                f.point(None);
                f.tip(None);
            }
            WM_LBUTTONDOWN => {
                let field = {
                    let mut f = self.face.borrow_mut();
                    f.point(Some((x, y)));
                    f.press();
                    f.tip(None);
                    match f.on.and_then(|p| f.surface.page.spot(p)).map(|s| &s.act) {
                        Some(Act::Field(fd)) => Some(*fd),
                        _ => None,
                    }
                };
                if let Some(fd) = field {
                    if self.face.borrow().st.field != Some(fd) {
                        self.write(fd);
                    }
                    let mut f = self.face.borrow_mut();
                    f.aim(fd, w.0 & 4 != 0);
                    f.marking = Some(fd);
                }
                unsafe { SetCapture(h) };
                self.tick();
            }
            WM_LBUTTONUP => {
                let a = {
                    let mut f = self.face.borrow_mut();
                    f.point(Some((x, y)));
                    f.marking = None;
                    f.release()
                };
                let _ = unsafe { ReleaseCapture() };
                self.tick();
                if let Some(a) = a {
                    self.act(a);
                }
            }
            WM_CAPTURECHANGED => {
                // Closing the menu gives the mouse back too.
                if let Ok(mut f) = self.face.try_borrow_mut() {
                    drop(f.release());
                    f.marking = None;
                    f.choose();
                }
            }
            WM_CLIPBOARDUPDATE => {
                let mut f = self.face.borrow_mut();
                let now = can_paste();
                if std::mem::replace(&mut f.st.files.paste, now) != now {
                    f.paint();
                }
            }
            WM_APPCOMMAND => {
                let f = self.folder()?;
                // The side buttons of the mouse: APPCOMMAND_BROWSER_BACKWARD and _FORWARD.
                match l.0 >> 16 & 0xfff {
                    1 => f.back(),
                    2 => f.forward(),
                    _ => return None,
                }
                return Some(1);
            }
            WM_SETFOCUS if self.face.try_borrow().is_ok_and(|f| f.st.field.is_some()) => {}
            WM_SETFOCUS => self.folder()?.focus(),
            // To the list, not to another program.
            WM_KILLFOCUS if unsafe { IsChild(h, HWND(w.0 as _)) }.as_bool() => self.unwrite(),
            WM_CHAR => {
                let fd = self.face.borrow().st.field?;
                if let Some(c) = win::typed(w.0 as u16).filter(|c| !c.is_control()) {
                    self.edit(fd, |t| {
                        t.insert(c.encode_utf8(&mut [0; 4]));
                        true
                    });
                }
            }
            // The low half of `l` is the part of the window, and the message comes from the list too.
            WM_SETCURSOR if w.0 as isize == self.h && l.0 as u32 & 0xffff == HTCLIENT => {
                let f = self.face.try_borrow().ok()?;
                f.on.and_then(|p| f.surface.page.spot(p)).filter(|s| matches!(s.act, Act::Field(_)))?;
                unsafe { SetCursor(LoadCursorW(None, IDC_IBEAM).ok()) };
                return Some(1);
            }
            WM_ACTIVATE => {
                if w.0 & 0xffff != WA_INACTIVE as usize {
                    self.mail.drives();
                }
                return None;
            }
            WM_DEVICECHANGE => {
                self.mail.drives();
                return None;
            }
            // They come in crowds.
            WM_SETTINGCHANGE => {
                unsafe { SetTimer(Some(h), LOOK, 300, None) };
                return None;
            }
            WM_TIMER => {
                let _ = unsafe { KillTimer(Some(h), w.0) };
                let sys = self.face.borrow().st.look;
                match w.0 {
                    TICK => self.tick(),
                    HINT => self.face.borrow_mut().hint(),
                    FIND => self.search(),
                    LOOK if sys != util::system_look() || self.face.borrow().st.files.solid != self.face.borrow().solid() => self.look(None),
                    _ => {}
                }
            }
            WM_DISPLAYCHANGE => {
                self.face.borrow_mut().recover();
                return None;
            }
            NEWS => self.news(),
            LATE => {
                self.learn(None);
                self.tick();
            }
            WM_COPYDATA => return Some(self.asked(unsafe { &*(l.0 as *const COPYDATASTRUCT) }) as isize),
            WM_CLOSE => drop(self.close()),
            WM_ENDSESSION if w.0 != 0 => self.keep(),
            _ if m == called() => match w.0 {
                TELL => self.look(Some(rgb(l.0 as u32 & 0xff_ffff))),
                LEAVE => drop(self.close()),
                RENEW if self.close() => drop(spawn(&Target::Folder(self.here()), Some(self.face.borrow().st.accent))),
                _ => {}
            },
            _ => return None,
        }
        Some(0)
    }
    /// Edges to pull at, a strip to take the window by, and the rest.
    fn part(&self, x: i32, y: i32) -> u32 {
        let h = hwnd(self.h);
        let mut p = POINT { x, y };
        let _ = unsafe { ScreenToClient(h, &mut p) };
        let ((w, high), f) = (client(self.h), self.face.borrow());
        let b = (6.0 * f.scale) as i32;
        if !unsafe { IsZoomed(h) }.as_bool() {
            match (p.x < b, p.x >= w - b, p.y < b, p.y >= high - b) {
                (true, _, true, _) => return HTTOPLEFT,
                (_, true, true, _) => return HTTOPRIGHT,
                (true, _, _, true) => return HTBOTTOMLEFT,
                (_, true, _, true) => return HTBOTTOMRIGHT,
                (true, ..) => return HTLEFT,
                (_, true, ..) => return HTRIGHT,
                (_, _, true, _) => return HTTOP,
                (.., true) => return HTBOTTOM,
                _ => {}
            }
        }
        let (x, y) = (p.x as f32 / f.scale, p.y as f32 / f.scale);
        if y < HEAD && f.surface.page.hit(x, y).is_none() {
            HTCAPTION
        } else {
            HTCLIENT
        }
    }
}
impl Face {
    /// Whether nothing should shine through the window, as things are now.
    fn solid(&self) -> bool {
        !(self.st.pal.dark && self.st.look.transparency && self.st.cfg.look.glass != Glass::Solid && !places::high_contrast())
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            // All of the window is ours. One that fills the screen sticks out by its frame.
            WM_NCCALCSIZE if w.0 != 0 => {
                if IsZoomed(h).as_bool() {
                    let r = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    let d = GetDpiForWindow(h);
                    let b = GetSystemMetricsForDpi(SM_CXFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d);
                    (r.left, r.top, r.right, r.bottom) = (r.left + b, r.top + b, r.right - b, r.bottom - b);
                }
                return LRESULT(0);
            }
            // Or Windows draws its old frame over ours.
            WM_NCACTIVATE => return DefWindowProcW(h, m, w, LPARAM(-1)),
            // Black without any opacity, which lets the glass be seen.
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                FillRect(dc, &p.rcPaint, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                let _ = EndPaint(h, &p);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            _ => {}
        }
        // A panic cannot cross Windows: the program would end, and a copy with it.
        let r = std::panic::catch_unwind(|| win().filter(|w| w.h == id(h)).and_then(|me| me.hear(m, w, l)));
        r.ok().flatten().map_or_else(|| DefWindowProcW(h, m, w, l), LRESULT)
    }
}

fn hands_off() -> bool {
    std::env::var_os("SMOOTH_TEST").is_some()
}
/// Where the window opens, and whether it fills the screen.
fn place(p: &mut Prefs, size: f32) -> [i32; 4] {
    let all = util::monitors();
    let free: Vec<_> = all.iter().map(|m| places::free(m.id).unwrap_or([m.x, m.y, m.w, m.h])).collect();
    let (x, y) = util::cursor();
    let under = util::monitor_at(x, y);
    // For trials: this screen, whatever is remembered.
    let fixed = std::env::var("SMOOTH_SCREEN").ok().and_then(|s| s.parse::<usize>().ok()).filter(|n| *n < all.len());
    let here = fixed.or_else(|| all.iter().position(|m| m.id == under)).unwrap_or(0);
    let k = all.get(here).map_or(1.0, |m| m.scale) * size;
    // Nowhere, so in the middle, but as large as things are on that screen.
    let new = [i32::MAX, i32::MAX, (1180.0 * k) as i32, (740.0 * k) as i32];
    p.place = p.place.filter(|_| fixed.is_none()).or(Some(new));
    let mut r = placed(p, &free, here);
    // Not exactly on top of another one.
    let taken: Vec<_> = windows().into_iter().filter(|w| unsafe { IsWindowVisible(hwnd(w.0)) }.as_bool()).filter_map(|w| places::normal(w.0)).collect();
    for _ in 0..10 {
        if !taken.iter().any(|t| t[..2] == r[..2]) {
            break;
        }
        let step = (30.0 * k) as i32;
        r = placed(&Prefs { place: Some([r[0] + step, r[1] + step, r[2], r[3]]), ..p.clone() }, &free, here);
    }
    r
}

/// `--files`: show one folder, and stay until the window is closed and all is done.
pub fn run(args: &[String]) {
    // Before an update can give this file another name. And no folder is held on to by a program that merely started in it.
    let _ = exe().parent().map(std::env::set_current_dir);
    let (told, rest): (Vec<_>, Vec<_>) = args.iter().cloned().partition(|a| a.starts_with("--accent="));
    let accent = told.first().and_then(|a| Color::parse(&a["--accent=".len()..]));
    let to = target(&rest);
    let Ok(_queue) = crate::render::queue().and_then(|q| unsafe { OleInitialize(None) }.map(|_| q)) else { return explorer(&to) };
    let work = Work::watch();
    if open_window(&to, accent).is_err() {
        // One can always do with the window of Windows.
        WIN.take();
        return explorer(&to);
    }
    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
        let Some(w) = win() else { break };
        if !w.key(&m) {
            unsafe {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        // Some menu may have taken the message that ends this loop.
        if w.closed.get() {
            break;
        }
        // Only here is it certain that the list is not in the middle of something.
        if w.anew.take() {
            let to = Target::Folder(w.here());
            if w.fill(&to).is_err() {
                explorer(&to);
                post(w.h, WM_CLOSE);
            }
        }
    }
    if let Some(w) = win() {
        drop(w.folder.take());
    }
    // The window itself stays: progress windows belong to it.
    work.wait();
    // What is drawn has to go before the queue it is drawn with.
    WIN.take();
}

fn open_window(to: &Target, accent: Option<Color>) -> Result<()> {
    let (tx, late) = channel();
    let mail = Mail { tx, to: Default::default() };
    let m = mail.clone();
    util::thread("places", move || m.send(Late::Places(places::known())));
    mail.drives();
    let cfg = Config::load(&file("config.toml"));
    if accent.is_none() && Color::parse(&cfg.look.accent).is_none() {
        let (m, (x, y)) = (mail.clone(), util::cursor());
        util::thread("wallpaper", move || {
            if let Some(a) = smooth_core::color::accent(&wallpaper::pixels(&wallpaper::current(x, y), 320, 180).rgba()) {
                m.send(Late::Accent(a));
            }
        });
    }
    let mut st = State::new(cfg, util::system_look());
    st.accent = accent.unwrap_or(st.accent);
    st.files.paste = can_paste();
    let mut p: Prefs = store::load(&file("files.json"));
    let [x, y, w, h] = place(&mut p, st.cfg.general.size.factor());
    crate::app::look(&mut st);
    unsafe {
        let hi = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        // With a menu of its own Windows would draw its buttons too.
        let style = (WS_OVERLAPPEDWINDOW & !WS_SYSMENU) | WS_CLIPCHILDREN;
        let win = CreateWindowExW(Default::default(), CLASS, &HSTRING::from(tr("Folders")), style, x, y, w, h, None, None, Some(hi.into()), None)?;
        let made = (|| {
            SetPropW(win, HOME, Some(HANDLE(home() as _)))?;
            places::dress(id(win));
            // The frame as we want it, before anything is measured.
            SetWindowPos(win, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)?;
            let me = Rc::new(Win {
                h: id(win),
                face: RefCell::new(Face::new(id(win), st)?),
                folder: Default::default(),
                trail: Default::default(),
                mail,
                late,
                spoke: Default::default(),
                moved: Default::default(),
                anew: Default::default(),
                watched: Default::default(),
                closed: Default::default(),
                prefs: Rc::new(RefCell::new(p.clone())),
                looked: Default::default(),
                sorted: Default::default(),
                sought: Default::default(),
            });
            WIN.set(Some(me.clone()));
            me.mail.to.store(me.h, SeqCst);
            clipboard::watch(me.h);
            me.fill(to)?;
            // With the places from the start, if Windows does not take too long.
            let until = Instant::now() + Duration::from_millis(150);
            while let Ok(l) = me.late.recv_timeout(until.saturating_duration_since(Instant::now())) {
                if me.learn(Some(l)) {
                    break;
                }
            }
            let _ = ShowWindow(
                win,
                if hands_off() {
                    SW_SHOWNOACTIVATE
                } else if p.full {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOW
                },
            );
            if !hands_off() {
                let _ = SetForegroundWindow(win);
            }
            Ok(())
        })();
        if made.is_err() {
            WIN.take();
            let _ = DestroyWindow(win);
        }
        made
    }
}

// How the bar and these windows speak.

/// What a message to all of them asks for.
const TELL: usize = 1;
const LEAVE: usize = 2;
const RENEW: usize = 3;
/// What one of them is asked with a path.
const SHOW: usize = 0x5346_0001;
const SELECT: usize = 0x5346_0002;

fn called() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SmoothFilesCall")) })
}
/// This program, under the name it was started with.
fn exe() -> PathBuf {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| std::env::current_exe().unwrap_or_default()).clone()
}
fn home() -> isize {
    number(&util::data_dir().to_string_lossy())
}
/// A folder as a number, the same in every version. Never 0.
fn number(dir: &str) -> isize {
    (dir.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |n, b| (n ^ b as u64).wrapping_mul(0x100_0000_01b3)) | 1) as isize
}
/// Our windows and their processes, those too that are closed but not done.
fn windows() -> Vec<(isize, u32)> {
    let (mut v, mut last) = (vec![], None);
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, CLASS, None) {
            last = Some(h);
            if GetPropW(h, HOME).0 as isize == home() {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                v.push((id(h), pid));
            }
        }
    }
    v
}
fn call_all(what: usize, l: isize) -> Vec<u32> {
    let all = windows();
    for (h, _) in &all {
        let _ = unsafe { PostMessageW(Some(hwnd(*h)), called(), WPARAM(what), LPARAM(l)) };
    }
    all.into_iter().map(|w| w.1).collect()
}
fn ask(h: isize, what: usize, path: &str) -> bool {
    let d = COPYDATASTRUCT { dwData: what, cbData: path.len() as u32, lpData: path.as_ptr() as _ };
    let mut yes = 0;
    unsafe {
        // One that does not answer must not hold up the others.
        SendMessageTimeoutW(hwnd(h), WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 200, Some(&mut yes));
    }
    yes == 1
}
fn spawn(t: &Target, accent: Option<Color>) -> Option<Child> {
    let mut c = Command::new(exe());
    c.arg("--files").args(accent.map(|a| format!("--accent={}", a.hex())));
    match t {
        Target::ThisPc => {}
        Target::Folder(p) => drop(c.arg(p)),
        Target::Select(p) => drop(c.args(["--select", p])),
    }
    let child = c.spawn().ok();
    if child.is_none() {
        explorer(t);
    }
    child
}
/// Whether it broke down before it could show anything. Waits for as long as it runs. One that was shown stays longer than this.
fn broke(mut c: Child) -> bool {
    let t = Instant::now();
    c.wait().is_ok_and(|s| !s.success()) && t.elapsed() < Duration::from_secs(8)
}
/// The same in the window of Windows.
fn explorer(t: &Target) {
    match t {
        Target::ThisPc => drop(util::run("explorer.exe", THIS_PC, false)),
        Target::Folder(p) => drop(util::run("explorer.exe", &format!("\"{p}\""), false)),
        Target::Select(p) => util::reveal(p),
    }
}

/// Bring the window forward that shows this already, or open one. Not on the thread of the interface: every window is asked.
pub fn open(t: &Target, accent: Color) {
    let (what, path) = match t {
        Target::ThisPc => (SHOW, THIS_PC),
        Target::Folder(p) => (SHOW, p.as_str()),
        Target::Select(p) => (SELECT, p.as_str()),
    };
    if !hands_off() {
        util::earn_foreground();
        wins::let_forward();
    }
    let seen = windows().into_iter().filter(|w| unsafe { IsWindowVisible(hwnd(w.0)) }.as_bool());
    if !seen.into_iter().any(|w| ask(w.0, what, path)) {
        // The list loads parts of other programs, and one of those may bring it down.
        if spawn(t, Some(accent)).is_some_and(broke) {
            explorer(t);
        }
    }
}
/// The settings were changed, or the wallpaper.
pub fn tell_look(accent: Color) {
    let n = u32::from_str_radix(&accent.hex()[1..], 16).unwrap_or_default();
    call_all(TELL, n as isize);
}
/// Close all of them. `false` if one is still at work after a while.
pub fn leave() -> bool {
    let until = Instant::now() + Duration::from_secs(15);
    call_all(LEAVE, 0).into_iter().all(|pid| crate::guard::ended(pid, until.saturating_duration_since(Instant::now())))
}
/// Close all of them, and open the same folders with the program that is there now.
pub fn renew() {
    call_all(RENEW, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_that_breaks_down_is_noticed() {
        let end = |code: &str| broke(Command::new("cmd").args(["/c", "exit", code]).spawn().unwrap());
        assert!(end("101") && end("-1073741819") && !end("0"));
    }
    /// An old window must be found by a newer program.
    #[test]
    fn the_number_of_a_home_stays_the_same() {
        assert_eq!(number(r"C:\Users\A\Smooth"), number(r"c:\users\a\smooth"));
        assert_eq!(number("a"), 0xaf63_dc4c_8601_ec8du64 as isize);
    }
}
