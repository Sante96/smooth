//! How the window fills the screen, becomes small, and comes back. The animations of Windows take its glass away for as long as they last,
//! so the window itself moves, one step for every picture on the screen: it grows or shrinks for real, or sinks to the bar and fades.
use super::*;
use smooth_platform::Beat;
use std::collections::VecDeque;

/// Said for every picture on the screen while the window is on its way.
pub(super) const FLY: u32 = WM_APP + 3;
/// What was drawn for its next size is on the screen.
pub(super) const DRAWN: u32 = WM_APP + 4;
/// No more often than this: what is drawn on the glass only gets to the screen when this thread has nothing to do.
const STEP: Duration = Duration::from_millis(12);
/// How far it sinks on its way to the bar.
const DEEP: f32 = 56.0;

enum Way {
    /// From here to there, as one sees it, and the place Windows wants for it in the end.
    Grow([i32; 4], [i32; 4], [i32; 4]),
    /// Up from the bar.
    Come,
    /// Down to it, then this is done.
    Go(SHOW_WINDOW_CMD),
}
pub(super) struct Flight {
    way: Way,
    /// Of the first picture: what was done to get ready does not count.
    since: Option<Instant>,
    time: Duration,
    /// Where it goes as soon as what lies on the glass is drawn for that size. That comes later than the window would, by a picture or two, so
    /// some of them are always on their way.
    next: VecDeque<[i32; 4]>,
    /// When the last one of them was added.
    last: Option<Instant>,
    /// The end is among them, or was.
    all: bool,
    /// Since when the list has its new size, and its files go over to their new places.
    settled: Option<Instant>,
    /// Where it belongs while it sinks or rises.
    home: Option<(i32, i32)>,
    /// How much of it is seen when it begins to go.
    seen: f32,
    beat: Beat,
}

