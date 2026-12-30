//! The window for files on their way: one for all that was begun in a window for folders. It asks what has to be decided, and stays when the
//! folders are closed. Nothing of it exists as long as nothing takes long.
use crate::popup::Look;
use crate::state::{Act, JobAct, Load, State, What};
use crate::surface::{Cx, Place, Surface};
use crate::ui::Ctx;
use crate::uia::{self, Ask};
use crate::views::{carry as view, topic};
use crate::win;
use smooth_compose::parts::Lens;
use smooth_compose::{Backdrop, Bitmap, GlassStyle};
use smooth_core::carry::Pace;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::carry::{self as os, Job, Reply, Seen, Stage, Task};
use smooth_platform::image::Pixels;
use smooth_platform::util::{self, hwnd, id};
use smooth_platform::{apps, places};
use std::cell::{Cell, RefCell};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

const CLASS: PCWSTR = w!("SmoothJobs");
/// Around the glass, for its shadow.
const ROOM: f32 = 24.0;
/// What is done sooner is not worth a window.
const PATIENCE: Duration = Duration::from_millis(500);
/// How long one sees that it is done.
const DONE: Duration = Duration::from_millis(900);
const FAST: u32 = 60;
const SLOW: u32 = 250;

/// One operation, and what is remembered of it here.
struct Run {
    id: u32,
    job: Arc<Job>,
    since: Instant,
    last: Instant,
    pace: Pace,
    all: bool,
    over: Option<Instant>,
}
struct Face {
    h: isize,
    k: Look,
    st: State,
    lens: Lens,
    surface: Surface,
    on: Option<Place>,
    down: Option<(Place, JobAct)>,
    focus: Option<Place>,
    /// How large the glass is, and since when the window is larger than that.
    size: (f32, f32),
    shrink: Option<Instant>,
    /// What was said about it last: for the bar, and to those who cannot see it.
    title: String,
    said: String,
    _target: DesktopWindowTarget,
}
impl Drop for Face {
    fn drop(&mut self) {
        uia::forget(self.h);
        win::destroy(self.h);
    }
}
#[derive(Default)]
struct All {
    runs: Vec<Run>,
    next: u32,
    timer: usize,
    /// With what it is drawn, and the window for folders it belongs to. That one may be closed by now.
    look: Option<(Look, State)>,
    owner: isize,
}
type Pictures = (Sender<(String, Option<Pixels>)>, Receiver<(String, Option<Pixels>)>);
thread_local! {
    static ALL: RefCell<All> = RefCell::default();
    static FACE: RefCell<Option<Face>> = const { RefCell::new(None) };
    static LEAVING: Cell<bool> = const { Cell::new(false) };
    static PICTURES: Pictures = channel();
}

/// Do this. `st`: with the colours and the settings it is drawn with.
pub fn start(t: Task, k: Look, st: State, owner: isize) {
    if let Some(job) = os::begin(t, owner) {
        adopt(job, k, st, owner);
    }
}
/// Show what somebody else has begun.
pub fn adopt(job: Arc<Job>, k: Look, st: State, owner: isize) {
    let all = matches!(job.seen().stage, Stage::Asking(os::Question::Box(s)) if s.check.as_ref().is_some_and(|c| c.1));
    let now = Instant::now();
    ALL.with_borrow_mut(|a| {
        a.next += 1;
        a.runs.push(Run { id: a.next, job, since: now, last: now, pace: Pace::default(), all, over: None });
        (a.look, a.owner) = (Some((k, st)), owner);
    });
    every(FAST);
}
/// For trials: `copy|from|from|into`, or the same with `move`, or `erase|what|what`.
pub fn trial(line: &str) -> Option<Task> {
    let mut all: Vec<std::path::PathBuf> = line.split('|').skip(1).map(Into::into).collect();
    let how = line.split('|').next()?;
    if how == "erase" {
        return Some(Task::Erase(all.iter().filter_map(|p| os::thing(p)).collect()));
    }
    let into = all.pop()?;
    Some(Task::Carry { from: all, into, moving: how == "move", cut: None })
}
/// Look after them this often, or not at all.
fn every(time: u32) {
    ALL.with_borrow_mut(|a| unsafe {
        if a.timer != 0 {
            let _ = KillTimer(None, a.timer);
        }
        a.timer = if time > 0 { SetTimer(None, 0, time, Some(ticks)) } else { 0 };
    });
}
unsafe extern "system" fn ticks(_: HWND, _: u32, _: usize, _: u32) {
    // A panic cannot cross Windows: the program would end, and the copies with it.
    let _ = std::panic::catch_unwind(tick);
}
/// Everything is over, and what is drawn has to go.
pub fn forget() {
    every(0);
    FACE.take();
    ALL.with_borrow_mut(|a| a.look = None);
}

