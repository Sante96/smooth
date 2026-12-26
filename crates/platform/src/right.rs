//! The right button over the lists of Explorer. A click there is kept from it, because its menu cannot be replaced otherwise. A drag, and
//! whatever we cannot do, is handed back as if nobody had been in between. The pointer itself is never touched.
use crate::theirs::list_at;
use crate::Post;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// While this is set all clicks are for Windows.
pub static BUSY: AtomicBool = AtomicBool::new(false);
/// When a menu was wanted that has not come yet, or 0. A part of another program may hold it up for good.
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

type Shared = (State, Option<Post<(i32, i32)>>);
thread_local!(static STATE: RefCell<Shared> = const { RefCell::new((State::Free, None)) });

// Every movement of the mouse waits for this function, so there is next to nothing in it.
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let what = match w.0 as u32 {
        WM_MOUSEMOVE => What::Move,
        WM_RBUTTONDOWN => What::Down,
        WM_RBUTTONUP => What::Up,
        _ => return unsafe { CallNextHookEx(None, code, w, l) },
    };
    if code == HC_ACTION as i32 {
        let i = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        let v = STATE.with_borrow_mut(|(s, post)| {
            let v = s.step(what, (i.pt.x, i.pt.y), i.dwExtraInfo == OURS, || ready(i.time) && list_at(i.pt.x, i.pt.y).is_some());
            if let (true, Some(p)) = (v.open, post) {
                // Not again for a second click, or whoever is impatient would never get Windows' own.
                let _ = ASKED.compare_exchange(0, i.time.max(1), Relaxed, Relaxed);
                p((i.pt.x, i.pt.y));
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

/// `post` is told where a menu is wanted.
pub fn start(tell: Post<(i32, i32)>) {
    // Nobody has said which of the two buttons arrives here when they are swapped.
    if THREAD.load(Relaxed) != 0 || unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("right button", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        STATE.set((State::Free, Some(tell)));
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == SEND {
                let one = |f| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, dwExtraInfo: OURS, ..Default::default() } } };
                let all: Vec<INPUT> = [(PRESS, MOUSEEVENTF_RIGHTDOWN), (RELEASE, MOUSEEVENTF_RIGHTUP)].into_iter().filter(|a| m.wParam.0 & a.0 != 0).map(|a| one(a.1)).collect();
                SendInput(&all, size_of::<INPUT>() as i32);
            }
        }
        if let Ok(h) = h {
            let _ = UnhookWindowsHookEx(h);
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
