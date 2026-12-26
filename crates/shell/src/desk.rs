//! Our menu on the desktop and in the windows of File Explorer, and folders on the desktop that open in our window. It is a process of its own: the parts of other programs that fill the menu
//! of a file may do there what they want, and if it ever ends, the hook goes with it and Windows shows its own menu again.
use crate::app::file;
use crate::carry;
use crate::files;
use crate::popup;
use crate::state::State;
use crate::views::context;
use crate::win;
use smooth_compose::Gfx;
use smooth_core::color::Color;
use smooth_core::config::{Config, Glass};
use smooth_core::files::Target;
use smooth_platform::boxes;
use smooth_platform::carry::Job;
use smooth_platform::folder::Work;
use smooth_platform::right::Want;
use smooth_platform::theirs::{desktop_at, list_at, Hit, Theirs};
use smooth_platform::util::{self, hwnd, id};
use smooth_platform::{dialogs, menus, right, wins};
use std::cell::{Cell, RefCell};
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("SmoothDesk");
/// A menu is wanted, there on the screen.
const OPEN: u32 = WM_APP + 1;
/// The settings were changed, or the colour, which comes along.
const LOOK: u32 = WM_APP + 2;
/// Something on the desktop was clicked, there and then: is it a folder? And, if so: open it.
const CLICK: u32 = WM_APP + 3;
const TWICE: u32 = WM_APP + 4;
/// The Enter key was pressed in this list, the desktop.
const ENTER: u32 = WM_APP + 5;
/// Windows wants to know something: see `ASKS`.
const ASKED: u32 = WM_APP + 6;
/// For the windows that ask where to save something.
static COLOUR: AtomicU32 = AtomicU32::new(0);
static ASKS: Mutex<Vec<Arc<Job>>> = Mutex::new(vec![]);

fn number(c: Color) -> u32 {
    u32::from_str_radix(&c.hex()[1..], 16).unwrap_or_default()
}

// What the bar does with it.

/// The colour it is to have, and above that whether it is to be there at all.
static WANTED: AtomicU32 = AtomicU32::new(0);
const ON: u32 = 1 << 24;
static CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Have it there or not, in this colour.
pub fn keep(on: bool, accent: Color) {
    let now = number(accent) | if on { ON } else { 0 };
    let was = WANTED.swap(now, Relaxed);
    if was == now && !on {
        return;
    }
    util::thread("desk", || {
        let Ok(mut c) = CHILD.lock() else { return };
        // Whoever comes last finds what was wanted last.
        let want = WANTED.load(Relaxed);
        let alive = c.as_mut().is_some_and(|c| c.try_wait().is_ok_and(|s| s.is_none()));
        let (pid, colour) = (std::process::id().to_string(), want & !ON);
        match (want & ON != 0, alive) {
            (true, false) => *c = std::env::current_exe().ok().and_then(|exe| Command::new(exe).args(["--desk", &pid, &format!("#{colour:06x}")]).spawn().ok()),
            (true, true) => tell(LOOK, colour),
            (false, true) => tell(WM_CLOSE, 0),
            _ => {}
        }
    });
}
/// Not to that of another copy.
fn tell(m: u32, w: u32) {
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(None, last, CLASS, None) } {
        last = Some(h);
        if unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) } == std::process::id() as isize {
            let _ = unsafe { PostMessageW(Some(h), m, WPARAM(w as usize), LPARAM(0)) };
        }
    }
}

// The process itself.

struct Desk {
    h: isize,
    gfx: Rc<Gfx>,
    look: RefCell<(State, smooth_motion::Motion)>,
    /// A menu is open, or about to.
    open: Cell<bool>,
    /// Where the next one is wanted meanwhile.
    next: Cell<Option<(i32, i32)>>,
    /// Something was chosen in a menu, and may still be at work at the end.
    used: Cell<bool>,
    /// The folder on the desktop that was clicked last.
    folder: RefCell<Option<String>>,
}
thread_local!(static DESK: RefCell<Option<Rc<Desk>>> = const { RefCell::new(None) });

