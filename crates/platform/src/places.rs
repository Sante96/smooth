//! What the window for folders needs to know besides the folder: where to go from it, and where it can be.
use crate::util::hwnd;
use smooth_core::files::ID;
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The name and the path of a folder: one that Windows knows by a name (`shell:Desktop`), or any other. Those are not looked at, they
/// may be on a stick that is not there, or on a server that does not answer.
pub fn named(key: &str) -> Option<(String, String)> {
    if !key.starts_with("shell:") {
        let end = Path::new(key).file_name().map_or(key.trim_end_matches('\\').into(), |n| n.to_string_lossy());
        return Some((end.into(), key.into()));
    }
    unsafe {
        let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(key), None).ok()?;
        let name = |how| i.GetDisplayName(how).map(crate::util::take).ok();
        Some((name(SIGDN_NORMALDISPLAY)?, name(SIGDN_FILESYSPATH)?))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Fixed,
    /// It can be taken away.
    Stick,
    Disc,
    /// On another computer.
    Far,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub letter: char,
    pub kind: Kind,
    pub label: String,
    /// How much is free, and of how much; `None` while that is not known.
    pub room: Option<(u64, u64)>,
}
impl Drive {
    /// Ask the drive itself. Takes a while if it sleeps or is far away. `None` if there is nothing in it.
    pub fn look(self) -> Option<Drive> {
        let root = HSTRING::from(format!("{}:\\", self.letter));
        let (mut free, mut total, mut b) = (0u64, 0u64, [0u16; 64]);
        unsafe {
            // Or Windows asks for a disk to be put in.
            let mut was = Default::default();
            let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut was));
            let there = GetVolumeInformationW(&root, Some(&mut b), None, None, None, None).is_ok();
            let there = GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None).is_ok() && there && total > 0;
            let _ = SetThreadErrorMode(was, None);
            there.then(|| Drive { label: crate::util::text(&b).trim().into(), room: Some((free, total)), ..self })
        }
    }
}
/// All that have a letter, whether something is in them or not. Nothing is asked of them yet.
pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let letters = (b'A'..=b'Z').filter(|l| mask & 1 << (l - b'A') != 0).map(char::from);
    let all = letters.filter_map(|letter| {
        let kind = match unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}:\\"))) } {
            2 => Kind::Stick,
            4 => Kind::Far,
            5 => Kind::Disc,
            3 | 6 => Kind::Fixed,
            _ => return None,
        };
        Some(Drive { letter, kind, label: String::new(), room: None })
    });
    all.collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_have_names() {
        let own = |k: &str| named(k).map(|n| n.0);
        assert_eq!(own(r"D:\gone\there"), Some("there".into()));
        assert_eq!((own("D:\\"), own(r"\\server\share\dir")), (Some("D:".into()), Some("dir".into())));
        assert_eq!(own("shell:NoSuchFolder"), None);
        for k in smooth_core::files::KNOWN {
            assert!(named(k).is_some_and(|(n, p)| !n.is_empty() && Path::new(&p).is_absolute()), "{k}");
        }
    }
    #[test]
    fn the_disk_of_windows_has_room() {
        let c = std::env::var("SystemDrive").unwrap();
        let d = drives().into_iter().find(|d| c.starts_with(d.letter)).unwrap();
        assert!(d.kind == Kind::Fixed && d.room.is_none());
        assert!(d.look().unwrap().room.is_some_and(|(free, all)| free < all));
    }
}
