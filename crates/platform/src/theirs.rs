//! The lists of files that belong to Explorer: the desktop, and those in its windows. Everything here goes through what Windows offers to
//! other programs for it (`IShellWindows`); nothing of ours runs inside Explorer.
use crate::carry::{self, Task};
use crate::marks::{role, state, up};
use crate::menus::Native;
use crate::places::property;
use crate::util::{hwnd, id, take};
use crate::wins::class;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The list of Explorer that is seen at this place. Quick, because every click may wait for it.
pub fn list_at(x: i32, y: i32) -> Option<isize> {
    unsafe {
        let h = WindowFromPoint(POINT { x, y });
        let list = match class(h).as_str() {
            "SysListView32" => ["Progman", "WorkerW"].as_slice(),
            "DirectUIHWND" => &["CabinetWClass"],
            _ => return None,
        };
        let up = GetParent(h).ok().filter(|p| class(*p) == "SHELLDLL_DefView")?;
        list.contains(&class(GetAncestor(up, GA_ROOT)).as_str()).then(|| id(h))
    }
}

/// Whether the desktop itself is seen there.
pub fn desktop_at(x: i32, y: i32) -> bool {
    list_at(x, y).is_some_and(|h| class(hwnd(h)) == "SysListView32")
}

/// What a click there means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// The files that are selected.
    Files,
    /// The folder.
    Folder,
    /// Something that only Windows has a menu for.
    Other,
}

