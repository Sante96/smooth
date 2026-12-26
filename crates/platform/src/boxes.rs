//! The boxes in which Windows asks something in our own process, such as whether a file may really end differently. They stay out of sight,
//! and somebody of ours asks the same. A box with anything in it that is not understood is seen as it is.
use crate::carry::{Job, Kind, Question, Reply, Stage};
use crate::util::{hwnd, id};
use crate::wins::class;
use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::System::Variant::{VARIANT, VT_DISPATCH, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What a box says, and what one can answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Say {
    pub title: String,
    pub text: String,
    /// Something to tick, and whether it is.
    pub check: Option<(String, bool)>,
    /// From left to right, and which one Enter means.
    pub buttons: Vec<String>,
    pub usual: usize,
}
/// The buttons themselves.
#[derive(Clone, Default)]
struct Hands {
    buttons: Vec<isize>,
    check: Option<isize>,
}

pub(crate) type Tell = dyn Fn(Arc<Job>) -> bool + Send + Sync;
thread_local! {
    static TELL: RefCell<Option<Arc<Tell>>> = const { RefCell::new(None) };
    /// Those that were hidden before they were seen.
    static HIDDEN: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// From now on `tell` hears of every box, on another thread. If it says no, the box is seen.
pub fn watch(tell: impl Fn(Arc<Job>) -> bool + Send + Sync + 'static) {
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("boxes", move || unsafe {
        TELL.set(Some(Arc::new(tell)));
        SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, None, Some(hook), GetCurrentProcessId(), 0, WINEVENT_OUTOFCONTEXT);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    let _ = rx.recv();
}
fn cloak(h: isize, on: bool) {
    let on = BOOL(on as i32);
    let _ = unsafe { DwmSetWindowAttribute(hwnd(h), DWMWA_CLOAK, &on as *const _ as _, 4) };
}
unsafe extern "system" fn hook(_: HWINEVENTHOOK, e: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != 0 || child != 0 || h.is_invalid() || GetAncestor(h, GA_ROOT) != h {
        return;
    }
    let files = match class(h).as_str() {
        "#32770" => false,
        "OperationStatusWindow" => true,
        _ => return,
    };
    let h = id(h);
    match e {
        // It is filled before it is shown, which leaves the time to be faster.
        EVENT_OBJECT_CREATE => {
            cloak(h, true);
            HIDDEN.with_borrow_mut(|a| a.push(h));
        }
        EVENT_OBJECT_DESTROY => HIDDEN.with_borrow_mut(|a| a.retain(|b| *b != h)),
        EVENT_OBJECT_SHOW => {
            let ours = HIDDEN.with_borrow_mut(|a| a.iter().position(|b| *b == h).map(|i| a.swap_remove(i)).is_some());
            if let Some(tell) = TELL.with_borrow(|t| t.clone()).filter(|_| ours) {
                crate::util::thread("box", move || {
                    if !if files { follow(h, &*tell).unwrap_or(!there(h)) } else { stand_in(h, &*tell, &|s| Question::Box(s.clone())).0 } {
                        cloak(h, false);
                    }
                });
            }
        }
        _ => {}
    }
}
fn there(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))) }.as_bool()
}

/// Ask instead of this box, in the way of `what`, and press what was chosen. `false` if it has to be seen after all.
pub(crate) fn stand_in(h: isize, tell: &Tell, what: &dyn Fn(&Say) -> Question) -> (bool, Option<Reply>) {
    let begun = Instant::now();
    // What is in it comes a moment after it.
    let (say, hands) = loop {
        match read(h) {
            Some(s) => break s,
            None if !there(h) => return (true, None),
            None if begun.elapsed() > Duration::from_millis(700) => return (false, None),
            None => std::thread::sleep(Duration::from_millis(15)),
        }
    };
    let ask = what(&say);
    let job = Arc::new(Job::new(Kind::Box, 0, String::new(), [String::new(), String::new()], h, Stage::Asking(ask.clone())));
    if !tell(job.clone()) {
        return (false, None);
    }
    let reply = job.ask_while(ask, || there(h));
    job.over();
    if !there(h) {
        // Windows does not need it any more.
        return (true, None);
    }
    let press = |b: isize| drop(unsafe { PostMessageW(Some(hwnd(b)), BM_CLICK, WPARAM(0), LPARAM(0)) });
    match reply {
        Some(Reply::Press(i, on)) if i < hands.buttons.len() => {
            if let (Some(c), Some((_, was))) = (hands.check, &say.check) {
                if on != *was {
                    press(c);
                }
            }
            press(hands.buttons[i]);
        }
        Some(Reply::Yes) => press(hands.buttons[0]),
        // The last one is what does nothing: "No", "Cancel", or all there is.
        _ => press(*hands.buttons.last().unwrap()),
    }
    let t = Instant::now();
    while there(h) && t.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
    // Windows may take a while to do it, but then its box is hidden by itself.
    (!unsafe { IsWindowVisible(hwnd(h)) }.as_bool(), reply)
}

