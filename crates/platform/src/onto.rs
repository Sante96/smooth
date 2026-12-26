//! Places that are drawn by us, but behave like folders of Windows: files can be dropped on them, and they have a menu.
use crate::util::{hwnd, take};
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_RBUTTON, MODIFIERKEYS_FLAGS, SFGAO_FILESYSTEM, SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;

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
    /// The right button asks what to do.
    right: Cell<bool>,
}

/// The object with which Windows does something to what has this path.
pub(crate) unsafe fn handler<T: Interface>(h: HWND, path: &str) -> Result<T> {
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
            self.right.set(keys.contains(MK_RBUTTON));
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
                (Onto::Folder(p), Some(u)) => {
                    let to = || crate::carry::real_folder(&SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None).ok()?);
                    if !self.right.get() && crate::carry::give(|| crate::carry::dropped(d, to()?, e)) {
                        *what = crate::carry::done(e);
                        u.DragLeave()?;
                    } else {
                        u.Drop(d, keys, *at, what)?;
                    }
                }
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
        let t = Target { win, ask: Box::new(ask), helper, data: Default::default(), folders: Default::default(), at: Default::default(), allowed: Default::default(), right: Default::default() };
        RegisterDragDrop(hwnd(win), &IDropTarget::from(t))
    }
}
