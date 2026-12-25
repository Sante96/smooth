//! What the window for folders needs to know besides the folder: where to go from it, and where it can be.
use crate::util::hwnd;
use smooth_core::files::ID;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Desktop, Downloads, Documents, Pictures, Music and Videos, each with its name and path.
pub fn known() -> Vec<Option<(String, String)>> {
    let all = [FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Documents, FOLDERID_Pictures, FOLDERID_Music, FOLDERID_Videos];
    let all = all.into_iter().map(|id| unsafe {
        let i: IShellItem = SHGetKnownFolderItem(&id, KF_FLAG_DEFAULT, None).ok()?;
        let name = |how| i.GetDisplayName(how).map(crate::util::take).ok();
        Some((name(SIGDN_NORMALDISPLAY)?, name(SIGDN_FILESYSPATH)?))
    });
    all.collect()
}
/// The letters of the drives that are somewhere else.
pub fn remote() -> Vec<char> {
    const REMOTE: u32 = 4;
    let mask = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z').filter(|l| mask & 1 << (l - b'A') != 0).map(char::from).filter(|l| unsafe { GetDriveTypeW(&HSTRING::from(format!("{l}:\\"))) } == REMOTE).collect()
}
/// The part of a screen that is free for windows: x, y, width, height.
pub fn free(monitor: isize) -> Option<[i32; 4]> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let r = unsafe { GetMonitorInfoW(HMONITOR(monitor as _), &mut i) }.as_bool().then_some(i.rcWork)?;
    Some([r.left, r.top, r.right - r.left, r.bottom - r.top])
}
/// Where a window is when it does not fill the screen: x, y, width, height.
pub fn normal(h: isize) -> Option<[i32; 4]> {
    unsafe {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(hwnd(h), &mut p).ok()?;
        let r = p.rcNormalPosition;
        // It is counted from the free part of the screen.
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut i);
        let (dx, dy) = (i.rcWork.left - i.rcMonitor.left, i.rcWork.top - i.rcMonitor.top);
        Some([r.left + dx, r.top + dy, r.right - r.left, r.bottom - r.top])
    }
}
pub fn high_contrast() -> bool {
    let mut c = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, c.cbSize, Some(&mut c as *mut _ as _), Default::default()) }.is_ok() && c.dwFlags.contains(HCF_HIGHCONTRASTON)
}
/// On the bar the window is one of the folders, not of the program that draws the bar.
pub fn dress(h: isize) {
    unsafe {
        if let Ok(s) = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd(h)) {
            let _ = s.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(ID));
        }
        for (size, which) in [(SHGSI_SMALLICON, ICON_SMALL), (SHGSI_LARGEICON, ICON_BIG)] {
            let mut i = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
            if SHGetStockIconInfo(SIID_FOLDER, SHGSI_ICON | size, &mut i).is_ok() {
                SendMessageW(hwnd(h), WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(i.hIcon.0 as isize)));
            }
        }
    }
}