fn dressed(accent: Color) -> (State, smooth_motion::Motion) {
    let mut st = State::new(Config::load(&file("config.toml")), util::system_look());
    st.accent = accent;
    COLOUR.store(number(accent), Relaxed);
    let m = crate::app::look(&mut st);
    right::MENU.store(st.cfg.files.menu, Relaxed);
    right::ICONS.store(st.cfg.files.ours, Relaxed);
    dialogs::ON.store(st.cfg.files.asks(), Relaxed);
    (st, m)
}

impl Desk {
    /// Find out, if possible before the second click comes. What is not said here is kept waiting by it.
    fn click(&self, x: i32, y: i32, at: u32) {
        let sure = !self.open.get() && desktop_at(x, y);
        let way = sure.then(|| Theirs::of(list_at(x, y)?)?.way()).flatten();
        if way.is_some() { &right::FOLDER } else { &right::OTHER }.store(at, Relaxed);
        self.folder.replace(way);
    }
    fn twice(&self) {
        let p = self.folder.take();
        self.enter(p, right::click_back);
    }
    /// Go there, or let Explorer do what it would have done.
    fn enter(&self, p: Option<String>, back: fn()) {
        right::ASKED.store(0, Relaxed);
        let Some(p) = p else { return back() };
        if std::env::var_os("SMOOTH_TEST").is_none() {
            // Without the keyboard the desktop does not take the one click it has seen for the wish to rename.
            util::earn_foreground();
            let _ = unsafe { SetForegroundWindow(hwnd(self.h)) };
        }
        self.show_folder(p);
    }
    fn show_folder(&self, p: String) {
        let accent = self.look.borrow().0.accent;
        util::thread("open", move || files::open(&Target::Folder(p), accent));
    }
    fn ask(&self, (x, y): (i32, i32)) {
        if self.open.replace(true) {
            self.next.set(Some((x, y)));
            return popup::dismiss();
        }
        let mut at = Some((x, y));
        while let Some(p) = at {
            self.show(p);
            right::ASKED.store(0, Relaxed);
            at = self.next.take();
        }
        self.open.set(false);
    }
    /// With what something is drawn there.
    fn brush(&self, (x, y): (i32, i32)) -> popup::Look {
        let l = self.look.borrow();
        let scale = util::monitors().iter().find(|m| m.id == util::monitor_at(x, y)).map_or(1.0, |m| m.scale) * l.0.cfg.general.size.factor();
        popup::Look { gfx: self.gfx.clone(), pal: l.0.pal, motion: l.1, scale, solid: !l.0.look.transparency || l.0.cfg.look.glass == Glass::Solid }
    }
    fn lend(&self) -> State {
        carry::lend(&self.look.borrow().0)
    }
    fn show(&self, (x, y): (i32, i32)) {
        let Some(h) = list_at(x, y) else { return };
        // Windows can have it, unless the pointer has gone elsewhere since.
        let back = || {
            let (x, y) = util::cursor();
            if list_at(x, y) == Some(h) {
                right::hand_back();
            }
        };
        let list = if menus::read_aloud() { None } else { Theirs::of(h) };
        let Some((list, hit)) = list.map(|l| (l.pick(x, y), l)).map(|(hit, l)| (l, hit)).filter(|l| l.1 != Hit::Other) else { return back() };
        let trial = std::env::var_os("SMOOTH_TEST").is_some();
        if !trial {
            list.front();
        }
        let Ok(menu) = list.menu(self.h, hit == Hit::Files) else { return back() };
        let (first, rest) = context::arrange(menu.lines(None));
        if first.lines.is_empty() {
            return back();
        }
        // Another click has come in the meantime.
        let next = self.next.take();
        self.next.set(next);
        if next.is_some() {
            return;
        }
        // Only who is in front hears of the keys, and of clicks elsewhere.
        if !trial {
            util::earn_foreground();
            let _ = unsafe { SetForegroundWindow(hwnd(self.h)) };
        }
        let look = self.brush((x, y));
        let mut more = |id: usize| if id == context::MORE { rest.clone() } else { context::plain(menu.behind(id as u32)) };
        right::ASKED.store(0, Relaxed);
        let chosen = popup::ask(&look, self.h, [x, y, x, y], first, &mut more);
        unsafe {
            if GetForegroundWindow() == hwnd(self.h) {
                let _ = SetForegroundWindow(hwnd(list.root));
            }
        }
        let Some(id) = chosen.map(|i| i as u32) else { return };
        // A trial must never reach the files of the user, nor what they have copied.
        if trial && matches!(menu.name(id).as_str(), "undo" | "redo" | "delete" | "cut" | "copy" | "paste" | "pastelink") {
            return;
        }
        // What is started now may come to the front. Until it has, or as long as it takes, clicks are for Windows.
        wins::let_forward();
        right::BUSY.store(true, Relaxed);
        self.used.set(true);
        let run = || menu.run(id, (x, y));
        // The desktop is as large as all screens.
        let owner = if list.desktop { self.h } else { list.root };
        // What Explorer does itself it also asks itself, in boxes of its own.
        let ours = |t, verb| match t {
            Some(t) => {
                carry::start(t, look.clone(), self.lend(), owner);
                Ok(())
            }
            None => list.order(verb),
        };
        // What goes wrong is said by Windows.
        let _ = match menu.name(id).as_str() {
            "cut" => list.order(s!("cut")),
            "copy" => list.order(s!("copy")),
            "delete" => ours(list.erase(), s!("delete")),
            "paste" if hit == Hit::Folder => match list.paste() {
                Some(t) => ours(Some(t), s!("paste")),
                None => run(),
            },
            "extract" => list.unpack(owner).or_else(|_| run()),
            "rename" => list.rename(),
            "open" if !list.desktop && list.folder().is_some() => list.enter(),
            "open" if list.desktop => match list.way().filter(|_| self.look.borrow().0.cfg.files.ours) {
                Some(p) => {
                    self.show_folder(p);
                    Ok(())
                }
                None => run(),
            },
            _ => run(),
        };
        right::BUSY.store(false, Relaxed);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let desk = DESK.with_borrow(|d| d.clone());
    match (m, desk) {
        (OPEN, Some(d)) => d.ask((w.0 as i32, l.0 as i32)),
        (LOOK, Some(d)) => drop(d.look.replace(dressed(smooth_core::color::rgb(w.0 as u32)))),
        (CLICK, Some(d)) => d.click(l.0 as i16 as i32, (l.0 >> 16) as i16 as i32, w.0 as u32),
        (TWICE, Some(d)) => d.twice(),
        (ENTER, Some(d)) => d.enter(Theirs::of(w.0 as isize).and_then(|l| l.way()), right::enter_back),
        (ASKED, Some(d)) => {
            let all = ASKS.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
            all.into_iter().for_each(|job| carry::adopt(job, d.brush(util::cursor()), d.lend(), d.h));
        }
        // The size of the screens is asked for every time.
        (WM_DISPLAYCHANGE, Some(d)) => drop(d.gfx.recover()),
        (WM_CLOSE, _) => {
            // An open menu ends the loop around it as well.
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

/// `args`: the process it belongs to, and the colour.
pub fn run(args: &[String]) {
    let Ok(_queue) = crate::render::queue().and_then(|q| unsafe { OleInitialize(None) }.map(|_| q)) else { return };
    let owner = args.first().and_then(|a| a.parse::<u32>().ok()).unwrap_or_default();
    let accent = args.get(1).and_then(|a| Color::parse(a)).unwrap_or(smooth_core::color::rgb(0x7aa2f7));
    let made = (|| unsafe {
        let hi = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, ..Default::default() });
        // Never seen, but it can be in front.
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Smooth"), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
        SetWindowLongPtrW(h, GWLP_USERDATA, owner as isize);
        let d = Desk { h: id(h), gfx: Gfx::new()?, look: RefCell::new(dressed(accent)), open: Default::default(), next: Default::default(), used: Default::default(), folder: Default::default() };
        DESK.set(Some(Rc::new(d)));
        Ok::<_, Error>(id(h))
    })();
    let Ok(h) = made else { return };
    let work = Work::watch();
    boxes::watch(move |job| {
        let Ok(mut a) = ASKS.lock() else { return false };
        a.push(job);
        let told = unsafe { PostMessageW(Some(hwnd(h)), ASKED, WPARAM(0), LPARAM(0)) }.is_ok();
        if !told {
            a.pop();
        }
        told
    });
    dialogs::watch(|h| files::stand_in(h, smooth_core::color::rgb(COLOUR.load(Relaxed))));
    // When the bar goes, however that happens, so does this.
    util::thread("owner", move || unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, owner) {
            WaitForSingleObject(p, INFINITE);
            let _ = CloseHandle(p);
        }
        let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
    });
    if std::env::var_os("SMOOTH_TEST").is_none() {
        right::start(std::sync::Arc::new(move |w: Want| {
            let (m, w, l) = match w {
                Want::Menu(x, y) => (OPEN, x as usize, y as isize),
                Want::Look(x, y, at) => (CLICK, at as usize, (y as isize) << 16 | (x & 0xffff) as isize),
                Want::Open => (TWICE, 0, 0),
                Want::Enter(list) => (ENTER, list as usize, 0),
            };
            let _ = unsafe { PostMessageW(Some(hwnd(h)), m, WPARAM(w), LPARAM(l)) };
        }));
    }
    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
        unsafe {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        while let Some(e) = win::next() {
            if let win::Ev::Ask(h, id, what) = e {
                carry::wanted(h, id, &what);
            }
        }
    }
    right::stop();
    // Nobody is to find it any more, but files on their way arrive.
    win::destroy(h);
    if DESK.with_borrow(|d| d.as_ref().is_some_and(|d| d.used.get())) {
        work.wait();
    }
    carry::forget();
    // What is drawn has to go before the queue it is drawn with.
    popup::forget();
    DESK.take();
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::files::Prefs;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::*;