fn load(r: &Run, seen: Seen, k: Option<&Look>) -> Load {
    let tall = match (&seen.stage, k) {
        (Stage::Asking(os::Question::Box(s)), Some(k)) => {
            let sh = &k.gfx.shared;
            let high = |t: &str, size, weight, w| sh.measure(t, size, weight, Some(w)).1.ceil();
            (high(&s.title, 15.0, 600, view::TITLE), high(&s.text, 13.0, 400, view::TEXT), view::stacked(&s.buttons, |b| sh.measure(b, 13.0, 600, None).0))
        }
        _ => Default::default(),
    };
    let j = &r.job;
    let (first, from, into) = (j.first.clone(), j.from.clone(), j.into.clone());
    Load { id: r.id, kind: j.kind, count: j.count, first, from, into, seen, pace: r.pace.clone(), paused: j.paused(), stopping: j.stopping(), all: r.all, tall }
}
fn tick() {
    let now = Instant::now();
    let open = FACE.with_borrow(|f| f.is_some()) && !LEAVING.get();
    let mut busy = false;
    let shown: Vec<Load> = ALL.with_borrow_mut(|a| {
        let mut shown = vec![];
        let look = a.look.as_ref().map(|l| &l.0);
        a.runs.retain_mut(|r| {
            let mut seen = r.job.seen();
            let step = std::mem::replace(&mut r.last, now);
            if seen.stage == Stage::Working && !r.job.paused() {
                r.pace.step((now - step).as_secs_f64(), seen.bytes.0, seen.part);
                busy = true;
            }
            if seen.stage == Stage::Over {
                let since = *r.over.get_or_insert(now);
                if !open || r.job.stopping() || r.pace.way.is_empty() && seen.part == 0.0 || now - since > DONE {
                    return false;
                }
                (seen.part, seen.bytes.0, seen.items.0) = (1.0, seen.bytes.1, seen.items.1);
                busy = true;
            }
            if open || now - r.since > PATIENCE || matches!(seen.stage, Stage::Asking(_)) {
                shown.push(load(r, seen, look));
            } else {
                busy = true;
            }
            true
        });
        shown
    });
    let left = ALL.with_borrow(|a| a.runs.len());
    if !shown.is_empty() {
        LEAVING.set(false);
        if show(shown, now).is_err() {
            // The graphics card may have been taken away: once more, from the start.
            FACE.take();
        }
        busy |= FACE.with_borrow(|f| f.as_ref().is_some_and(|f| f.shrink.is_some()));
        every(if busy { FAST } else { SLOW });
    } else if left == 0 {
        leave();
    }
}
/// It fades out, then it is gone.
fn leave() {
    let time = FACE.with_borrow(|f| f.as_ref().map(|f| (f.h, f.k.motion.content_out(), f.surface.glass.pop_out(f.k.motion.content_out()).is_ok())));
    match time {
        Some((h, time, true)) if !LEAVING.replace(true) => {
            // The keyboard goes back to the folders at once.
            let owner = ALL.with_borrow(|a| a.owner);
            if unsafe { GetForegroundWindow() == hwnd(h) && IsWindowVisible(hwnd(owner)).as_bool() } {
                let _ = unsafe { SetForegroundWindow(hwnd(owner)) };
            }
            every(time.as_millis() as u32 + 40);
        }
        _ => {
            LEAVING.set(false);
            every(0);
            FACE.take();
        }
    }
}

