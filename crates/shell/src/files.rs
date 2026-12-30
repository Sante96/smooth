//! The window for folders. Every one is a process of its own: what is copied there goes on whatever becomes of the bar, and what
//! breaks there breaks alone. The other half of this file is how the bar speaks to these windows.
mod fly;
use crate::app::file;
use crate::glance::{Peek, Sight, Wanted};
use crate::input::field_key;
use crate::stage::{self, Stage};
use crate::state::{Act, Favourite, Field, FilesAct, FilesMenu, Pick, Recent, State, What};
use crate::surface::{Cx, Place, Pull, Surface};
use crate::ui::{g, Ctx, Role, Spot, Ui};
use crate::uia::Ask;
use crate::views::files::{self as view, Area, Nothing, HEAD};
use crate::views::{context, topic};
use crate::{carry, popup, win};
use smooth_compose::glass::{fade, go};
use smooth_compose::parts::Lens;
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer, Shape};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Config, Glass};
use smooth_core::edit::TextBox;
use smooth_core::files::{self as core, on_disk, parts, patterns, placed, tab_width, targets, Asked, Deed, Group, Look, Order, Prefs, Target, GALLERY, LINUX, LIST_ROUND, NETWORK, TAB_GAP, THIS_PC};
use smooth_core::i18n::tr;
use smooth_core::{rect, store, Rect};
use smooth_motion::Motion;
use smooth_platform::dialogs::{self, Dialog, Fate, How, Told};
use smooth_platform::folder::{self, can_paste, way_to, Folder, News, Step, Work};
use smooth_platform::glance::{self, Film, Inside};
use smooth_platform::image::Pixels;
use smooth_platform::menus::{self, Native};
use smooth_platform::onto::{self, Drag, Onto};
use smooth_platform::places::{Drive, Kid, Kind};
use smooth_platform::util::{self, hwnd, id};
use smooth_platform::{apps, backdrop, clipboard, places, wallpaper, wins};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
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
use windows::UI::Composition::{ContainerVisual, InsetClip, SpriteVisual};
use windows_numerics::{Vector2, Vector3};

const CLASS: PCWSTR = w!("SmoothFiles");
/// Whose window it is: a copy with other data is another program.
const HOME: PCWSTR = w!("SmoothHome");
/// The list has something to say.
const NEWS: u32 = WM_APP + 1;
/// A thread has.
const LATE: u32 = WM_APP + 2;
/// So many names of selected files are written where one says which to open. Hundreds would take long to draw. All the files are handed over.
const LENT: usize = 50;
/// The keyboard came to the window, and is for the list.
const HAND: u32 = WM_APP + 40;
/// Timers.
const TICK: usize = 1;
const LOOK: usize = 2;
const HINT: usize = 3;
/// Nothing was typed for a while: search.
const FIND: usize = 4;
/// The window has come, and may be animated again.
const CAME: usize = 5;
const STAND: usize = 6;
/// What Windows shows in all folders has changed.
const AGAIN: usize = 7;
/// Something about the file that is looked into goes on by itself.
const PEEK: usize = 8;

