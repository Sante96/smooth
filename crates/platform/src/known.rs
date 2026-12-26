//! Our lists among the open folders that Windows keeps count of. A program that wants a file shown in its folder has Windows open the
//! folder, then waits here for its window, up to 20 seconds, to select the file in it.
use crate::util::hwnd;
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Only where folders of other programs come to us. For everything else nobody has to know.
pub static KNOWN: AtomicBool = AtomicBool::new(false);

/// Whoever finds the window here asks it for its list. That has to happen on the thread of the list, so it is not agile.
#[implement(IWebBrowserApp, IServiceProvider, Agile = false)]
struct Door(IExplorerBrowser, isize);
fn no<T>() -> Result<T> {
    Err(E_NOTIMPL.into())
}
impl IServiceProvider_Impl for Door_Impl {
    fn QueryService(&self, service: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        unsafe {
            if let Ok(p) = self.0.cast::<IServiceProvider>() {
                if (p.vtable().QueryService)(p.as_raw(), service, iid, out).is_ok() {
                    return Ok(());
                }
            }
            self.0.query(iid, out).ok()
        }
    }
}
impl IDispatch_Impl for Door_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        Err(DISP_E_UNKNOWNNAME.into())
    }
    fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> {
        Err(DISP_E_MEMBERNOTFOUND.into())
    }
}

impl IWebBrowser_Impl for Door_Impl {
    fn GoBack(&self) -> Result<()> {
        no()
    }
    fn GoForward(&self) -> Result<()> {
        no()
    }
    fn GoHome(&self) -> Result<()> {
        no()
    }
    fn GoSearch(&self) -> Result<()> {
        no()
    }
    fn Navigate(&self, _: &BSTR, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT) -> Result<()> {
        no()
    }
    fn Refresh(&self) -> Result<()> {
        no()
    }
    fn Refresh2(&self, _: *const VARIANT) -> Result<()> {
        no()
    }
    fn Stop(&self) -> Result<()> {
        no()
    }
    fn Application(&self) -> Result<IDispatch> {
        no()
    }
    fn Parent(&self) -> Result<IDispatch> {
        no()
    }
    fn Container(&self) -> Result<IDispatch> {
        no()
    }
    fn Document(&self) -> Result<IDispatch> {
        unsafe { self.0.GetCurrentView::<IShellView>()?.GetItemObject(SVGIO_BACKGROUND) }
    }
    fn TopLevelContainer(&self) -> Result<VARIANT_BOOL> {
        no()
    }
    fn Type(&self) -> Result<BSTR> {
        no()
    }
    fn Left(&self) -> Result<i32> {
        no()
    }
    fn SetLeft(&self, _: i32) -> Result<()> {
        no()
    }
    fn Top(&self) -> Result<i32> {
        no()
    }
    fn SetTop(&self, _: i32) -> Result<()> {
        no()
    }
    fn Width(&self) -> Result<i32> {
        no()
    }
    fn SetWidth(&self, _: i32) -> Result<()> {
        no()
    }
    fn Height(&self) -> Result<i32> {
        no()
    }
    fn SetHeight(&self, _: i32) -> Result<()> {
        no()
    }
    fn LocationName(&self) -> Result<BSTR> {
        no()
    }
    fn LocationURL(&self) -> Result<BSTR> {
        no()
    }
    fn Busy(&self) -> Result<VARIANT_BOOL> {
        no()
    }
}
impl IWebBrowserApp_Impl for Door_Impl {
    fn Quit(&self) -> Result<()> {
        unsafe { PostMessageW(Some(hwnd(self.1)), WM_CLOSE, WPARAM(0), LPARAM(0)) }
    }
    fn ClientToWindow(&self, _: *mut i32, _: *mut i32) -> Result<()> {
        no()
    }
    fn PutProperty(&self, _: &BSTR, _: &VARIANT) -> Result<()> {
        no()
    }
    fn GetProperty(&self, _: &BSTR) -> Result<VARIANT> {
        no()
    }
    fn Name(&self) -> Result<BSTR> {
        no()
    }
    fn HWND(&self) -> Result<SHANDLE_PTR> {
        Ok(SHANDLE_PTR(self.1))
    }
    fn FullName(&self) -> Result<BSTR> {
        no()
    }
    fn Path(&self) -> Result<BSTR> {
        no()
    }
    fn Visible(&self) -> Result<VARIANT_BOOL> {
        Ok(VARIANT_TRUE)
    }
    fn SetVisible(&self, _: VARIANT_BOOL) -> Result<()> {
        no()
    }
    fn StatusBar(&self) -> Result<VARIANT_BOOL> {
        no()
    }
    fn SetStatusBar(&self, _: VARIANT_BOOL) -> Result<()> {
        no()
    }
    fn StatusText(&self) -> Result<BSTR> {
        no()
    }
    fn SetStatusText(&self, _: &BSTR) -> Result<()> {
        no()
    }
    fn ToolBar(&self) -> Result<i32> {
        no()
    }
    fn SetToolBar(&self, _: i32) -> Result<()> {
        no()
    }
    fn MenuBar(&self) -> Result<VARIANT_BOOL> {
        no()
    }
    fn SetMenuBar(&self, _: VARIANT_BOOL) -> Result<()> {
        no()
    }
    fn FullScreen(&self) -> Result<VARIANT_BOOL> {
        no()
    }
    fn SetFullScreen(&self, _: VARIANT_BOOL) -> Result<()> {
        no()
    }
}

#[derive(Default)]
pub(crate) struct Listed(Cell<Option<i32>>);
impl Listed {
    /// The list `eb` in the window `h` shows this folder now.
    pub(crate) fn at(&self, eb: &IExplorerBrowser, h: isize, i: &IShellItem) {
        if KNOWN.load(Relaxed) {
            let _ = self.tell(eb, h, i);
        }
    }
    fn tell(&self, eb: &IExplorerBrowser, h: isize, i: &IShellItem) -> Result<()> {
        unsafe {
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
            let n = match self.0.get() {
                Some(n) => n,
                None => {
                    let door: IWebBrowserApp = Door(eb.clone(), h).into();
                    all.Register(&door, hwnd(h).0 as i32, SWC_BROWSER)?
                }
            };
            self.0.set(Some(n));
            let p = SHGetIDListFromObject(i)?;
            let at = InitVariantFromBuffer(p as _, ILGetSize(Some(p)));
            CoTaskMemFree(Some(p as _));
            all.OnNavigate(n, &at?)
        }
    }
    pub(crate) fn gone(&self) {
        if let Some(n) = self.0.take() {
            let _ = unsafe { CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL).and_then(|all| all.Revoke(n)) };
        }
    }
}