fn hands_off() -> bool {
    std::env::var_os("SMOOTH_TEST").is_some()
}
fn asking(l: &Load) -> bool {
    matches!(l.seen.stage, Stage::Asking(_))
}
/// Put these into the window, which is opened if there is none.
fn show(all: Vec<Load>, now: Instant) -> Result<()> {
    let ask = all.iter().find(|l| asking(l)).map(|l| format!("{}. {}", view::title(l), view::sub(l)));
    let first = &all[0];
    let title = if asking(first) || first.seen.part == 0.0 { view::title(first) } else { format!("{}% · {}", (first.seen.part * 100.0) as i32, view::title(first)) };
    let new = FACE.with_borrow(|f| f.is_none());
    let mut all = Some(all);
    if new {
        let Some((k, st, owner)) = ALL.with_borrow_mut(|a| a.look.as_ref().map(|(k, st)| (k.clone(), fresh(st), a.owner))) else { return Ok(()) };
        let f = Face::new(k, State { jobs: all.take().unwrap_or_default(), ..st }, owner)?;
        FACE.set(Some(f));
    }
    let h = FACE.with_borrow_mut(|f| -> Result<isize> {
        let Some(f) = f.as_mut() else { return Ok(0) };
        PICTURES.with(|(_, rx)| {
            let new: Vec<_> = rx.try_iter().map(|(k, p)| (k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)))).collect();
            f.st.icons.borrow_mut().extend(new);
        });
        if let Some(all) = all {
            f.update(all, now)?;
        }
        f.pictures();
        if f.title != title {
            let _ = unsafe { SetWindowTextW(hwnd(f.h), &HSTRING::from(&title)) };
            f.title.clone_from(&title);
            f.publish();
        }
        Ok(f.h)
    })?;
    // From here on Windows may ask the window something.
    if new {
        unsafe {
            let _ = SetWindowPos(hwnd(h), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
    let ask = ask.unwrap_or_default();
    let news = FACE.with_borrow_mut(|f| f.as_mut().is_some_and(|f| std::mem::replace(&mut f.said, ask.clone()) != ask));
    if news && !ask.is_empty() {
        if !hands_off() {
            // If another program is in front, the button in the bar blinks instead.
            let _ = unsafe { SetForegroundWindow(hwnd(h)) };
        }
        uia::say(h, &ask);
    }
    Ok(())
}
/// The same settings and colours, without anything in it.
fn fresh(st: &State) -> State {
    let mut new = State::new(st.cfg.clone(), st.look);
    (new.pal, new.accent) = (st.pal, st.accent);
    new
}
/// The state that the window for folders lends.
pub fn lend(st: &State) -> State {
    fresh(st)
}

impl Face {
    fn new(k: Look, st: State, owner: isize) -> Result<Face> {
        let s = k.scale;
        let size = view::size(&st);
        let room = (ROOM * s).round() as i32;
        let (pw, ph) = ((size.0 * s).round() as i32 + 2 * room, (size.1 * s).round() as i32 + 2 * room);
        let mut o = RECT::default();
        if unsafe { IsWindowVisible(hwnd(owner)) }.as_bool() {
            let _ = unsafe { GetWindowRect(hwnd(owner), &mut o) };
        } else {
            // On behalf of the desktop: on the screen where the pointer is.
            let (x, y) = util::cursor();
            let on = util::monitor_at(x, y);
            if let Some(m) = util::monitors().iter().find(|m| m.id == on) {
                o = RECT { left: m.x, top: m.y, right: m.x + m.w, bottom: m.y + m.h };
            }
        }
        let m = util::monitor_at((o.left + o.right) / 2, (o.top + o.bottom) / 2);
        let free = places::free(m).or_else(|| util::monitors().iter().find(|a| a.id == m).map(|m| [m.x, m.y, m.w, m.h])).unwrap_or([0, 0, 1280, 720]);
        // In the middle of the folders, a little higher.
        let x = ((o.left + o.right - pw) / 2).min(free[0] + free[2] - pw).max(free[0]);
        let y = (o.top + (o.bottom - o.top - ph) * 2 / 5).min(free[1] + free[3] - ph).max(free[1]);
        let h = unsafe {
            let hi = GetModuleHandleW(None)?;
            // Twice is no harm.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW, CLASS, &HSTRING::from(tr("Folders")), WS_POPUP | WS_MINIMIZEBOX, x, y, pw, ph, None, None, Some(hi.into()), None)?
        };
        places::dress(id(h));
        let make = || -> Result<_> {
            let on = BOOL(1);
            unsafe {
                DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4)?;
                let _ = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, 4);
            }
            let c = &k.gfx.compositor;
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, true)? };
            let root = c.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            let b = if k.solid || !util::win11() { Backdrop::Solid } else { Backdrop::Live };
            let (style, lens) = (GlassStyle::new(&k.gfx, b, s, (if k.pal.dark { 0.6 } else { 0.4 }, 1.0), (0.0, 1.0))?, Lens::new(&k.gfx)?);
            let cx = Cx { gfx: &k.gfx, st: &st, motion: k.motion, ctx: context(size), scale: s, lens: &lens };
            let surface = Surface::new(&cx, &style, (pw as f32, ph as f32), &What::Jobs, place(size), (0.5, 0.5))?;
            root.Children()?.InsertAtTop(&surface.glass.root)?;
            surface.glass.pop_in((pw as f32 / 2.0, ph as f32 / 2.0), k.motion.popover())?;
            Ok((target, lens, surface))
        };
        match make() {
            Ok((target, lens, surface)) => {
                Ok(Face { h: id(h), k, st, lens, surface, on: None, down: None, focus: None, size, shrink: None, title: String::new(), said: String::new(), _target: target })
            }
            Err(e) => {
                win::destroy(id(h));
                Err(e)
            }
        }
    }
    fn with<R>(&mut self, f: impl FnOnce(&Cx, &mut Surface) -> R) -> R {
        let cx = Cx { gfx: &self.k.gfx, st: &self.st, motion: self.k.motion, ctx: context(self.size), scale: self.k.scale, lens: &self.lens };
        f(&cx, &mut self.surface)
    }
    /// The window as large as this glass and its shadow.
    fn fit(&mut self, (w, h): (f32, f32)) -> Result<()> {
        let (s, room) = (self.k.scale, 2 * (ROOM * self.k.scale).round() as i32);
        let (w, h) = ((w * s).round() as i32 + room, (h * s).round() as i32 + room);
        self.surface.glass.resize_overlay(w as f32, h as f32)?;
        unsafe { SetWindowPos(hwnd(self.h), None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) }
    }
    fn update(&mut self, all: Vec<Load>, now: Instant) -> Result<()> {
        self.st.jobs = all;
        let size = view::size(&self.st);
        if size != self.size {
            // Room to grow into, now; what is too much goes when the glass has shrunk.
            let was = std::mem::replace(&mut self.size, size);
            self.fit((size.0, size.1.max(was.1)))?;
            self.shrink = (was.1 > size.1).then(|| now + Duration::from_millis(500));
        } else if self.shrink.is_some_and(|t| now >= t) {
            self.shrink = None;
            self.fit(size)?;
        }
        let spring = self.k.motion.follow();
        let before = self.surface.page.order().len();
        self.with(|cx, s| s.update(cx, &What::Jobs, place(size), topic::VIEW, spring))?;
        self.surface.tick(now);
        if self.surface.page.order().len() != before {
            // Other buttons.
            (self.focus, self.down) = (None, None);
            self.stand_on(None);
        }
        self.point(None, true);
        Ok(())
    }
    /// What the files look like is found out elsewhere.
    fn pictures(&mut self) {
        let new: Vec<_> = self.st.wanted.take().into_iter().collect();
        let px = (56.0 * self.k.scale).round() as i32;
        self.st.icons.borrow_mut().extend(new.iter().map(|k| (k.clone(), None)));
        for p in new {
            let tx = PICTURES.with(|c| c.0.clone());
            util::thread("pictures", move || {
                let pic = apps::preview(&p, px);
                let _ = tx.send((p, pic));
            });
        }
    }
    fn act(&self, p: Place) -> Option<(u32, JobAct)> {
        match self.surface.page.spot(p)?.act {
            Act::Jobs(i, a) => Some((i, a)),
            _ => None,
        }
    }
    /// The pointer is there, in pixels of the window; `None`: where it was.
    fn point(&mut self, at: Option<POINT>, again: bool) {
        let p = at.unwrap_or_else(|| {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            let inside = unsafe { WindowFromPoint(p) } == hwnd(self.h);
            let _ = unsafe { ScreenToClient(hwnd(self.h), &mut p) };
            if inside {
                p
            } else {
                POINT { x: -1, y: -1 }
            }
        });
        let (x, y) = (p.x as f32 / self.k.scale - ROOM, p.y as f32 / self.k.scale - ROOM);
        let on = self.surface.page.hit(x, y);
        if on != self.on || again && on.is_some() {
            self.on = on;
            let _ = self.with(|cx, s| s.page.hover(cx, on));
        }
        if on.is_some() {
            self.surface.page.shine(self.k.scale, x, y);
        }
    }
    /// The keyboard is there now.
    fn stand_on(&mut self, p: Option<Place>) {
        self.focus = p;
        let _ = self.with(|cx, s| s.page.focus(cx, &What::Jobs, p));
        self.publish();
    }
    fn publish(&self) {
        let page = &self.surface.page;
        let all = page.order().into_iter().filter_map(|p| page.place(p).map(|r| (p, r.offset(ROOM, ROOM)))).collect();
        uia::publish_window(self.h, &self.st, page, self.k.scale, &[(&self.title, all)], self.focus);
    }
    fn press(&mut self, down: bool) -> Option<(u32, JobAct)> {
        if down {
            self.down = self.on.and_then(|p| Some((p, self.act(p)?.1)));
            if let Some((p, _)) = self.down {
                let _ = self.with(|cx, s| s.page.press(cx, p, Some((0.0, 0.0))));
            }
            return None;
        }
        let (p, a) = self.down.take()?;
        let _ = self.with(|cx, s| s.page.press(cx, p, None));
        self.on.and_then(|p| self.act(p)).filter(|n| n.1 == a)
    }
    /// What Enter means when nothing has the keyboard, and Escape: the answers to the first question.
    fn usual(&self, yes: bool) -> Option<(u32, JobAct)> {
        use smooth_core::carry::Answer;
        let l = self.st.jobs.iter().find(|l| asking(l))?;
        if let Stage::Asking(os::Question::Box(s)) = &l.seen.stage {
            return Some((l.id, if yes { JobAct::Press(s.usual) } else { JobAct::Stop }));
        }
        if let (Stage::Asking(os::Question::Over(_)), true) = (&l.seen.stage, yes) {
            // Whoever has just saved with Enter may press it twice: nothing is lost by it.
            return Some((l.id, JobAct::Clash(Answer::Both)));
        }
        let clash = matches!(l.seen.stage, Stage::Asking(os::Question::Clash(..)));
        Some((
            l.id,
            match (yes, clash) {
                (true, true) => JobAct::Clash(Answer::Replace),
                (true, false) => JobAct::Yes,
                (false, true) => JobAct::Stop,
                (false, false) => JobAct::No,
            },
        ))
    }
    fn key(&mut self, k: VIRTUAL_KEY) -> Option<(u32, JobAct)> {
        let all = self.surface.page.order();
        let at = self.focus.and_then(|p| all.iter().position(|q| *q == p));
        let n = all.len();
        let back = k == VK_LEFT || k == VK_UP || k == VK_TAB && win::held(VK_SHIFT);
        match k {
            VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if n > 0 => {
                let to = match at {
                    Some(i) => (i + if back { n - 1 } else { 1 }) % n,
                    None => {
                        if back {
                            n - 1
                        } else {
                            0
                        }
                    }
                };
                self.stand_on(Some(all[to]));
                None
            }
            VK_RETURN | VK_SPACE => match self.focus {
                Some(p) => self.act(p),
                None => self.usual(true).filter(|_| k == VK_RETURN),
            },
            VK_ESCAPE => self.usual(false),
            _ => None,
        }
    }
}
fn context((w, h): (f32, f32)) -> Ctx {
    Ctx { apps: 0, monitor: 0, w, h }
}
fn place((w, h): (f32, f32)) -> Rect {
    rect(ROOM, ROOM, w, h)
}

