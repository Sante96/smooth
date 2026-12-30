//! A menu of glass, in windows of its own: glass blurs what lies behind its window, never what is drawn in the same one. `ask` returns
//! when something was chosen, like a menu of Windows.
use crate::ui::{g, Ui};
use crate::win;
use smooth_compose::painter::Shared;
use smooth_compose::parts::Frame;
use smooth_compose::{Align, Backdrop, Bitmap, Gfx, Glass, GlassStyle, Layer, Painter, Shape};
use smooth_core::color::Palette;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::places;
use smooth_platform::util::{self, hwnd, id};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::ContainerVisual;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows_numerics::Vector3;

#[derive(Clone, Default)]
pub struct Item {
    pub id: usize,
    pub glyph: Option<char>,
    /// Instead of the sign.
    pub pic: Option<Rc<Bitmap>>,
    pub label: String,
    /// The key that chooses it.
    pub letter: Option<char>,
    pub off: bool,
    /// It destroys something.
    pub bad: bool,
    /// What a double click does.
    pub main: bool,
    /// There is another menu behind it.
    pub sub: bool,
}
#[derive(Clone, Default)]
pub struct Page {
    /// Side by side at the top.
    pub tools: Vec<Item>,
    /// `None` is a gap.
    pub lines: Vec<Option<Item>>,
}
/// What it is drawn with.
#[derive(Clone)]
pub struct Look {
    pub gfx: Rc<Gfx>,
    pub pal: Palette,
    pub motion: Motion,
    pub scale: f32,
    /// Without glass.
    pub solid: bool,
}

const LINE: f32 = 30.0;
const SPACE: f32 = 9.0;
const TOOL: f32 = 50.0;
const EDGE: f32 = 5.0;
const ROUND: f32 = 12.0;
/// Around the glass, for its shadow.
const ROOM: f32 = 24.0;
const CLASS: PCWSTR = w!("SmoothMenu");
/// The pointer has rested on a line for a while.
const REST: usize = 1;
/// It has faded out.
const GONE: usize = 2;

/// Where everything is.
struct Plan {
    w: f32,
    h: f32,
    items: Vec<(Item, Rect)>,
    /// How many of them are tools.
    tools: usize,
    gaps: Vec<Rect>,
}
impl Plan {
    fn new(sh: &Shared, page: Page) -> Plan {
        let wide = |i: &Item, size, weight| sh.measure(&i.label, size, weight, None).0.ceil();
        let lines = page.lines.iter().flatten().map(|i| wide(i, 13.0, if i.main { 600 } else { 400 }) + if i.sub { 66.0 } else { 52.0 });
        let one = page.tools.iter().map(|i| wide(i, 10.5, 400) + 12.0).fold(46.0, f32::max);
        let n = page.tools.len();
        let inner = lines.fold(130.0, f32::max).min(360.0).max(one * n as f32);
        let mut y = EDGE;
        let mut items: Vec<_> = page.tools.into_iter().enumerate().map(|(k, i)| (i, rect(EDGE + inner / n as f32 * k as f32, y, inner / n as f32, TOOL))).collect();
        let mut gaps = vec![];
        let mut gap = |y: &mut f32| {
            gaps.push(rect(EDGE + 8.0, *y + (SPACE / 2.0).floor(), inner - 16.0, 1.0));
            *y += SPACE;
        };
        if n > 0 {
            y += TOOL;
            if !page.lines.is_empty() {
                gap(&mut y);
            }
        }
        for l in page.lines {
            match l {
                Some(i) => {
                    items.push((i, rect(EDGE, y, inner, LINE)));
                    y += LINE;
                }
                None => gap(&mut y),
            }
        }
        Plan { w: inner + 2.0 * EDGE, h: y + EDGE, items, tools: n, gaps }
    }
    fn at(&self, x: f32, y: f32) -> Option<usize> {
        self.items.iter().position(|(i, r)| !i.off && r.contains(x, y))
    }
    /// The next one with a key, from this one.
    fn walk(&self, from: Option<usize>, down: bool) -> Option<usize> {
        let n = self.items.len();
        // Up and down pass by the tools as one line.
        let next = |i: usize| if down { (i + 1) % n } else { (i + n - 1) % n };
        let mut i = from.map_or(if down { 0 } else { n.checked_sub(1)? }, next);
        for _ in 0..n {
            let beside = from.is_some_and(|f| f < self.tools && i < self.tools);
            if !self.items[i].0.off && !beside {
                return Some(i);
            }
            i = next(i);
        }
        from
    }
    fn beside(&self, from: usize, right: bool) -> Option<usize> {
        let mut all: Vec<usize> = if right { (from + 1..self.tools).collect() } else { (0..from.min(self.tools)).rev().collect() };
        all.retain(|i| !self.items[*i].0.off);
        all.first().copied()
    }
    fn draw(&self, p: &Painter, pal: &Palette) {
        for r in &self.gaps {
            p.fill(*r, 0.0, pal.line);
        }
        for (n, (i, r)) in self.items.iter().enumerate() {
            let dim = if i.off { 0.38 } else { 1.0 };
            let col = |c: smooth_core::color::Color| c.alpha(c.a * dim);
            let text = col(if i.bad { pal.bad } else { pal.text });
            let sign = col(if i.bad { pal.bad } else { pal.accent });
            if n < self.tools {
                if let Some(c) = i.glyph {
                    p.icon(c, rect(r.x, r.y + 7.0, r.w, 20.0), 16.0, sign);
                }
                p.text(&i.label, rect(r.x, r.y + 29.0, r.w, 15.0), Ui::style(10.5, 400, if i.bad { text } else { col(pal.dim) }, Align::Center));
                continue;
            }
            let a = rect(r.x + 8.0, r.cy() - 8.0, 16.0, 16.0);
            match (&i.pic, i.glyph) {
                (Some(b), _) => p.image_fit(b, a, dim),
                (None, Some(c)) => p.icon(c, a, 14.0, sign),
                _ => {}
            }
            let end = if i.sub { 26.0 } else { 10.0 };
            p.text(&i.label, rect(r.x + 34.0, r.y, r.w - 34.0 - end, r.h), Ui::style(13.0, if i.main { 600 } else { 400 }, text, Align::Left));
            if i.sub {
                p.icon(g::RIGHT, rect(r.right() - 22.0, r.y, 14.0, r.h), 9.0, col(pal.dim));
            }
        }
    }
}

