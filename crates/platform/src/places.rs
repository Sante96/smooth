//! What the window for folders needs to know besides the folder: where to go from it, and where it can be.
use crate::util::hwnd;
use smooth_core::files::{ID, KNOWN, THIS_PC};
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};
use windows::Win32::System::SystemServices::{SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_HASSUBFOLDER, SFGAO_STREAM};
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

/// What to remember of this folder: the name Windows has for it, if there is one, or its path.
pub fn key(path: &str) -> String {
    KNOWN.iter().find(|k| named(k).is_some_and(|n| n.1.eq_ignore_ascii_case(path))).map_or(path.into(), |k| k.to_string())
}

/// A property of Windows by its name.
pub(crate) fn property(name: PCWSTR) -> PROPERTYKEY {
    let mut k = PROPERTYKEY::default();
    let _ = unsafe { PSGetPropertyKeyFromName(name, &mut k) };
    k
}
/// Everything in a place of Windows, one after the other.
fn each(place: Result<IShellItem>, mut f: impl FnMut(&IShellItem2)) -> Result<()> {
    unsafe {
        let i = place?;
        let all: IEnumShellItems = i.BindToHandler(None, &BHID_EnumItems)?;
        let mut one = [None];
        while all.Next(&mut one, None).is_ok() {
            let Some(i) = one[0].take() else { break };
            if let Ok(i) = i.cast() {
                f(&i);
            }
        }
    }
    Ok(())
}
fn at(path: &str) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}
fn words(i: &IShellItem2, how: SIGDN) -> Option<String> {
    unsafe { i.GetDisplayName(how) }.map(crate::util::take).ok()
}

/// What Windows remembers of the folders and files that were used.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Used {
    /// Folders that somebody pinned, and others that are used a lot. Paths.
    pub pinned: Vec<String>,
    pub often: Vec<String>,
    /// Files, the last one first, and when that was.
    pub files: Vec<(String, i64)>,
}
/// Takes a moment. Empty where Windows was told to remember nothing.
pub fn used() -> Used {
    let mut u = Used::default();
    let (pinned, when) = (property(w!("System.Home.IsPinned")), property(w!("System.DateAccessed")));
    let _ = each(at("shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}"), |i| unsafe {
        let Some(path) = words(i, SIGDN_FILESYSPATH) else { return };
        let kind = i.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM).unwrap_or(SFGAO_FLAGS(0));
        if i.GetBool(&pinned).is_ok_and(|b| b.as_bool()) {
            u.pinned.push(path);
        } else if kind == SFGAO_FOLDER {
            u.often.push(path);
        } else {
            let t = i.GetFileTime(&when).map_or(0, |t| (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64);
            u.files.push((path, t / 10_000_000 - 11_644_473_600));
        }
    });
    u.files.sort_by_key(|f| -f.1);
    u
}
/// The name and the path of everything else that File Explorer has on the left, such as clouds and the network, and of what is
/// connected without a letter, such as phones.
pub fn tree() -> Vec<(String, String)> {
    const HOMES: [&str; 3] = [THIS_PC, "::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}", "::{679F85CB-0220-4080-B29B-5540CC05AAB6}"];
    let (mut v, pinned) = (vec![], property(w!("System.IsPinnedToNameSpaceTree")));
    // Some drives are there too, but those are known already.
    let new = |p: &(String, String)| !p.1.ends_with(":\\") && !HOMES.iter().any(|h| h.eq_ignore_ascii_case(&p.1));
    let mut add = |i: &IShellItem2| v.extend(words(i, SIGDN_NORMALDISPLAY).zip(words(i, SIGDN_DESKTOPABSOLUTEPARSING)).filter(new));
    let _ = each(unsafe { SHGetKnownFolderItem(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) }, |i| {
        if unsafe { i.GetBool(&pinned) }.is_ok_and(|b| b.as_bool()) {
            add(i);
        }
    });
    let _ = each(at(THIS_PC), |i| {
        if words(i, SIGDN_FILESYSPATH).is_none() {
            add(i);
        }
    });
    v
}

