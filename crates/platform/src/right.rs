//! The right button over the lists of Explorer. A click there is kept from it, because its menu cannot be replaced otherwise. A drag, and
//! whatever we cannot do, is handed back as if nobody had been in between. The pointer itself is never touched.
//!
//! And the left button over the desktop: the second click on a folder is kept from Explorer, which would open its own window. So is the
//! Enter key there; only while the desktop is in front is there anybody who listens to keys.
use crate::theirs::{desktop_at, list_at};
use crate::wins::class;
use crate::Post;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Whether our menu is wanted, and whether folders on the desktop open in our window.
pub static MENU: AtomicBool = AtomicBool::new(false);
pub static ICONS: AtomicBool = AtomicBool::new(false);
/// The time of the last click that has selected a folder on the desktop, and of the last one that has not.
pub static FOLDER: AtomicU32 = AtomicU32::new(0);
pub static OTHER: AtomicU32 = AtomicU32::new(0);
/// While this is set all clicks are for Windows.
pub static BUSY: AtomicBool = AtomicBool::new(false);
/// When something was wanted that has not come yet, or 0. A part of another program may hold it up for good.
pub static ASKED: AtomicU32 = AtomicU32::new(0);
/// How long that may take before clicks go to Windows again.
const PATIENCE: u32 = 1500;
static THREAD: AtomicU32 = AtomicU32::new(0);
/// How we know what we have sent ourselves.
const OURS: usize = 0x5346_0010;
/// To the thread of the hook: press, release.
const SEND: u32 = WM_APP;
const PRESS: usize = 1;
const RELEASE: usize = 2;
/// A click of the left one, and the Enter key.
const CLICK: usize = 4;
const ENTER: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Free,
    /// Pressed on a list, there.
    Held(i32, i32),
    /// It became a drag. Explorer is to be told about the press, and may not have been yet. The last is whether the button is up already.
    Told(bool),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Down,
    Move,
    Up,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Verdict {
    swallow: bool,
    /// Press or release it for Explorer.
    send: usize,
    /// A menu is wanted.
    open: bool,
}
impl State {
    /// `list` says whether a list is there, and is only asked for a press.
    fn step(&mut self, w: What, (x, y): (i32, i32), ours: bool, list: impl FnOnce() -> bool) -> Verdict {
        let mut v = Verdict::default();
        match (*self, w) {
            // It has arrived. If the button came up before that, now is the time to say so.
            (State::Told(up), What::Down) if ours => {
                v.send = if up { RELEASE } else { 0 };
                *self = State::Free;
            }
            _ if ours => {}
            (_, What::Down) => {
                v.swallow = list();
                *self = if v.swallow { State::Held(x, y) } else { State::Free };
            }
            (State::Held(a, b), What::Move) if (x - a).abs().max((y - b).abs()) > 4 => {
                *self = State::Told(false);
                v.send = PRESS;
            }
            (State::Held(..), What::Up) => {
                *self = State::Free;
                (v.swallow, v.open) = (true, true);
            }
            (State::Told(_), What::Up) => {
                *self = State::Told(true);
                v.swallow = true;
            }
            _ => {}
        }
        v
    }
}

/// What is wanted of us.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Want {
    /// A menu, there.
    Menu(i32, i32),
    /// To say in `FOLDER` whether the click there at this time has selected a folder.
    Look(i32, i32, u32),
    /// That folder, or the click back if it is none.
    Open,
    /// The folder that is selected in this list, or the key back.
    Enter(isize),
}