fn act(what: Option<(u32, JobAct)>) {
    let Some((n, a)) = what else { return };
    ALL.with_borrow_mut(|all| {
        let Some(r) = all.runs.iter_mut().find(|r| r.id == n) else { return };
        match a {
            JobAct::Pause => r.job.pause(!r.job.paused()),
            JobAct::Stop => r.job.stop(),
            JobAct::Yes => r.job.answer(Reply::Yes),
            JobAct::No => r.job.answer(Reply::No),
            JobAct::Clash(c) => r.job.answer(Reply::Clash(c, std::mem::take(&mut r.all))),
            JobAct::All => r.all = !r.all,
            JobAct::Press(i) => r.job.answer(Reply::Press(i, r.all)),
        }
    });
    every(FAST);
}
/// Asked for by a screen reader. Whether it was about this window.
pub fn wanted(h: isize, id: usize, what: &Ask) -> bool {
    let p = uia::place(id);
    let done = FACE.with_borrow_mut(|f| {
        let f = f.as_mut().filter(|f| f.h == h)?;
        if *what == Ask::Focus {
            f.stand_on(Some(p));
            return Some(None);
        }
        Some(f.act(p))
    });
    let ours = done.is_some();
    act(done.flatten());
    ours
}

fn hear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
    let at = || POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
    let face = |f: &mut dyn FnMut(&mut Face) -> Option<(u32, JobAct)>| act(FACE.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.as_mut().and_then(f))));
    match m {
        WM_NCHITTEST => {
            let mut p = at();
            let _ = unsafe { ScreenToClient(h, &mut p) };
            let on = FACE.with(|c| {
                let c = c.try_borrow().ok()?;
                let f = c.as_ref()?;
                let (x, y) = (p.x as f32 / f.k.scale - ROOM, p.y as f32 / f.k.scale - ROOM);
                let inside = rect(0.0, 0.0, f.size.0, f.size.1).contains(x, y);
                Some(if f.surface.page.hit(x, y).is_some() {
                    HTCLIENT
                } else if inside {
                    HTCAPTION
                } else {
                    0
                })
            });
            return Some(match on {
                // The shadow is not there.
                Some(0) | None => HTTRANSPARENT as isize,
                Some(n) => n as isize,
            });
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            face(&mut |f| {
                f.point(Some(at()), false);
                None
            });
        }
        // WM_MOUSELEAVE
        0x02A3 => face(&mut |f| {
            f.point(Some(POINT { x: -1, y: -1 }), false);
            None
        }),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(h) };
            face(&mut |f| {
                f.point(Some(at()), false);
                f.press(true)
            });
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            face(&mut |f| {
                f.point(Some(at()), false);
                f.press(false)
            });
        }
        WM_KEYDOWN if l.0 >> 30 & 1 == 0 || w.0 as u16 == VK_TAB.0 => face(&mut |f| f.key(VIRTUAL_KEY(w.0 as u16))),
        WM_GETOBJECT => return uia::answer(h, w, l).map(|r| r.0),
        // What is not a question goes on without being seen.
        WM_CLOSE => {
            let asks = FACE.with(|c| c.try_borrow().ok().and_then(|c| c.as_ref().map(|f| f.usual(false))));
            match asks.flatten() {
                Some(a) => act(Some(a)),
                None => drop(unsafe { ShowWindow(h, SW_MINIMIZE) }),
            }
        }
        WM_PAINT => drop(unsafe { ValidateRect(Some(h), None) }),
        WM_ERASEBKGND => return Some(1),
        _ => return None,
    }
    Some(0)
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let r = std::panic::catch_unwind(|| hear(h, m, w, l));
    r.ok().flatten().map_or_else(|| unsafe { DefWindowProcW(h, m, w, l) }, LRESULT)
}