pub struct Theirs {
    browser: IShellBrowser,
    view: IShellView,
    list: IFolderView2,
    pub desktop: bool,
    pub root: isize,
}
impl Theirs {
    /// The one this window belongs to.
    pub fn of(h: isize) -> Option<Theirs> {
        unsafe {
            let up = GetParent(hwnd(h)).ok()?;
            let root = GetAncestor(up, GA_ROOT);
            let desktop = class(root) != "CabinetWClass";
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
            let open = |d: IDispatch| {
                let browser: IShellBrowser = d.cast::<IServiceProvider>().ok()?.QueryService(&SID_STopLevelBrowser).ok()?;
                let view = browser.QueryActiveShellView().ok()?;
                // Tabs are browsers of their own in the same window.
                (view.GetWindow().ok()? == up).then_some(())?;
                Some(Theirs { list: view.cast().ok()?, browser, view, desktop, root: id(root) })
            };
            if desktop {
                let mut n = 0;
                return open(all.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut n, SWFO_NEEDDISPATCH).ok()?);
            }
            (0..all.Count().ok()?).find_map(|i| open(all.Item(&VARIANT::from(i)).ok()?))
        }
    }
    /// Select what is there, as a click with the right button does.
    pub fn pick(&self, x: i32, y: i32) -> Hit {
        unsafe {
            let (mut a, mut child) = (None, VARIANT::default());
            if AccessibleObjectFromPoint(POINT { x, y }, &mut a, &mut child).is_err() {
                return Hit::Other;
            }
            let Some(mut a): Option<IAccessible> = a else { return Hit::Other };
            const SELECTED: u32 = STATE_SYSTEM_SELECTED;
            // The desktop only counts its files.
            if i32::try_from(&child).is_ok_and(|n| n > 0) {
                let is = a.get_accState(&child).ok().and_then(|v| i32::try_from(&v).ok()).unwrap_or_default() as u32;
                if is & SELECTED == 0 && a.accSelect(SELFLAG_TAKESELECTION as i32, &child).is_err() {
                    return Hit::Other;
                }
                return Hit::Files;
            }
            // A picture and a name lie in their file.
            for _ in 0..12 {
                match role(&a) {
                    ROLE_SYSTEM_LISTITEM => {
                        if state(&a) & SELECTED == 0 && a.accSelect(SELFLAG_TAKESELECTION as i32, &VARIANT::from(CHILDID_SELF as i32)).is_err() {
                            return Hit::Other;
                        }
                        return Hit::Files;
                    }
                    ROLE_SYSTEM_SPLITBUTTON | ROLE_SYSTEM_COLUMNHEADER | ROLE_SYSTEM_SCROLLBAR => return Hit::Other,
                    ROLE_SYSTEM_LIST | ROLE_SYSTEM_WINDOW => break,
                    _ => {}
                }
                let Some(next) = up(&a) else { break };
                a = next;
            }
            let _ = self.view.SelectItem(std::ptr::null(), SVSI_DESELECTOTHERS.0 as u32);
            Hit::Folder
        }
    }
    /// Bring its window forward, which a click does as well.
    pub fn front(&self) {
        unsafe {
            if GetForegroundWindow() != hwnd(self.root) {
                crate::util::earn_foreground();
                let _ = SetForegroundWindow(hwnd(self.root));
            }
        }
    }
    /// The menu of the files is made here, that of the folder by Explorer: only there does it know how to sort and to look.
    pub fn menu(&self, win: isize, files: bool) -> Result<Native> {
        unsafe {
            if !files {
                let menu = Native::far(hwnd(win), self.view.GetItemObject(SVGIO_BACKGROUND)?)?;
                menu.learn(|| {
                    let here: IShellItem = self.list.GetFolder()?;
                    Native::new(hwnd(win), here.BindToHandler::<_, IShellFolder>(None, &BHID_SFObject)?.CreateViewObject(hwnd(win))?, CMF_NORMAL)
                });
                return Ok(menu);
            }
            let menu = self.selected()?.BindToHandler(None, &BHID_SFUIObject)?;
            Native::new(hwnd(win), menu, CMF_NORMAL | CMF_CANRENAME)
        }
    }
    fn selected(&self) -> Result<IShellItemArray> {
        unsafe { SHCreateShellItemArrayFromDataObject(&self.list.Items::<IDataObject>(SVGIO_SELECTION)?) }
    }
    /// The path of what is selected, if that is one folder.
    pub fn folder(&self) -> Option<String> {
        unsafe {
            let all = self.selected().ok()?;
            if all.GetCount().ok()? != 1 {
                return None;
            }
            let i = all.GetItemAt(0).ok()?;
            let is = i.GetAttributes(SFGAO_FLAGS(SFGAO_FOLDER.0 | SFGAO_STREAM.0 | SFGAO_LINK.0)).ok()?;
            (is.0 & (SFGAO_FOLDER.0 | SFGAO_STREAM.0 | SFGAO_LINK.0) == SFGAO_FOLDER.0).then(|| i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok().map(take))?
        }
    }
    /// The same, and where a link leads that is selected. The link says so itself: the folder may be far away.
    pub fn way(&self) -> Option<String> {
        // Its pages are only shown by the window of Windows.
        const CONTROL: &str = "::{26EE0668";
        let link = || unsafe {
            let all = self.selected().ok()?;
            let i: IShellItem2 = all.GetItemAt(0).ok().filter(|_| all.GetCount().is_ok_and(|n| n == 1))?.cast().ok()?;
            let is = SFGAO_FLAGS(i.GetUInt32(&property(w!("System.Link.TargetSFGAOFlags"))).ok()?);
            (is.contains(SFGAO_FOLDER) && !is.contains(SFGAO_STREAM)).then(|| i.GetString(&property(w!("System.Link.TargetParsingPath"))).ok().map(take))?
        };
        self.folder().or_else(link).filter(|p| !p.to_uppercase().starts_with(CONTROL))
    }
    /// Go into the folder that is selected, in the same window.
    pub fn enter(&self) -> Result<()> {
        unsafe {
            let p = SHGetIDListFromObject(&self.selected()?.GetItemAt(0)?)?;
            let r = self.browser.BrowseObject(p, SBSP_SAMEBROWSER | SBSP_ABSOLUTE);
            CoTaskMemFree(Some(p as _));
            r
        }
    }
    /// What it takes to delete what is selected.
    pub fn erase(&self) -> Option<Task> {
        let here: IShellItem = unsafe { self.list.GetFolder() }.ok()?;
        let bin = unsafe { here.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) }.map(take).is_ok_and(|p| p.eq_ignore_ascii_case(smooth_core::files::BIN));
        carry::erased(&self.selected().ok()?, false, bin)
    }
    /// What it takes to put here what is on the clipboard.
    pub fn paste(&self) -> Option<Task> {
        carry::pasted(carry::real_folder(&unsafe { self.list.GetFolder::<IShellItem>() }.ok()?)?)
    }
    /// The archives that are selected.
    pub fn unpack(&self, owner: isize) -> Result<()> {
        carry::unpack(&self.selected()?, owner)
    }
    /// Let the user type another name.
    pub fn rename(&self) -> Result<()> {
        unsafe { self.list.DoRename() }
    }
    /// Cut, copy or delete what is selected. Explorer does it, so it shows what is cut, and it goes on without us.
    pub fn order(&self, verb: PCSTR) -> Result<()> {
        unsafe {
            let menu: IContextMenu = self.view.GetItemObject(SVGIO_SELECTION)?;
            let m = CreatePopupMenu()?;
            // It is filled, and says that it was not.
            let _ = menu.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL);
            let what = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: self.view.GetWindow()?, lpVerb: verb, nShow: SW_SHOWNORMAL.0, ..Default::default() };
            let done = menu.InvokeCommand(&what);
            let _ = DestroyMenu(m);
            done
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::OleInitialize;
    /// Only reads. Needs a desktop with at least one file.
    #[test]
    #[ignore]
    fn the_desktop_has_a_menu() {
        unsafe {
            OleInitialize(None).unwrap();
            let top = FindWindowW(w!("Progman"), None).unwrap();
            let view = FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None).unwrap();
            let list = FindWindowExW(Some(view), None, w!("SysListView32"), None).unwrap();
            let d = Theirs::of(id(list)).unwrap();
            assert!(d.desktop && d.root == id(top));
            let verbs: Vec<String> = d.menu(0, false).unwrap().lines(None).into_iter().flatten().map(|e| e.verb).collect();
            for v in ["view", "arrange", "refresh", "new", "display", "personalize"] {
                assert_eq!(verbs.iter().filter(|a| *a == v).count(), 1, "{v} in {verbs:?}");
            }
            assert!(carry::real_folder(&d.list.GetFolder::<IShellItem>().unwrap()).is_some_and(|p| p.is_dir()));
            // Asked for between the two clicks of a double click.
            let t = std::time::Instant::now();
            let _ = Theirs::of(id(list)).unwrap().way();
            println!("what is selected: {:?}", t.elapsed());
            // Its files are numbers, not objects: `pick` counts on it.
            let mut a: Option<IAccessible> = None;
            AccessibleObjectFromWindow(list, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut a as *mut _ as _).unwrap();
            let (a, one) = (a.unwrap(), VARIANT::from(1));
            assert_eq!(i32::try_from(&a.get_accRole(&one).unwrap()).unwrap() as u32, ROLE_SYSTEM_LISTITEM);
            let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
            a.accLocation(&mut x, &mut y, &mut w, &mut h, &one).unwrap();
            assert_eq!(i32::try_from(&a.accHitTest(x + w / 2, y + 8).unwrap()).unwrap(), 1);
        }
    }
}