/// The left button on the desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Twice {
    /// Where it was pressed last, and when.
    last: Option<(i32, i32, u32)>,
    /// The second click is ours, until the button comes up.
    ours: bool,
}
impl Twice {
    /// `near`: how long and how far apart two clicks may be. `known`: the last click on a folder, and on something else. `desktop` is only
    /// asked for a press. Whether to keep it from Explorer, and what is wanted.
    fn step(&mut self, down: bool, (x, y, t): (i32, i32, u32), near: (u32, i32, i32), known: [u32; 2], desktop: impl Fn() -> bool) -> (bool, Option<Want>) {
        if !down {
            if std::mem::take(&mut self.ours) {
                return (true, None);
            }
            return (false, self.last.map(|(x, y, t)| Want::Look(x, y, t)));
        }
        // Who is so fast that nobody knows yet gets the click back later, if it was no folder.
        let twice = |(a, b, was): (i32, i32, u32)| was != known[1] && t.wrapping_sub(was) <= near.0 && (x - a).abs() <= near.1 && (y - b).abs() <= near.2;
        if self.last.take().is_some_and(twice) && desktop() {
            self.ours = true;
            return (true, Some(Want::Open));
        }
        // 0 is no time.
        self.last = desktop().then_some((x, y, t.max(1)));
        (false, None)
    }
}

type Shared = (State, Twice, Option<Post<Want>>);
thread_local!(static STATE: RefCell<Shared> = const { RefCell::new((State::Free, Twice { last: None, ours: false }, None)) });

// Every movement of the mouse waits for this function, so there is next to nothing in it.
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let what = match w.0 as u32 {
        WM_MOUSEMOVE => What::Move,
        WM_RBUTTONDOWN => What::Down,
        WM_RBUTTONUP => What::Up,
        WM_LBUTTONDOWN | WM_LBUTTONUP if code == HC_ACTION as i32 => {
            let i = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
            if left(w.0 as u32 == WM_LBUTTONDOWN, i) {
                return LRESULT(1);
            }
            return unsafe { CallNextHookEx(None, code, w, l) };
        }
        _ => return unsafe { CallNextHookEx(None, code, w, l) },
    };
    if code == HC_ACTION as i32 {
        let i = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        let v = STATE.with_borrow_mut(|(s, _, post)| {
            let v = s.step(what, (i.pt.x, i.pt.y), i.dwExtraInfo == OURS, || MENU.load(Relaxed) && ready(i.time) && list_at(i.pt.x, i.pt.y).is_some());
            if let (true, Some(p)) = (v.open, post) {
                // Not again for a second click, or whoever is impatient would never get Windows' own.
                let _ = ASKED.compare_exchange(0, i.time.max(1), Relaxed, Relaxed);
                p(Want::Menu(i.pt.x, i.pt.y));
            }
            v
        });
        if v.send != 0 {
            post(v.send);
        }
        if v.swallow {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}
/// With a key it means something else: several files, or what is known about one.
fn plain() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].iter().all(|k| unsafe { GetAsyncKeyState(k.0 as i32) } >= 0)
}
fn left(down: bool, i: &MSLLHOOKSTRUCT) -> bool {
    if i.dwExtraInfo == OURS {
        return false;
    }
    let near = unsafe { (GetDoubleClickTime(), GetSystemMetrics(SM_CXDOUBLECLK) / 2, GetSystemMetrics(SM_CYDOUBLECLK) / 2) };
    STATE.with_borrow_mut(|(_, s, post)| {
        let on = || ICONS.load(Relaxed) && ready(i.time) && plain() && desktop_at(i.pt.x, i.pt.y);
        let (keep, want) = s.step(down, (i.pt.x, i.pt.y, i.time), near, [FOLDER.load(Relaxed), OTHER.load(Relaxed)], on);
        if want == Some(Want::Open) {
            let _ = ASKED.compare_exchange(0, i.time.max(1), Relaxed, Relaxed);
        }
        want.zip(post.as_ref()).into_iter().for_each(|(w, p)| p(w));
        keep
    })
}
/// The Enter key. Whether it is ours from now on, whether to keep it from Explorer, and whether somebody has to look.
fn enter(held: bool, down: bool, desktop: impl FnOnce() -> bool) -> (bool, bool, bool) {
    // Held down it comes again and again.
    let new = !held && down && desktop();
    (new || held && down, new || held, new)
}
/// Whether the key that is down now is ours.
static KEY: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if code == HC_ACTION as i32 && k.vkCode == VK_RETURN.0 as u32 && k.dwExtraInfo != OURS {
            let mut list = None;
            let (held, keep, look) = enter(KEY.load(Relaxed), w.0 as u32 == WM_KEYDOWN, || {
                list = (ICONS.load(Relaxed) && ready(k.time) && plain()).then(desktop_keys).flatten();
                list.is_some()
            });
            if KEY.swap(held, Relaxed) && !held {
                front(Default::default(), 0, GetForegroundWindow(), 0, 0, 0, 0);
            }
            if let (true, Some(list)) = (look, list) {
                let _ = ASKED.compare_exchange(0, k.time.max(1), Relaxed, Relaxed);
                STATE.with_borrow(|s| s.2.iter().for_each(|p| p(Want::Enter(list))));
            }
            if keep {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
/// The list of the desktop, if it has the keyboard. While a name is typed there it has not.
fn desktop_keys() -> Option<isize> {
    let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(0, &mut i) }.ok()?;
    (class(i.hwndFocus) == "SysListView32" && desktop(i.hwndActive)).then_some(i.hwndFocus.0 as isize)
}
fn desktop(h: HWND) -> bool {
    matches!(class(h).as_str(), "Progman" | "WorkerW")
}
thread_local!(static KEYS: RefCell<Option<HHOOK>> = const { RefCell::new(None) });
/// Another window is in front.
unsafe extern "system" fn front(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    let was = KEYS.take();
    unsafe {
        let now = match was {
            None if desktop(h) => SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0).ok(),
            // The release of a key takes the right to come to the front from the window that is just opening. This one nobody hears.
            Some(k) if !desktop(h) && !KEY.load(Relaxed) => {
                let _ = UnhookWindowsHookEx(k);
                None
            }
            as_is => as_is,
        };
        KEYS.set(now);
    }
}
fn ready(now: u32) -> bool {
    let asked = ASKED.load(Relaxed);
    !BUSY.load(Relaxed) && (asked == 0 || now.wrapping_sub(asked) < PATIENCE)
}
fn post(what: usize) {
    let _ = unsafe { PostThreadMessageW(THREAD.load(Relaxed), SEND, WPARAM(what), LPARAM(0)) };
}
/// Click where the pointer is, and leave it to Explorer this time.
pub fn hand_back() {
    post(PRESS | RELEASE);
}

