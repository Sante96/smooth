//! The menus Windows has for files and folders, with what other programs put there: read, so that they can be drawn by us.
use crate::image::{from_hbitmap, Pixels};
use crate::subclass::{subclass_next, subclass_remove, subclass_set};
use crate::util::{hwnd, text};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: u32,
    pub text: String,
    /// The letter that chooses it.
    pub letter: Option<char>,
    /// Its name for programs, if it has one: the same in every language.
    pub verb: String,
    pub pic: Option<Pixels>,
    /// What to ask for the menu behind it.
    pub sub: Option<isize>,
    pub off: bool,
    pub on: bool,
    /// What a double click does.
    pub main: bool,
}
/// `None` is a gap.
pub type Line = Option<Entry>;

const FIRST: u32 = 1;
pub struct Native {
    menu: IContextMenu,
    all: HMENU,
    win: HWND,
    /// The number of an entry with a menu behind it, that menu, and its place in the one it is in.
    subs: RefCell<Vec<(u32, isize, u32)>>,
    /// It is the one of another program.
    far: bool,
    /// The names of what was read.
    verbs: RefCell<Vec<(u32, String)>>,
}
impl Drop for Native {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.all) };
    }
}
/// The words without the mark for the letter, and that letter. What follows a tab are keys.
fn words(s: &str) -> (String, Option<char>) {
    let s = s.split('\t').next().unwrap_or_default();
    let (mut out, mut letter, mut c) = (String::new(), None, s.chars());
    while let Some(x) = c.next() {
        match x {
            '&' => match c.next() {
                Some('&') => out.push('&'),
                Some(' ') => out.push_str("& "),
                Some(l) => {
                    letter = l.to_lowercase().next();
                    out.push(l);
                }
                None => {}
            },
            _ => out.push(x),
        }
    }
    (out.trim().into(), letter)
}

