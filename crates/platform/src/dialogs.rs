//! The window in which another program asks for files or a folder, or where to save something. It stays there, but out of sight: ours is seen instead, and what is
//! chosen in ours is written into it. Nothing of ours runs in the other program. A window with anything in it that is not understood, such
//! as a field that the program has added, is seen as it is; and so is one for which nobody of ours is left.
use crate::boxes::{self, Say};
use crate::carry::{self, Question, Reply};
use crate::util::{hwnd, id};
use crate::wins::{class, pid};
use smooth_core::carry::Answer;
use smooth_core::files::{address, on_disk, quoted, unused, KNOWN};
use std::cell::RefCell;
use std::path::Path;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Whether ours is wanted.
pub static ON: AtomicBool = AtomicBool::new(false);

type Begin = dyn Fn(isize) -> Option<Child> + Send + Sync;
thread_local!(static BEGIN: RefCell<Option<Arc<Begin>>> = const { RefCell::new(None) });

/// From now on `begin` starts the process that asks instead of such a window.
pub fn watch(begin: impl Fn(isize) -> Option<Child> + Send + Sync + 'static) {
    crate::util::thread("dialogs", move || unsafe {
        // It does next to nothing, and must not come late, however busy the computer is.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        BEGIN.set(Some(Arc::new(begin)));
        claim();
        SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_CREATE, None, Some(made), 0, 0, WINEVENT_OUTOFCONTEXT);
        turn();
    });
}
/// Two copies of Smooth can run at once, and only one is to stand in: the last to come, until it goes.
const MINE: PCWSTR = w!("SmoothDialogs");
fn claim() {
    let _ = unsafe { SetPropW(GetShellWindow(), MINE, Some(HANDLE(std::process::id() as usize as _))) };
}
fn mine() -> bool {
    let who = unsafe { GetPropW(GetShellWindow(), MINE) }.0 as usize as u32;
    let free = who == 0 || crate::util::process_path(who).is_none();
    if free {
        claim();
    }
    free || who == std::process::id()
}
unsafe fn turn() {
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        DispatchMessageW(&m);
    }
}
unsafe extern "system" fn made(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    // The list of files comes some 150 ms before the window is shown.
    if object != 0 || child != 0 || !ON.load(Relaxed) || class(h) != "DUIViewWndClassName" {
        return;
    }
    let root = GetAncestor(h, GA_ROOT);
    if class(root) != "#32770" || IsWindowVisible(root).as_bool() || !mine() {
        return;
    }
    let (root, Some(begin)) = (id(root), BEGIN.with_borrow(|b| b.clone())) else { return };
    crate::util::thread("dialog", move || {
        // Hiding takes until the program looks at its messages. When the field for the name is there it is too late to begin with it.
        let first = |on| drop(unsafe { SetThreadPriority(GetCurrentThread(), if on { THREAD_PRIORITY_TIME_CRITICAL } else { THREAD_PRIORITY_NORMAL }) });
        first(true);
        // Not that of a program with more rights.
        if !hide(root) {
            return;
        }
        // Whatever becomes of ours.
        let _back = Back(root);
        if !asks(root) {
            return;
        }
        first(false);
        let Some(mut c) = begin(root) else { return };
        if Dialog::wait(root).is_none() {
            show(root);
        }
        let _ = c.wait();
    });
}
/// Whether it is about files at all, as soon as that can be told.
fn asks(h: isize) -> bool {
    while there(h) {
        if within(h).into_iter().any(|k| how(k).is_some()) {
            return true;
        }
        if unsafe { IsWindowVisible(hwnd(h)) }.as_bool() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    false
}
/// What is asked for, if this is the field for its name.
fn how(k: HWND) -> Option<How> {
    if class(k) != "Edit" {
        return None;
    }
    let up = |h: HWND| unsafe { GetParent(h) }.unwrap_or_default();
    let above = up(k);
    match (unsafe { GetDlgCtrlID(k) }, class(above).as_str(), class(up(above)).as_str()) {
        (1001, "ComboBox", SINK) => Some(How::Save),
        (NAME, "ComboBox", "ComboBoxEx32") => Some(How::Open),
        (FOLDER, "#32770", _) => Some(How::Folder),
        _ => None,
    }
}
fn within(h: isize) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumChildWindows(Some(hwnd(h)), Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all
}
/// Where files are opened: their name, their kind and the words before both. And where a folder is chosen.
const NAME: i32 = 1148;
const KINDS: i32 = 1136;
const WORDS: [i32; 2] = [1089, 1090];
const FOLDER: i32 = 1152;
/// What Windows puts around every field in there, its own and those of the program.
const SINK: &str = "FloatNotifySink";

/// Shows that window again in the end, if it is still there.
pub struct Back(pub isize);
impl Drop for Back {
    fn drop(&mut self) {
        show(self.0);
    }
}
fn there(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))) }.as_bool()
}
const UNSEEN: isize = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
/// Out of sight, and the mouse goes through. Windows only cloaks what is one's own.
fn hide(h: isize) -> bool {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, ex | UNSEEN);
        GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE) & UNSEEN == UNSEEN && SetLayeredWindowAttributes(hwnd(h), COLORREF(0), 0, LWA_ALPHA).is_ok()
    }
}
pub fn show(h: isize) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
        if ex & UNSEEN == UNSEEN {
            let _ = SetLayeredWindowAttributes(hwnd(h), COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, ex & !UNSEEN);
            let _ = RedrawWindow(Some(hwnd(h)), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
        }
    }
}