/// The same for the second click on the desktop, which was not on a folder, and for the Enter key.
pub fn click_back() {
    post(CLICK);
}
pub fn enter_back() {
    post(ENTER);
}

/// `tell` hears what is wanted.
pub fn start(tell: Post<Want>) {
    // Nobody has said which of the two buttons arrives here when they are swapped.
    if THREAD.load(Relaxed) != 0 || unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("right button", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        STATE.set((State::Free, Twice::default(), Some(tell)));
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0);
        let e = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front), 0, 0, WINEVENT_OUTOFCONTEXT);
        front(e, 0, GetForegroundWindow(), 0, 0, 0, 0);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == SEND {
                let one = |f| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, dwExtraInfo: OURS, ..Default::default() } } };
                let tap = |f| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_RETURN, wScan: 0x1c, dwFlags: f, dwExtraInfo: OURS, ..Default::default() } } };
                let all = [
                    (PRESS, one(MOUSEEVENTF_RIGHTDOWN)),
                    (RELEASE, one(MOUSEEVENTF_RIGHTUP)),
                    (CLICK, one(MOUSEEVENTF_LEFTDOWN)),
                    (CLICK, one(MOUSEEVENTF_LEFTUP)),
                    (ENTER, tap(Default::default())),
                    (ENTER, tap(KEYEVENTF_KEYUP)),
                ];
                let all: Vec<INPUT> = all.into_iter().filter(|a| m.wParam.0 & a.0 != 0).map(|a| a.1).collect();
                SendInput(&all, size_of::<INPUT>() as i32);
            }
        }
        if let Ok(h) = h {
            let _ = UnhookWindowsHookEx(h);
        }
        let _ = UnhookWinEvent(e);
        if let Some(k) = KEYS.take() {
            let _ = UnhookWindowsHookEx(k);
        }
        THREAD.store(0, Relaxed);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