/// For pictures of a menu: its size, and what paints it.
pub fn picture(sh: &Shared, page: Page) -> ((f32, f32), impl Fn(&Painter, &Palette)) {
    let plan = Plan::new(sh, page);
    ((plan.w, plan.h), move |p: &Painter, pal: &Palette| plan.draw(p, pal))
}

/// Where a menu of this size goes, in pixels: below `by`, or beside it; on the other side if there is no room. All of it lies in `free`.
fn put(by: [i32; 4], (w, h): (i32, i32), free: [i32; 4], beside: bool, gap: i32) -> (i32, i32) {
    let [l, t, r, b] = by;
    let (x, y) = if beside {
        (if r + gap + w <= free[2] { r + gap } else { l - gap - w }, t)
    } else {
        (if l + w <= free[2] { l } else { r - w }, if b + gap + h <= free[3] || t - gap - h < free[1] { b + gap } else { t - gap - h })
    };
    (x.min(free[2] - w).max(free[0]), y.min(free[3] - h).max(free[1]))
}

struct Level {
    h: isize,
    plan: Plan,
    /// Without the room around it, on the screen.
    at: [i32; 4],
    scale: f32,
    hot: Cell<Option<usize>>,
    /// What was opened from here.
    open: Cell<Option<usize>>,
    /// How far it is scrolled.
    y: Cell<f32>,
    roll: ContainerVisual,
    mark: Frame,
    glass: Glass,
    _text: Layer,
    _target: DesktopWindowTarget,
}
impl Drop for Level {
    fn drop(&mut self) {
        win::destroy(self.h);
    }
}
thread_local! {
    /// Fading out.
    static LEAVING: RefCell<Vec<Level>> = const { RefCell::new(vec![]) };
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => LRESULT(0),
        WM_TIMER if w.0 == GONE => {
            let gone = LEAVING.with_borrow_mut(|v| v.iter().position(|x| x.h == id(h)).map(|i| v.remove(i)));
            drop(gone);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

impl Level {
    fn new(k: &Look, owner: isize, page: Page, by: [i32; 4], beside: bool) -> Result<Level> {
        let s = k.scale;
        let plan = Plan::new(&k.gfx.shared, page);
        let m = util::monitor_at(by[0], by[1]);
        let free = places::free(m).or_else(|| util::monitors().iter().find(|a| a.id == m).map(|m| [m.x, m.y, m.w, m.h])).unwrap_or([0, 0, 1280, 720]);
        let free = [free[0] + 6, free[1] + 6, free[0] + free[2] - 6, free[1] + free[3] - 6];
        let size = ((plan.w * s).round() as i32, ((plan.h * s).round() as i32).min(free[3] - free[1]));
        let (x, y) = put(by, size, free, beside, if beside { (2.0 * s) as i32 } else { (6.0 * s) as i32 });
        let room = (ROOM * s).round() as i32;
        let (pw, ph) = (size.0 + 2 * room, size.1 + 2 * room);
        let h = unsafe {
            let hi = GetModuleHandleW(None)?;
            // Twice is no harm.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            CreateWindowExW(style, CLASS, &HSTRING::from(smooth_core::i18n::tr("Menu")), WS_POPUP, x - room, y - room, pw, ph, Some(hwnd(owner)), None, Some(hi.into()), None)?
        };
        let make = || -> Result<_> {
            let on = BOOL(1);
            unsafe { DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4)? };
            let c = &k.gfx.compositor;
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, true)? };
            let root = c.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            let glass = Glass::new(&k.gfx, (pw as f32, ph as f32))?;
            let b = if k.solid || !util::win11() { Backdrop::Solid } else { Backdrop::Live };
            glass.style(&GlassStyle::new(&k.gfx, b, s, (if k.pal.dark { 0.45 } else { 0.3 }, 1.0), (0.0, 1.0))?, &k.pal, Duration::ZERO)?;
            root.Children()?.InsertAtTop(&glass.root)?;
            glass.move_to(Shape { rect: rect(room as f32, room as f32, size.0 as f32, size.1 as f32), radius: ROUND * s }, None)?;
            let roll = c.CreateContainerVisual()?;
            roll.SetOffset(Vector3 { X: room as f32, Y: room as f32, Z: 0.0 })?;
            glass.content.Children()?.InsertAtTop(&roll)?;
            let mark = Frame::soft(&k.gfx, (plan.w * s, plan.h * s), k.pal.accent.alpha(0.2))?;
            roll.Children()?.InsertAtTop(&mark.visual)?;
            let text = k.gfx.layer()?;
            text.paint(plan.w, plan.h, s, |p| plan.draw(p, &k.pal))?;
            roll.Children()?.InsertAtTop(&text.visual)?;
            // Out of the corner it belongs to.
            let from = (if x + size.0 / 2 < by[0] { room + size.0 } else { room }, if y + size.1 / 2 < by[1] { room + size.1 } else { room });
            glass.pop_in((from.0 as f32, from.1 as f32), k.motion.popover())?;
            Ok((target, glass, roll, mark, text))
        };
        match make() {
            Ok((target, glass, roll, mark, text)) => {
                win::visible(id(h), true);
                let at = [x, y, x + size.0, y + size.1];
                Ok(Level { h: id(h), plan, at, scale: s, hot: Cell::new(None), open: Cell::new(None), y: Cell::new(0.0), roll, mark, glass, _text: text, _target: target })
            }
            Err(e) => {
                win::destroy(id(h));
                Err(e)
            }
        }
    }
    fn local(&self, p: POINT) -> Option<(f32, f32)> {
        let [l, t, r, b] = self.at;
        let inside = p.x >= l && p.x < r && p.y >= t && p.y < b;
        inside.then(|| ((p.x - l) as f32 / self.scale, (p.y - t) as f32 / self.scale + self.y.get()))
    }
    fn light(&self, k: &Look, n: Option<usize>) {
        self.hot.set(n);
        let s = self.scale;
        let _ = match n.or(self.open.get()) {
            Some(n) => {
                let r = self.plan.items[n].1;
                self.mark.go(rect(r.x * s, r.y * s, r.w * s, r.h * s), 8.0 * s, k.motion.feedback(), k.motion.content_in().mul_f32(0.6))
            }
            None => self.mark.hide(k.motion.content_out()),
        };
    }
    fn shine(&self, (x, y): (f32, f32)) {
        let _ = self.mark.shine(x * self.scale, y * self.scale, 150.0 * self.scale);
    }
    fn scroll(&self, to: f32) {
        let most = (self.plan.h - (self.at[3] - self.at[1]) as f32 / self.scale).max(0.0);
        self.y.set(to.clamp(0.0, most));
        let room = (ROOM * self.scale).round();
        let _ = self.roll.SetOffset(Vector3 { X: room, Y: room - (self.y.get() * self.scale).round(), Z: 0.0 });
    }
    /// With the keys: light it, and bring it into sight.
    fn step(&self, k: &Look, n: Option<usize>) {
        self.light(k, n);
        let Some(r) = n.map(|n| self.plan.items[n].1) else { return };
        let (y, h) = (self.y.get(), (self.at[3] - self.at[1]) as f32 / self.scale);
        self.scroll(if r.y - EDGE < y {
            r.y - EDGE
        } else if r.bottom() + EDGE > y + h {
            r.bottom() + EDGE - h
        } else {
            y
        });
        self.shine((r.cx(), r.cy()));
    }
    /// Where this line is on the screen.
    fn line(&self, n: usize) -> [i32; 4] {
        let r = self.plan.items[n].1;
        let y = |v: f32| self.at[1] + ((v - self.y.get()) * self.scale) as i32;
        [self.at[0], y(r.y - EDGE), self.at[2], y(r.bottom())]
    }
    fn leave(self, k: &Look) {
        let time = k.motion.content_out();
        let _ = self.glass.pop_out(time);
        unsafe { SetTimer(Some(hwnd(self.h)), GONE, time.as_millis() as u32 + 40, None) };
        LEAVING.with_borrow_mut(|v| v.push(self));
    }
}