    /// A program asks where to save something, in every way that ours has to deal with. On the second screen, if there is one. For the process
    /// of ours the program has to be there: `cargo build` with the same profile.
    #[test]
    #[ignore = "needs a desktop"]
    fn another_program_saves_with_our_window() {
        struct Temp(std::path::PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let temp = Temp(std::env::temp_dir().join(format!("smooth-saves-{}", std::process::id())));
        let at = |n: &str| temp.0.join(n).to_string_lossy().into_owned();
        for d in ["home", "a", "a\\sub"] {
            std::fs::create_dir_all(at(d)).unwrap();
        }
        for n in ["a\\picture.png", "a\\text.txt"] {
            std::fs::write(at(n), "old").unwrap();
        }
        std::env::set_var("SMOOTH_HOME", at("home"));
        std::env::set_var("SMOOTH_TEST", "1");
        smooth_core::store::save(&file("files.json"), &Prefs { places: Some(vec![at("a")]), ..Default::default() }).unwrap();
        // Out of `target/fast/build/…/out`, or `target/fast/deps`.
        let exe = std::env::current_exe().unwrap().ancestors().map(|d| d.join("smooth.exe")).find(|p| p.is_file()).expect("smooth.exe is not built");
        dialogs::ON.store(true, Relaxed);
        dialogs::watch(move |h| Command::new(&exe).args(["--files".into(), format!("--pick={h}")]).spawn().ok());
        std::thread::sleep(Duration::from_millis(100));

        let m = util::monitors().pop().unwrap();
        let program = move |kind: &'static str, folder: String| {
            let (tx, rx) = channel();
            std::thread::spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("Static"), w!("Program"), WS_POPUP | WS_VISIBLE, m.x + 100, m.y + 60, 1300, 900, None, None, None, None).unwrap();
                let class = if kind == "open" { FileOpenDialog } else { FileSaveDialog };
                let d: IFileDialog = CoCreateInstance(&class, None, CLSCTX_ALL).unwrap();
                let kinds = [COMDLG_FILTERSPEC { pszName: w!("Pictures"), pszSpec: w!("*.png") }, COMDLG_FILTERSPEC { pszName: w!("Texts"), pszSpec: w!("*.txt") }];
                d.SetFileTypes(&kinds).unwrap();
                d.SetFolder(&SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(folder), None).unwrap()).unwrap();
                d.SetFileName(w!("picture.png")).unwrap();
                d.SetDefaultExtension(w!("png")).unwrap();
                if kind == "own" {
                    d.cast::<IFileDialogCustomize>().unwrap().AddCheckButton(1, w!("With everything"), true).unwrap();
                }
                let r = d.Show(Some(h)).and_then(|_| d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)).map(util::take);
                let _ = DestroyWindow(h);
                let _ = tx.send(r.ok());
            });
            rx
        };
        let me = std::process::id();
        let all = |class: PCWSTR| {
            let (mut v, mut last) = (vec![], None);
            while let Ok(h) = unsafe { FindWindowExW(None, last, class, None) } {
                last = Some(h);
                if unsafe { IsWindowVisible(h) }.as_bool() {
                    v.push(h);
                }
            }
            v
        };
        let theirs = || all(w!("#32770")).into_iter().find(|h| wins::pid(*h) == me);
        let seen = |h: HWND| {
            let mut a = 255;
            let layered = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32 & WS_EX_LAYERED.0 != 0;
            layered && unsafe { GetLayeredWindowAttributes(h, None, Some(&mut a), None) }.is_ok() && a == 0
        };
        let until = |what: &str, f: &dyn Fn() -> Option<HWND>| {
            let t = Instant::now();
            loop {
                if let Some(h) = f() {
                    return h;
                }
                assert!(t.elapsed() < Duration::from_secs(9), "{what}");
                std::thread::sleep(Duration::from_millis(3));
            }
        };
        // Those that are there already are the user's.
        let (before, jobs) = (all(w!("SmoothFiles")), all(w!("SmoothJobs")));
        let ours = || all(w!("SmoothFiles")).into_iter().find(|h| !before.contains(h));
        let asks = || all(w!("SmoothJobs")).into_iter().find(|h| !jobs.contains(h));
        let key = |h: HWND, k: VIRTUAL_KEY| drop(unsafe { PostMessageW(Some(h), WM_KEYDOWN, WPARAM(k.0 as usize), LPARAM(1)) });
        let write = |h: HWND, s: &str| s.encode_utf16().for_each(|c| drop(unsafe { PostMessageW(Some(h), WM_CHAR, WPARAM(c as usize), LPARAM(1)) }));
        let open = |kind: &'static str| {
            let rx = program(kind, at("a"));
            let t = until("theirs", &theirs);
            if kind.is_empty() {
                assert!(seen(t), "that of Windows was seen");
            }
            (rx, t, Instant::now())
        };
        let ready = |t: Instant| {
            let h = until("ours", &ours);
            println!("ours after {:?}", t.elapsed());
            std::thread::sleep(Duration::from_millis(700));
            h
        };
        let answer = |rx: std::sync::mpsc::Receiver<Option<String>>| rx.recv_timeout(Duration::from_secs(6)).expect("no answer");
        let gone = || until("ours goes", &|| ours().is_none().then_some(HWND::default()));

        // Another name: how it ends stays.
        let (rx, _, t) = open("");
        let h = ready(t);
        if let Ok(p) = std::env::var("SMOOTH_SHOT") {
            shot(h, &p);
        }
        write(h, "new");
        key(h, VK_RETURN);
        assert_eq!(answer(rx), Some(at("a\\new.png")));
        gone();

        // One that is there: not after all, then both.
        let (rx, t, s) = open("");
        let h = ready(s);
        key(h, VK_RETURN);
        let q = until("question", &asks);
        assert!(all(w!("#32770")).into_iter().filter(|h| wins::pid(*h) == me).all(seen), "a box of Windows was seen");
        std::thread::sleep(Duration::from_millis(400));
        key(q, VK_ESCAPE);
        until("question goes", &|| asks().is_none().then_some(q));
        std::thread::sleep(Duration::from_millis(1200));
        assert!(ours() == Some(h) && theirs() == Some(t) && seen(t));
        key(h, VK_RETURN);
        let q = until("question", &asks);
        std::thread::sleep(Duration::from_millis(400));
        key(q, VK_RETURN);
        assert_eq!(answer(rx), Some(at("a\\picture (2).png")));
        gone();

        // Into a folder that is written, and replace nothing there.
        let (rx, _, s) = open("");
        let h = ready(s);
        (0..20).for_each(|_| key(h, VK_DELETE));
        write(h, "sub");
        (0..20).for_each(|_| key(h, VK_DELETE));
        key(h, VK_RETURN);
        std::thread::sleep(Duration::from_millis(1200));
        write(h, "deep");
        key(h, VK_RETURN);
        assert_eq!(answer(rx), Some(at("a\\sub\\deep.png")));
        gone();

        // Another kind of file, all with the keys: on to the kind, its menu, the second line.
        let (rx, _, s) = open("");
        let h = ready(s);
        key(h, VK_TAB);
        key(h, VK_RETURN);
        std::thread::sleep(Duration::from_millis(600));
        for k in [VK_DOWN, VK_DOWN, VK_RETURN] {
            key(h, k);
            std::thread::sleep(Duration::from_millis(150));
        }
        std::thread::sleep(Duration::from_millis(500));
        if let Ok(p) = std::env::var("SMOOTH_SHOT") {
            shot(h, &p);
        }
        // To the last button.
        (0..2).for_each(|_| key(h, VK_TAB));
        key(h, VK_RETURN);
        assert_eq!(answer(rx), Some(at("a\\picture.txt")));
        gone();

        // Not at all, by us and by the program.
        let (rx, _, s) = open("");
        key(ready(s), VK_ESCAPE);
        assert_eq!(answer(rx), None);
        gone();
        let (rx, t, s) = open("");
        ready(s);
        let _ = unsafe { PostMessageW(Some(t), WM_COMMAND, WPARAM(2), LPARAM(0)) };
        assert_eq!(answer(rx), None);
        gone();

        // With something of its own it is that of Windows, and so it is where files are opened.
        for kind in ["own", "open"] {
            let (rx, t, s) = open(kind);
            until("that of Windows is seen", &|| (!seen(t)).then_some(t));
            println!("theirs after {:?}", s.elapsed());
            std::thread::sleep(Duration::from_millis(900));
            assert!(ours().is_none() && !seen(t));
            let _ = unsafe { PostMessageW(Some(t), WM_COMMAND, WPARAM(2), LPARAM(0)) };
            assert_eq!(answer(rx), None);
        }
    }
    /// For whoever wants to look at it. Without the column, which shows the folders of the user.
    fn shot(h: HWND, to: &str) {
        use windows::Win32::Graphics::Gdi::*;
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).unwrap();
            let (x, w, high) = (r.left + 240, r.right - r.left - 240, r.bottom - r.top);
            let (d, m) = (GetDC(None), CreateCompatibleDC(None));
            let b = CreateCompatibleBitmap(d, w, high);
            SelectObject(m, b.into());
            BitBlt(m, 0, 0, w, high, Some(d), x, r.top, SRCCOPY).unwrap();
            let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut px = vec![0u8; (w * high * 4) as usize];
            GetDIBits(m, b, 0, high as u32, Some(px.as_mut_ptr() as _), &mut i, DIB_RGB_COLORS);
            std::fs::write(to, [&w.to_le_bytes()[..], &high.to_le_bytes()[..], &px].concat()).unwrap();
        }
    }
}