/// What the window says in which Windows copies.
#[derive(Default)]
struct Page {
    /// What it does, and the file it is at.
    what: String,
    name: String,
    part: Option<f32>,
    pause: Option<IUIAutomationElement>,
    stop: Option<IUIAutomationElement>,
    /// Something it wants to know.
    ask: Option<(Say, Vec<IUIAutomationElement>, Option<IUIAutomationElement>)>,
}
fn page(u: &IUIAutomation, h: isize) -> Result<Page> {
    unsafe {
        let kid = FindWindowExW(Some(hwnd(h)), None, w!("DirectUIHWND"), None)?;
        let all = u.ElementFromHandle(kid)?.FindAll(TreeScope_Descendants, &u.CreateTrueCondition()?)?;
        let (mut p, mut say, mut hands, mut check, mut texts) = (Page::default(), Say::default(), vec![], None, vec![]);
        for i in 0..all.Length()? {
            let e = all.GetElement(i)?;
            let (kind, id, name) = (e.CurrentControlType()?, e.CurrentAutomationId()?.to_string(), e.CurrentName()?.to_string());
            // shortcut: of several operations at a time only the first is seen, the next one when that is over. Enough as long as ours do most.
            if id.starts_with("eltTile") && !p.what.is_empty() {
                break;
            }
            match id.as_str() {
                "eltPauseButton" => p.pause = Some(e),
                "eltCancelButton" => p.stop = Some(e),
                "eltItemName" => p.name = name,
                // The way itself is in the name of the whole. For each file by itself there would be yet another window.
                "eltStartText" | "eltMiddleText" | "eltSummary" | "IdTileDecideForEach" => {}
                _ if id.starts_with("eltTile") => {
                    p.what = name.split(" - ").next().unwrap_or_default().into();
                    p.part = percent(&name);
                }
                _ if kind == UIA_ButtonControlTypeId && e.CurrentIsEnabled()?.as_bool() && !name.is_empty() => {
                    say.buttons.push(name);
                    hands.push(e);
                }
                _ if kind == UIA_CheckBoxControlTypeId && check.is_none() => {
                    let on = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?.CurrentToggleState()? == ToggleState_On;
                    say.check = Some((name, on));
                    check = Some(e);
                }
                _ if kind == UIA_TextControlTypeId && !name.trim().is_empty() => texts.push(name),
                _ => {}
            }
        }
        if p.pause.is_none() && !hands.is_empty() {
            (say.title, say.text) = (crate::wins::title(h), texts.join("\n"));
            p.ask = Some((say, hands, check));
        }
        Ok(p)
    }
}
/// The number before the sign, wherever it stands.
fn percent(s: &str) -> Option<f32> {
    let before = s[..s.rfind('%')?].trim_end();
    let from = before.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    before[from..].parse::<f32>().ok().map(|n| (n / 100.0).min(1.0))
}
/// Show how far Windows is, and hand on what is wanted of it. `false` if its window has to be seen after all.
fn follow(h: isize, tell: &Tell) -> Result<bool> {
    let u: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let press = |e: &IUIAutomationElement| unsafe { e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke() };
    let open = || there(h) && unsafe { IsWindowVisible(hwnd(h)) }.as_bool();
    let begun = Instant::now();
    let (mut job, mut paused, mut stopped): (Option<Arc<Job>>, bool, bool) = (None, false, false);
    // Whatever happens, nobody waits for it for ever.
    struct End(Option<Arc<Job>>);
    impl Drop for End {
        fn drop(&mut self) {
            if let Some(j) = &self.0 {
                j.over();
            }
        }
    }
    let mut end = End(None);
    while open() {
        let p = match page(&u, h) {
            Ok(p) if !p.what.is_empty() => p,
            _ if !open() => break,
            _ if job.is_none() && begun.elapsed() > Duration::from_secs(2) => return Ok(false),
            _ => {
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }
        };
        let j = match &job {
            Some(j) => j.clone(),
            None => {
                let j = Arc::new(Job::new(Kind::Theirs, 1, p.what.clone(), [String::new(), String::new()], h, Stage::Looking));
                if !tell(j.clone()) {
                    return Ok(false);
                }
                (job, end.0) = (Some(j.clone()), Some(j.clone()));
                j
            }
        };
        if let Some((say, hands, check)) = p.ask {
            let was = say.check.as_ref().is_some_and(|c| c.1);
            match j.ask_while(Question::Box(say), open) {
                Some(Reply::Press(i, on)) if i < hands.len() => {
                    if let Some(c) = check.filter(|_| on != was) {
                        unsafe { c.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?.Toggle()? };
                    }
                    press(&hands[i])?;
                }
                _ if open() => {
                    // Without a sign for it the window itself is closed.
                    if p.stop.as_ref().is_none_or(|s| press(s).is_err()) {
                        let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                    }
                }
                _ => break,
            }
            std::thread::sleep(Duration::from_millis(150));
            continue;
        }
        if let Some(part) = p.part {
            // Its bytes are only told in words. This is as good for the speed and the time that is left.
            j.goes(part, p.name);
        }
        if j.stopping() && !stopped {
            stopped = p.stop.as_ref().is_some_and(|s| press(s).is_ok());
        } else if j.paused() != paused && !j.stopping() {
            if let Some(b) = &p.pause {
                press(b)?;
                paused = j.paused();
            }
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    Ok(true)
}

/// Nothing if it is not all there yet, or not all understood.
fn read(h: isize) -> Option<(Say, Hands)> {
    let mut kids: Vec<isize> = vec![];
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<isize>)).push(id(h));
        true.into()
    }
    let _ = unsafe { EnumChildWindows(Some(hwnd(h)), Some(each), LPARAM(&mut kids as *mut _ as isize)) };
    kids.retain(|k| unsafe { IsWindowVisible(hwnd(*k)) }.as_bool());
    let name = |k: isize| plain(&crate::wins::title(k));
    let (mut say, mut hands, mut texts) = (Say::default(), Hands::default(), vec![]);
    for k in kids {
        match class(hwnd(k)).as_str() {
            "Button" => match unsafe { GetWindowLongW(hwnd(k), GWL_STYLE) } & BS_TYPEMASK {
                kind @ (0 | 1 | 14 | 15) => {
                    if kind & 1 == 1 {
                        say.usual = hands.buttons.len();
                    }
                    say.buttons.push(name(k));
                    hands.buttons.push(k);
                }
                2 | 3 if hands.check.is_none() => {
                    say.check = Some((name(k), unsafe { SendMessageW(hwnd(k), BM_GETCHECK, None, None) }.0 == 1));
                    hands.check = Some(k);
                }
                // A frame around others.
                7 => {}
                _ => return None,
            },
            "Static" => texts.push(crate::wins::title(k)),
            "DirectUIHWND" => texts.extend(written(k)?),
            "CtrlNotifySink" => {}
            _ => return None,
        }
    }
    texts.retain(|t| !t.trim().is_empty());
    if hands.buttons.is_empty() || texts.is_empty() || say.buttons.iter().any(|b| b.is_empty()) {
        return None;
    }
    // A headline is short, and there is more below it.
    let head = texts.len() > 1 && texts[0].chars().count() < 80 && !texts[0].contains('\n');
    say.title = if head { texts.remove(0) } else { crate::wins::title(h) };
    say.text = texts.join("\n\n").replace('\r', "");
    Some((say, hands))
}
/// The name of a button without the sign for its key.
pub(crate) fn plain(s: &str) -> String {
    s.replace("&&", "\u{1}").replace('&', "").replace('\u{1}', "&")
}
/// The texts in a box that Windows draws itself. Nothing if there is more than texts, pictures and what are windows of their own.
fn written(h: isize) -> Option<Vec<String>> {
    unsafe {
        let mut p = std::ptr::null_mut();
        AccessibleObjectFromWindow(hwnd(h), OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut p).ok()?;
        let all = IAccessible::from_raw(p);
        let mut kids = vec![VARIANT::default(); all.accChildCount().ok()?.clamp(0, 64) as usize];
        let mut n = 0;
        AccessibleChildren(&all, 0, &mut kids, &mut n).ok()?;
        let mut texts = vec![];
        for k in kids.iter().take(n as usize) {
            if k.vt() != VT_DISPATCH {
                return None;
            }
            let k = k.Anonymous.Anonymous.Anonymous.pdispVal.as_ref()?.cast::<IAccessible>().ok()?;
            let me = VARIANT::from(0i32);
            let role = k.get_accRole(&me).ok()?;
            let role = if role.vt() == VT_I4 { role.Anonymous.Anonymous.Anonymous.lVal as u32 } else { 0 };
            match role {
                ROLE_SYSTEM_STATICTEXT => texts.push(k.get_accName(&me).ok()?.to_string()),
                ROLE_SYSTEM_GRAPHIC | ROLE_SYSTEM_WINDOW => {}
                _ => return None,
            }
        }
        Some(texts)
    }
}