/// Between two places, `done` from 0 to 1.
fn between(a: [i32; 4], b: [i32; 4], done: f32) -> [i32; 4] {
    // The edges, not the size: or one that should stay would tremble.
    let edge = |a: i32, b: i32| a + ((b - a) as f32 * done).round() as i32;
    let (x, y) = (edge(a[0], b[0]), edge(a[1], b[1]));
    [x, y, edge(a[0] + a[2], b[0] + b[2]) - x, edge(a[1] + a[3], b[1] + b[3]) - y]
}
/// Fast at first, and slow where it arrives.
fn arrive(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

/// The window can be seen through from its first moment, by nothing: a window that only learns this later blinks.
pub(super) fn veil(h: isize, seen: f32) {
    let _ = unsafe { SetLayeredWindowAttributes(hwnd(h), COLORREF(0), (seen.clamp(0.0, 1.0) * 255.0).round() as u8, LWA_ALPHA) };
}
/// Hear of it before this window becomes small, whoever asks for that.
pub(super) fn listen() {
    unsafe extern "system" fn heard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let cmd = SHOW_WINDOW_CMD(l.0 as i32 & 0xffff);
        if code as u32 == HCBT_MINMAX && cmd == SW_SHOWMAXIMIZED {
            // Where it is now is the place Windows brings it back to later, and it has noted that already. That is not to be one on the way:
            // so once more, from where it belongs.
            let again = std::panic::catch_unwind(|| win().filter(|me| me.h == w.0 as isize && !me.ours.get()).is_some_and(|me| me.be_there()));
            if again.unwrap_or(false) {
                let _ = unsafe { ShowWindowAsync(HWND(w.0 as _), cmd) };
                return LRESULT(1);
            }
        }
        if code as u32 == HCBT_MINMAX && matches!(cmd, SW_SHOWMINIMIZED | SW_MINIMIZE | SW_SHOWMINNOACTIVE) {
            let kept = std::panic::catch_unwind(|| win().filter(|me| me.h == w.0 as isize).is_some_and(|me| me.sink(cmd)));
            if kept.unwrap_or(false) {
                return LRESULT(1);
            }
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }
    // Only for this thread. It ends with it.
    let _ = unsafe { SetWindowsHookExW(WH_CBT, Some(heard), None, windows::Win32::System::Threading::GetCurrentThreadId()) };
}

impl Win {
    fn motion(&self) -> Option<Motion> {
        self.face.try_borrow().ok().map(|f| f.motion).filter(|m| !m.reduced)
    }
    fn set_out(&self, way: Way, time: Duration, home: Option<(i32, i32)>, seen: f32) {
        self.flight.replace(Some(Flight { way, since: None, time, next: Default::default(), last: None, all: false, settled: None, home, seen, beat: Beat::new(hwnd(self.h), FLY) }));
    }
    /// Whether the window is growing or shrinking just now.
    pub(super) fn growing(&self) -> bool {
        self.flight.borrow().as_ref().is_some_and(|f| matches!(f.way, Way::Grow(..)))
    }
    /// Whether this is only a place on the way, not yet the one where Windows lets a full window stick out of the screen by its frame.
    pub(super) fn under_way(&self, r: RECT) -> bool {
        self.flight.borrow().as_ref().is_some_and(|f| matches!(f.way, Way::Grow(.., last) if last != [r.left, r.top, r.right - r.left, r.bottom - r.top]))
    }
    /// Set by us, so nobody has to think about it.
    fn set(&self, r: Option<[i32; 4]>, at: Option<(i32, i32)>, more: SET_WINDOW_POS_FLAGS) {
        let was = self.ours.replace(true);
        let [x, y, w, h] = r.unwrap_or_else(|| at.map_or([0; 4], |(x, y)| [x, y, 0, 0]));
        let keep = if r.is_some() { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOSIZE };
        let _ = unsafe { SetWindowPos(hwnd(self.h), None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | keep | more) };
        self.ours.set(was);
    }

    /// It is about to fill the screen, or does so no longer. It stays where it is for now and goes there by itself. `false` if it has to jump.
    pub(super) fn grow(&self, p: &mut WINDOWPOS) -> bool {
        let h = hwnd(self.h);
        let (full, was) = (unsafe { IsZoomed(h) }.as_bool(), self.face.try_borrow().is_ok_and(|f| f.st.files.full));
        // Half a screen is forgotten by Windows as soon as someone else moves the window. And what hangs on the pointer cannot go its own way.
        if full == was || self.held_by.get() || !full && unsafe { IsWindowArranged(h) }.as_bool() {
            return false;
        }
        let Some(m) = self.motion() else { return false };
        // It turns back from where it is.
        if self.growing() {
            self.flight.take();
            self.folders().iter().for_each(|f| f.land());
        }
        self.land();
        sudden(self.h, true);
        let (mut o, (w, high)) = (POINT::default(), client(self.h));
        let _ = unsafe { ClientToScreen(h, &mut o) };
        let (from, last, out) = ([o.x, o.y, w, high], [p.x, p.y, p.cx, p.cy], if full { frame(h) } else { 0 });
        let to = [p.x + out, p.y + out, p.cx - 2 * out, p.cy - 2 * out];
        self.set_out(Way::Grow(from, to, last), m.window(), None, 1.0);
        if let Ok(mut f) = self.face.try_borrow_mut() {
            f.reach = (w.max(to[2]) as f32, high.max(to[3]) as f32);
        }
        [p.x, p.y, p.cx, p.cy] = from;
        p.flags |= SWP_FRAMECHANGED;
        p.flags &= !(SWP_NOMOVE | SWP_NOSIZE);
        if let Some(f) = self.folder().filter(|_| !self.tab().home()) {
            let k = self.face.borrow().scale;
            f.lift(self.room_for((to[2] as f32 / k, to[3] as f32 / k), k));
            // A smaller list is quick. A larger one takes as long as some pictures, so it waits until nobody sees that the window stands still.
            if to[2] < w {
                self.settle(to);
            }
        }
        post(self.h, FLY);
        true
    }
    /// Someone else moves the window while it is on its way. They are right.
    pub(super) fn give_way(&self, p: &WINDOWPOS) {
        let moves = !p.flags.contains(SWP_NOMOVE | SWP_NOSIZE);
        if moves && self.flight.borrow().as_ref().is_some_and(|f| f.since.is_some() && !matches!(f.way, Way::Go(_))) {
            self.land();
        }
    }
    /// Be there at once, and do not go away after all. `false` if it was not on its way.
    fn be_there(&self) -> bool {
        let gone = self.flight.borrow().as_ref().map(|f| (matches!(f.way, Way::Go(_)), f.home));
        match gone {
            None => return false,
            Some((true, home)) => {
                self.flight.take();
                self.set_home(home);
                veil(self.h, 1.0);
            }
            _ => self.land(),
        }
        true
    }
    /// It is about to become small. `true` if it goes on its way first.
    fn sink(&self, cmd: SHOW_WINDOW_CMD) -> bool {
        if self.ours.get() || self.closed.get() || !unsafe { IsWindowVisible(hwnd(self.h)).as_bool() && !IsIconic(hwnd(self.h)).as_bool() } {
            return false;
        }
        // shortcut: Windows says nothing when a window that is not small yet is asked to come back, so that is lost until it is down, a hook on
        // more than this thread would be needed if anyone misses it.
        if self.flight.borrow().as_ref().is_some_and(|f| matches!(f.way, Way::Go(_))) {
            return true;
        }
        let Some(m) = self.motion() else { return false };
        // It had only just begun to rise.
        let (home, seen) = self.flight.borrow().as_ref().map_or((None, 1.0), |f| (f.home, if matches!(f.way, Way::Come) { arrive(f.part()) } else { 1.0 }));
        if home.is_none() {
            self.land();
        }
        self.set_out(Way::Go(cmd), m.window_out(), home, seen);
        true
    }
    /// It comes back from the bar. Nothing is seen of it yet.
    pub(super) fn rise(&self) {
        let Some(m) = self.motion() else { return self.come() };
        sudden(self.h, true);
        veil(self.h, 0.0);
        self.set_out(Way::Come, m.window(), None, 0.0);
    }

    /// The next picture.
    pub(super) fn fly(&self) {
        let h = hwnd(self.h);
        // Nothing stays borrowed: Windows calls back when the window moves.
        let (step, end) = {
            let mut all = self.flight.borrow_mut();
            let Some(f) = all.as_mut() else { return };
            f.beat.heard();
            if unsafe { IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() } {
                return;
            }
            if f.since.is_none() {
                // The first picture is one step on the way already.
                f.since = Some(Instant::now() - Duration::from_millis(16));
                if f.home.is_none() && !matches!(f.way, Way::Grow(..)) && !unsafe { IsWindowArranged(h) }.as_bool() {
                    let mut r = RECT::default();
                    f.home = unsafe { GetWindowRect(h, &mut r) }.is_ok().then_some((r.left, r.top));
                }
            }
            let t = f.part();
            match f.way {
                Way::Grow(a, b, _) => {
                    if f.all || f.next.len() > 2 || f.last.is_some_and(|l| l.elapsed() < STEP) {
                        let there = f.all && f.next.is_empty();
                        drop(all);
                        if there {
                            self.rearrange(b);
                        }
                        return;
                    }
                    let mut next = between(a, b, arrive(t));
                    // The last pixels take the longest, and nobody sees them.
                    f.all = t >= 1.0 || (0..4).all(|i| (next[i] - b[i]).abs() < 3);
                    if f.all {
                        next = b;
                    }
                    f.next.push_back(next);
                    f.last = Some(Instant::now());
                    ((Some(next), None, 1.0), false)
                }
                Way::Come => ((None, f.home.map(|p| (p, 1.0 - arrive(t))), arrive(t)), t >= 1.0),
                Way::Go(_) => ((None, f.home.map(|p| (p, 1.0 - f.seen * (1.0 - t * t))), f.seen * (1.0 - t * t)), t >= 1.0),
            }
        };
        if end {
            return self.land();
        }
        match step {
            (Some(next), ..) => {
                self.lay(next[2], next[3]);
                let c = self.face.borrow().gfx.compositor.clone();
                let h = self.h;
                let told = c.RequestCommitAsync().and_then(|a| a.when(move |_| post(h, DRAWN)));
                if told.is_err() {
                    self.drawn();
                }
            }
            (_, at, seen) => {
                veil(self.h, seen);
                if let Some(((x, y), low)) = at {
                    let (k, edge) = self.face.try_borrow().map_or((1.0, Default::default()), |f| (f.scale, f.st.cfg.bar.edge));
                    let deep = if edge == smooth_core::config::Edge::Top { -DEEP } else { DEEP };
                    self.set(None, Some((x, y + (deep * k * low).round() as i32)), Default::default());
                }
            }
        }
    }
    /// Now the window too.
    pub(super) fn drawn(&self) {
        let (now, more, place) = {
            let mut all = self.flight.borrow_mut();
            let Some(f) = all.as_mut() else { return };
            let (Some(now), Way::Grow(a, b, last)) = (f.next.pop_front(), &f.way) else { return };
            // Windows does not let a full window be just as large as the screen, and would move it at the very end.
            (now, b[2] > a[2], if now == *b { *last } else { now })
        };
        // Whatever is larger goes first: too much of the list is cut off by the window, too little of it leaves a gap.
        if more {
            self.fill_in(now);
        }
        self.set(Some(place), None, Default::default());
        if !more {
            self.fill_in(now);
        }
        let _ = unsafe { RedrawWindow(Some(hwnd(self.h)), None, None, RDW_INVALIDATE | RDW_NOCHILDREN | RDW_UPDATENOW) };
    }
    /// The window is where it should be. The files follow.
    fn rearrange(&self, to: [i32; 4]) {
        if self.flight.borrow().as_ref().is_some_and(|f| f.settled.is_none()) {
            self.settle(to);
        }
        self.fill_in(to);
        if self.mixed() >= 1.0 {
            self.land();
        }
    }
    fn settle(&self, to: [i32; 4]) {
        if let Some(f) = self.folder().filter(|_| !self.tab().home()) {
            let k = self.face.borrow().scale;
            f.settle(self.room_for((to[2] as f32 / k, to[3] as f32 / k), k), (LIST_ROUND * k).ceil() as i32);
        }
        if let Some(f) = self.flight.borrow_mut().as_mut() {
            f.settled = Some(Instant::now());
        }
    }
    /// How much of the new arrangement is seen, from 0 to 1.
    fn mixed(&self) -> f32 {
        let time = self.motion().map_or(Duration::ZERO, |m| m.content_in().mul_f32(0.75)).as_secs_f32().max(0.001);
        self.flight.borrow().as_ref().and_then(|f| f.settled).map_or(0.0, |s| (s.elapsed().as_secs_f32() / time).min(1.0))
    }
    /// The list is as large as there is room.
    fn fill_in(&self, now: [i32; 4]) {
        if let Some(f) = self.folder() {
            // The old arrangement of the files is gone before the window has arrived.
            let k = self.face.borrow().scale;
            f.glide(self.room_for((now[2] as f32 / k, now[3] as f32 / k), k), self.mixed());
        }
    }
    /// Wherever it is on its way: be there.
    pub(super) fn land(&self) {
        let Some(f) = self.flight.take() else { return };
        match f.way {
            Way::Grow(.., last) => {
                if let Ok(mut f) = self.face.try_borrow_mut() {
                    f.reach = (0.0, 0.0);
                }
                self.set(Some(last), None, SWP_FRAMECHANGED);
                self.fit();
                self.folders().iter().for_each(|f| f.land());
                sudden(self.h, false);
            }
            Way::Come => {
                self.set_home(f.home);
                veil(self.h, 1.0);
                sudden(self.h, false);
            }
            Way::Go(cmd) => {
                veil(self.h, 0.0);
                self.set_home(f.home);
                sudden(self.h, true);
                let was = self.ours.replace(true);
                let _ = unsafe { ShowWindow(hwnd(self.h), cmd) };
                self.ours.set(was);
                // The pictures of small windows on the bar are not to be empty.
                veil(self.h, 1.0);
            }
        }
    }
    fn set_home(&self, at: Option<(i32, i32)>) {
        if at.is_some() {
            self.set(None, at, Default::default());
        }
    }
}
impl Flight {
    fn part(&self) -> f32 {
        self.since.map_or(0.0, |s| (s.elapsed().as_secs_f32() / self.time.as_secs_f32().max(0.001)).min(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_ends_where_it_should_and_its_edges_never_go_back() {
        let (a, b) = ([2220, 150, 1240, 760], [1920, 0, 1920, 1080]);
        assert_eq!((between(a, b, arrive(0.0)), between(a, b, arrive(1.0)), between(b, a, 1.0)), (a, b, a));
        let mut was = a;
        for i in 0..=50 {
            let r = between(a, b, arrive(i as f32 / 50.0));
            assert!(r[0] <= was[0] && r[1] <= was[1] && r[0] + r[2] >= was[0] + was[2] && r[1] + r[3] >= was[1] + was[3], "{r:?}");
            was = r;
        }
    }
}