/// Take the hook away.
pub fn stop() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        let _ = unsafe { PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
    for _ in 0..50 {
        if THREAD.load(Relaxed) == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enter_is_ours_until_it_comes_up() {
        assert_eq!(enter(false, true, || true), (true, true, true));
        assert_eq!(enter(true, true, || true), (true, true, false));
        assert_eq!(enter(true, false, || true), (false, true, false));
        // Not on the desktop, and the end of a press that was not ours.
        assert_eq!(enter(false, true, || false), (false, false, false));
        assert_eq!(enter(false, false, || true), (false, false, false));
    }
    /// What reaches Explorer, what is sent for it, and how often a menu opens.
    fn run(list: bool, all: &[(What, i32, bool)]) -> (Vec<What>, Vec<usize>, usize) {
        let (mut s, mut seen, mut sent, mut menus) = (State::Free, vec![], vec![], 0);
        for (w, x, ours) in all {
            let v = s.step(*w, (*x, 0), *ours, || list);
            if !v.swallow {
                seen.push(*w);
            }
            sent.extend((v.send != 0).then_some(v.send));
            menus += v.open as usize;
        }
        assert_eq!(s, State::Free);
        (seen, sent, menus)
    }
    use What::*;
    #[test]
    fn a_click_on_a_list_is_ours() {
        assert_eq!(run(true, &[(Down, 0, false), (Move, 3, false), (Up, 3, false)]), (vec![Move], vec![], 1));
        assert_eq!(run(false, &[(Down, 0, false), (Move, 9, false), (Up, 9, false)]), (vec![Down, Move, Up], vec![], 0));
    }
    #[test]
    fn the_second_click_on_a_folder_is_ours() {
        let near = (500, 2, 2);
        let at = |t| (10, 10, t);
        let mut s = Twice::default();
        assert_eq!((s.step(true, at(100), near, [0; 2], || true), s.step(false, at(150), near, [0; 2], || true)), ((false, None), (false, Some(Want::Look(10, 10, 100)))));
        // It has turned out to be one.
        assert_eq!((s.step(true, at(300), near, [100, 0], || true), s.step(false, at(350), near, [100, 0], || true)), ((true, Some(Want::Open)), (true, None)));
        assert_eq!(s, Twice::default());
        // Not known yet: whoever has asked for it finds out, and gives it back if need be.
        s.step(true, at(400), near, [100, 0], || true);
        assert_eq!(s.step(true, at(430), near, [100, 0], || true), (true, Some(Want::Open)));
        // Not one, too late, too far away, not on the desktop: all of it is for Explorer.
        for (known, second, desktop) in [([0, 100], at(300), true), ([100, 0], at(700), true), ([100, 0], (14, 10, 300), true), ([100, 0], at(300), false)] {
            let mut s = Twice::default();
            let all = [s.step(true, at(100), near, [0; 2], || desktop), s.step(false, at(150), near, [0; 2], || desktop)];
            assert!(all.iter().all(|a| !a.0) && desktop == all[1].1.is_some());
            assert!(!s.step(true, second, near, known, || desktop).0);
        }
    }
    #[test]
    fn a_drag_is_not() {
        assert_eq!(run(true, &[(Down, 0, false), (Move, 9, false), (Down, 9, true), (Move, 20, false), (Up, 20, false)]), (vec![Move, Down, Move, Up], vec![PRESS], 0));
    }
    #[test]
    fn no_button_stays_down() {
        // Up again before Explorer has heard of the press.
        let all = [(Down, 0, false), (Move, 9, false), (Up, 9, false), (Down, 9, true), (Up, 9, true)];
        assert_eq!(run(true, &all), (vec![Move, Down, Up], vec![PRESS, RELEASE], 0));
    }
    #[test]
    fn who_waits_too_long_gets_the_menu_of_windows() {
        assert!(ready(5000));
        ASKED.store(5000, Relaxed);
        assert_eq!((ready(6000), ready(7000)), (true, false));
        ASKED.store(0, Relaxed);
        assert!(ready(7000));
    }
    #[test]
    fn what_is_handed_back_is_left_alone() {
        assert_eq!(run(true, &[(Down, 0, true), (Up, 0, true)]), (vec![Down, Up], vec![], 0));
    }
}