#[cfg(test)]
mod tests {
    /// Windows copies with its own window, which nobody sees: one hears how far it is, and answers what it asks.
    #[test]
    #[ignore = "Windows copies 3 GB in a folder of its own"]
    fn what_windows_copies_is_followed() {
        use super::*;
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        use windows::Win32::UI::Shell::*;
        struct Temp(std::path::PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let t = Temp(std::env::temp_dir().join(format!("smooth-boxes-{}", std::process::id())));
        for d in ["a", "b"] {
            std::fs::create_dir_all(t.0.join(d)).unwrap();
            for n in ["x.txt", "y.txt"] {
                std::fs::write(t.0.join(d).join(n), d).unwrap();
            }
        }
        std::fs::write(t.0.join("a").join("big.bin"), vec![7u8; 1 << 30]).unwrap();
        let (tx, jobs) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        watch(move |j| tx.lock().unwrap().send(j).is_ok());
        let (from, done) = (t.0.clone(), Arc::new(AtomicBool::new(false)));
        let end = done.clone();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).unwrap();
            let item = |p: std::path::PathBuf| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p.as_os_str()), None).unwrap();
            let into = item(from.join("b"));
            for i in 0..3 {
                op.CopyItem(&item(from.join("a").join("big.bin")), &into, &HSTRING::from(format!("big{i}.bin")), None).unwrap();
            }
            for n in ["x.txt", "y.txt"] {
                op.CopyItem(&item(from.join("a").join(n)), &into, None, None).unwrap();
            }
            op.PerformOperations().unwrap();
            end.store(true, SeqCst);
        });
        let job: Arc<Job> = jobs.recv_timeout(Duration::from_secs(10)).unwrap();
        let (begun, mut most, mut asked) = (Instant::now(), 0.0f32, None);
        loop {
            assert!(begun.elapsed() < Duration::from_secs(25), "{:?}", job.seen());
            let seen = job.seen();
            match seen.stage {
                Stage::Working => most = most.max(seen.part),
                Stage::Over => break,
                _ => {}
            }
            if let (Stage::Asking(Question::Box(say)), None) = (seen.stage, &asked) {
                job.answer(Reply::Press(0, false));
                asked = Some(say);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let say = asked.unwrap();
        assert!(!job.first.is_empty() && say.buttons.len() == 2 && !say.text.is_empty(), "{} {say:?}", job.first);
        assert!(most > 0.0, "{most}");
        assert_eq!(std::fs::read(t.0.join("b").join("x.txt")).unwrap(), b"a");
        assert!(done.load(SeqCst));
    }
    #[test]
    fn the_number_is_found() {
        let all = ["Copia di 8 elementi - Completamento operazione: 73%", "%", "100 % complete", "nothing", "è99%"];
        assert_eq!(all.map(super::percent), [Some(0.73), None, Some(1.0), None, Some(0.99)]);
    }
    #[test]
    fn a_button_has_a_plain_name() {
        assert_eq!((super::plain("&Sì"), super::plain("Save && &close")), ("Sì".into(), "Save & close".into()));
    }
}