/// A program that hangs is not waited for.
fn send(h: isize, m: u32, w: usize, l: isize) -> Option<usize> {
    let mut n = 0;
    let ok = unsafe { SendMessageTimeoutW(hwnd(h), m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 1000, Some(&mut n)) };
    (ok.0 != 0).then_some(n)
}
fn text(h: isize) -> String {
    let mut b = [0u16; 1024];
    let n = send(h, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize).unwrap_or(0);
    String::from_utf16_lossy(&b[..n.min(b.len())])
}
fn write(h: isize, s: &str) {
    let s = HSTRING::from(s);
    send(h, WM_SETTEXT, 0, s.as_ptr() as isize);
}
fn press(h: isize) {
    let _ = unsafe { PostMessageW(Some(hwnd(h)), BM_CLICK, WPARAM(0), LPARAM(0)) };
}

/// What is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    Save,
    Open,
    Folder,
}
/// What the program wants to know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asks {
    pub title: String,
    pub name: String,
    /// The kinds of file it can write, in its own words, and which one is chosen.
    pub kinds: Vec<String>,
    pub kind: usize,
    /// Where it would begin, if that can be told.
    pub folder: Option<String>,
    pub save: String,
    pub cancel: String,
}
/// How it is answered.
#[derive(Clone, Copy, Debug)]
pub struct Dialog {
    pub h: isize,
    pub how: How,
    name: isize,
    kinds: isize,
    save: isize,
}
/// What became of an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    /// The program has it.
    Done,
    /// Something was asked, and another name or place is wanted.
    Stays,
    /// It is a folder: that is where somebody wants to go.
    Folder(String),
    /// Nothing happened at all.
    Stuck,
}
/// What happens to it meanwhile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fate {
    Gone,
    /// It has come to the front, where nobody sees it.
    Front,
}