/// A folder in another one.
#[derive(Clone, Debug, PartialEq)]
pub struct Kid {
    pub name: String,
    pub path: String,
    /// Whether there are folders in it as well.
    pub more: bool,
}
/// The folders in this one, as Windows names and sorts them. Takes as long as the disk does, or the server.
pub fn folders(path: &str) -> Vec<Kid> {
    let mut v = vec![];
    let _ = (|| unsafe {
        let dir: IShellFolder = at(path)?.BindToHandler(None, &BHID_SFObject)?;
        let mut all = None;
        dir.EnumObjects(HWND::default(), SHCONTF_FOLDERS.0 as u32, &mut all).ok()?;
        let Some(all) = all else { return Ok(()) };
        let mut one = [std::ptr::null_mut()];
        while all.Next(&mut one, None) == S_OK {
            let i: Result<IShellItem2> = SHCreateItemWithParent(None, &dir, one[0]);
            CoTaskMemFree(Some(one[0] as _));
            let Ok(i) = i else { continue };
            // Archives count as folders too, but they are files.
            let is = i.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM | SFGAO_HASSUBFOLDER).unwrap_or(SFGAO_FLAGS(0));
            if is.contains(SFGAO_STREAM) || !is.contains(SFGAO_FOLDER) {
                continue;
            }
            if let Some((name, path)) = words(&i, SIGDN_NORMALDISPLAY).zip(words(&i, SIGDN_DESKTOPABSOLUTEPARSING)) {
                v.push(Kid { name, path, more: is.contains(SFGAO_HASSUBFOLDER) });
            }
        }
        Ok::<_, Error>(())
    })();
    v.sort_by(|a, b| unsafe { StrCmpLogicalW(&HSTRING::from(&a.name), &HSTRING::from(&b.name)) }.cmp(&0));
    v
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
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    #[test]
    fn folders_have_names() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let own = |k: &str| named(k).map(|n| n.0);
        assert_eq!(own(r"D:\gone\there"), Some("there".into()));
        assert_eq!((own("D:\\"), own(r"\\server\share\dir")), (Some("D:".into()), Some("dir".into())));
        assert_eq!(own("shell:NoSuchFolder"), None);
        for k in smooth_core::files::KNOWN {
            assert!(named(k).is_some_and(|(n, p)| !n.is_empty() && Path::new(&p).is_absolute()), "{k}");
        }
    }
    #[test]
    fn windows_tells_what_was_used_and_what_there_is() {
        std::thread::spawn(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let t = std::time::Instant::now();
            let u = used();
            let a = t.elapsed();
            let all = tree();
            // Only how many: whose they are is nobody's business.
            println!("{} pinned, {} often, {} files in {a:?}; {} more in {:?}", u.pinned.len(), u.often.len(), u.files.len(), all.len(), t.elapsed() - a);
            assert!(u.files.windows(2).all(|f| f[0].1 >= f[1].1) && u.pinned.iter().chain(&u.often).all(|p| Path::new(p).is_absolute()));
            assert!(all.iter().all(|(n, p)| !n.is_empty() && !p.is_empty() && !p.eq_ignore_ascii_case(THIS_PC)));
            assert!(named(KNOWN[0]).is_some_and(|n| key(&n.1) == KNOWN[0]) && key(r"C:\gone") == r"C:\gone");
        })
        .join()
        .unwrap();
    }
    #[test]
    fn folders_have_folders() {
        std::thread::spawn(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let dir = std::env::temp_dir().join(format!("smooth-kids-{}", std::process::id()));
            for d in ["10", "9\\in", "b"] {
                std::fs::create_dir_all(dir.join(d)).unwrap();
            }
            std::fs::write(dir.join("a.txt"), "").unwrap();
            let all = folders(&dir.to_string_lossy());
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(all.iter().map(|k| (k.name.as_str(), k.more)).collect::<Vec<_>>(), [("9", true), ("10", false), ("b", false)]);
            assert!(Path::new(&all[0].path).is_absolute() && folders(r"Q:\gone").is_empty());
        })
        .join()
        .unwrap();
    }
    #[test]
    fn the_disk_of_windows_has_room() {
        let c = std::env::var("SystemDrive").unwrap();
        let d = drives().into_iter().find(|d| c.starts_with(d.letter)).unwrap();
        assert!(d.kind == Kind::Fixed && d.room.is_none());
        assert!(d.look().unwrap().room.is_some_and(|(free, all)| free < all));
    }
}
