//! Places that are drawn by us, but behave like folders of Windows: files can be dropped on them, and they have a menu.
use crate::subclass::{subclass_next, subclass_remove, subclass_set};
use crate::util::{hwnd, take};
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MODIFIERKEYS_FLAGS, SFGAO_FILESYSTEM, SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What becomes of files at some point of the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Onto {
    #[default]
    Nothing,
    /// They go into the folder with this path.
    Folder(String),
    /// The folders are only taken note of.
    Note,
}
/// What is asked of the window, in its pixels.
pub enum Drag<'a> {
    /// They are there. The paths, if all of them are folders.
    Over(i32, i32, &'a [String]),
    /// Whether they could be dropped where they were last.
    Good(bool),
    /// They were let go there.
    Noted(i32, i32, &'a [String]),
    Gone,
}

#[implement(IDropTarget)]
struct Target {
    win: isize,
    ask: Box<dyn Fn(Drag) -> Onto>,
    /// Draws the dragged picture under the pointer.
    helper: Option<IDropTargetHelper>,
    data: RefCell<Option<IDataObject>>,
    folders: RefCell<Vec<String>>,
    /// Where they are, and what Windows does with files there.
    at: RefCell<(Onto, Option<IDropTarget>)>,
    /// What the other program allows.
    allowed: Cell<DROPEFFECT>,
}

/// The object with which Windows does something to what has this path.
unsafe fn handler<T: Interface>(h: HWND, path: &str) -> Result<T> {
    let mut p: *mut ITEMIDLIST = std::ptr::null_mut();
    SHParseDisplayName(&HSTRING::from(path), None, &mut p, 0, None)?;
    let mut last = std::ptr::null_mut();
    let r = SHBindToParent::<IShellFolder>(p, Some(&mut last)).and_then(|up| up.GetUIObjectOf(h, &[last as *const ITEMIDLIST], None));
    ILFree(Some(p));
    r
}
/// The paths, if all of it are folders.
unsafe fn folders(d: &IDataObject) -> Vec<String> {
    let all = || -> Result<Vec<String>> {
        let a: IShellItemArray = SHCreateShellItemArrayFromDataObject(d)?;
        (0..a.GetCount()?)
            .map(|i| {
                let i = a.GetItemAt(i)?;
                let want = SFGAO_FLAGS(SFGAO_FOLDER.0 | SFGAO_FILESYSTEM.0 | SFGAO_STREAM.0);
                // An archive that Windows opens as a folder is a file nevertheless.
                if i.GetAttributes(want)?.0 & want.0 != SFGAO_FOLDER.0 | SFGAO_FILESYSTEM.0 {
                    return Err(E_FAIL.into());
                }
                i.GetDisplayName(SIGDN_FILESYSPATH).map(take)
            })
            .collect()
    };
    all().unwrap_or_default()
}

impl Target {
    fn local(&self, at: &POINTL) -> (i32, i32) {
        let mut p = POINT { x: at.x, y: at.y };
        let _ = unsafe { ScreenToClient(hwnd(self.win), &mut p) };
        (p.x, p.y)
    }
    fn over(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, what: *mut DROPEFFECT) {
        let ((x, y), allowed) = (self.local(at), self.allowed.get());
        let dirs = self.folders.borrow().clone();
        let new = (self.ask)(Drag::Over(x, y, &dirs));
        let (was, mut under) = self.at.borrow().clone();
        let mut e = allowed;
        unsafe {
            if new != was {
                if let Some(u) = under.take() {
                    let _ = u.DragLeave();
                }
                if let (Onto::Folder(p), Some(d)) = (&new, &*self.data.borrow()) {
                    // shortcut: a server that has gone away holds this up, as it does in Explorer; look for it on a thread if it ever hurts.
                    under = handler::<IDropTarget>(hwnd(self.win), p).ok().filter(|u| u.DragEnter(d, keys, *at, &mut e).is_ok());
                }
                self.at.replace((new.clone(), under.clone()));
            } else if let Some(u) = &under {
                if u.DragOver(keys, *at, &mut e).is_err() {
                    e = DROPEFFECT_NONE;
                }
            }
            let e = match new {
                Onto::Folder(_) if under.is_some() => e,
                // Never as if they were moved: the other program would delete them.
                Onto::Note if allowed.0 & DROPEFFECT_LINK.0 != 0 => DROPEFFECT_LINK,
                Onto::Note => DROPEFFECT(allowed.0 & DROPEFFECT_COPY.0),
                _ => DROPEFFECT_NONE,
            };
            (self.ask)(Drag::Good(e != DROPEFFECT_NONE));
            *what = e;
        }
    }
    fn leave(&self) -> (Onto, Option<IDropTarget>) {
        self.data.take();
        self.folders.take();
        (self.ask)(Drag::Gone);
        self.at.take()
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, what: *mut DROPEFFECT) -> Result<()> {
        let d = d.ok()?;
        unsafe {
            self.allowed.set(*what);
            self.data.replace(Some(d.clone()));
            self.folders.replace(folders(d));
            self.over(keys, at, what);
            if let Some(h) = &self.helper {
                let _ = h.DragEnter(hwnd(self.win), d, &POINT { x: at.x, y: at.y }, *what);
            }
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, what: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            self.allowed.set(*what);
            self.over(keys, at, what);
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&POINT { x: at.x, y: at.y }, *what);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        unsafe {
            if let (_, Some(u)) = self.leave() {
                let _ = u.DragLeave();
            }
            if let Some(h) = &self.helper {
                let _ = h.DragLeave();
            }
        }
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, what: *mut DROPEFFECT) -> Result<()> {
        let d = d.ok()?;
        unsafe {
            self.allowed.set(*what);
            let mut e = *what;
            self.over(keys, at, &mut e);
            if let Some(h) = &self.helper {
                let _ = h.Drop(d, &POINT { x: at.x, y: at.y }, e);
            }
            let ((x, y), dirs) = (self.local(at), self.folders.borrow().clone());
            match self.leave() {
                (Onto::Folder(_), Some(u)) => u.Drop(d, keys, *at, what)?,
                (Onto::Note, _) => {
                    (self.ask)(Drag::Noted(x, y, &dirs));
                    *what = e;
                }
                _ => *what = DROPEFFECT_NONE,
            }
        }
        Ok(())
    }
}
/// Let files be dropped on what is drawn in a window.
pub fn accept(win: isize, ask: impl Fn(Drag) -> Onto + 'static) -> Result<()> {
    unsafe {
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t = Target { win, ask: Box::new(ask), helper, data: Default::default(), folders: Default::default(), at: Default::default(), allowed: Default::default() };
        RegisterDragDrop(hwnd(win), &IDropTarget::from(t))
    }
}

/// What was chosen in the menu of Windows and is for us to do.
#[derive(Debug, PartialEq)]
pub enum Chosen {
    Open,
    Tab,
    Window,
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
/// The menu that Windows has for this, at a point of the screen. What is chosen is done, unless it is for us.
pub fn menu(win: isize, path: &str, x: i32, y: i32) -> Result<Option<Chosen>> {
    const FIRST: u32 = 1;
    unsafe {
        let h = hwnd(win);
        let menu: IContextMenu = handler(h, path)?;
        let m = CreatePopupMenu()?;
        let r = (|| {
            menu.QueryContextMenu(m, 0, FIRST, 0x7fff, CMF_NORMAL).ok()?;
            let me = &menu as *const _ as usize;
            let _ = subclass_set(h, Some(hear), me, me);
            let n = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, h, None).0 as u32;
            let _ = subclass_remove(h, Some(hear), me);
            if n < FIRST {
                return Ok(None);
            }
            let mut b = [0u16; 128];
            let verb = menu.GetCommandString((n - FIRST) as usize, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), b.len() as u32).map(|_| crate::util::text(&b)).unwrap_or_default();
            match verb.to_lowercase().as_str() {
                "open" | "explore" => return Ok(Some(Chosen::Open)),
                "opennewtab" => return Ok(Some(Chosen::Tab)),
                "opennewwindow" => return Ok(Some(Chosen::Window)),
                _ => {}
            }
            let what = (n - FIRST) as usize;
            let i = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                hwnd: h,
                lpVerb: PCSTR(what as _),
                lpVerbW: PCWSTR(what as _),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: POINT { x, y },
                ..Default::default()
            };
            menu.InvokeCommand(&i as *const _ as _)?;
            Ok(None)
        })();
        let _ = DestroyMenu(m);
        r
    }
}