impl Dialog {
    /// As soon as it is all there. Nothing if there is more in it than we know.
    pub fn wait(h: isize) -> Option<(Dialog, Asks)> {
        let begun = Instant::now();
        while there(h) && begun.elapsed() < Duration::from_secs(8) {
            if unsafe { IsWindowVisible(hwnd(h)) }.as_bool() {
                return Dialog::read(h);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        None
    }
    fn read(h: isize) -> Option<(Dialog, Asks)> {
        let (mut d, mut a) = (Dialog { h, how: How::Save, name: 0, kinds: 0, save: 0 }, Asks { title: crate::wins::title(h), ..Default::default() });
        for k in within(h).into_iter().filter(|k| unsafe { IsWindowVisible(*k) }.as_bool()) {
            if let Some(w) = how(k) {
                (d.name, d.how) = (id(k), w);
                continue;
            }
            let (up, me) = unsafe { (GetParent(k).unwrap_or_default(), GetDlgCtrlID(k)) };
            let ours = id(up) == h;
            match (class(k).as_str(), class(up).as_str()) {
                // Its own two come first, that for the name with a field in it.
                ("ComboBox", SINK) if unsafe { FindWindowExW(Some(k), None, w!("Edit"), None) }.is_ok() => {}
                ("ComboBox", SINK) if d.kinds == 0 => d.kinds = id(k),
                (_, SINK) => return None,
                ("ComboBox", _) if ours && me == KINDS => d.kinds = id(k),
                ("Static", _) if ours && WORDS.contains(&me) => {}
                ("Button", _) if ours && me == IDOK.0 => (d.save, a.save) = (id(k), boxes::plain(&text(id(k)))),
                ("Button", _) if ours && me == IDCANCEL.0 => a.cancel = boxes::plain(&text(id(k))),
                ("Button" | "ComboBox" | "Edit" | "Static" | "#32770", _) if ours => return None,
                ("ToolbarWindow32", "Breadcrumb Parent") => a.folder = place(address(&text(id(k)))),
                _ => {}
            }
        }
        if d.name == 0 || d.save == 0 {
            return None;
        }
        a.name = text(d.name);
        if d.kinds != 0 {
            // Texts are fetched by Windows, whoever they belong to.
            let line = |i| {
                let mut b = vec![0u16; send(d.kinds, CB_GETLBTEXTLEN, i, 0).filter(|n| *n < 0x8000)? + 1];
                let n = send(d.kinds, CB_GETLBTEXT, i, b.as_mut_ptr() as isize)?;
                Some(String::from_utf16_lossy(&b[..n.min(b.len())]))
            };
            a.kinds = (0..send(d.kinds, CB_GETCOUNT, 0, 0).filter(|n| *n < 1000)?).map(line).collect::<Option<_>>()?;
            a.kind = send(d.kinds, CB_GETCURSEL, 0, 0).filter(|i| *i < a.kinds.len()).unwrap_or(0);
        }
        Some((d, a))
    }
    /// Whether several can be chosen. Only the list knows; asking it takes a while.
    pub fn many(&self) -> bool {
        let list = || within(self.h).into_iter().find(|k| class(*k) == "DirectUIHWND" && unsafe { GetParent(*k) }.is_ok_and(|p| class(p) == "SHELLDLL_DefView"));
        let ask = |u: &IUIAutomation, l: HWND| unsafe {
            let selects = u.CreatePropertyCondition(UIA_IsSelectionPatternAvailablePropertyId, &true.into())?;
            u.ElementFromHandle(l)?.FindFirst(TreeScope_Subtree, &selects)?.GetCurrentPatternAs::<IUIAutomationSelectionPattern>(UIA_SelectionPatternId)?.CurrentCanSelectMultiple()
        };
        let Ok(u) = (unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }) else { return false };
        let begun = Instant::now();
        while there(self.h) && begun.elapsed() < Duration::from_secs(5) {
            if let Some(Ok(yes)) = list().map(|l| ask(&u, l)) {
                return yes.as_bool();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
    /// The window of the program that it stands before.
    pub fn owner(&self) -> isize {
        unsafe { GetWindow(hwnd(self.h), GW_OWNER) }.map_or(0, id)
    }
    pub fn topmost(&self) -> bool {
        unsafe { GetWindowLongPtrW(hwnd(self.h), GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0 }
    }
    /// Another kind of file. Windows knows how such names end: what this one is called from now on.
    pub fn kind(&self, i: usize, name: &str) -> String {
        write(self.name, name);
        let Some(up) = unsafe { GetParent(hwnd(self.kinds)) }.ok() else { return name.into() };
        send(self.kinds, CB_SETCURSEL, i, 0);
        let me = unsafe { GetDlgCtrlID(hwnd(self.kinds)) } as usize & 0xffff;
        send(id(up), WM_COMMAND, me | (CBN_SELENDOK as usize) << 16, self.kinds);
        // It says so to itself first.
        std::thread::sleep(Duration::from_millis(60));
        Some(text(self.name)).filter(|n| !n.is_empty()).unwrap_or_else(|| name.into())
    }
    /// Tell of what happens to it, and keep out of sight what it asks. For the one process that stands in for it.
    pub fn follow(&self, tell: impl Fn(Fate) + Send + 'static) {
        let me = *self;
        crate::util::thread("follow", move || unsafe {
            let of = pid(hwnd(me.h));
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            WATCHED.set(Some((me.h, Box::new(tell))));
            SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, None, Some(theirs), of, 0, WINEVENT_OUTOFCONTEXT);
            SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(theirs), of, 0, WINEVENT_OUTOFCONTEXT);
            if !there(me.h) {
                WATCHED.with_borrow(|w| w.iter().for_each(|w| (w.1)(Fate::Gone)));
            }
            turn();
        });
    }
    /// Save it as this. What Windows or the program still asks goes to `tell`. That can take as long as somebody thinks about it.
    pub fn give(&self, all: &[String], tell: &boxes::Tell) -> Told {
        if let ([path], true) = (all, self.how != How::Folder) {
            if Path::new(path).is_dir() {
                return Told::Folder(path.into());
            }
        }
        let (mut path, mut asked) = (quoted(all), false);
        BOXES.lock().unwrap().clear();
        let begin = |p: &str| {
            write(self.name, p);
            press(self.save);
            Instant::now()
        };
        let mut since = begin(&path);
        loop {
            if !there(self.h) || !unsafe { IsWindowVisible(hwnd(self.h)) }.as_bool() {
                return Told::Done;
            }
            let next = BOXES.lock().unwrap().pop();
            if let Some(b) = next {
                asked = true;
                let ask = |s: &Say| if self.how == How::Save && is_there(s, &path) { Question::Over(carry::known(path.as_ref())) } else { Question::Box(s.clone()) };
                match boxes::stand_in(b, tell, &ask) {
                    (false, _) => {
                        // The one of Windows, for as long as it takes.
                        show(b);
                        while there(b) && there(self.h) {
                            std::thread::sleep(Duration::from_millis(30));
                        }
                    }
                    (_, Some(Reply::Clash(Answer::Both, _))) => {
                        let p = Path::new(&path);
                        let part = |s: Option<&std::ffi::OsStr>| s.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        let end = p.extension().map(|_| format!(".{}", part(p.extension()))).unwrap_or_default();
                        path = p.with_file_name(unused(&part(p.file_stem()), &end, |n| p.with_file_name(n).exists())).to_string_lossy().into_owned();
                        since = begin(&path);
                        continue;
                    }
                    _ => {}
                }
                since = Instant::now();
            }
            match since.elapsed() {
                t if asked && t > Duration::from_millis(700) => return Told::Stays,
                // It was a shortcut to a folder, and Windows has followed it.
                t if self.how == How::Open && t > Duration::from_millis(400) && text(self.name).is_empty() => {
                    let path = within(self.h).into_iter().find(|k| class(*k) == "ToolbarWindow32" && unsafe { GetParent(*k) }.is_ok_and(|p| class(p) == "Breadcrumb Parent"));
                    return path.and_then(|k| place(address(&text(id(k))))).map_or(Told::Stuck, Told::Folder);
                }
                // Some look at a server first.
                t if t > Duration::from_secs(5) => return Told::Stuck,
                _ => std::thread::sleep(Duration::from_millis(8)),
            }
        }
    }
    pub fn cancel(&self) {
        let _ = unsafe { PostMessageW(Some(hwnd(self.h)), WM_COMMAND, WPARAM(IDCANCEL.0 as usize), LPARAM(0)) };
    }
    /// Whether it is over, after a while.
    pub fn over(&self) -> bool {
        let t = Instant::now();
        while there(self.h) && unsafe { IsWindowVisible(hwnd(self.h)) }.as_bool() {
            if t.elapsed() > Duration::from_millis(1500) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }
}
/// Whether this asks if the file may be replaced. Other questions with two answers name the whole path, or mean "yes" at first.
fn is_there(s: &Say, path: &str) -> bool {
    let p = Path::new(path);
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    s.buttons.len() == 2 && s.usual == 1 && s.check.is_none() && s.text.contains(&name) && !s.text.contains(path) && p.is_file()
}
/// Where that is. Of the folders everybody has, Windows only tells the name.
fn place(address: &str) -> Option<String> {
    if on_disk(address) {
        return Some(address.into());
    }
    let last = address.rsplit('\\').next()?;
    KNOWN.iter().chain(&["shell:OneDrive", "shell:Profile"]).filter_map(|k| crate::places::named(k)).find(|n| n.0 == last).map(|n| n.1)
}

/// What the window that is watched asks, out of sight until somebody of ours does.
static BOXES: Mutex<Vec<isize>> = Mutex::new(vec![]);
type Watched = (isize, Box<dyn Fn(Fate)>);
thread_local! {
    static WATCHED: RefCell<Option<Watched>> = const { RefCell::new(None) };
    static HIDDEN: RefCell<Vec<isize>> = const { RefCell::new(vec![]) };
}
unsafe extern "system" fn theirs(_: HWINEVENTHOOK, e: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != 0 || child != 0 || h.is_invalid() {
        return;
    }
    let me = id(h);
    WATCHED.with_borrow(|w| {
        let Some((d, tell)) = w else { return };
        match e {
            EVENT_OBJECT_DESTROY if me == *d => tell(Fate::Gone),
            EVENT_OBJECT_DESTROY => HIDDEN.with_borrow_mut(|a| a.retain(|b| *b != me)),
            EVENT_SYSTEM_FOREGROUND if me == *d => tell(Fate::Front),
            // Only a few milliseconds before it is shown.
            EVENT_OBJECT_CREATE if GetWindow(h, GW_OWNER).is_ok_and(|o| id(o) == *d) && class(h) == "#32770" && hide(me) => HIDDEN.with_borrow_mut(|a| a.push(me)),
            EVENT_OBJECT_SHOW if HIDDEN.with_borrow(|a| a.contains(&me)) => BOXES.lock().unwrap().push(me),
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_about_a_file_that_is_there_is_known() {
        let me = std::env::current_exe().unwrap();
        let (path, name) = (me.to_str().unwrap(), me.file_name().unwrap().to_str().unwrap());
        let ask = |text: String, usual| Say { text, usual, buttons: vec!["Yes".into(), "No".into()], ..Default::default() };
        assert!(is_there(&ask(format!("{name} already exists.\nDo you want to replace it?"), 1), path));
        assert!(!is_there(&ask(format!("{path}\nYou have no permission. Save it in Documents instead?"), 1), path));
        assert!(!is_there(&ask(format!("{name} is odd. Go on?"), 0), path));
        assert!(!is_there(&ask("x.txt already exists. Replace it?".into(), 1), r"C:\nowhere\x.txt"));
    }
    #[test]
    fn a_folder_with_only_a_name_is_found() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let (name, path) = crate::places::named("shell:Personal").unwrap();
        assert_eq!(place(&name), Some(path.clone()));
        assert_eq!(place(&format!(r"Libraries\{name}")), Some(path));
        assert_eq!((place(r"C:\a\b"), place("No such folder at all")), (Some(r"C:\a\b".into()), None));
    }
}