thread_local! {
    static THREAD: Cell<u32> = const { Cell::new(0) };
    static LOST: Cell<bool> = const { Cell::new(false) };
}
/// Close the menu that is open.
pub fn dismiss() {
    LOST.set(true);
    let _ = unsafe { PostThreadMessageW(THREAD.get(), WM_NULL, WPARAM(0), LPARAM(0)) };
}
/// Those that are fading out, at once.
pub fn forget() {
    drop(LEAVING.take());
}
/// Another program has come to the front.
unsafe extern "system" fn fore(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    dismiss();
}

struct Open<'a> {
    k: &'a Look,
    owner: isize,
    all: Vec<Level>,
    more: &'a mut dyn FnMut(usize) -> Page,
}
impl Open<'_> {
    /// Close all but the first `n`.
    fn cut(&mut self, n: usize) {
        while self.all.len() > n {
            if let Some(l) = self.all.pop() {
                l.leave(self.k);
            }
        }
        if let Some(l) = self.all.last() {
            l.open.set(None);
        }
    }
    /// Open what is behind the lit line of this level, or nothing.
    fn enter(&mut self, n: usize) -> bool {
        let Some(i) = self.all[n].hot.get() else { return false };
        if self.all[n].open.get() == Some(i) {
            return true;
        }
        self.cut(n + 1);
        let item = &self.all[n].plan.items[i].0;
        if !item.sub {
            return false;
        }
        let page = (self.more)(item.id);
        if page.lines.is_empty() {
            return false;
        }
        let Ok(l) = Level::new(self.k, self.owner, page, self.all[n].line(i), true) else { return false };
        self.all[n].open.set(Some(i));
        self.all.push(l);
        true
    }
    fn at(&self, p: POINT) -> Option<(usize, (f32, f32))> {
        self.all.iter().enumerate().rev().find_map(|(n, l)| l.local(p).map(|a| (n, a)))
    }
    /// The pointer is there. The level, and the line it is on.
    fn point(&mut self, p: POINT) -> Option<(usize, Option<usize>)> {
        let on = self.at(p);
        let first = hwnd(self.all[0].h);
        for (n, l) in self.all.iter().enumerate() {
            let hot = on.filter(|o| o.0 == n).and_then(|(_, (x, y))| l.plan.at(x, y));
            if l.hot.get() != hot {
                l.light(self.k, hot);
                // On the way to the next menu one passes over other lines.
                unsafe { SetTimer(Some(first), REST, 180, None) };
            }
        }
        let (n, at) = on?;
        self.all[n].shine(at);
        Some((n, self.all[n].hot.get()))
    }
    fn key(&mut self, k: VIRTUAL_KEY) -> Option<Option<usize>> {
        let n = self.all.len() - 1;
        let (l, hot) = (&self.all[n], self.all[n].hot.get());
        match k {
            VK_UP | VK_DOWN => l.step(self.k, l.plan.walk(hot, k == VK_DOWN)),
            VK_HOME | VK_END => l.step(self.k, l.plan.walk(None, k == VK_HOME)),
            VK_LEFT | VK_RIGHT if hot.is_some_and(|h| h < l.plan.tools) => {
                if let Some(to) = hot.and_then(|h| l.plan.beside(h, k == VK_RIGHT)) {
                    l.step(self.k, Some(to));
                }
            }
            VK_LEFT | VK_ESCAPE if n > 0 => {
                let was = self.all[n - 1].open.get();
                self.cut(n);
                self.all[n - 1].light(self.k, was);
            }
            VK_ESCAPE | VK_MENU | VK_F10 | VK_LWIN | VK_RWIN => return Some(None),
            VK_RIGHT => self.inside(n),
            VK_RETURN | VK_SPACE => return self.take(n),
            _ => {}
        }
        None
    }
    fn inside(&mut self, n: usize) {
        if self.enter(n) {
            if let Some(l) = self.all.get(n + 1) {
                l.step(self.k, l.plan.walk(None, true));
            }
        }
    }
    /// What is lit is chosen: all is over, unless there is more behind it.
    fn take(&mut self, n: usize) -> Option<Option<usize>> {
        let i = self.all[n].hot.get()?;
        let item = &self.all[n].plan.items[i].0;
        if item.sub {
            self.inside(n);
            return None;
        }
        Some(Some(item.id))
    }
    fn letter(&mut self, c: char) -> Option<Option<usize>> {
        let n = self.all.len() - 1;
        let l = &self.all[n];
        let c = c.to_lowercase().next()?;
        let is = |i: &Item| !i.off && i.letter.or_else(|| i.label.chars().next().and_then(|c| c.to_lowercase().next())) == Some(c);
        let some: Vec<usize> = (0..l.plan.items.len()).filter(|i| is(&l.plan.items[*i].0)).collect();
        // One of several: the next one.
        let to = some.iter().copied().find(|i| l.hot.get().is_none_or(|h| *i > h)).or(some.first().copied())?;
        l.step(self.k, Some(to));
        if some.len() == 1 {
            return self.take(n);
        }
        None
    }
}