impl Native {
    /// Of whatever has this path.
    pub fn of(win: isize, path: &str) -> Result<Native> {
        unsafe { Native::new(hwnd(win), crate::onto::handler(hwnd(win), path)?, CMF_NORMAL) }
    }
    pub(crate) fn new(win: HWND, menu: IContextMenu, flags: u32) -> Result<Native> {
        unsafe {
            // Not `GetKeyState`: the keyboard may belong to another program.
            let more = if GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 { CMF_EXTENDEDVERBS } else { 0 };
            let me = Native { menu, all: CreatePopupMenu()?, win, subs: Default::default(), far: false, verbs: Default::default() };
            me.menu.QueryContextMenu(me.all, 0, FIRST, 0x7fff, flags | more).ok()?;
            Ok(me)
        }
    }
    /// One that lives in another program, which also does what is chosen.
    pub(crate) fn far(win: HWND, menu: IContextMenu) -> Result<Native> {
        let mut me = Native::new(win, menu, CMF_NORMAL)?;
        me.far = true;
        Ok(me)
    }
    /// The pictures of another program arrive without what is transparent. So they are taken from the same menu, made here: `twin`. It takes
    /// a while, and is only asked for when there is a picture that was not seen before.
    pub(crate) fn learn(&self, twin: impl FnOnce() -> Result<Native>) {
        let mine: Vec<Entry> = self.lines(None).into_iter().flatten().filter(|e| e.pic.is_some()).collect();
        if PICS.with_borrow(|p| mine.iter().all(|e| p.contains_key(&e.text))) {
            return;
        }
        let good = twin().map(|t| t.lines(None)).unwrap_or_default();
        PICS.with_borrow_mut(|p| {
            // What the twin does not have stays as it is.
            for e in good.into_iter().flatten().chain(mine) {
                if let Some(pic) = e.pic {
                    p.entry(e.text).or_insert(pic);
                }
            }
        });
    }
    fn tell(&self, m: u32, w: WPARAM, l: LPARAM) {
        unsafe {
            let mut r = LRESULT(0);
            let _ = match self.menu.cast::<IContextMenu3>() {
                Ok(m3) => m3.HandleMenuMsg2(m, w, l, Some(&mut r)),
                Err(_) => self.menu.cast::<IContextMenu2>().and_then(|m2| m2.HandleMenuMsg(m, w, l)),
            };
        }
    }
    fn verb(&self, id: u32, label: &str, last: bool) -> String {
        if !(FIRST..0x8000).contains(&id) {
            return String::new();
        }
        let mut b = [0u16; 128];
        // On the way to another program it must not be null.
        let ask = |how, b: &mut [u16; 128]| unsafe { self.menu.GetCommandString((id - FIRST) as usize, how, Some(&0), PSTR(b.as_mut_ptr() as _), b.len() as u32) };
        let v = if !self.far {
            ask(GCS_VERBW, &mut b).map(|_| text(&b).to_lowercase()).unwrap_or_default()
        } else {
            let letter = ask(GCS_VERBW, &mut b).map(|_| text(&b)).unwrap_or_default();
            whole(&letter, self.subs.borrow().iter().any(|s| s.0 == id), last, |v| self.verbs.borrow().iter().any(|a| a.1 == v)).into()
        };
        // The only one of Windows that has no name.
        if v.is_empty() && label == send_to() {
            return "sendto".into();
        }
        v
    }
    /// The name of an entry for programs.
    pub fn name(&self, id: u32) -> String {
        let known = self.verbs.borrow().iter().find(|v| v.0 == id).map(|v| v.1.clone());
        known.unwrap_or_else(|| self.verb(id, "", false))
    }
    /// The menu behind the entry with this number.
    pub fn behind(&self, id: u32) -> Vec<Line> {
        // On its own, or it would still be borrowed when the menus behind that one are added.
        let sub = self.subs.borrow().iter().find(|s| s.0 == id).map(|s| s.1);
        sub.map_or(vec![], |s| self.lines(Some(s)))
    }
    /// What is in the menu, or in the one behind an entry.
    pub fn lines(&self, within: Option<isize>) -> Vec<Line> {
        let m = within.map_or(self.all, |s| HMENU(s as _));
        if within.is_none() {
            // It may be read again.
            self.subs.borrow_mut().clear();
            self.verbs.borrow_mut().clear();
        }
        let place = self.subs.borrow().iter().find(|s| Some(s.1) == within).map_or(0, |s| s.2);
        // Many are filled only when they are opened.
        self.tell(WM_INITMENUPOPUP, WPARAM(m.0 as usize), LPARAM(place as isize));
        let mut all: Vec<Line> = vec![];
        let count = unsafe { GetMenuItemCount(Some(m)) }.max(0) as u32;
        // For one with a menu behind it that bit is part of a number.
        let gap = |i: &u32| unsafe { GetSubMenu(m, *i as i32).is_invalid() && GetMenuState(m, *i, MF_BYPOSITION) & MF_SEPARATOR.0 != 0 };
        // Where the last part begins.
        let last = (0..count).rev().skip_while(gap).find(gap).unwrap_or(0);
        for i in 0..count {
            let mut b = [0u16; 512];
            let mut n = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_BITMAP | MIIM_STRING | MIIM_DATA | MIIM_CHECKMARKS,
                dwTypeData: PWSTR(b.as_mut_ptr()),
                cch: b.len() as u32 - 1,
                ..Default::default()
            };
            if unsafe { GetMenuItemInfoW(m, i, true, &mut n) }.is_err() {
                continue;
            }
            if n.fType.0 & MFT_SEPARATOR.0 != 0 {
                if all.last().is_some_and(|l| l.is_some()) {
                    all.push(None);
                }
                continue;
            }
            let (text, letter) = words(&text(&b));
            let sub = (!n.hSubMenu.is_invalid()).then_some(n.hSubMenu.0 as isize);
            if let Some(s) = sub {
                self.subs.borrow_mut().push((n.wID, s, i));
            }
            // What lies behind an entry of another program is known by its place, not by a name.
            let verb = if self.far && within.is_some() { String::new() } else { self.verb(n.wID, &text, i >= last) };
            self.verbs.borrow_mut().push((n.wID, verb.clone()));
            // Up to 11 they are signs of Windows; real ones may well be negative.
            let own = [n.hbmpItem, n.hbmpUnchecked].into_iter().find(|b| !(-1..=11).contains(&(b.0 as isize)));
            let pic = own.and_then(|b| match self.far {
                true => PICS.with_borrow(|p| p.get(&text).cloned()).or_else(|| from_hbitmap(HBITMAP(b.0)).map(cut_out)),
                false => from_hbitmap(HBITMAP(b.0)).map(solid),
            });
            all.push(Some(Entry { id: n.wID, letter, verb, text, pic, sub, off: n.fState.0 & MFS_DISABLED.0 != 0, on: n.fState.0 & MFS_CHECKED.0 != 0, main: n.fState.0 & MFS_DEFAULT.0 != 0 }));
        }
        if all.last().is_some_and(|l| l.is_none()) {
            all.pop();
        }
        all
    }
    /// Do what this entry does. The point is where it was chosen.
    pub fn run(&self, id: u32, (x, y): (i32, i32)) -> Result<()> {
        let what = (id - FIRST) as usize;
        let held = |k: VIRTUAL_KEY, flag| if unsafe { GetKeyState(k.0 as i32) } < 0 { flag } else { 0 };
        let i = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE | held(VK_SHIFT, CMIC_MASK_SHIFT_DOWN) | held(VK_CONTROL, CMIC_MASK_CONTROL_DOWN),
            hwnd: self.win,
            lpVerb: PCSTR(what as _),
            lpVerbW: PCWSTR(what as _),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: POINT { x, y },
            ..Default::default()
        };
        unsafe { self.menu.InvokeCommand(&i as *const _ as _) }
    }
    /// Let Windows show it, for those who have it read to them.
    pub fn show(&self, win: isize, (x, y): (i32, i32)) -> Option<u32> {
        unsafe {
            let (h, me) = (hwnd(win), &self.menu as *const _ as usize);
            let _ = subclass_set(h, Some(hear), me, me);
            let n = TrackPopupMenuEx(self.all, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, h, None).0 as u32;
            let _ = subclass_remove(h, Some(hear), me);
            (n >= FIRST).then_some(n)
        }
    }
}
thread_local! {
    /// The pictures of entries, by what they are called.
    static PICS: RefCell<HashMap<String, Pixels>> = RefCell::default();
}
/// A picture that stands on black: take away what reaches it from the edges.
fn cut_out(mut p: Pixels) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    let q = p.bgra.as_chunks_mut::<4>().0;
    let mut next: Vec<usize> = (0..w * h).filter(|i| i % w == 0 || i % w == w - 1 || i / w == 0 || i / w == h - 1).collect();
    while let Some(i) = next.pop() {
        if q[i][3] != 255 {
            continue;
        }
        // At the rim it is darker the less there is of it.
        q[i][3] = q[i][0].max(q[i][1]).max(q[i][2]);
        if q[i][3] == 0 {
            let near = [(i % w > 0).then(|| i - 1), (i % w < w - 1).then(|| i + 1), (i >= w).then(|| i - w), (i + w < w * h).then(|| i + w)];
            next.extend(near.into_iter().flatten());
        }
    }
    p
}
/// An old picture without alpha would not be seen at all.
fn solid(mut p: Pixels) -> Pixels {
    let q = p.bgra.as_chunks_mut::<4>().0;
    if q.iter().all(|c| c[3] == 0) {
        // What it has in the corner is its paper.
        let paper = q.first().copied().unwrap_or_default();
        q.iter_mut().filter(|c| **c != paper).for_each(|c| c[3] = 255);
        q.iter_mut().filter(|c| c[3] == 0).for_each(|c| *c = [0; 4]);
    }
    p
}
/// Of a name only the first letter comes across. So ours are the entries of Windows that can be told by it, by the menu behind them, and
/// by standing in the last part of the menu.
fn whole(letter: &str, sub: bool, last: bool, known: impl Fn(&str) -> bool) -> &'static str {
    match (letter, sub) {
        ("v", true) => "view",
        ("v", false) => "viewcustomwizard",
        ("a", true) => "arrange",
        ("g", true) => "groupby",
        ("N", true) => "new",
        ("W", true) => "windows.share",
        ("p", false) if last => "properties",
        ("D", false) if last => "display",
        ("P", false) if last => "personalize",
        ("r", false) if known("refresh") => "redo",
        ("r", false) => "refresh",
        ("p", false) if known("paste") => "pastelink",
        ("p", false) => "paste",
        ("u", false) => "undo",
        _ => "",
    }
}
/// What "Send to" is called here.
fn send_to() -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetModuleHandleW(w!("shell32.dll")).map_or(0, |m| LoadStringW(Some(m.into()), 30312, PWSTR(b.as_mut_ptr()), b.len() as i32)) };
    words(&String::from_utf16_lossy(&b[..n.max(0) as usize])).0
}
/// Whether somebody has the screen read to them.
pub fn read_aloud() -> bool {
    let mut on = BOOL(0);
    let _ = unsafe { SystemParametersInfoW(SPI_GETSCREENREADER, 0, Some(&mut on as *mut _ as _), Default::default()) };
    on.as_bool()
}
/// Parts of the menu are drawn by whoever put them there.
unsafe extern "system" fn hear(h: HWND, m: u32, w: WPARAM, l: LPARAM, id: usize, data: usize) -> LRESULT {
    match m {
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            let (menu, mut r) = (&*(data as *const IContextMenu), LRESULT(0));
            let done = match menu.cast::<IContextMenu3>() {
                Ok(m3) => m3.HandleMenuMsg2(m, w, l, Some(&mut r)).is_ok(),
                Err(_) => menu.cast::<IContextMenu2>().is_ok_and(|m2| m2.HandleMenuMsg(m, w, l).is_ok()),
            };
            if done {
                return r;
            }
        }
        WM_NCDESTROY => drop(subclass_remove(h, Some(hear), id)),
        _ => {}
    }
    subclass_next(h, m, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_letter_is_enough() {
        let mut all: Vec<&str> = vec![];
        for (l, sub) in [("v", true), ("r", false), ("v", false), ("p", false), ("p", false), ("u", false), ("r", false), ("D", false), ("N", true), ("p", false)] {
            let last = all.contains(&"new");
            let v = whole(l, sub, last, |v| all.contains(&v));
            all.push(v);
        }
        assert_eq!(all, ["view", "refresh", "viewcustomwizard", "paste", "pastelink", "undo", "redo", "", "new", "properties"]);
    }
    #[test]
    fn the_black_around_a_picture_goes() {
        // A white ring on black, with black in it, that touches no edge.
        let (o, x) = ([0, 0, 0, 255], [255, 255, 255, 255]);
        let all = [o, o, o, o, o, o, x, x, x, o, o, x, o, x, o, o, x, x, x, o, o, o, o, o, o];
        let p = cut_out(Pixels { w: 5, h: 5, bgra: all.concat() });
        let clear: Vec<usize> = (0..25).filter(|i| p.bgra[i * 4 + 3] == 0).collect();
        assert_eq!((clear.len(), clear.contains(&12)), (16, false));
    }
    #[implement(IContextMenu)]
    struct Fake;
    impl IContextMenu_Impl for Fake_Impl {
        fn QueryContextMenu(&self, m: HMENU, _: u32, first: u32, _: u32, _: u32) -> HRESULT {
            unsafe {
                let (a, b) = (CreatePopupMenu().unwrap(), CreatePopupMenu().unwrap());
                AppendMenuW(b, MF_STRING, first as usize, w!("In the last")).unwrap();
                AppendMenuW(a, MF_POPUP, b.0 as usize, w!("Second")).unwrap();
                AppendMenuW(m, MF_POPUP, a.0 as usize, w!("First")).unwrap();
            }
            S_OK
        }
        fn InvokeCommand(&self, _: *const CMINVOKECOMMANDINFO) -> Result<()> {
            Ok(())
        }
        fn GetCommandString(&self, _: usize, _: u32, _: *const u32, _: PSTR, _: u32) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
    }
    #[test]
    fn menus_lie_behind_menus() {
        let n = Native::new(HWND::default(), Fake.into(), 0).unwrap();
        let mut now = n.lines(None);
        let mut seen = vec![];
        while let Some(Some(e)) = now.first().cloned() {
            seen.push(e.text.clone());
            now = e.sub.map_or(vec![], |_| n.behind(e.id));
        }
        assert_eq!(seen, ["First", "Second", "In the last"]);
    }
    #[test]
    fn the_letter_is_taken_out() {
        assert_eq!(words("&Apri\tCtrl+O"), ("Apri".into(), Some('a')));
        assert_eq!((words("Taglia & cuci"), words("R&&D"), words("Fine&")), (("Taglia & cuci".into(), None), ("R&D".into(), None), ("Fine".into(), None)));
    }
}