/// What was found out on other threads.
enum Late {
    Places(Vec<Favourite>),
    /// Who is here, the folders used often, and the files used last.
    Used(String, Vec<Favourite>, Vec<Recent>),
    Tree(Vec<Favourite>),
    /// The folders in this one.
    Kids(String, Vec<Kid>),
    /// What a file looks like.
    Pic(String, Option<Pixels>),
    Drives(Vec<Drive>),
    /// One of them has answered at last.
    Drive(Drive),
    Accent(Color),
    /// What a file looks like inside, and what there is to say about it.
    Glance(String, Option<Sight>, Option<String>),
    /// One page of it, all there is to see in the picture, or a film.
    Page(String, u32, Pixels),
    Closer(String, Option<Pixels>),
    Film(String, Film),
    /// Where a path leads that was typed, or why nowhere.
    Way(String, std::result::Result<Target, String>),
    /// Windows wants to know something.
    Asks(Arc<smooth_platform::carry::Job>),
    /// What became of the window of the other program, of what it was told, and what the file is called now.
    Fate(Fate),
    Told(Told),
    Called(String),
    /// Several files can be chosen there.
    Many,
}
#[derive(Clone)]
struct Mail {
    tx: Sender<Late>,
    /// The window, once there is one.
    to: Arc<AtomicIsize>,
    /// Drives far away are being asked.
    busy: Arc<AtomicBool>,
    /// The file that is looked into.
    wanted: Arc<Mutex<String>>,
    /// The folders whose folders are being looked for.
    asked: Arc<Mutex<Vec<String>>>,
}
impl Mail {
    fn send(&self, l: Late) {
        let _ = self.tx.send(l);
        post(self.to.load(SeqCst), LATE);
    }
    /// What else is in the column, and how much room there is; that may take a sleeping disk seconds.
    fn drives(&self) {
        let me = self.clone();
        util::thread("tree", move || {
            let sign = |p: &str| match p {
                p if p.eq_ignore_ascii_case(GALLERY) => g::PHOTOS,
                p if p.eq_ignore_ascii_case(NETWORK) => g::NETWORK,
                p if p.eq_ignore_ascii_case(LINUX) => g::CODE,
                p if p.starts_with(THIS_PC) => g::PHONE,
                _ => g::CLOUD,
            };
            me.send(Late::Tree(places::tree().into_iter().map(|(name, path)| Favourite { key: path.clone(), name, glyph: sign(&path), path }).collect()));
        });
        let me = self.clone();
        util::thread("drives", move || {
            let (far, near): (Vec<_>, Vec<_>) = places::drives().into_iter().partition(|d| d.kind == Kind::Far);
            let mut all: Vec<_> = near.into_iter().filter_map(Drive::look).chain(far.iter().cloned()).collect();
            all.sort_by_key(|d| d.letter);
            me.send(Late::Drives(all));
            // A server that is gone lets one wait for long: never twice at a time.
            if !far.is_empty() && !me.busy.swap(true, SeqCst) {
                far.into_iter().filter_map(Drive::look).for_each(|d| me.send(Late::Drive(d)));
                me.busy.store(false, SeqCst);
            }
        });
    }
    /// What folders there are in this one. A server that is gone lets one wait for long: never twice at a time.
    fn kids(&self, path: &str) {
        let mut asked = self.asked.lock().unwrap();
        if asked.iter().any(|p| p == path) {
            return;
        }
        asked.push(path.into());
        let (me, path) = (self.clone(), path.to_string());
        util::thread("kids", move || {
            let all = places::folders(&path);
            me.asked.lock().unwrap().retain(|p| *p != path);
            me.send(Late::Kids(path, all));
        });
    }
    /// The names of the favourites, and where they are; and what was used last.
    fn places(&self) {
        let me = self.clone();
        util::thread("places", move || {
            const GLYPHS: [char; 6] = [g::DESKTOP, g::DOWNLOAD, g::FILE, g::PICTURE, g::MUSIC, g::VIDEO];
            let one = |key: String| {
                let (name, path) = places::named(&key)?;
                let glyph = core::KNOWN.iter().position(|k| *k == key).map_or(g::FOLDER, |i| GLYPHS[i]);
                Some(Favourite { key, name, glyph, path })
            };
            let own = store::load::<Prefs>(&file("files.json")).places;
            let chosen = own.is_some();
            let send = |keys: Vec<String>| me.send(Late::Places(keys.into_iter().filter_map(one).collect()));
            own.into_iter().for_each(send);
            let used = places::used();
            if !chosen {
                // Those pinned in Windows, until somebody changes them here.
                send(if used.pinned.is_empty() { core::KNOWN.map(String::from).into() } else { used.pinned.iter().map(|p| places::key(p)).collect() });
            }
            let file = |(path, at): (String, i64)| {
                let p = std::path::Path::new(&path);
                let name = |p: &std::path::Path| p.file_name().map_or_else(|| p.to_string_lossy(), |n| n.to_string_lossy()).into_owned();
                Recent { name: name(p), from: p.parent().map(name).unwrap_or_default(), at, path }
            };
            me.send(Late::Used(util::user_name(), used.often.into_iter().filter_map(one).collect(), used.files.into_iter().map(file).collect()));
        });
    }
    /// What is in there. `px`: how large a picture may be. `first`: none was looked into before.
    fn glance(&self, path: String, px: i32, first: bool) {
        let me = self.clone();
        util::thread("glance", move || {
            // Whoever holds an arrow key passes by most of them.
            if !first {
                std::thread::sleep(Duration::from_millis(40));
            }
            let wanted = || *me.wanted.lock().unwrap() == path;
            if !wanted() {
                return;
            }
            let (what, about) = glance::look(&path, px);
            let text = matches!(what, Some(Inside::Text(_)));
            let sight = what.map(|w| match w {
                Inside::Picture(p) => Sight::Picture(p),
                Inside::Icon(p) => Sight::Icon(p),
                Inside::Text(t) => Sight::Text(t),
            });
            me.send(Late::Glance(path.clone(), sight, Some(about)));
            if text || !wanted() {
                return;
            }
            // Until then one sees its first page or a picture out of it.
            let _ = glance::pages(&path, |all, ask| me.send(Late::Glance(path.clone(), Some(Sight::Pages(all, ask)), None)), |i, p| me.send(Late::Page(path.clone(), i, p)));
            if let Some(f) = Film::open(&path).filter(|_| wanted()) {
                me.send(Late::Film(path, f));
            }
        });
    }
    /// The same picture with all there is to see in it.
    fn closer(&self, path: String) {
        let me = self.clone();
        util::thread("closer", move || {
            let p = glance::closer(&path);
            me.send(Late::Closer(path, p));
        });
    }
    /// What these look like. Some take seconds, so that others go on meanwhile.
    fn pictures(&self, all: Vec<String>, px: i32) {
        for i in 0..4.min(all.len()) {
            let (me, some) = (self.clone(), all.iter().skip(i).step_by(4).cloned().collect::<Vec<_>>());
            util::thread("pictures", move || {
                for p in some {
                    let pic = apps::preview(&p, px);
                    me.send(Late::Pic(p, pic));
                }
            });
        }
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
    /// The sheet behind everything is at least this large, in pixels, while the window is on its way: it always comes a picture early or late.
    reach: (f32, f32),
    /// The pointer, what is under it, and what was pressed there.
    at: Option<(f32, f32)>,
    on: Option<Place>,
    down: Option<(Place, FilesAct)>,
    /// The same of the middle button.
    pressed: Option<FilesAct>,
    /// Where the button went down, and the field whose text is being marked since.
    from: (f32, f32),
    marking: Option<Field>,
    /// Where the keyboard is, if neither in the list nor in a field, and what is there: after painting places have other numbers.
    focus: Option<(Place, FilesAct)>,
    h: isize,
    /// What is being moved about with the pointer.
    carry: Option<Carry>,
    /// What files are being dragged over, or before which favourite they are.
    over: (Option<FilesAct>, Option<usize>),
    /// The first page, and whether it is seen.
    home: Front,
    homely: bool,
    row: Row,
    mail: Mail,
    /// What is above the list.
    stage: Stage,
    /// The file that is looked into, over all the rest.
    peek: Option<Peek>,
    /// All of it, except for what is above the list.
    root: ContainerVisual,
    _target: DesktopWindowTarget,
}

/// The tabs. Each is seen through a window of its own onto one picture of all, so that it can glide to its place.
struct Row {
    root: ContainerVisual,
    layer: Layer,
    parts: Vec<(u32, Rect, ContainerVisual, SpriteVisual)>,
    /// How large the window was.
    size: (f32, f32),
}
impl Row {
    fn new(gfx: &Rc<Gfx>) -> Result<Row> {
        Ok(Row { root: gfx.compositor.CreateContainerVisual()?, layer: gfx.layer()?, parts: vec![], size: (0.0, 0.0) })
    }
    fn paint(&mut self, st: &State, size: (f32, f32), k: f32, m: &Motion) -> Result<()> {
        let mut all = vec![];
        let high = parts(size.0, size.1).tabs.bottom() + 2.0;
        self.layer.paint(size.0, high, k, |p| all = view::tabs(&mut Ui::new(p, st, Ctx { apps: 0, monitor: 0, w: size.0, h: size.1 })))?;
        let (kids, first) = (self.root.Children()?, self.parts.is_empty());
        // While the window changes its size nothing may lag behind.
        let on = m.feedback().filter(|_| std::mem::replace(&mut self.size, size) == size);
        let was = std::mem::take(&mut self.parts);
        for (_, _, v, _) in was.iter().filter(|w| all.iter().all(|a| a.0 != w.0)) {
            kids.Remove(v)?;
        }
        for (n, r) in all {
            let at = crate::surface::px(r, k);
            let (v, pic, old) = match was.iter().find(|w| w.0 == n) {
                Some((_, old, v, pic)) => (v.clone(), pic.clone(), Some(*old)),
                None => {
                    let c = self.root.Compositor()?;
                    let (v, pic) = (c.CreateContainerVisual()?, c.CreateSpriteVisual()?);
                    v.SetClip(&c.CreateInsetClip()?)?;
                    pic.SetBrush(self.layer.brush())?;
                    v.Children()?.InsertAtTop(&pic)?;
                    kids.InsertAtBottom(&v)?;
                    (v, pic, None)
                }
            };
            pic.SetSize(self.layer.visual.Size()?)?;
            pic.SetOffset(Vector3 { X: -at.x, Y: 0.0, Z: 0.0 })?;
            v.SetSize(Vector2 { X: at.w, Y: high * k })?;
            match old {
                Some(old) if old.x == r.x => {}
                Some(_) => go(&v, h!("Offset.X"), None, at.x, on, Duration::ZERO)?,
                None if first => go(&v, h!("Offset.X"), None, at.x, None, Duration::ZERO)?,
                // Out from under the one before it.
                None => {
                    go(&v, h!("Offset.X"), Some(at.x - (28.0 * k).round()), at.x, on, Duration::ZERO)?;
                    fade(&v, Some(0.0), 1.0, m.content_in(), Duration::ZERO)?;
                }
            }
            self.parts.push((n, r, v, pic));
        }
        Ok(())
    }
}

/// The first page. It is painted as one, and seen in parts that move on their own.
struct Front {
    root: ContainerVisual,
    layer: Layer,
    parts: Vec<(SpriteVisual, InsetClip)>,
}
impl Front {
    fn new(gfx: &Rc<Gfx>) -> Result<Front> {
        Ok(Front { root: gfx.compositor.CreateContainerVisual()?, layer: gfx.layer()?, parts: vec![] })
    }
    /// `seen`: parts that are new come up now. If not, all wait for `come`.
    fn paint(&mut self, st: &State, (w, h): (f32, f32), k: f32, seen: Option<Duration>) -> Result<()> {
        let mut all = vec![];
        self.layer.paint(w, h, k, |p| all = view::home(&mut Ui::new(p, st, Ctx { apps: 0, monitor: 0, w, h })))?;
        // In the order they are read.
        all.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        let kids = self.root.Children()?;
        for (v, _) in self.parts.drain(all.len().min(self.parts.len())..) {
            kids.Remove(&v)?;
        }
        let size = self.layer.visual.Size()?;
        for (i, r) in all.into_iter().enumerate() {
            if i == self.parts.len() {
                let c = self.root.Compositor()?;
                let (v, clip) = (c.CreateSpriteVisual()?, c.CreateInsetClip()?);
                v.SetBrush(self.layer.brush())?;
                v.SetClip(&clip)?;
                fade(&v, Some(0.0), if seen.is_some() { 1.0 } else { 0.0 }, seen.unwrap_or_default(), Duration::ZERO)?;
                kids.InsertAtTop(&v)?;
                self.parts.push((v, clip));
            }
            let ((v, clip), r) = (&self.parts[i], crate::surface::px(r, k));
            v.SetSize(size)?;
            clip.SetLeftInset(r.x)?;
            clip.SetTopInset(r.y)?;
            clip.SetRightInset(size.X - r.right())?;
            clip.SetBottomInset(size.Y - r.bottom())?;
        }
        Ok(())
    }
    /// One part after the other rises to its place.
    fn come(&self, m: &Motion, k: f32) -> Result<()> {
        for (i, (v, _)) in self.parts.iter().enumerate() {
            let after = m.content_in().mul_f32(0.22 * i as f32);
            fade(v, Some(0.0), 1.0, m.content_in().mul_f32(1.4), after)?;
            go(v, h!("Offset.Y"), m.follow().map(|_| 22.0 * k), 0.0, m.follow(), after)?;
        }
        Ok(())
    }
    fn leave(&self, m: &Motion) -> Result<()> {
        self.parts.iter().try_for_each(|(v, _)| fade(v, None, 0.0, m.content_out(), Duration::ZERO))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Carry {
    /// The tab that is seen.
    Tab,
    Place(usize),
}

/// The size of things on the screen the window is on.
fn scale(h: isize, st: &State) -> f32 {
    unsafe { GetDpiForWindow(hwnd(h)) as f32 / 96.0 * st.cfg.general.size / 100.0 }
}
/// How far a window that fills the screen sticks out of it on every side.
fn frame(h: HWND) -> i32 {
    unsafe {
        let d = GetDpiForWindow(h);
        GetSystemMetricsForDpi(SM_CXFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d)
    }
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

/// Without the animation Windows has for windows that come, or that fill the screen: as long as it lasts nothing behind them is blurred.
fn sudden(h: isize, on: bool) {
    let v = on as i32;
    let _ = unsafe { DwmSetWindowAttribute(hwnd(h), DWMWA_TRANSITIONS_FORCEDISABLED, &v as *const _ as _, 4) };
}

impl Face {
    fn new(h: isize, mut st: State, mail: Mail) -> Result<Face> {
        let gfx = Gfx::new()?;
        let (motion, b) = dress(h, &mut st);
        let scale = scale(h, &st);
        let (pw, ph) = client(h);
        let size = (pw as f32 / scale, ph as f32 / scale);
        // Below the windows inside this one, so the list lies on top.
        let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(h), false)? };
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (style, lens) = (GlassStyle::new(&gfx, b, scale, (0.0, 1.0), (0.0, 1.0))?, Lens::new(&gfx)?);
        let cx = Cx { gfx: &gfx, st: &st, motion, ctx: Ctx { apps: 0, monitor: 0, w: size.0, h: size.1 }, scale, lens: &lens };
        let surface = Surface::new(&cx, &style, (pw as f32, ph as f32), &What::Files, rect(0.0, 0.0, size.0, size.1), (0.0, 0.0))?;
        root.Children()?.InsertAtTop(&surface.glass.root)?;
        surface.glass.show()?;
        let home = Front::new(&gfx)?;
        root.Children()?.InsertAtTop(&home.root)?;
        let row = Row::new(&gfx)?;
        root.Children()?.InsertAtTop(&row.root)?;
        let stage = Stage::new(h, &gfx, st.pal.accent)?;
        Ok(Face {
            peek: None,
            home,
            homely: false,
            row,
            mail,
            stage,
            gfx,
            st,
            motion,
            lens,
            style,
            surface,
            scale,
            size,
            flat: false,
            reach: (0.0, 0.0),
            at: None,
            on: None,
            down: None,
            pressed: None,
            from: (0.0, 0.0),
            marking: None,
            focus: None,
            h,
            carry: None,
            over: Default::default(),
            root,
            _target: target,
        })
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
        let Some(p) = self.on.filter(|_| self.down.is_none()) else { return };
        if let Some((t, r)) = self.surface.page.spot(p).and_then(|s| s.tip.clone()).zip(self.surface.page.place(p)) {
            self.tip(Some((&t, [r.x, r.y - 6.0, r.bottom() + 6.0])));
        }
    }
    /// The file that is looked into, unless it is on its way back.
    fn peeks(&mut self) -> Option<&mut Peek> {
        self.peek.as_mut().filter(|p| !p.leaving())
    }
    /// Look into this file, or into none. `rank`: which one of how many it is, `spot`: where it is.
    fn look_into(&mut self, what: Option<(String, String)>, rank: Option<(i32, i32)>, spot: Option<Rect>) {
        let Some((name, path)) = what else {
            self.mail.wanted.lock().unwrap().clear();
            if self.peeks().is_some_and(|p| p.leave(spot).is_err()) {
                self.unpeek();
            }
            return;
        };
        if self.peeks().is_some_and(|p| p.path == path) {
            return;
        }
        self.mail.wanted.lock().unwrap().clone_from(&path);
        let new = self.peeks().is_none();
        self.mail.glance(path.clone(), ((self.size.0.max(self.size.1) * self.scale) as i32).clamp(256, 2560), new);
        if new {
            self.unpeek();
            self.tip(None);
            let _ = self.mark(None, false);
            let made = Peek::new(&self.gfx, self.size, self.scale, &self.st.pal, self.motion);
            self.peek = made.and_then(|p| self.stage.root.Children()?.InsertAtTop(&p.root).map(|_| p)).ok();
        }
        if let Some(p) = &mut self.peek {
            p.name(name, path, rank);
            if new {
                let _ = p.show(None, None).and_then(|_| p.come(spot));
            }
        }
    }
    fn unpeek(&mut self) {
        if let Some(p) = self.peek.take() {
            let _ = self.stage.root.Children().and_then(|c| c.Remove(&p.root));
            drop(p);
            self.gfx.trim();
        }
    }
    /// The window or its colours are others now.
    fn repeek(&mut self) {
        let (size, k, pal, m) = (self.size, self.scale, self.st.pal, self.motion);
        if let Some(p) = self.peeks() {
            let _ = p.dress(size, k, &pal, m);
        }
    }
    fn with<R>(&mut self, f: impl FnOnce(&Cx, &mut Surface, &GlassStyle) -> R) -> R {
        let cx = Cx { gfx: &self.gfx, st: &self.st, motion: self.motion, ctx: Ctx { apps: 0, monitor: 0, w: self.size.0, h: self.size.1 }, scale: self.scale, lens: &self.lens };
        f(&cx, &mut self.surface, &self.style)
    }
    fn paint(&mut self) {
        let ((w, h), flat, reach) = (self.size, self.flat, self.reach);
        let done = self.with(|cx, s, _| {
            s.glass.resize_overlay(w * cx.scale, h * cx.scale)?;
            s.update(cx, &What::Files, rect(0.0, 0.0, w, h), topic::VIEW, None)?;
            let to = s.glass.target();
            s.glass.move_to(Shape { rect: Rect { w: to.rect.w.max(reach.0), h: to.rect.h.max(reach.1), ..to.rect }, radius: if flat { 0.0 } else { to.radius } }, None)
        });
        let list = crate::surface::px(view::parts_of(&self.st.files, w, h).list, self.scale);
        let done = done.and_then(|_| self.tabs()).and_then(|_| self.page());
        let f = &self.st.files;
        // What is no real folder, the bin for one, takes no new files.
        let empty = (f.empty && !f.home).then_some(match () {
            _ if f.finding => Nothing::Search,
            _ if f.here.starts_with("::") => Nothing::Place,
            _ => Nothing::Folder,
        });
        if done.is_err() || self.stage.place(list, self.scale, &self.st.pal, empty, &self.motion).is_err() {
            self.recover();
        }
        self.hover(true);
        let new = self.focus.take().and_then(|(p, act)| {
            let i = |p: Place| match p {
                Place::Chrome(i) | Place::Body(i) | Place::Day(i) => i,
            };
            let all = self.surface.page.order().into_iter().filter(|q| std::mem::discriminant(q) == std::mem::discriminant(&p));
            all.filter(|q| self.act(*q).as_ref() == Some(&act)).min_by_key(|q| i(*q).abs_diff(i(p)))
        });
        self.focus_on(new);
    }
    /// The keyboard is there now, or somewhere else.
    fn focus_on(&mut self, p: Option<Place>) {
        self.focus = p.and_then(|p| Some((p, self.act(p)?)));
        let p = self.focus.as_ref().map(|f| f.0);
        let _ = self.with(|cx, s, _| s.page.focus(cx, &What::Files, p));
        let all = Area::ALL.map(|a| (a.name(), self.area(a)));
        crate::uia::publish_window(self.h, &self.st, &self.surface.page, self.scale, &all, p);
    }
    /// What can be clicked in this part, in the order it is read, and where it is.
    fn area(&self, a: Area) -> Vec<(Place, Rect)> {
        let page = &self.surface.page;
        let of = |p: Place, r| if matches!(p, Place::Body(_)) { Area::Side } else { Area::of(self.size, &self.st.files, r) };
        page.order().into_iter().filter_map(|p| Some((p, page.place(p)?))).filter(|(p, r)| of(*p, *r) == a).collect()
    }
    /// Where the keyboard is, as far as we know.
    fn area_now(&self) -> Option<Area> {
        let field = || self.st.field.and_then(|f| self.surface.page.order().into_iter().find(|p| self.surface.page.spot(*p).is_some_and(|s| matches!(s.act, Act::Field(g) if g == f))));
        let p = self.focus.as_ref().map(|f| f.0).or_else(field)?;
        Area::ALL.into_iter().find(|a| self.area(*a).iter().any(|q| q.0 == p))
    }
    /// Where one begins in this part: with the tab or the folder that is open.
    fn first(&self, a: Area) -> Option<Place> {
        let (all, here) = (self.area(a), &self.st.files.here);
        let now = |p: &Place| match self.surface.page.spot(*p) {
            Some(Spot { act: Act::Files(FilesAct::Place(p)), .. }) => a == Area::Side && p.eq_ignore_ascii_case(here),
            s => a == Area::Tabs && s.is_some_and(|s| s.role == Role::Radio(true)),
        };
        all.iter().find(|p| now(&p.0)).or(all.first()).map(|p| p.0)
    }
    /// The next one in the same part, in this direction. Only the first page is more than a row or a column.
    fn beside(&self, k: VIRTUAL_KEY) -> Option<Place> {
        let (p, _) = self.focus.as_ref()?;
        let a = self.area_now()?;
        let mut all = self.area(a);
        if a == Area::Main && !matches!(k, VK_HOME | VK_END) {
            let way = match k {
                VK_LEFT => (-1.0, 0.0),
                VK_RIGHT => (1.0, 0.0),
                VK_UP => (0.0, -1.0),
                _ => (0.0, 1.0),
            };
            return crate::surface::toward(self.surface.page.place(*p)?, all, way);
        }
        // The arrows open and close folders, and Ctrl+W a tab.
        all.retain(|q| q.0 == *p || !matches!(self.act(q.0), Some(FilesAct::Fold(_) | FilesAct::Shut(_))));
        let i = all.iter().position(|q| q.0 == *p)?;
        let to = match k {
            VK_HOME => 0,
            VK_END => all.len() - 1,
            VK_LEFT | VK_UP => i.checked_sub(1)?,
            _ => i + 1,
        };
        all.get(to).map(|q| q.0)
    }
    /// The folder in the column that the one with the keyboard is in.
    fn parent(&self) -> Option<Place> {
        let (Place::Body(i), _) = *self.focus.as_ref()? else { return None };
        let x = |i: usize| self.surface.page.spot(Place::Body(i)).filter(|s| matches!(s.act, Act::Files(FilesAct::Place(_)))).map(|s| s.r.x);
        let now = x(i)?;
        (0..i).rev().find(|n| x(*n).is_some_and(|x| x < now)).map(Place::Body)
    }
    /// The way to the folder in the column that has the keyboard, and whether it is open; if it has something to open.
    fn twig(&self) -> Option<(String, bool)> {
        let Some((Place::Body(i), _)) = self.focus else { return None };
        match self.act(Place::Body(i + 1)) {
            Some(FilesAct::Fold(w)) => Some((w.clone(), self.st.files.open.contains(&w))),
            _ => None,
        }
    }
    /// One that was closed fades out where it was, on what is left of the old picture.
    fn tabs(&mut self) -> Result<()> {
        let left: Vec<usize> = (0..self.row.parts.len()).filter(|i| self.row.parts[*i].0 != view::PLUS && !self.st.files.ids.contains(&self.row.parts[*i].0)).collect();
        if !left.is_empty() {
            let new = Row::new(&self.gfx)?;
            self.root.Children()?.InsertAbove(&new.root, &self.row.root)?;
            let old = std::mem::replace(&mut self.row, new);
            let time = self.motion.content_out();
            for (i, (n, r, v, _)) in old.parts.into_iter().enumerate() {
                if left.contains(&i) {
                    fade(&v, None, 0.0, time, Duration::ZERO)?;
                    continue;
                }
                // The others go on from where they are, with the new picture.
                old.root.Children()?.Remove(&v)?;
                let c = self.gfx.compositor.CreateSpriteVisual()?;
                c.SetBrush(self.row.layer.brush())?;
                v.Children()?.RemoveAll()?;
                v.Children()?.InsertAtTop(&c)?;
                self.row.root.Children()?.InsertAtBottom(&v)?;
                self.row.parts.push((n, r, v, c));
            }
            self.row.size = old.size;
            self.surface.page.bury(&self.root, old.root.cast()?, time);
        }
        self.row.paint(&self.st, self.size, self.scale, &self.motion)
    }
    /// The first page, instead of a list.
    fn page(&mut self) -> Result<()> {
        let on = self.st.files.home;
        if on {
            let st = &self.st;
            self.home.paint(st, self.size, self.scale, self.homely.then(|| self.motion.content_in()))?;
            // Asked for once, whatever comes of it.
            let new: Vec<_> = st.wanted.take().into_iter().collect();
            if !new.is_empty() {
                st.icons.borrow_mut().extend(new.iter().map(|k| (k.clone(), None)));
                self.mail.pictures(new, (48.0 * self.scale).round() as i32);
            }
        }
        if std::mem::replace(&mut self.homely, on) != on {
            if on {
                self.home.come(&self.motion, self.scale)?;
            } else {
                self.home.leave(&self.motion)?;
            }
        }
        Ok(())
    }
    /// Another first page fades in where the old one fades out.
    fn turn_home(&mut self, time: Duration) -> Result<()> {
        let new = Front::new(&self.gfx)?;
        let all = self.root.Children()?;
        all.InsertAbove(&new.root, &self.home.root)?;
        let old = std::mem::replace(&mut self.home, new);
        self.page()?;
        // Its parts are there at once, all of it together is not.
        self.home.parts.iter().try_for_each(|(v, _)| fade(v, None, 1.0, Duration::ZERO, Duration::ZERO))?;
        fade(&self.home.root, Some(0.0), 1.0, time.mul_f32(0.7), Duration::ZERO)?;
        fade(&old.root, None, 0.0, time, Duration::ZERO)?;
        self.surface.page.bury(&self.root, old.root.cast()?, time);
        Ok(())
    }
    /// The graphics card may have been taken away or replaced.
    fn recover(&mut self) {
        if self.gfx.recover() {
            self.unpeek();
            self.restyle(self.style.backdrop.clone(), Duration::ZERO);
        }
    }
    /// With a `time` the old look fades into the new one.
    fn restyle(&mut self, b: Backdrop, time: Duration) {
        if let Ok(s) = GlassStyle::new(&self.gfx, b, self.scale, (0.0, 1.0), (0.0, 1.0)) {
            self.style = s;
        }
        let _ = self.with(|cx, s, style| s.redo(cx, style, time));
        if self.homely && !time.is_zero() {
            // The first page is painted anew at once, below what is left of the old one.
            let _ = self.turn_home(time);
        }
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
        if let (Some(_), Some((x, y))) = (on, self.at) {
            self.surface.page.shine(self.scale, x, y);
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
        crate::uia::say(self.h, why);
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
            t.place(sh.char_at(&t.text, size, 400, x - r.x, smooth_core::i18n::rtl()), mark);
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

impl Face {
    /// What is asked for in the field and beside it.
    fn asked(&self) -> Asked {
        Asked { words: self.st.draft(Field::Find).trim().into(), sift: self.st.files.sift }
    }
    fn ask(&mut self, a: &Asked) {
        self.st.drafts.insert(Field::Find, TextBox::new(&a.words));
        self.st.files.sift = a.sift;
    }
    /// Files are being dragged there, in pixels. What they are over is seen only if it is `good`.
    fn drag(&mut self, x: i32, y: i32, folders: bool) {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let page = &self.surface.page;
        let gap = page.inside(x, y).filter(|i| folders && i.1).and_then(|((_, y), _)| view::between(&self.st.files, y));
        let act = page.hit(x, y).filter(|_| gap.is_none()).and_then(|p| self.act(p));
        let act = act.and_then(|a| match a {
            FilesAct::Shut(i) => Some(FilesAct::Tab(i)),
            FilesAct::Place(_) | FilesAct::Crumb(_) | FilesAct::Tab(_) => Some(a),
            _ => None,
        });
        self.over = (act, gap);
        // At its ends the column moves on.
        let edge = page.inside(x, y).filter(|i| i.1).zip(self.surface.page.out.body).map_or(0.0, |(_, (a, _))| match y - a.y {
            d if d < 16.0 => -12.0,
            d if d > a.h - 16.0 => 12.0,
            _ => 0.0,
        });
        if edge != 0.0 {
            let _ = self.with(|cx, s, _| s.page.finger(cx, &What::Files, None, Pull::By(edge)));
        }
    }
    fn good(&mut self, yes: bool) {
        let (onto, gap) = if yes { self.over.clone() } else { Default::default() };
        let v = &mut self.st.files;
        if (&v.onto, v.gap) != (&onto, gap) {
            (v.onto, v.gap) = (onto, gap);
            self.at = None;
            self.paint();
        }
    }
    /// Take what was pressed along with the pointer.
    fn carry(&mut self) {
        let Some((p, a)) = self.down.clone() else { return };
        self.carry = match (a, self.surface.page.spot(p).map(|s| &s.alt)) {
            (FilesAct::Tab(_), _) => Some(Carry::Tab),
            (_, Some(Act::Files(FilesAct::Menu(FilesMenu::Place(i))))) => Some(Carry::Place(*i)),
            _ => return,
        };
        // It is not a click any more.
        self.release();
    }
}

/// One of the folders of the window.
struct Tab {
    id: u32,
    folder: RefCell<Option<Rc<Folder>>>,
    /// The folders down to the open one.
    trail: RefCell<Vec<Step>>,
    /// Whether the list has spoken since it was last asked, and whether it is somewhere else now.
    spoke: Cell<bool>,
    moved: Cell<bool>,
    /// How this folder looks and what it is sorted by, from now on.
    looked: Cell<Option<Look>>,
    sorted: Cell<Option<Order>>,
    grouped: Cell<Option<Group>>,
    /// Where the right button was pressed, and whether on files.
    asked: Cell<Option<([i32; 2], bool)>>,
    /// A file was chosen in it.
    chosen: Cell<bool>,
    /// The words that were last searched for.
    sought: RefCell<Asked>,
}
impl Default for Tab {
    fn default() -> Self {
        thread_local!(static LAST: Cell<u32> = const { Cell::new(0) });
        LAST.set(LAST.get() + 1);
        Tab {
            id: LAST.get(),
            folder: Default::default(),
            trail: Default::default(),
            spoke: Default::default(),
            moved: Default::default(),
            looked: Default::default(),
            sorted: Default::default(),
            grouped: Default::default(),
            asked: Default::default(),
            chosen: Default::default(),
            sought: Default::default(),
        }
    }
}
impl Tab {
    fn folder(&self) -> Option<Rc<Folder>> {
        self.folder.borrow().clone()
    }
    fn here(&self) -> String {
        self.trail.borrow().last().map(|s| s.path.clone()).unwrap_or_default()
    }
    /// Whether it shows the first page. What is found there is a list again.
    fn home(&self) -> bool {
        self.here().eq_ignore_ascii_case(THIS_PC) && self.folder().is_none_or(|f| f.finding().is_none())
    }
}
/// The way to the first page, with our name for it.
fn homeward() -> Step {
    Step { name: tr("Home page").into(), path: THIS_PC.into() }
}

struct Win {
    h: isize,
    face: RefCell<Face>,
    /// Never without one.
    tabs: RefCell<Vec<Rc<Tab>>>,
    /// The one that is seen.
    on: Cell<usize>,
    /// These were closed.
    gone: RefCell<Vec<Rc<Tab>>>,
    /// Where they were, the last one at the end.
    past: RefCell<Vec<(usize, String)>>,
    /// What files are being held over, and since when.
    held: RefCell<Option<(FilesAct, Instant)>>,
    mail: Mail,
    late: Receiver<Late>,
    /// The list has to be made again, in other colours.
    anew: Cell<bool>,
    watched: Cell<bool>,
    closed: Cell<bool>,
    /// Its size changes by a lot at once.
    leap: Cell<bool>,
    /// It is on its way from one place to another.
    flight: RefCell<Option<fly::Flight>>,
    /// We are the ones who move it.
    ours: Cell<bool>,
    /// The pointer has it by its title or an edge.
    held_by: Cell<bool>,
    /// When the last letter was typed.
    typed: Cell<Option<Instant>>,
    /// How folders look and what they are sorted by.
    prefs: Rc<RefCell<Prefs>>,
    /// The window of another program that this one stands in for, and whether nobody waits for an answer any more.
    pick: Option<Dialog>,
    told: Cell<bool>,
    /// What the list has put into the field for the name, and which files that are.
    lent: RefCell<(String, Vec<String>)>,
}
thread_local!(static WIN: RefCell<Option<Rc<Win>>> = const { RefCell::new(None) });
fn win() -> Option<Rc<Win>> {
    WIN.with(|w| w.try_borrow().ok().and_then(|w| w.clone()))
}

// Windows calls the window procedure in the middle of our own calls: nothing may stay borrowed while Windows is asked for something.
impl Win {
    fn tab(&self) -> Rc<Tab> {
        self.tabs.borrow()[self.on.get()].clone()
    }
    fn folder(&self) -> Option<Rc<Folder>> {
        self.tab().folder()
    }
    fn folders(&self) -> Vec<Rc<Folder>> {
        self.tabs.borrow().iter().filter_map(|t| t.folder()).collect()
    }
    fn here(&self) -> String {
        self.tab().here()
    }
    /// The place for the list, in pixels.
    fn room(&self) -> [i32; 4] {
        let f = self.face.borrow();
        self.room_for(f.size, f.scale)
    }
    fn room_for(&self, (w, h): (f32, f32), k: f32) -> [i32; 4] {
        let r = crate::surface::px(parts(w, if self.pick.is_some() { (h - view::PICK).max(0.0) } else { h }).list, k);
        [r.x, r.y, r.w, r.h].map(|v| v as i32)
    }
    fn put(&self, f: &Folder) {
        f.place(self.room(), self.round());
    }
    /// How round the corners of the list are.
    fn round(&self) -> i32 {
        (LIST_ROUND * self.face.borrow().scale).ceil() as i32
    }
    /// Make the list of a tab, and send it there.
    fn fill(self: &Rc<Self>, t: &Rc<Tab>, to: &Target) -> Result<()> {
        drop(t.folder.take());
        let dark = self.face.borrow().st.pal.dark;
        let me = (Rc::downgrade(self), Rc::downgrade(t));
        let f = Rc::new(Folder::new(self.h, self.room(), dark, move |n| {
            if let Some((w, t)) = me.0.upgrade().zip(me.1.upgrade()) {
                w.told(&t, n);
            }
        })?);
        if self.pick.is_some() {
            f.choose(self.names_of_kind());
            f.single(!self.many());
        }
        t.folder.replace(Some(f.clone()));
        self.put(&f);
        if !Rc::ptr_eq(t, &self.tab()) || to.home() {
            f.show(false);
        }
        let prefs = self.prefs.clone();
        f.looks(move |p| prefs.try_borrow().map_or_else(|_| Default::default(), |l| (l.looks.of(p), l.orders.of(p), l.groups.of(p))));
        self.tint();
        f.rest(stage::time(&self.face.borrow().motion));
        f.go(to);
        Ok(())
    }
    /// The colour of the marks in the list.
    fn tint(&self) {
        let c = self.face.borrow().st.pal.accent;
        self.folders().iter().for_each(|f| f.accent(c));
    }
    /// One more tab, at the end.
    fn add(self: &Rc<Self>, to: &Target, front: bool) {
        if self.pick.is_some() {
            // There is one folder, the one it goes to.
            return self.folder().into_iter().for_each(|f| f.go(to));
        }
        let t = Rc::new(Tab::default());
        if to.home() {
            // It is known already what that is called.
            t.trail.replace(vec![homeward()]);
        }
        self.tabs.borrow_mut().push(t.clone());
        if self.fill(&t, to).is_err() {
            self.tabs.borrow_mut().retain(|o| !Rc::ptr_eq(o, &t));
        } else if front {
            self.turn(self.tabs.borrow().len() - 1);
        }
        self.names();
    }
    /// See another tab.
    fn turn(&self, i: usize) {
        let was = self.tab();
        if i == self.on.get() || i >= self.tabs.borrow().len() {
            return;
        }
        // What was typed last is not searched for any more.
        let _ = unsafe { KillTimer(Some(hwnd(self.h)), FIND) };
        self.unwrite();
        self.on.set(i);
        let t = self.tab();
        let asked = t.sought.borrow().clone();
        {
            let mut f = self.face.borrow_mut();
            f.ask(&asked);
            f.look_into(None, None, None);
            f.tip(None);
            let _ = f.mark(None, false);
        }
        if let Some(f) = t.folder() {
            self.put(&f);
            f.show(!t.home());
        }
        if let Some(f) = was.folder() {
            f.show(false);
        }
        self.view(&t, true, &asked);
    }
    /// Close a tab, and with the last one the window.
    fn shut(&self, i: usize) {
        let n = self.tabs.borrow().len();
        if n < 2 {
            return post(self.h, WM_CLOSE);
        }
        if i == self.on.get() {
            self.turn(if i + 1 < n { i + 1 } else { i - 1 });
        }
        let t = self.tabs.borrow_mut().remove(i);
        self.past.borrow_mut().push((i, t.here()));
        if self.on.get() > i {
            self.on.set(self.on.get() - 1);
        }
        // Its list may be in the middle of something.
        self.gone.borrow_mut().push(t);
        self.names();
    }
    /// Put the last tab in this place, and see it.
    fn stand(&self, at: usize) {
        let last = self.tabs.borrow().len() - 1;
        let was = self.tab();
        {
            let mut all = self.tabs.borrow_mut();
            let t = all.remove(last);
            all.insert(at.min(last), t);
        }
        let on = self.tabs.borrow().iter().position(|t| Rc::ptr_eq(t, &was)).unwrap_or(0);
        self.on.set(on);
        self.turn(at.min(last));
        self.names();
    }
    /// This tab becomes a window, there on the screen or where Windows likes it.
    fn part_with(&self, i: usize, at: Option<(i32, i32)>) {
        let Some(t) = self.tabs.borrow().get(i).cloned().filter(|_| self.tabs.borrow().len() > 1) else { return };
        let at = at.zip(places::normal(self.h)).map(|((x, y), [.., w, h])| format!("--at={x},{y},{w},{h}"));
        // It is only taken from here if there is a window that has it.
        if begin(&[Target::Folder(t.here())], 0, Some(self.face.borrow().st.accent), at).is_some() {
            self.shut(i);
            self.past.borrow_mut().pop();
        }
    }
    /// Draw the tabs as they are now.
    fn names(&self) {
        let mut f = self.face.borrow_mut();
        self.name(&mut f);
        f.paint();
    }
    fn name(&self, f: &mut Face) {
        let one = |t: &Rc<Tab>| t.trail.borrow().last().map_or_else(|| (tr("Folders").into(), String::new()), |s| (s.name.clone(), s.path.clone()));
        f.st.files.tabs = self.tabs.borrow().iter().map(one).collect();
        f.st.files.tab = self.on.get();
        f.st.files.ids = self.tabs.borrow().iter().map(|t| t.id).collect();
        f.st.files.shut = !self.past.borrow().is_empty();
    }
    /// What is carried goes where the pointer is.
    fn move_on(&self) {
        let mut f = self.face.borrow_mut();
        let (Some(what), Some((x, y))) = (f.carry, f.at) else { return };
        match what {
            Carry::Tab => {
                let (row, was) = (parts(f.size.0, f.size.1).tabs, self.on.get());
                let mut all = self.tabs.borrow_mut();
                let out = all.len() > 1 && !(row.y - 46.0..row.bottom() + 46.0).contains(&y);
                unsafe { SetCursor(LoadCursorW(None, if out { IDC_SIZEALL } else { IDC_ARROW }).ok()) };
                if std::mem::replace(&mut f.st.files.leaving, out) != out {
                    drop(all);
                    return f.paint();
                }
                let to = (((x - row.x) / (tab_width(all.len(), row.w) + TAB_GAP)).max(0.0) as usize).min(all.len() - 1);
                if to == was {
                    return;
                }
                let t = all.remove(was);
                all.insert(to, t);
                drop(all);
                self.on.set(to);
                self.name(&mut f);
            }
            Carry::Place(was) => {
                let Some(((_, y), _)) = f.surface.page.inside(x, y) else { return };
                let (to, all) = (view::nearest(&f.st.files, y), &mut f.st.files.places);
                if to == was || was >= all.len() {
                    return;
                }
                let p = all.remove(was);
                all.insert(to, p);
                f.carry = Some(Carry::Place(to));
            }
        }
        f.paint();
    }
    /// Take these into the list on the left, or to another place in it, in all windows. `before` counts what is seen.
    fn note(&self, keys: &[String], before: usize) {
        let next = self.face.borrow().st.files.places.get(before).map(|p| p.key.clone());
        self.change(|all| {
            for k in keys {
                let at = all.iter().position(|o| Some(o) == next.as_ref()).unwrap_or(all.len());
                core::put(all, k, at);
            }
        });
    }
    fn change(&self, how: impl FnOnce(&mut Vec<String>)) {
        let path = file("files.json");
        let mut p: Prefs = store::load(&path);
        // The first time it starts from what is seen.
        let mut all = p.places.take().unwrap_or_else(|| self.face.borrow().st.files.places.iter().map(|p| p.key.clone()).collect());
        how(&mut all);
        p.places = Some(all);
        let _ = store::save(&path, &p);
        // To this one as well.
        call_all(FAVES, 0);
    }
    /// Files are dragged over what we draw, or dropped there.
    fn dragged(&self, d: Drag) -> Onto {
        let Ok(mut f) = self.face.try_borrow_mut() else { return Onto::Nothing };
        match d {
            Drag::Over(x, y, dirs) => {
                f.drag(x, y, !dirs.is_empty());
                let (act, gap) = f.over.clone();
                drop(f);
                // For a while over a tab, and it is seen; over a folder on the left, and those in it are.
                let what = act.clone().filter(|a| gap.is_none() && !matches!(a, FilesAct::Crumb(_)));
                let held = self.held.take().filter(|h| Some(&h.0) == what.as_ref()).or(what.map(|a| (a, Instant::now())));
                match held {
                    Some((FilesAct::Tab(i), t)) if t.elapsed() > Duration::from_millis(600) => self.turn(i),
                    Some((FilesAct::Place(_), t)) if t.elapsed() > Duration::from_millis(800) => {
                        if let Some((way, true)) = self.under(x, y) {
                            self.fold(&way);
                        }
                    }
                    h => drop(self.held.replace(h)),
                }
                let to = match act {
                    _ if gap.is_some() => return Onto::Note,
                    Some(FilesAct::Place(p)) => Some(p),
                    Some(FilesAct::Crumb(i)) => self.tab().trail.borrow().get(i).map(|s| s.path.clone()),
                    Some(FilesAct::Tab(i)) => self.tabs.borrow().get(i).map(|t| t.here()),
                    _ => None,
                };
                return to.filter(|p| !p.is_empty()).map_or(Onto::Nothing, Onto::Folder);
            }
            Drag::Good(yes) => f.good(yes),
            Drag::Gone => {
                f.good(false);
                self.held.take();
            }
            Drag::Noted(x, y, dirs) => {
                f.drag(x, y, true);
                let gap = f.over.1;
                drop(f);
                if let Some(i) = gap {
                    self.note(&dirs.iter().map(|p| places::key(p)).collect::<Vec<_>>(), i);
                }
            }
        }
        Onto::Nothing
    }
    /// The folder of the column at this place of the window, in pixels, and whether it could be opened there.
    fn under(&self, x: i32, y: i32) -> Option<(String, bool)> {
        let f = self.face.borrow();
        let ((_, y), seen) = f.surface.page.inside(x as f32 / f.scale, y as f32 / f.scale)?;
        view::at(&f.st.files, y).filter(|_| seen)
    }
    /// Show the folders in one on the left, or hide them. Those further down stay open for the next time.
    fn fold(&self, way: &str) {
        let path = view::end(way);
        let open = {
            let mut f = self.face.borrow_mut();
            let v = &mut f.st.files;
            let known = v.kids.get(path).is_some_and(|k| !k.is_empty());
            let open = !v.open.iter().any(|o| o == way);
            if open {
                v.open.push(way.into());
            } else {
                v.open.retain(|o| o != way);
                if known {
                    // The arrow turns at once, not only when all is over.
                    v.going = Some(way.into());
                    f.paint();
                    f.st.files.going = None;
                }
            }
            f.st.files.fold = known.then(|| way.into());
            f.paint();
            f.st.files.fold = None;
            open
        };
        if open {
            self.mail.kids(path);
        }
        let path = file("files.json");
        let mut p: Prefs = store::load(&path);
        p.open.clone_from(&self.face.borrow().st.files.open);
        let _ = store::save(&path, &p);
        self.tick();
    }
    /// Look again what folders there are in those that are open on the left.
    fn leaves(&self) {
        let all = self.face.borrow().st.files.open.clone();
        all.iter().for_each(|w| self.mail.kids(view::end(w)));
    }
    /// Said from inside the list, sometimes hundreds of times in a row.
    fn told(&self, t: &Rc<Tab>, n: News) {
        if let (News::Over(..) | News::At(_) | News::Tip(_), Ok(mut f)) = (&n, self.face.try_borrow_mut()) {
            if !Rc::ptr_eq(t, &self.tab()) {
                return;
            }
            let k = f.scale;
            // Without these the list is only less lively.
            let _ = match n {
                News::Over(r, goal) => f.mark(r, goal),
                News::At([x, y]) => f.stage.shine(x as f32, y as f32, k),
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
            News::Moved => t.moved.set(true),
            News::Changed => {}
            News::Look(l) => t.looked.set(Some(l)),
            News::Order(o) => t.sorted.set(Some(o)),
            News::Group(g) => t.grouped.set(Some(g)),
            News::Menu(at, files) => t.asked.set(Some((at, files))),
            News::Chosen => t.chosen.set(true),
            _ => return,
        }
        if !t.spoke.replace(true) {
            post(self.h, NEWS);
        }
    }
    fn news(self: &Rc<Self>) {
        let all = self.tabs.borrow().clone();
        for t in all.iter().filter(|t| t.spoke.take()) {
            self.hear_of(t);
        }
        if self.face.borrow_mut().peeks().is_some() {
            self.look_into();
        }
        if all.iter().any(|t| t.chosen.take()) {
            self.take();
        }
        if let Some((at, files)) = all.iter().find_map(|t| t.asked.take()) {
            self.right(at, files);
        }
    }
    /// Look into what is selected.
    fn look_into(&self) {
        let list = self.folder().filter(|_| !self.tab().home());
        let what = list.as_ref().and_then(|f| f.chosen());
        self.peek_at(what, list.and_then(|f| f.rank()));
    }
    fn peek_at(&self, what: Option<(String, String)>, rank: Option<(i32, i32)>) {
        let spot = self.folder().and_then(|f| f.spot()).map(|[x, y, w, h]| {
            let (mut p, k) = (POINT { x, y }, self.face.borrow().scale);
            let _ = unsafe { ScreenToClient(hwnd(self.h), &mut p) };
            rect(p.x as f32 / k, p.y as f32 / k, w as f32 / k, h as f32 / k)
        });
        self.face.borrow_mut().look_into(what, rank, spot);
        self.peeked();
    }
    /// Let go of what is over, and look again when there is more.
    fn peeked(&self) {
        let mut f = self.face.borrow_mut();
        let Some((gone, next)) = f.peek.as_mut().map(|p| p.tick()) else { return };
        if gone {
            f.unpeek();
        } else if let Some(t) = next {
            unsafe { SetTimer(Some(hwnd(self.h)), PEEK, t.as_millis() as u32 + 1, None) };
        }
    }
    /// While a file is looked into all of the window is for that. Whether the message was; if not, it goes on to the list.
    fn peeking(&self, m: &MSG) -> bool {
        let h = hwnd(self.h);
        let shut = || self.peek_at(None, None);
        let by = |d: i32| {
            if let Some(f) = self.folder() {
                f.pass(d);
            }
        };
        match m.message {
            WM_MOUSEFIRST..=WM_MOUSELAST => {
                let mut p = POINT { x: m.lParam.0 as i16 as i32, y: (m.lParam.0 >> 16) as i16 as i32 };
                let turned = matches!(m.message, WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
                unsafe {
                    if !turned {
                        let _ = ClientToScreen(m.hwnd, &mut p);
                    }
                    let _ = ScreenToClient(h, &mut p);
                }
                let (wanted, held, path) = {
                    let mut f = self.face.borrow_mut();
                    let k = f.scale;
                    let Some(q) = f.peeks() else { return true };
                    let w = q.mouse(m.message, (p.x as f32 / k, p.y as f32 / k), if turned { (m.wParam.0 >> 16) as i16 as f32 / 120.0 } else { 0.0 });
                    (w, q.held(), q.path.clone())
                };
                // What is held is still held outside of the window.
                match m.message {
                    WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if held => drop(unsafe { SetCapture(h) }),
                    WM_LBUTTONUP => drop(unsafe { ReleaseCapture() }),
                    _ => {}
                }
                match wanted {
                    Wanted::Nothing => {}
                    Wanted::Close => shut(),
                    Wanted::Pass(d) => by(d),
                    Wanted::Closer => self.face.borrow().mail.closer(path),
                    Wanted::Open => {
                        shut();
                        if let Some(f) = self.folder() {
                            f.enter();
                        }
                    }
                }
                self.peeked();
                true
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let k = VIRTUAL_KEY(m.wParam.0 as u16);
                let plain = m.message == WM_KEYDOWN;
                match k {
                    // Held down it comes again and again.
                    VK_SPACE if m.lParam.0 >> 30 & 1 == 1 => return true,
                    VK_SPACE | VK_ESCAPE => {
                        shut();
                        return true;
                    }
                    VK_LEFT | VK_RIGHT if plain => {
                        by(if k == VK_LEFT { -1 } else { 1 });
                        return true;
                    }
                    VK_PRIOR | VK_NEXT | VK_HOME | VK_END if plain => {
                        let mut f = self.face.borrow_mut();
                        let Some(p) = f.peeks().filter(|p| p.scrolls()) else { return false };
                        let page = p.sheet();
                        p.scroll(match k {
                            VK_PRIOR => -page,
                            VK_NEXT => page,
                            VK_HOME => f32::MIN,
                            _ => f32::MAX,
                        });
                        return true;
                    }
                    VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END | VK_SHIFT | VK_CONTROL | VK_MENU if plain => return false,
                    _ => {}
                }
                shut();
                false
            }
            _ => false,
        }
    }
    fn hear_of(&self, t: &Rc<Tab>) {
        let Some(folder) = t.folder() else { return };
        let moved = t.moved.take();
        let trail = moved.then(|| folder.trail());
        // Of the folder one was in when it was chosen.
        let (looked, sorted, grouped) = (t.looked.take(), t.sorted.take(), t.grouped.take());
        if looked.is_some() || sorted.is_some() || grouped.is_some() {
            let here = t.here();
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
                if let Some(g) = grouped {
                    p.groups.set(&here, g);
                }
            }
            let _ = store::save(&path, &p);
        }
        if let Some(mut new) = trail {
            if let Some(s) = new.iter_mut().find(|s| s.path.eq_ignore_ascii_case(THIS_PC)) {
                *s = homeward();
            }
            t.trail.replace(new);
        }
        let was = t.sought.replace(folder.finding().unwrap_or_default());
        if Rc::ptr_eq(t, &self.tab()) {
            self.view(t, moved, &was);
        } else if moved {
            self.names();
        }
    }
    /// What is clicked lends its name. `all`: what is selected, and whether that is a folder.
    fn lend(&self, all: Vec<(String, bool)>, moved: bool) {
        let mut f = self.face.borrow_mut();
        let st = &mut f.st;
        let Some(q) = &mut st.files.pick else { return };
        let folders = q.how == How::Folder;
        let into = all.first().filter(|a| a.1 && !folders && all.len() == 1).map(|a| a.0.clone());
        let new = q.into != into;
        q.into = into;
        let (any, some): (bool, Vec<String>) = (!all.is_empty(), all.into_iter().filter(|a| a.1 == folders).map(|a| a.0).collect());
        let mut lent = self.lent.borrow_mut();
        let own = st.drafts.get(&Field::Name).is_some_and(|t| !t.text.is_empty() && t.text != lent.0);
        let text = if some.is_empty() {
            // Whoever goes on to a folder does not mean that file any more. A folder that is not selected either.
            let stays = own || if folders { any } else { !any || q.how == How::Save };
            (!stays && !lent.1.is_empty() || folders && moved).then(String::new)
        } else {
            let name = |p: &'_ String| p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p).to_string();
            let names = some.iter().take(LENT).map(name).chain((some.len() > LENT).then(|| "…".into()));
            (some != lent.1).then(|| core::quoted(&names.collect::<Vec<_>>()))
        };
        if let Some(t) = &text {
            st.drafts.insert(Field::Name, TextBox::new(t));
            *lent = (t.clone(), some);
        }
        if new || text.is_some() {
            f.paint();
        }
    }
    fn many(&self) -> bool {
        self.face.borrow().st.files.pick.as_ref().is_some_and(|p| p.many)
    }
    /// Show what there is to say about the tab that is seen. `was`: what was searched for until now.
    fn view(&self, t: &Tab, moved: bool, was: &Asked) {
        let Some(folder) = t.folder() else { return };
        let ((count, selected), empty, order) = (folder.counts(), folder.empty(), folder.order());
        let (size, extra) = if selected > 0 { folder.picked() } else { (None, None) };
        if self.pick.is_some() {
            self.lend(if selected > 0 { folder.taken() } else { vec![] }, moved);
        }
        let asked = t.sought.borrow().clone();
        let finding = folder.finding().is_some();
        let busy = finding && !folder.whole();
        let kept = self.prefs.borrow().looks.of(&t.here());
        let look = if finding { folder.look().unwrap_or(kept) } else { kept };
        let (mut title, home) = (None, t.home());
        if home {
            folder.show(false);
        }
        {
            let mut f = self.face.borrow_mut();
            // One went back to a search, or away from one; unless something else is being typed already.
            let other = *was != asked && f.asked() == *was;
            if other {
                f.ask(&asked);
            }
            if home && !f.st.files.home {
                let _ = f.mark(None, false);
                f.tip(None);
                self.mail.places();
            }
            let v = &mut f.st.files;
            let other = other || std::mem::replace(&mut v.home, home) != home;
            if !moved && v.count != count && v.open.iter().any(|w| view::end(w).eq_ignore_ascii_case(&v.here)) {
                // It may have been a folder that came or went.
                self.mail.kids(&v.here);
            }
            if !moved && !other && (v.count, v.selected, v.size, v.extra, v.empty, v.look, v.order, v.finding, v.busy) == (count, selected, size, extra, empty, look, order, finding, busy) {
                return;
            }
            (v.count, v.selected, v.size, v.extra, v.empty, v.look, v.order, v.finding, v.busy) = (count, selected, size, extra, empty, look, order, finding, busy);
            if moved {
                v.trail = t.trail.borrow().iter().map(|s| s.name.clone()).collect();
                v.here = t.here();
                title = v.trail.last().cloned();
                self.name(&mut f);
            }
            f.paint();
        }
        if !home {
            folder.show(true);
        }
        if let Some(t) = title.filter(|_| self.pick.is_none()) {
            let _ = unsafe { SetWindowTextW(hwnd(self.h), &HSTRING::from(t)) };
        }
        if moved && self.face.borrow().st.field != Some(Field::Name) {
            // The list that had the keyboard is gone. Whoever writes a name goes on.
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
            if fd == Field::Name {
                // How it ends mostly stays.
                t.anchor = 0;
                t.caret = core::stem(&t.text);
            }
            f.st.field = Some(fd);
            f.st.files.seeking = fd == Field::Find;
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
        self.put_down(false);
    }
    /// `near`: the keyboard only goes on to something beside it.
    fn put_down(&self, near: bool) {
        let Ok(mut f) = self.face.try_borrow_mut() else { return };
        let was = f.st.field.take();
        let sought = !near && std::mem::take(&mut f.st.files.seeking);
        if was.is_some() || sought {
            if was == Some(Field::Path) {
                f.st.drafts.remove(&Field::Path);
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
        let asked = self.face.borrow().asked();
        let tab = self.tab();
        if tab.sought.replace(asked.clone()) == asked {
            return;
        }
        if asked.nothing() {
            folder.found_enough();
        } else if folder.find(&asked).is_err() {
            tab.sought.replace(folder.finding().unwrap_or_default());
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
        if self.face.borrow().focus.is_some() {
            self.face.borrow_mut().focus_on(None);
        }
        if unsafe { GetForegroundWindow() } == hwnd(self.h) {
            if self.tab().home() {
                // There is no list that could have it.
                let _ = unsafe { SetFocus(Some(hwnd(self.h))) };
            } else if let Some(f) = self.folder() {
                f.focus();
            }
        }
    }
    /// A menu was closed without choosing: what had the keyboard keeps it.
    fn stay(&self) {
        if self.face.borrow().focus.is_none() {
            self.focus();
        }
    }
    /// One folder up. Above the first page there is nothing.
    fn up(&self) {
        if let Some(f) = self.folder().filter(|_| !self.tab().home()) {
            f.up();
        }
    }
    /// Take in what the threads found. Whether the places were among it.
    fn learn(&self, first: Option<Late>) -> bool {
        let mut had = false;
        let mut f = self.face.borrow_mut();
        let (mut again, mut way, mut asks) = (false, None, vec![]);
        let (mut fates, mut told, mut many) = (vec![], None, false);
        for l in first.into_iter().chain(self.late.try_iter()) {
            let st = &mut f.st;
            match l {
                Late::Places(p) => {
                    had = true;
                    if p == st.files.places {
                        continue;
                    }
                    st.files.places = p;
                }
                Late::Used(name, often, recent) => {
                    // It also says how long ago that was.
                    let same = !st.files.home || st.user == name && st.files.often == often && st.files.recent == recent && st.now / 60 == util::local_now() / 60;
                    (st.user, st.now) = (name, util::local_now());
                    (st.files.often, st.files.recent) = (often, recent);
                    if same {
                        continue;
                    }
                }
                Late::Tree(all) if all == st.files.tree => continue,
                Late::Tree(all) => st.files.tree = all,
                Late::Kids(path, all) => {
                    let v = &mut st.files;
                    let known = v.kids.contains_key(&path);
                    let way = v.open.iter().find(|w| view::end(w) == path).cloned();
                    if all.is_empty() {
                        // Nothing to open here after all, or not any more.
                        v.open.retain(|w| view::end(w) != path);
                    }
                    let seen = way.is_some() && v.kids.get(&path) != Some(&all);
                    v.kids.insert(path, all);
                    if seen {
                        v.fold = way.filter(|_| !known);
                        f.paint();
                        f.st.files.fold = None;
                    }
                    continue;
                }
                Late::Pic(path, pic) => {
                    st.icons.borrow_mut().insert(path, pic.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                    if !st.files.home {
                        continue;
                    }
                }
                Late::Drives(mut all) => {
                    // What is far away has not answered yet: until then as it was.
                    for d in all.iter_mut().filter(|d| d.kind == Kind::Far) {
                        if let Some(o) = st.files.drives.iter().find(|o| (o.letter, o.kind) == (d.letter, d.kind)) {
                            *d = o.clone();
                        }
                    }
                    if all == st.files.drives {
                        continue;
                    }
                    st.files.drives = all;
                }
                Late::Drive(d) => match st.files.drives.iter_mut().find(|o| (o.letter, o.kind) == (d.letter, d.kind)) {
                    Some(o) if *o != d => *o = d,
                    _ => continue,
                },
                Late::Glance(path, what, about) => {
                    if let Some(p) = f.peeks().filter(|p| p.path == path) {
                        let _ = p.show(what, about.as_deref());
                    }
                    continue;
                }
                Late::Page(path, i, pic) => {
                    if let Some(p) = f.peeks().filter(|p| p.path == path) {
                        let _ = p.page(i, pic);
                    }
                    continue;
                }
                Late::Closer(path, pic) => {
                    if let Some(p) = f.peeks().filter(|p| p.path == path) {
                        let _ = p.finer(pic);
                    }
                    continue;
                }
                Late::Film(path, film) => {
                    if let Some(p) = f.peeks().filter(|p| p.path == path) {
                        let _ = p.plays(film);
                    }
                    continue;
                }
                Late::Way(text, to) => {
                    way = Some((text, to));
                    continue;
                }
                Late::Asks(job) => {
                    asks.push(job);
                    continue;
                }
                Late::Fate(f) => {
                    fates.push(f);
                    continue;
                }
                Late::Told(t) => {
                    told = Some(t);
                    if let Some(p) = &mut st.files.pick {
                        p.busy = false;
                    }
                }
                Late::Many => {
                    many = true;
                    st.files.pick.iter_mut().for_each(|p| p.many = true);
                }
                Late::Called(n) => {
                    let mut t = TextBox::new(&n);
                    (t.anchor, t.caret) = (0, core::stem(&n));
                    st.drafts.insert(Field::Name, t);
                }
                Late::Accent(a) => {
                    st.accent = a;
                    let (motion, b) = dress(self.h, st);
                    f.motion = motion;
                    f.restyle(b, crate::app::recolor(&motion));
                }
            }
            again = true;
        }
        if again {
            f.paint();
        }
        drop(f);
        self.tint();
        self.tick();
        if let Some((text, to)) = way {
            self.known(&text, to);
        }
        if many {
            self.folder().into_iter().for_each(|f| f.single(false));
        }
        if let Some(t) = told {
            self.answered(t);
        }
        for f in fates {
            match f {
                Fate::Gone => {
                    self.told.set(true);
                    post(self.h, WM_CLOSE);
                }
                // Somebody clicked the program, which waits.
                Fate::Front => self.forward(),
            }
        }
        for job in asks {
            let st = carry::lend(&self.face.borrow().st);
            carry::adopt(job, self.brush(), st, self.h);
        }
        had
    }
    /// Follow the size of the window.
    fn fit(&self) {
        let (w, h) = client(self.h);
        // On its way it says itself how large things are.
        if w == 0 || h == 0 || self.growing() {
            return;
        }
        if let (true, Some(f)) = (self.leap.get(), self.folder()) {
            f.wide();
        }
        self.lay(w, h);
        match self.folder() {
            Some(f) if self.leap.get() => self.put(&f),
            Some(f) => f.follow(self.room(), self.round()),
            None => {}
        }
        if self.leap.take() {
            let now = |how| unsafe {
                let _ = RedrawWindow(Some(hwnd(self.h)), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW | how);
            };
            now(RDW_NOCHILDREN);
            match self.folder() {
                // What is around the list only changes on the screen when this thread has nothing to do. The list has its picture until then.
                Some(f) if f.braced() => drop(unsafe { SetTimer(Some(hwnd(self.h)), STAND, 40, None) }),
                _ => now(RDW_ALLCHILDREN),
            }
        }
        self.tick();
    }
    /// All but the list, in a window of this size.
    fn lay(&self, w: i32, h: i32) {
        let full = unsafe { IsZoomed(hwnd(self.h)) }.as_bool();
        let flat = full || unsafe { IsWindowArranged(hwnd(self.h)) }.as_bool() || !util::win11();
        let mut f = self.face.borrow_mut();
        f.scale = scale(self.h, &f.st);
        f.size = (w as f32 / f.scale, h as f32 / f.scale);
        f.flat = flat;
        f.st.files.full = full;
        f.paint();
        f.repeek();
    }
    /// The settings of Smooth or of Windows are others now.
    fn look(&self, accent: Option<Color>) {
        let (cfg, look) = (Config::load(&file("config.toml")), util::system_look());
        smooth_platform::known::KNOWN.store(cfg.files.everywhere(), SeqCst);
        {
            let mut f = self.face.borrow_mut();
            let was = (f.st.pal.dark, f.scale);
            (f.st.cfg, f.st.look) = (cfg, look);
            f.st.accent = accent.unwrap_or(f.st.accent);
            let (motion, b) = dress(self.h, &mut f.st);
            (f.motion, f.scale) = (motion, scale(self.h, &f.st));
            let same = was == (f.st.pal.dark, f.scale);
            f.restyle(b, if same { crate::app::recolor(&motion) } else { Duration::ZERO });
            if f.st.pal.dark != was.0 {
                self.anew.set(true);
            }
        }
        self.tint();
        let time = stage::time(&self.face.borrow().motion);
        self.folders().iter().for_each(|f| f.rest(time));
        self.fit();
        self.tick();
    }
    /// The window is about to be seen. What is on the glass fades in instead.
    fn come(&self) {
        sudden(self.h, true);
        if let Ok(f) = self.face.try_borrow() {
            let _ = fade(&f.root, Some(0.0), 1.0, f.motion.content_in(), Duration::ZERO);
            if f.homely {
                let _ = f.home.come(&f.motion, f.scale);
            }
        }
        unsafe { SetTimer(Some(hwnd(self.h)), CAME, 400, None) };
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
            FilesAct::NewTab => return self.add(&Target::ThisPc, true),
            FilesAct::Fold(way) => return self.fold(&way),
            FilesAct::Open(p) if self.pick.is_some() => return self.folder().into_iter().for_each(|f| f.go(&Target::Select(p.clone()))),
            FilesAct::Take => return self.take(),
            FilesAct::Kind(i) => return self.kind(i),
            FilesAct::Open(p) => return util::thread("open", move || _ = util::open(&p)),
            FilesAct::Tab(i) => return self.turn(i),
            FilesAct::Shut(i) => return self.shut(i),
            FilesAct::Twin(i) => {
                let to = self.tabs.borrow().get(i).map(|t| t.here());
                if let Some(p) = to {
                    self.add(&Target::Folder(p), false);
                    self.stand(i + 1);
                }
                return;
            }
            FilesAct::Alone(i) => return self.part_with(i, None),
            FilesAct::Rest(i) => {
                self.turn(i);
                (0..self.tabs.borrow().len()).rev().filter(|n| *n != i).for_each(|n| self.shut(n));
                return;
            }
            FilesAct::Reopen => {
                let last = self.past.borrow_mut().pop();
                if let Some((i, p)) = last {
                    self.add(&Target::Folder(p), false);
                    self.stand(i);
                }
                return;
            }
            FilesAct::Forget(i) => {
                let key = self.face.borrow().st.files.places.get(i).map(|p| p.key.clone());
                return self.change(|all| all.retain(|k| Some(k) != key.as_ref()));
            }
            FilesAct::Aside(i) => {
                let to = self.face.borrow().st.files.places.get(i).map(|p| p.path.clone());
                return to.into_iter().for_each(|p| self.add(&Target::Folder(p), false));
            }
            FilesAct::Max => {
                let _ = unsafe { ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }) };
            }
            _ => {}
        }
        if matches!(a, FilesAct::Reload) {
            self.mail.drives();
            self.mail.places();
            self.leaves();
        }
        let Some(f) = self.folder() else { return };
        if matches!(a, FilesAct::Back | FilesAct::Forward | FilesAct::Up | FilesAct::Crumb(_) | FilesAct::Place(_)) {
            // What was typed last is not searched for any more, least of all somewhere else.
            let _ = unsafe { KillTimer(Some(h), FIND) };
            let was = self.tab().sought.borrow().clone();
            self.face.borrow_mut().ask(&was);
        }
        match a {
            FilesAct::Write => return self.write(Field::Path),
            FilesAct::Clear => {
                self.face.borrow_mut().ask(&Asked::default());
                self.search();
                self.unwrite();
                self.ink();
            }
            FilesAct::Sift(s) => {
                {
                    let mut f = self.face.borrow_mut();
                    f.st.files.sift = s;
                    f.paint();
                }
                self.search();
            }
            FilesAct::Back => f.back(),
            FilesAct::Forward => f.forward(),
            FilesAct::Up => self.up(),
            FilesAct::Crumb(i) => {
                let to = self.tab().trail.borrow().get(i).map(|s| s.path.clone());
                if let Some(p) = to {
                    f.go_to(&p);
                }
            }
            FilesAct::Reload if !self.tab().home() => f.refresh(),
            FilesAct::Place(p) => {
                let at = self.face.borrow().at.map(|(x, y)| (x, y, self.face.borrow().scale));
                if let Some((way, _)) = at.and_then(|(x, y, k)| self.under((x * k) as i32, (y * k) as i32)).filter(|w| view::end(&w.0) == p) {
                    self.face.borrow_mut().st.files.picked = way;
                }
                f.go_to(&p);
            }
            FilesAct::Look(l) => f.view(l),
            FilesAct::Sort(o) => f.sort(o),
            FilesAct::Group(g) => f.group(g),
            // The lists hear of it like those of File Explorer.
            FilesAct::Show(ends, hidden) => folder::show(ends, hidden),
            FilesAct::Menu(m) => {
                let known = (folder::shown(), self.prefs.borrow().groups.of(&self.here()), f.grouped());
                let (all, by) = {
                    let mut f = self.face.borrow_mut();
                    (f.st.files.shown, f.st.files.group, f.st.files.grouped) = known;
                    let by = match m {
                        // Where it was clicked.
                        FilesMenu::Place(_) | FilesMenu::Tab(_) => f.at.map(|(x, y)| rect(x, y, 0.0, 0.0)),
                        _ => f.on.and_then(|p| f.surface.page.place(p)),
                    };
                    (view::lines(&f.st.files, m), by)
                };
                let Some(by) = by else { return };
                // The lines of the menu behind one of them.
                const BEHIND: usize = 100;
                let mut behind = vec![];
                let mut more = |i: usize| {
                    if let Some(Some((_, _, FilesAct::Menu(m)))) = all.get(i) {
                        behind = view::lines(&self.face.borrow().st.files, *m);
                    }
                    view::page(&behind, BEHIND)
                };
                let chosen = popup::ask(&self.brush(), self.h, self.on_screen(by), view::page(&all, 0), &mut more);
                if let Some((_, _, a)) = chosen.and_then(|i| if i < BEHIND { all.into_iter().nth(i) } else { behind.into_iter().nth(i - BEHIND) }.flatten()) {
                    return self.act(a);
                }
                return self.stay();
            }
            FilesAct::Do(d) => {
                // Before, or the name that is being typed would lose the keyboard.
                self.focus();
                return f.act(d);
            }
            FilesAct::Native(path) => {
                let at = {
                    let mut f = self.face.borrow_mut();
                    f.tip(None);
                    f.at.unwrap_or_default()
                };
                let by = self.on_screen(rect(at.0, at.1, 0.0, 0.0));
                // What goes wrong is said by Windows.
                let Ok(menu) = Native::of(self.h, &path) else { return };
                let mut all = menu.lines(None);
                if path.starts_with("::") {
                    // It would only take their sign from the desktop.
                    all.retain(|l| l.as_ref().is_none_or(|e| e.verb != "delete"));
                }
                let Some((id, verb)) = self.offer(&menu, all, by) else { return self.stay() };
                match verb.as_str() {
                    "open" | "explore" if self.face.borrow().st.files.recent.iter().any(|r| r.path == path) => return self.act(FilesAct::Open(path)),
                    "open" | "explore" => f.go_to(&path),
                    "opennewtab" => self.add(&Target::Folder(path), false),
                    "opennewwindow" => drop(spawn(&[Target::Folder(path)], 0, Some(self.face.borrow().st.accent))),
                    _ => drop(menu.run(id, (by[0], by[1]))),
                }
            }
            _ => {}
        }
        self.focus();
    }
    /// With what menus are drawn. Nothing stays borrowed while one is open.
    fn brush(&self) -> popup::Look {
        let f = self.face.borrow();
        popup::Look { gfx: f.gfx.clone(), pal: f.st.pal, motion: f.motion, scale: f.scale, solid: matches!(f.style.backdrop, Backdrop::Solid) }
    }
    /// A part of the window in pixels of the screen: left, top, right, bottom.
    fn on_screen(&self, r: Rect) -> [i32; 4] {
        let k = self.face.borrow().scale;
        let mut p = POINT::default();
        let _ = unsafe { ClientToScreen(hwnd(self.h), &mut p) };
        [p.x + (r.x * k) as i32, p.y + (r.y * k) as i32, p.x + (r.right() * k) as i32, p.y + (r.bottom() * k) as i32]
    }
    /// Show a menu of Windows there. What was chosen, and its name for programs.
    fn offer(&self, menu: &Native, all: Vec<menus::Line>, by: [i32; 4]) -> Option<(u32, String)> {
        if menus::read_aloud() {
            return menu.show(self.h, (by[0], by[1])).map(|id| (id, menu.name(id)));
        }
        let (first, rest) = context::arrange(all);
        let mut more = |id: usize| if id == context::MORE { rest.clone() } else { context::plain(menu.behind(id as u32)) };
        popup::ask(&self.brush(), self.h, by, first, &mut more).map(|id| (id as u32, menu.name(id as u32)))
    }
    /// The right button was pressed in the list.
    fn right(self: &Rc<Self>, [x, y]: [i32; 2], files: bool) {
        self.face.borrow_mut().tip(None);
        let Some((f, menu)) = self.folder().and_then(|f| f.menu(files).ok().map(|m| (f, m))) else { return };
        let Some((id, verb)) = self.offer(&menu, menu.lines(None), [x, y, x, y]) else { return self.focus() };
        // Windows would open one more window for these, and maybe one of its own.
        if let Some(p) = files.then(|| f.way()).flatten() {
            match verb.as_str() {
                "open" | "explore" => {
                    self.focus();
                    return f.go_to(&p);
                }
                "opennewtab" => return self.add(&Target::Folder(p), false),
                "opennewwindow" => return drop(spawn(&[Target::Folder(p)], 0, Some(self.face.borrow().st.accent))),
                _ => {}
            }
        }
        let deed = match verb.as_str() {
            // Nothing is opened where something is saved.
            "open" if files && self.pick.is_some() => return self.take(),
            "cut" => Deed::Cut,
            "copy" => Deed::Copy,
            // Into the one that is selected.
            "paste" if !files => Deed::Paste,
            "extract" => Deed::Unpack,
            "rename" => Deed::Rename,
            "delete" => Deed::Delete,
            "newfolder" => Deed::NewFolder,
            _ => {
                self.focus();
                return drop(menu.run(id, (x, y)));
            }
        };
        self.act(FilesAct::Do(deed));
    }
    /// The middle button closes tabs, and opens folders in new ones.
    fn middle(self: &Rc<Self>, a: FilesAct) {
        let to = match a {
            FilesAct::Tab(i) | FilesAct::Shut(i) => return self.shut(i),
            FilesAct::Place(p) => Some(p),
            FilesAct::Crumb(i) => self.tab().trail.borrow().get(i).map(|s| s.path.clone()),
            _ => None,
        };
        if let Some(p) = to {
            self.add(&Target::Folder(p), false);
        }
    }
    /// Take the keyboard from the list to what we draw, there.
    fn stand_on(&self, p: Place) {
        let act = self.face.borrow().surface.page.spot(p).map(|s| s.act.clone());
        if let Some(Act::Field(fd)) = act {
            self.face.borrow_mut().focus_on(None);
            return self.write(fd);
        }
        self.put_down(true);
        self.face.borrow_mut().focus_on(Some(p));
        // This would bring a window to the front that is not there.
        if unsafe { GetForegroundWindow() } == hwnd(self.h) {
            let _ = unsafe { SetFocus(Some(hwnd(self.h))) };
        }
    }
    /// To the next part of the window, or the one before.
    fn stroll(&self, back: bool) {
        // Whoever says what a file is called goes on to its kind, and to the end.
        let next = {
            let f = self.face.borrow();
            let row = if f.area_now() == Some(Area::Pick) { f.area(Area::Pick) } else { vec![] };
            let field = |p: &Place| f.st.field.is_some() && f.surface.page.spot(*p).is_some_and(|s| matches!(s.act, Act::Field(fd) if Some(fd) == f.st.field));
            let at = row.iter().position(|(p, _)| f.focus.as_ref().map_or_else(|| field(p), |f| f.0 == *p));
            at.and_then(|i| if back { i.checked_sub(1) } else { Some(i + 1) }).and_then(|i| row.get(i)).map(|p| p.0)
        };
        if let Some(p) = next {
            return self.stand_on(p);
        }
        let to = {
            let f = self.face.borrow();
            let home = f.st.files.home;
            // On the first page nobody has the keyboard to begin with.
            if home && !back && f.area_now().is_none() {
                f.first(Area::Main)
            } else {
                let (n, i) = (Area::ALL.len(), f.area_now().unwrap_or(Area::Main) as usize);
                let next = (1..n).map(|d| Area::ALL[(if back { i + n - d } else { i + d }) % n]);
                // The list is there even if nothing of ours is.
                next.map(|a| (a, f.first(a))).find(|(a, p)| p.is_some() || *a == Area::Main).and_then(|a| a.1)
            }
        };
        match to {
            Some(p) => self.stand_on(p),
            None => self.leave(),
        }
    }
    /// As if it was clicked.
    fn press_on(self: &Rc<Self>, p: Place, menu: bool) {
        let act = {
            let mut f = self.face.borrow_mut();
            let Some((s, r)) = f.surface.page.spot(p).cloned().zip(f.surface.page.place(p)) else { return };
            f.tip(None);
            // Menus open there.
            (f.at, f.on) = (Some(r.center_point()), Some(p));
            if menu {
                s.alt
            } else {
                s.act
            }
        };
        match act {
            Act::Files(a) => self.act(a),
            Act::Field(fd) => self.write(fd),
            _ => {}
        }
        let mut f = self.face.borrow_mut();
        f.at = None;
        f.hover(false);
    }
    /// A key while the keyboard is on something we draw, or on the first page.
    fn step(self: &Rc<Self>, k: VIRTUAL_KEY, again: bool) -> bool {
        let (on, twig, home) = {
            let f = self.face.borrow();
            (f.focus.as_ref().map(|f| f.0), f.twig(), f.st.files.home)
        };
        let Some(p) = on else {
            if home && matches!(k, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
                self.stroll(false);
                return true;
            }
            return false;
        };
        let side = self.face.borrow().area_now() == Some(Area::Side);
        match k {
            VK_RETURN | VK_SPACE if !again => self.press_on(p, false),
            VK_APPS => self.press_on(p, true),
            VK_ESCAPE => self.leave(),
            VK_RIGHT if side && twig.as_ref().is_some_and(|t| !t.1) => self.fold(&twig.unwrap().0),
            VK_LEFT if side && twig.as_ref().is_some_and(|t| t.1) => self.fold(&twig.unwrap().0),
            // To the folder this one is in.
            VK_LEFT if side => {
                let up = self.face.borrow().parent();
                up.into_iter().for_each(|p| self.stand_on(p));
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END => {
                let to = self.face.borrow().beside(k);
                to.into_iter().for_each(|p| self.stand_on(p));
            }
            VK_RETURN | VK_SPACE => {}
            _ => return false,
        }
        true
    }
    /// Asked for by a screen reader.
    fn wanted(self: &Rc<Self>, id: usize, what: Ask) {
        let p = crate::uia::place(id);
        let act = self.face.borrow().surface.page.spot(p).map(|s| s.act.clone());
        match (what, act) {
            (_, None) => {}
            (Ask::Focus, _) => self.stand_on(p),
            (Ask::Text(t), Some(Act::Field(fd))) => {
                self.write(fd);
                self.edit(fd, |x| {
                    *x = TextBox::new(&t);
                    true
                });
            }
            _ => self.press_on(p, false),
        }
    }
    /// Keys, before they go where they were typed. The list comes first.
    fn key(self: &Rc<Self>, m: &MSG) -> bool {
        let h = hwnd(self.h);
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let k = VIRTUAL_KEY(m.wParam.0 as u16);
        let (ctrl, alt) = (held(VK_CONTROL), held(VK_MENU));
        let inside = unsafe { IsChild(h, m.hwnd) }.as_bool();
        let peeks = self.face.borrow_mut().peeks().is_some();
        if peeks {
            if (m.hwnd == h || inside) && self.peeking(m) {
                return true;
            }
        } else if m.message == WM_KEYDOWN && inside && wins::class(m.hwnd) != "Edit" && !ctrl && !alt {
            // In the middle of a name that is typed to find a file, a space is a space.
            if k != VK_SPACE {
                self.typed.set((VK_0.0..=VK_Z.0).contains(&k.0).then(Instant::now));
            } else if !held(VK_SHIFT) && self.typed.get().is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
                if m.lParam.0 >> 30 & 1 == 0 {
                    self.look_into();
                }
                if self.face.borrow_mut().peeks().is_some() {
                    return true;
                }
            }
        }
        let field = match (m.message, k) {
            (WM_KEYDOWN, VK_L) if ctrl && !alt => Some(Field::Path),
            (WM_KEYDOWN, VK_F4) if !ctrl => Some(Field::Path),
            (WM_SYSKEYDOWN, VK_D) if !ctrl => Some(Field::Path),
            (WM_KEYDOWN, VK_F | VK_E) if ctrl && !alt => Some(Field::Find),
            (WM_KEYDOWN, VK_F3) if !ctrl => Some(Field::Find),
            _ => None,
        };
        // Not while a name is typed, nor in a window that asks something.
        let ours = || (m.hwnd == h || unsafe { IsChild(h, m.hwnd) }.as_bool()) && wins::class(m.hwnd) != "Edit";
        if let Some(fd) = field.filter(|_| ours()) {
            self.write(fd);
            return true;
        }
        if m.message == WM_KEYDOWN && ctrl && !alt && matches!(k, VK_T | VK_W | VK_TAB) && ours() {
            let (n, on) = (self.tabs.borrow().len(), self.on.get());
            match k {
                VK_T if held(VK_SHIFT) => self.act(FilesAct::Reopen),
                VK_T => self.act(FilesAct::NewTab),
                VK_W => self.shut(on),
                _ => self.turn((on + if held(VK_SHIFT) { n - 1 } else { 1 }) % n),
            }
            return true;
        }
        if m.message == WM_KEYDOWN && !alt && (k == VK_F5 && !ctrl || k == VK_R && ctrl) && m.lParam.0 >> 30 & 1 == 0 && ours() {
            self.act(FilesAct::Reload);
            return true;
        }
        let written = self.face.borrow().st.field;
        if let Some(fd) = written.filter(|_| m.hwnd == h && m.message == WM_KEYDOWN) {
            match k {
                VK_RETURN if fd == Field::Name => self.take(),
                VK_ESCAPE if fd == Field::Name => post(self.h, WM_CLOSE),
                VK_ESCAPE if fd == Field::Find => self.act(FilesAct::Clear),
                VK_RETURN if fd == Field::Path => self.walk(),
                VK_RETURN | VK_DOWN if fd == Field::Find => {
                    self.search();
                    self.leave();
                }
                VK_TAB if !ctrl && !alt => self.stroll(held(VK_SHIFT)),
                VK_ESCAPE | VK_TAB => self.leave(),
                _ if alt => return false,
                _ => return self.edit(fd, |t| field_key(t, self.h, false, k, ctrl, held(VK_SHIFT))),
            }
            return true;
        }
        if m.message == WM_KEYDOWN && !ctrl && !alt && ours() {
            if matches!(k, VK_TAB | VK_F6) {
                self.stroll(held(VK_SHIFT));
                return true;
            }
            if m.hwnd == h && self.step(k, m.lParam.0 >> 30 & 1 == 1) {
                return true;
            }
        }
        if m.message == WM_SYSKEYDOWN && k == VK_F10 && held(VK_SHIFT) && m.hwnd == h && self.step(VK_APPS, false) {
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
                VK_UP => self.up(),
                VK_F4 => post(self.h, WM_CLOSE),
                _ => return false,
            },
            WM_KEYDOWN if k == VK_BACK => self.up(),
            WM_KEYDOWN if k == VK_ESCAPE && self.pick.is_some() => post(self.h, WM_CLOSE),
            WM_KEYDOWN if k == VK_N && held(VK_CONTROL) && held(VK_SHIFT) && !held(VK_MENU) => f.act(Deed::NewFolder),
            WM_KEYDOWN if held(VK_CONTROL) && !held(VK_MENU) && !held(VK_SHIFT) => match k {
                VK_N => drop(spawn(&[Target::Folder(self.here())], 0, Some(self.face.borrow().st.accent))),
                _ => return false,
            },
            _ => return false,
        }
        true
    }
    fn keep(&self) {
        let path = file("files.json");
        let mut p: Prefs = store::load(&path);
        if self.pick.is_some() {
            let k = self.face.borrow().scale;
            p.pick = places::normal(self.h).map(|r| [r[2] as f32 / k, r[3] as f32 / k]).or(p.pick);
            return drop(store::save(&path, &p));
        }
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
        self.land();
        self.closed.set(true);
        self.keep();
        if let Some(d) = &self.pick {
            if !self.told.get() {
                d.cancel();
            }
            // As long as we are the ones in front we may say who is next.
            if unsafe { GetForegroundWindow() } == hwnd(self.h) {
                let _ = unsafe { SetForegroundWindow(hwnd(d.owner())) };
            }
        }
        unsafe {
            // An open menu would hold everything up.
            let _ = EndMenu();
            let _ = ShowWindow(hwnd(self.h), SW_HIDE);
            PostQuitMessage(0);
        }
        true
    }
    /// The names that go with the kind of file that is chosen.
    fn names_of_kind(&self) -> Vec<String> {
        let f = self.face.borrow();
        let Some(p) = &f.st.files.pick else { return vec![] };
        if p.how == How::Folder {
            return vec![core::NO_FILE.into()];
        }
        p.kinds.get(p.kind).map_or(vec![], |k| patterns(k))
    }
    fn kind(&self, i: usize) {
        let Some(d) = self.pick else { return };
        let name = {
            let mut f = self.face.borrow_mut();
            f.st.files.pick.iter_mut().for_each(|p| p.kind = i);
            f.paint();
            f.st.draft(Field::Name).to_string()
        };
        self.folder().into_iter().for_each(|f| f.choose(self.names_of_kind()));
        let mail = self.mail.clone();
        util::thread("kind", move || mail.send(Late::Called(d.kind(i, &name))));
        self.write(Field::Name);
    }
    /// Hand what was chosen over to the program that wants it.
    fn take(&self) {
        let Some(d) = self.pick else { return };
        let here = self.here();
        let (into, text) = {
            let f = self.face.borrow();
            let Some(q) = f.st.files.pick.as_ref().filter(|q| !q.busy) else { return };
            (q.into.clone().filter(|_| q.goes(&f.st)), f.st.draft(Field::Name).trim().to_string())
        };
        if let Some(p) = into {
            return self.folder().into_iter().for_each(|f| f.go_to(&p));
        }
        if d.how != How::Folder && text.contains(['*', '?']) && !text.contains("://") {
            // No file is called that: it says which ones to show.
            return self.folder().into_iter().for_each(|f| f.choose(patterns(&format!("({text})"))));
        }
        let all = match &*self.lent.borrow() {
            (t, all) if *t == text && !all.is_empty() => Some(all.clone()),
            _ if !text.is_empty() => core::unquoted(&text, &here),
            _ if d.how == How::Folder => Some(vec![here]),
            _ => return,
        };
        let Some(all) = all.filter(|a| d.how != How::Folder || a.iter().all(|p| on_disk(p))) else {
            return self.face.borrow_mut().complain(Field::Name, tr("Choose a folder first"));
        };
        {
            let mut f = self.face.borrow_mut();
            f.st.files.pick.iter_mut().for_each(|p| p.busy = true);
            f.paint();
        }
        let mail = self.mail.clone();
        util::thread("take", move || {
            let to = mail.clone();
            let ask = move |job| {
                to.send(Late::Asks(job));
                true
            };
            mail.send(Late::Told(d.give(&all, &ask)));
        });
    }
    fn answered(&self, t: Told) {
        match t {
            Told::Done => {
                self.told.set(true);
                post(self.h, WM_CLOSE);
            }
            Told::Stays => self.write(Field::Name),
            Told::Folder(p) => {
                self.face.borrow_mut().st.drafts.remove(&Field::Name);
                self.folder().into_iter().for_each(|f| f.go_to(&p));
                self.write(Field::Name);
            }
            // One can always do with the window of Windows.
            Told::Stuck => {
                self.told.set(true);
                self.pick.iter().for_each(|d| dialogs::show(d.h));
                post(self.h, WM_CLOSE);
            }
        }
    }
    /// To the front, with whatever we are asking.
    fn forward(&self) {
        if !hands_off() && !self.closed.get() {
            util::earn_foreground();
            let _ = unsafe { SetForegroundWindow(GetLastActivePopup(hwnd(self.h))) };
        }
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
        let Some(folder) = folder.and_then(|f| f.to_str()).map(plain) else { return false };
        let has = |i: &usize| self.tabs.borrow().get(*i).is_some_and(|t| plain(&t.here()) == folder);
        // The one that is seen before the others.
        let Some(i) = [self.on.get()].into_iter().chain(0..self.tabs.borrow().len()).find(has) else { return false };
        self.turn(i);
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
            // From the bar, where it was small.
            WM_QUERYOPEN => {
                self.rise();
                return None;
            }
            // It is about to fill the screen or a part of it, or does no longer, by whatever way. Whoever pulls at an edge gets there in small
            // steps; and where a small window is, is far outside.
            WM_WINDOWPOSCHANGING if self.ours.get() => return None,
            WM_WINDOWPOSCHANGING => {
                let p = unsafe { &mut *(l.0 as *mut WINDOWPOS) };
                let ((w, high), out) = (client(self.h), if unsafe { IsZoomed(h) }.as_bool() { frame(h) * 2 } else { 0 });
                let (cx, cy) = (p.cx - out, p.cy - out);
                let leap = !p.flags.contains(SWP_NOSIZE) && p.x > -32000 && (cx - w).abs().max((cy - high).abs()) > 160;
                let leap = leap && unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() };
                if leap && self.grow(p) {
                    return None;
                }
                self.give_way(p);
                if leap {
                    sudden(self.h, true);
                    unsafe { SetTimer(Some(h), CAME, 400, None) };
                    self.leap.set(true);
                    // Or the old list would be seen beside the new one.
                    p.flags |= SWP_NOCOPYBITS;
                    // It takes long to fill a larger place. Until it has, the window stays as it is.
                    if let (true, Some(f)) = (cx * cy > w * high, self.folder().filter(|_| !self.tab().home())) {
                        let k = self.face.borrow().scale;
                        f.brace(self.room_for((cx as f32 / k, cy as f32 / k), k), self.round());
                    }
                } else if !p.flags.contains(SWP_NOSIZE) && p.x > -32000 && cy < high && !self.growing() {
                    // A smaller window would cut off the edge where the files fade out, so the list goes first.
                    if let Some(f) = self.folder() {
                        let k = self.face.borrow().scale;
                        f.follow(self.room_for((cx.min(w) as f32 / k, cy.min(high) as f32 / k), k), self.round());
                    }
                }
                return None;
            }
            WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
                self.land();
                self.held_by.set(m == WM_ENTERSIZEMOVE);
                return None;
            }
            fly::FLY => self.fly(),
            fly::DRAWN => self.drawn(),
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
                if f.carry.is_some() {
                    drop(f);
                    self.move_on();
                    return Some(0);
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
                if far {
                    f.carry();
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
            WM_MBUTTONDOWN => {
                let mut f = self.face.borrow_mut();
                f.point(Some((x, y)));
                f.tip(None);
                f.pressed = f.on.and_then(|p| f.act(p));
            }
            WM_MBUTTONUP => {
                let a = {
                    let mut f = self.face.borrow_mut();
                    f.point(Some((x, y)));
                    f.pressed.take().filter(|a| f.on.and_then(|p| f.act(p)).as_ref() == Some(a))
                };
                if let Some(a) = a {
                    self.middle(a);
                }
            }
            WM_RBUTTONUP => {
                let a = {
                    let mut f = self.face.borrow_mut();
                    f.point(Some((x, y)));
                    f.tip(None);
                    f.on.and_then(|p| f.surface.page.spot(p)).map(|s| s.alt.clone())
                };
                if let Some(Act::Files(a)) = a {
                    self.act(a);
                }
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                let _ = unsafe { ScreenToClient(h, &mut p) };
                let turn = win::Wheel::new((w.0 >> 16) as i16 as i32);
                let mut f = self.face.borrow_mut();
                f.point(Some((p.x, p.y)));
                if f.at.and_then(|(x, y)| f.surface.page.inside(x, y)).is_some_and(|i| i.1) {
                    f.tip(None);
                    let _ = f.with(|cx, s, _| s.page.scroll(cx, &What::Files, None, turn));
                    f.hover(true);
                }
            }
            WM_LBUTTONDOWN => {
                let field = {
                    let mut f = self.face.borrow_mut();
                    f.focus_on(None);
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
                // At once, so that it is this one that is moved.
                let tab = match self.face.borrow().down {
                    Some((_, FilesAct::Tab(i))) => Some(i),
                    _ => None,
                };
                if let Some(i) = tab {
                    self.turn(i);
                }
                self.tick();
            }
            WM_LBUTTONUP => {
                let (a, carried, out) = {
                    let mut f = self.face.borrow_mut();
                    f.point(Some((x, y)));
                    f.marking = None;
                    (f.release(), f.carry.take(), std::mem::take(&mut f.st.files.leaving))
                };
                let _ = unsafe { ReleaseCapture() };
                if out {
                    // The pointer stays on its tab.
                    let mut p = POINT { x, y };
                    let _ = unsafe { ClientToScreen(h, &mut p) };
                    let k = self.face.borrow().scale;
                    self.part_with(self.on.get(), Some((p.x - (70.0 * k) as i32, p.y - (25.0 * k) as i32)));
                    self.names();
                }
                if let Some(Carry::Place(i)) = carried {
                    let key = self.face.borrow().st.files.places.get(i).map(|p| p.key.clone());
                    self.note(key.as_slice(), i + 1);
                }
                self.tick();
                if let Some(a) = a {
                    self.act(a);
                }
            }
            WM_CAPTURECHANGED => {
                if let Ok(mut f) = self.face.try_borrow_mut() {
                    drop(f.release());
                    f.marking = None;
                    if std::mem::take(&mut f.st.files.leaving) {
                        f.paint();
                    }
                    if let Some(Carry::Place(_)) = f.carry.take() {
                        // It was not let go: all as before.
                        self.mail.places();
                    }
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
            WM_SETFOCUS if self.face.try_borrow().is_ok_and(|f| f.st.field.is_some() || f.focus.is_some()) => {}
            WM_SETFOCUS if self.tab().home() => {}
            // Not at once: Windows also says so while it destroys the list that had it, and would crash if that got it back.
            WM_SETFOCUS => post(self.h, HAND),
            HAND => {
                let own = self.face.try_borrow().is_ok_and(|f| f.st.field.is_none() && f.focus.is_none());
                if own && !self.tab().home() && unsafe { GetFocus() } == h {
                    self.folder()?.focus();
                }
            }
            // To the list, not to another program.
            WM_KILLFOCUS if unsafe { IsChild(h, HWND(w.0 as _)) }.as_bool() => {
                if let Ok(mut f) = self.face.try_borrow_mut() {
                    f.focus_on(None);
                }
                self.unwrite();
            }
            WM_GETOBJECT => return crate::uia::answer(h, w, l).map(|r| r.0),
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
                    self.mail.places();
                    self.leaves();
                }
                return None;
            }
            WM_DEVICECHANGE => {
                self.mail.drives();
                return None;
            }
            // They come in crowds.
            WM_SETTINGCHANGE => {
                if l.0 != 0 && unsafe { PCWSTR(l.0 as _).to_string() }.is_ok_and(|s| s == "ShellState") {
                    unsafe { SetTimer(Some(h), AGAIN, 20, None) };
                }
                unsafe { SetTimer(Some(h), LOOK, 300, None) };
                return None;
            }
            WM_TIMER => {
                let _ = unsafe { KillTimer(Some(h), w.0) };
                let sys = self.face.borrow().st.look;
                match w.0 {
                    TICK => self.tick(),
                    CAME => {
                        sudden(self.h, false);
                        // It has not changed after all.
                        if self.leap.get() {
                            self.fit();
                        }
                    }
                    HINT => self.face.borrow_mut().hint(),
                    STAND => self.folders().iter().for_each(|f| f.stand()),
                    FIND => self.search(),
                    PEEK => self.peeked(),
                    AGAIN => self.folders().iter().for_each(|f| f.refresh()),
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
                self.peeked();
                self.tick();
            }
            WM_COPYDATA => return Some(self.asked(unsafe { &*(l.0 as *const COPYDATASTRUCT) }) as isize),
            WM_CLOSE => drop(self.close()),
            WM_ENDSESSION if w.0 != 0 => self.keep(),
            _ if m == called() => match w.0 {
                TELL => self.look(Some(rgb(l.0 as u32 & 0xff_ffff))),
                LEAVE => drop(self.close()),
                FAVES => self.mail.places(),
                RENEW if self.close() => {
                    let all: Vec<_> = self.tabs.borrow().iter().map(|t| Target::Folder(t.here())).collect();
                    drop(spawn(&all, self.on.get(), Some(self.face.borrow().st.accent)));
                }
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
                // On its way there it is as large as one sees it.
                if IsZoomed(h).as_bool() && !win().is_some_and(|w| w.h == id(h) && w.under_way((*(l.0 as *const NCCALCSIZE_PARAMS)).rgrc[0])) {
                    let r = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    let b = frame(h);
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

/// In the middle of the window of a program, on its screen.
fn before(owner: isize, size: Option<[f32; 2]>, factor: f32) -> [i32; 4] {
    let mut o = RECT::default();
    let seen = unsafe { IsWindowVisible(hwnd(owner)).as_bool() && !IsIconic(hwnd(owner)).as_bool() && GetWindowRect(hwnd(owner), &mut o).is_ok() };
    let (cx, cy) = if seen { ((o.left + o.right) / 2, (o.top + o.bottom) / 2) } else { util::cursor() };
    let on = util::monitor_at(cx, cy);
    let all = util::monitors();
    let m = all.iter().find(|m| m.id == on);
    let k = m.map_or(1.0, |m| m.scale) * factor;
    let [x, y, w, h] = places::free(on).or(m.map(|m| [m.x, m.y, m.w, m.h])).unwrap_or([0, 0, 1280, 720]);
    let [sw, sh] = size.unwrap_or([980.0, 640.0]);
    let (sw, sh) = (((sw * k) as i32).min(w), ((sh * k) as i32).min(h));
    let (cx, cy) = if seen { (cx, cy) } else { (x + w / 2, y + h / 2) };
    [(cx - sw / 2).clamp(x, x + w - sw), (cy - sh / 2).clamp(y, y + h - sh), sw, sh]
}

/// `--files`: show one folder, and stay until the window is closed and all is done.
pub fn run(args: &[String]) {
    // Before an update can give this file another name. And no folder is held on to by a program that merely started in it.
    let _ = exe().parent().map(std::env::set_current_dir);
    let (told, rest): (Vec<_>, Vec<_>) = args.iter().cloned().partition(|a| a.starts_with("--accent=") || a.starts_with("--at=") || a.starts_with("--pick="));
    let accent = told.iter().find_map(|a| Color::parse(a.strip_prefix("--accent=")?));
    let at = told.iter().find_map(|a| core::standing(a));
    let (mut to, on) = targets(&rest);
    let pick = told.iter().find_map(|a| a.strip_prefix("--pick=")?.parse().ok());
    // However this ends.
    let _back = pick.map(dialogs::Back);
    let Ok(_queue) = crate::render::queue().and_then(|q| unsafe { OleInitialize(None) }.map(|_| q)) else { return explorer(&to[on]) };
    let pick = match pick.map(Dialog::wait) {
        None => None,
        Some(Some(p)) => Some(p),
        // It has something in it that ours has not.
        Some(None) => return,
    };
    if let Some((_, a)) = &pick {
        to = vec![a.folder.clone().map_or(Target::ThisPc, Target::Folder)];
    }
    let picks = pick.is_some();
    let work = Work::watch();
    if open_window(&to, on, accent, at, pick).is_err() {
        if picks {
            return drop(WIN.take());
        }
        // One can always do with the window of Windows.
        WIN.take();
        return explorer(&to[on]);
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
        while let Some(e) = win::next() {
            if let win::Ev::Ask(h, id, what) = e {
                if !carry::wanted(h, id, &what) {
                    w.wanted(id, what);
                }
            }
        }
        // Some menu may have taken the message that ends this loop.
        if w.closed.get() {
            break;
        }
        // Only here is it certain that the list is not in the middle of something.
        w.gone.take().iter().for_each(|t| drop(t.folder.take()));
        if w.anew.take() {
            let all = w.tabs.borrow().clone();
            for t in all {
                let to = Target::Folder(t.here());
                if w.fill(&t, &to).is_err() {
                    explorer(&to);
                    post(w.h, WM_CLOSE);
                }
            }
        }
    }
    if let Some(w) = win() {
        let all: Vec<_> = w.gone.take().into_iter().chain(w.tabs.borrow().clone()).collect();
        all.iter().for_each(|t| drop(t.folder.take()));
    }
    // The window itself stays: progress windows belong to it.
    work.wait();
    carry::forget();
    if let Some(w) = win() {
        if let Some(d) = &w.pick {
            // What was chosen takes effect, or that nothing was.
            d.over();
        }
        crate::uia::forget(w.h);
    }
    // What is drawn has to go before the queue it is drawn with.
    WIN.take();
}

fn open_window(to: &[Target], on: usize, accent: Option<Color>, at: Option<[i32; 4]>, pick: Option<(Dialog, dialogs::Asks)>) -> Result<()> {
    let (tx, late) = channel();
    let mail = Mail { tx, to: Default::default(), busy: Default::default(), wanted: Default::default(), asked: Default::default() };
    mail.places();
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
    smooth_platform::known::KNOWN.store(cfg.files.everywhere(), SeqCst);
    let mut st = State::new(cfg, util::system_look());
    st.accent = accent.unwrap_or(st.accent);
    st.files.paste = can_paste();
    st.files.home = to[on].home();
    if st.files.home {
        (st.files.here, st.files.trail) = (THIS_PC.into(), vec![homeward().name]);
    }
    let mut p: Prefs = store::load(&file("files.json"));
    st.files.open.clone_from(&p.open);
    p.open.iter().for_each(|w| mail.kids(view::end(w)));
    if at.is_some() || pick.is_some() {
        p.full = false;
    }
    let size = st.cfg.general.size / 100.0;
    let [x, y, w, h] = at.or_else(|| pick.as_ref().map(|(d, _)| before(d.owner(), p.pick, size))).unwrap_or_else(|| place(&mut p, size));
    let pick = pick.map(|(d, a)| {
        st.drafts.insert(Field::Name, TextBox::new(&a.name));
        // They are there as long as the window, and with it the process.
        let kinds = a.kinds.into_iter().map(|k| &*k.leak()).collect();
        st.files.pick = Some(Pick { how: d.how, many: false, into: None, title: a.title, kinds, kind: a.kind, save: a.save, cancel: a.cancel, busy: false });
        d
    });
    let title = st.files.pick.as_ref().map_or(tr("Folders").into(), |p| p.title.clone());
    let kind = match &pick {
        // It belongs to the program: not one more in the bar.
        Some(d) => WS_EX_TOOLWINDOW | if d.topmost() { WS_EX_TOPMOST } else { Default::default() },
        None => Default::default(),
    };
    crate::app::look(&mut st);
    unsafe {
        let hi = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        // With a menu of its own Windows would draw its buttons too.
        let style = (WS_OVERLAPPEDWINDOW & !WS_SYSMENU) | WS_CLIPCHILDREN;
        let win = CreateWindowExW(WS_EX_LAYERED | kind, CLASS, &HSTRING::from(title), style, x, y, w, h, None, None, Some(hi.into()), None)?;
        let made = (|| {
            // Nobody else has folders shown in it.
            if pick.is_none() {
                SetPropW(win, HOME, Some(HANDLE(home() as _)))?;
            }
            places::dress(id(win));
            fly::veil(id(win), 1.0);
            fly::listen();
            // The frame as we want it, before anything is measured.
            SetWindowPos(win, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)?;
            let me = Rc::new(Win {
                h: id(win),
                face: RefCell::new(Face::new(id(win), st, mail.clone())?),
                tabs: RefCell::new(to.iter().map(|to| Rc::new(Tab { trail: RefCell::new(if to.home() { vec![homeward()] } else { vec![] }), ..Default::default() })).collect()),
                on: Cell::new(on),
                gone: Default::default(),
                past: Default::default(),
                held: Default::default(),
                mail,
                late,
                anew: Default::default(),
                watched: Default::default(),
                closed: Default::default(),
                leap: Default::default(),
                flight: Default::default(),
                ours: Default::default(),
                held_by: Default::default(),
                typed: Default::default(),
                prefs: Rc::new(RefCell::new(p.clone())),
                pick,
                told: Default::default(),
                lent: Default::default(),
            });
            WIN.set(Some(me.clone()));
            me.mail.to.store(me.h, SeqCst);
            clipboard::watch(me.h);
            let w = Rc::downgrade(&me);
            // Without it nothing can be dropped beside the list, no more.
            let _ = onto::accept(me.h, move |d| w.upgrade().map_or(Onto::Nothing, |w| w.dragged(d)));
            let w = Rc::downgrade(&me);
            smooth_platform::carry::take_over(move |t| {
                let Some(w) = w.upgrade() else { return };
                let (k, st) = (w.brush(), carry::lend(&w.face.borrow().st));
                carry::start(t, k, st, w.h);
            });
            let mail = me.mail.clone();
            smooth_platform::boxes::watch(move |job| {
                let there = IsWindow(Some(hwnd(mail.to.load(SeqCst)))).as_bool();
                if there {
                    mail.send(Late::Asks(job));
                }
                there
            });
            me.names();
            me.fill(&me.tab(), &to[on])?;
            // With the places from the start, if Windows does not take too long.
            let until = Instant::now() + Duration::from_millis(150);
            while let Ok(l) = me.late.recv_timeout(until.saturating_duration_since(Instant::now())) {
                if me.learn(Some(l)) {
                    break;
                }
            }
            me.come();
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
            if let Some(d) = &me.pick {
                let mail = me.mail.clone();
                d.follow(move |f| mail.send(Late::Fate(f)));
                if d.how != How::Save {
                    let (d, mail) = (*d, me.mail.clone());
                    util::thread("many", move || {
                        if d.many() {
                            mail.send(Late::Many);
                        }
                    });
                }
                me.forward();
                me.write(Field::Name);
            } else if !hands_off() {
                let _ = SetForegroundWindow(win);
            }
            let others = me.tabs.borrow().clone();
            let tasks = std::env::var("SMOOTH_TASK").ok().filter(|_| hands_off());
            for t in tasks.iter().flat_map(|t| t.lines()).filter_map(carry::trial) {
                carry::start(t, me.brush(), carry::lend(&me.face.borrow().st), me.h);
            }
            for (t, to) in others.iter().zip(to).filter(|(t, _)| !Rc::ptr_eq(t, &me.tab())) {
                let _ = me.fill(t, to);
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
/// The favourites are others now.
const FAVES: usize = 4;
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
/// A window with these folders, of which one is seen.
fn spawn(all: &[Target], on: usize, accent: Option<Color>) -> Option<Child> {
    begin(all, on, accent, None)
}
/// `at`: where it is to stand, as `standing` reads it.
fn begin(all: &[Target], on: usize, accent: Option<Color>, at: Option<String>) -> Option<Child> {
    let mut c = Command::new(exe());
    c.arg("--files").args(accent.map(|a| format!("--accent={}", a.hex()))).args(at);
    if on > 0 {
        c.arg(format!("--tab={on}"));
    }
    for t in all {
        match t {
            Target::ThisPc => {}
            Target::Folder(p) => drop(c.arg(p)),
            Target::Select(p) => drop(c.args(["--select", p])),
        }
    }
    let child = c.spawn().ok();
    if child.is_none() {
        all.iter().for_each(explorer);
    }
    child
}
/// Whether it broke down before it could show anything. One that was shown stays longer than this.
fn broke(mut c: Child) -> bool {
    crate::guard::ended(c.id(), Duration::from_secs(8)) && c.wait().is_ok_and(|s| !s.success())
}
/// The same in the window of Windows.
fn explorer(t: &Target) {
    match t {
        Target::ThisPc => drop(util::run("explorer.exe", THIS_PC, false)),
        Target::Folder(p) => drop(util::run("explorer.exe", &format!("\"{p}\""), false)),
        Target::Select(p) => util::reveal(p),
    }
}

/// Ask instead of this window of another program.
pub fn stand_in(h: isize, accent: Color) -> Option<Child> {
    Command::new(exe()).args(["--files".into(), format!("--pick={h}"), format!("--accent={}", accent.hex())]).spawn().ok()
}

/// `--open`: another program opens this folder.
pub fn handed(args: &[String]) {
    match core::handed(args.first().map_or(THIS_PC, |a| a)) {
        Ok(t) => bring(&t, None),
        // It never comes back to us from there.
        Err(p) => explorer(&Target::Folder(p)),
    }
}
/// Bring the window forward that shows this already, or open one. Not on the thread of the interface: every window is asked.
pub fn open(t: &Target, accent: Color) {
    bring(t, Some(accent));
}
fn bring(t: &Target, accent: Option<Color>) {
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
        if spawn(std::slice::from_ref(t), 0, accent).is_some_and(broke) {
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
    /// Files over the column, the tabs and the path of a real window, on the second screen if there is one. The bin only says that it
    /// would take them.
    #[test]
    #[ignore = "needs a desktop"]
    fn files_are_dropped_on_what_we_draw() {
        use windows::Win32::System::Com::IDataObject;
        use windows::Win32::System::Ole::*;
        use windows::Win32::System::SystemServices::MK_LBUTTON;
        use windows::Win32::UI::Shell::*;
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let temp = Temp(std::env::temp_dir().join(format!("smooth-onto-{}", std::process::id())));
        let at = |n: &str| temp.0.join(n).to_string_lossy().into_owned();
        for d in ["home", "a", "b", "new"] {
            std::fs::create_dir_all(at(d)).unwrap();
        }
        std::fs::write(at("one.txt"), "1").unwrap();
        for (k, v) in [("SMOOTH_HOME", at("home")), ("SMOOTH_TEST", "1".into()), ("SMOOTH_SCREEN", (util::monitors().len() - 1).to_string())] {
            std::env::set_var(k, v);
        }
        store::save(&file("files.json"), &Prefs { places: Some(vec![at("b")]), ..Default::default() }).unwrap();
        let _queue = crate::render::queue().unwrap();
        unsafe { OleInitialize(None).unwrap() };
        open_window(&[Target::Folder(at("a")), Target::Folder(at("b"))], 0, None, None, None).unwrap();
        let w = win().unwrap();
        let pump = |ms: u64| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(ms) {
                let mut m = MSG::default();
                while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                    unsafe { DispatchMessageW(&m) };
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let t = Instant::now();
            while !done() {
                assert!(t.elapsed() < Duration::from_secs(8), "{what}");
                pump(20);
            }
        };
        until("opens", &|| w.tabs.borrow().iter().all(|t| !t.here().is_empty()) && !w.face.borrow().st.files.drives.is_empty() && !w.face.borrow().st.files.places.is_empty());
        let data = |p: &str| -> IDataObject { unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None).unwrap().BindToHandler(None, &BHID_DataObject).unwrap() } };
        let to = unsafe { IDropTarget::from_raw_borrowed(&GetPropW(hwnd(w.h), w!("OleDropTargetInterface")).0).unwrap().clone() };
        // The middle of what does this, or a point above it.
        let spot = |a: FilesAct, up: bool| {
            let f = w.face.borrow();
            let r = f.surface.page.order().into_iter().find(|p| f.act(*p) == Some(a.clone())).and_then(|p| f.surface.page.place(p)).unwrap();
            let mut p = POINT { x: (r.cx() * f.scale) as i32, y: (if up { r.y + 3.0 } else { r.cy() } * f.scale) as i32 };
            let _ = unsafe { ClientToScreen(hwnd(w.h), &mut p) };
            POINTL { x: p.x, y: p.y }
        };
        let any = || DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        let (one, new) = (data(&at("one.txt")), data(&at("new")));
        let seen = || (w.face.borrow().st.files.onto.clone(), w.face.borrow().st.files.gap);
        unsafe {
            let (b, mut e) = (FilesAct::Place(at("b")), any());
            to.DragEnter(&one, MK_LBUTTON, spot(b.clone(), false), &mut e).unwrap();
            assert_eq!((e, seen()), (DROPEFFECT_MOVE, (Some(b.clone()), None)));
            pump(500);
            // A file is no favourite: also there it goes into the folder.
            to.DragOver(MK_LBUTTON, spot(b.clone(), true), &mut any()).unwrap();
            assert_eq!(seen(), (Some(b.clone()), None));
            for a in [FilesAct::Place(core::BIN.into()), FilesAct::Crumb(w.tab().trail.borrow().len() - 1), FilesAct::Tab(1)] {
                let mut e = any();
                to.DragOver(MK_LBUTTON, spot(a.clone(), false), &mut e).unwrap();
                assert!(e != DROPEFFECT_NONE && seen().0 == Some(a.clone()), "{a:?} {e:?}");
                pump(300);
            }
            // It was held over the tab for long enough.
            pump(400);
            to.DragOver(MK_LBUTTON, spot(FilesAct::Tab(1), false), &mut any()).unwrap();
            assert_eq!((w.on.get(), w.here()), (1, at("b")));
            // Nothing happens beside all that.
            let mut e = any();
            to.DragOver(MK_LBUTTON, spot(FilesAct::NewTab, false), &mut e).unwrap_or(());
            assert_eq!((e, seen()), (DROPEFFECT_NONE, (None, None)));
            to.Drop(&one, MK_LBUTTON, spot(b.clone(), false), &mut any()).unwrap();
            until("is moved", &|| PathBuf::from(at("b")).join("one.txt").exists() && !PathBuf::from(at("one.txt")).exists());

            let mut e = any();
            to.DragEnter(&new, MK_LBUTTON, spot(b.clone(), true), &mut e).unwrap();
            assert_eq!((e, seen()), (DROPEFFECT_LINK, (None, Some(0))));
            pump(500);
            to.Drop(&new, MK_LBUTTON, spot(b.clone(), true), &mut any()).unwrap();
            until("is noted", &|| w.face.borrow().st.files.places.len() == 2);
            assert_eq!(store::load::<Prefs>(&file("files.json")).places(), [at("new"), at("b")]);
            assert!(PathBuf::from(at("new")).exists() && seen() == (None, None));

            // Keys that are held only for this thread.
            let press = |k: VIRTUAL_KEY, shift: bool| {
                let mut held = [0u8; 256];
                held[VK_CONTROL.0 as usize] = 0x80;
                held[VK_SHIFT.0 as usize] = if shift { 0x80 } else { 0 };
                SetKeyboardState(&held).unwrap();
                assert!(w.key(&MSG { hwnd: hwnd(w.h), message: WM_KEYDOWN, wParam: WPARAM(k.0 as usize), ..Default::default() }));
                SetKeyboardState(&[0; 256]).unwrap();
                pump(50);
                (w.tabs.borrow().len(), w.on.get())
            };
            let all = [press(VK_T, false), press(VK_TAB, false), press(VK_TAB, true), press(VK_W, false), press(VK_W, false), press(VK_T, true)];
            assert_eq!(all, [(3, 2), (3, 0), (3, 2), (2, 1), (1, 0), (2, 1)]);
            assert_eq!(w.here(), at("b"), "the tab that was closed last");
        }
        pump(300);
        for t in w.tabs.borrow().iter() {
            drop(t.folder.take());
        }
        WIN.take();
        let _ = unsafe { DestroyWindow(hwnd(w.h)) };
    }
    /// An old window must be found by a newer program.
    #[test]
    fn the_number_of_a_home_stays_the_same() {
        assert_eq!(number(r"C:\Users\A\Smooth"), number(r"c:\users\a\smooth"));
        assert_eq!(number("a"), 0xaf63_dc4c_8601_ec8du64 as isize);
    }
}