/// Show a menu below `by` (left, top, right, bottom on the screen), and wait. `more` says what is behind a line.
pub fn ask(k: &Look, owner: isize, by: [i32; 4], page: Page, more: &mut dyn FnMut(usize) -> Page) -> Option<usize> {
    if page.lines.is_empty() && page.tools.is_empty() {
        return None;
    }
    let first = Level::new(k, owner, page, by, false).ok()?;
    let h = hwnd(first.h);
    let mut o = Open { k, owner, all: vec![first], more };
    let hook = unsafe {
        SetCapture(h);
        THREAD.set(GetCurrentThreadId());
        LOST.set(false);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        // In trials others come to the front all the time.
        std::env::var_os("SMOOTH_TEST").is_none().then(|| SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(fore), 0, 0, flags))
    };
    let (mut m, mut again) = (MSG::default(), None);
    let done = loop {
        if unsafe { GetMessageW(&mut m, None, 0, 0) }.0 <= 0 {
            // For the loop around this one.
            unsafe { PostQuitMessage(m.wParam.0 as i32) };
            break None;
        }
        if LOST.get() || unsafe { GetCapture() } != h || !unsafe { IsWindow(Some(hwnd(owner))) }.as_bool() {
            break None;
        }
        let end = match m.message {
            WM_MOUSEWHEEL => {
                let p = POINT { x: m.lParam.0 as i16 as i32, y: (m.lParam.0 >> 16) as i16 as i32 };
                if let Some((n, _)) = o.at(p) {
                    let l = &o.all[n];
                    l.scroll(l.y.get() - (m.wParam.0 >> 16) as i16 as f32 / 120.0 * LINE * 3.0);
                    o.point(p);
                }
                None
            }
            WM_MOUSEFIRST..=WM_MOUSELAST => {
                let mut p = POINT { x: m.lParam.0 as i16 as i32, y: (m.lParam.0 >> 16) as i16 as i32 };
                let _ = unsafe { ClientToScreen(m.hwnd, &mut p) };
                let on = o.point(p);
                match (m.message, on) {
                    (WM_LBUTTONUP | WM_RBUTTONUP, Some((n, Some(_)))) => {
                        let sub = o.all[n].hot.get().is_some_and(|i| o.all[n].plan.items[i].0.sub);
                        if sub {
                            o.enter(n);
                            None
                        } else {
                            o.take(n)
                        }
                    }
                    (WM_LBUTTONDOWN | WM_MBUTTONDOWN, None) => Some(None),
                    (WM_RBUTTONDOWN, None) => {
                        // Whoever asks for another menu gets it at once.
                        again = Some(p);
                        Some(None)
                    }
                    _ => None,
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let end = o.key(VIRTUAL_KEY(m.wParam.0 as u16));
                if end.is_none() {
                    unsafe {
                        let _ = TranslateMessage(&m);
                    }
                }
                end
            }
            WM_CHAR | WM_SYSCHAR => char::from_u32(m.wParam.0 as u32).filter(|c| c.is_alphanumeric()).and_then(|c| o.letter(c)),
            WM_KEYFIRST..=WM_KEYLAST => None,
            WM_TIMER if m.hwnd == h && m.wParam.0 == REST => {
                let _ = unsafe { KillTimer(Some(h), REST) };
                // The last one the pointer is in.
                if let Some(n) = o.all.iter().rposition(|l| l.hot.get().is_some()) {
                    if !o.enter(n) {
                        o.cut(n + 1);
                        let l = &o.all[n];
                        l.light(o.k, l.hot.get());
                    }
                }
                None
            }
            _ => {
                unsafe {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                None
            }
        };
        if let Some(end) = end {
            break end;
        }
    };
    unsafe {
        if let Some(h) = hook {
            let _ = UnhookWinEvent(h);
        }
        if GetCapture() == h {
            let _ = ReleaseCapture();
        }
    }
    o.cut(0);
    if let Some(mut p) = again {
        unsafe {
            let to = WindowFromPoint(p);
            let mut pid = 0;
            GetWindowThreadProcessId(to, Some(&mut pid));
            if pid == GetCurrentProcessId() {
                let _ = ScreenToClient(to, &mut p);
                let _ = PostMessageW(Some(to), WM_RBUTTONDOWN, WPARAM(2), LPARAM((p.y << 16 | p.x & 0xffff) as isize));
            }
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    fn one(id: usize, off: bool) -> Item {
        Item { id, label: format!("Line {id}"), off, ..Default::default() }
    }
    fn plan() -> Plan {
        let page = Page { tools: vec![one(0, false), one(1, true), one(2, false)], lines: vec![Some(one(3, false)), None, Some(one(4, true)), Some(one(5, false))] };
        Plan::new(&Gfx::fonts().unwrap(), page)
    }
    #[test]
    fn a_menu_knows_its_lines() {
        let p = plan();
        let mid = |n: usize| (p.items[n].1.cx(), p.items[n].1.cy());
        for (n, want) in [(0, Some(0)), (1, None), (2, Some(2)), (3, Some(3)), (4, None), (5, Some(5))] {
            assert_eq!(p.at(mid(n).0, mid(n).1), want);
        }
        assert_eq!((p.at(1.0, 1.0), p.at(p.gaps[1].cx(), p.gaps[1].y)), (None, None));
        assert!(p.items.iter().all(|(_, r)| r.x >= EDGE && r.right() <= p.w - EDGE + 0.01 && r.bottom() <= p.h - EDGE + 0.01));
    }
    #[test]
    fn keys_pass_by_what_cannot_be_chosen() {
        let p = plan();
        assert_eq!((p.walk(None, true), p.walk(Some(0), true), p.walk(Some(3), true), p.walk(Some(5), true), p.walk(None, false)), (Some(0), Some(3), Some(5), Some(0), Some(5)));
        assert_eq!((p.beside(0, true), p.beside(2, false), p.beside(2, true)), (Some(2), Some(0), None));
    }
    #[test]
    fn a_menu_stays_on_the_screen() {
        let free = [0, 0, 1000, 800];
        assert_eq!(put([100, 100, 100, 100], (200, 300), free, false, 6), (100, 106));
        // Up and to the left where there is no room.
        assert_eq!(put([950, 700, 950, 700], (200, 300), free, false, 6), (750, 394));
        assert_eq!(put([600, 100, 900, 130], (200, 300), free, true, 2), (398, 100));
        assert_eq!(put([10, 700, 300, 730], (200, 780), free, true, 2), (302, 20));
    }
}
