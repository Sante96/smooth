//! The desktop picture: which it is, what it looks like, and changing it.
use crate::image::{self, Pixels};
use crate::util::{hwnd, take, thread};
use crate::wins::{class, pid};
use crate::Post;
use windows::core::*;
use windows::Win32::Foundation::{HWND, POINT, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// The screen at a point of the desktop, by the name this interface has for it.
fn monitor(d: &IDesktopWallpaper, x: i32, y: i32) -> Option<HSTRING> {
    unsafe {
        let all: Vec<HSTRING> = (0..d.GetMonitorDevicePathCount().ok()?).filter_map(|i| Some(HSTRING::from(take(d.GetMonitorDevicePathAt(i).ok()?)))).collect();
        let rects: Vec<RECT> = all.iter().map(|m| d.GetMonitorRECT(m).unwrap_or_default()).collect();
        rects.iter().position(|r| holds(r, x, y)).map(|i| all[i].clone())
    }
}
fn holds(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// The picture shown at a point of the desktop, or a plain colour if there is none.
pub enum Picture {
    File(String),
    Colour(u8, u8, u8),
    /// What a live wallpaper shows at this moment.
    Frame(Pixels),
}

/// The window behind the desktop icons, if another program draws there: Wallpaper Engine and its like. Windows
/// knows nothing about their picture.
pub fn live() -> Option<isize> {
    unsafe {
        let next = |parent: Option<HWND>, after: Option<HWND>| FindWindowExW(parent, after, w!("WorkerW"), PCWSTR::null()).ok();
        let progman = FindWindowW(w!("Progman"), PCWSTR::null()).ok()?;
        // Inside of Progman since Windows 11 24H2, next to it before.
        let old = std::iter::successors(next(None, None), |h| next(None, Some(*h)));
        let foreign = |h: &HWND| {
            let child = GetWindow(*h, GW_CHILD).ok();
            std::iter::successors(child, |c| GetWindow(*c, GW_HWNDNEXT).ok()).any(|c| pid(c) != pid(progman) && class(c) != "SHELLDLL_DefView" && IsWindowVisible(c).as_bool())
        };
        let shell = |h: &HWND| pid(*h) == pid(progman) && IsWindowVisible(*h).as_bool();
        next(Some(progman), None).into_iter().chain(old).filter(shell).find(foreign).map(|h| h.0 as isize)
    }
}
/// The upper `most` rows of it, and where it is.
fn grab(most: i32) -> Option<(Pixels, RECT)> {
    let h = hwnd(live()?);
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        let screen = GetDC(None);
        let (dc, b) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, r.right - r.left, most.min(r.bottom - r.top)));
        ReleaseDC(None, screen);
        let was = SelectObject(dc, b.into());
        let ok = PrintWindow(h, dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        SelectObject(dc, was);
        let all = image::from_hbitmap(b).filter(|_| ok);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(dc);
        Some((all?, r))
    }
}
/// The part of it on the monitor at a point.
pub fn frame(x: i32, y: i32) -> Option<Pixels> {
    let (all, r) = grab(i32::MAX)?;
    unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut i);
        let within = |v: i32, max: u32| v.clamp(0, max as i32) as usize;
        let (left, right) = (within(i.rcMonitor.left - r.left, all.w), within(i.rcMonitor.right - r.left, all.w));
        let (top, bottom) = (within(i.rcMonitor.top - r.top, all.h), within(i.rcMonitor.bottom - r.top, all.h));
        let mut bgra: Vec<u8> = all.bgra.chunks_exact(all.w as usize * 4).take(bottom).skip(top).flat_map(|l| &l[left * 4..right * 4]).copied().collect();
        // Black all over: it does not let itself be read.
        if bgra.as_chunks::<4>().0.iter().all(|p| p[..3] == [0; 3]) {
            return None;
        }
        bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        Some(Pixels { w: (right - left) as u32, h: (bottom - top) as u32, bgra })
    }
}

/// Tells when a live wallpaper is another one: nobody else does. Looks at a strip along its upper edge only, which costs next to nothing.
pub struct Watch {
    last: Vec<u8>,
    /// It has changed, and perhaps is still fading over.
    stir: bool,
    /// How many times it may still ask for a look at all of the picture. A film would ask for ever.
    left: f32,
}
impl Default for Watch {
    fn default() -> Self {
        Watch { last: vec![], stir: false, left: 8.0 }
    }
}
impl Watch {
    /// Twice a second. Whether the whole picture is worth a look.
    pub fn look(&mut self) -> bool {
        grab(48).is_some_and(|(p, _)| self.news(cells(&p)))
    }
    fn news(&mut self, now: Vec<u8>) -> bool {
        self.left = (self.left + 1.0 / 60.0).min(8.0);
        // Black all over while one goes and the next has not come.
        if now.iter().all(|v| *v == 0) {
            return false;
        }
        let apart: u32 = self.last.iter().zip(&now).map(|(a, b)| a.abs_diff(*b) as u32).sum();
        let first = self.last.is_empty();
        let moved = !first && (self.last.len() != now.len() || apart > 6 * now.len() as u32);
        if first || moved {
            self.last = now;
        }
        // Once more when it has come to rest.
        let ask = (moved || self.stir) && self.left >= 1.0;
        self.stir = moved;
        if ask {
            self.left -= 1.0;
        }
        ask
    }
}
/// The mean colours along the lowest row, so that something small that moves does not count.
fn cells(p: &Pixels) -> Vec<u8> {
    let row = &p.bgra[(p.h as usize - 1) * p.w as usize * 4..];
    row.chunks(64 * 4).flat_map(|c| (0..3).map(|i| (c.iter().skip(i).step_by(4).map(|v| *v as usize).sum::<usize>() / (c.len() / 4)) as u8)).collect()
}

pub fn current(x: i32, y: i32) -> Picture {
    frame(x, y).map_or_else(|| still(x, y), Picture::Frame)
}
/// The one Windows itself knows about.
fn still(x: i32, y: i32) -> Picture {
    let read = || -> Result<Picture> {
        unsafe {
            let d = desktop()?;
            let mut path = monitor(&d, x, y).and_then(|m| d.GetWallpaper(&m).ok()).map(take).unwrap_or_default();
            if path.is_empty() {
                path = d.GetWallpaper(PCWSTR::null()).map(take).unwrap_or_default();
            }
            if !path.is_empty() && std::path::Path::new(&path).is_file() {
                return Ok(Picture::File(path));
            }
            // Live wallpapers leave a copy of a frame here, and so does Windows itself.
            if let Some(a) = std::env::var_os("APPDATA") {
                let p = std::path::Path::new(&a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
                if !path.is_empty() && p.is_file() {
                    return Ok(Picture::File(p.to_string_lossy().into_owned()));
                }
            }
            let c = d.GetBackgroundColor()?.0;
            Ok(Picture::Colour(c as u8, (c >> 8) as u8, (c >> 16) as u8))
        }
    };
    read().unwrap_or(Picture::Colour(20, 22, 30))
}

/// The desktop at `w`×`h`, cropped the way Windows fills the screen.
pub fn pixels(p: &Picture, w: u32, h: u32) -> Pixels {
    let plain = |r: u8, g: u8, b: u8| Pixels { w, h, bgra: [b, g, r, 255].repeat((w * h) as usize) };
    match p {
        Picture::Colour(r, g, b) => plain(*r, *g, *b),
        Picture::Frame(i) => crop(i, w, h),
        Picture::File(f) => match image::load(f, w.max(h) * 2) {
            Ok(i) => crop(&i, w, h),
            Err(_) => plain(20, 22, 30),
        },
    }
}
fn crop(i: &Pixels, w: u32, h: u32) -> Pixels {
    let k = (w as f32 / i.w as f32).max(h as f32 / i.h as f32);
    let (sw, sh) = ((w as f32 / k) as u32, (h as f32 / k) as u32);
    let (x, y) = ((i.w - sw.min(i.w)) / 2, (i.h - sh.min(i.h)) / 2);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for r in 0..h {
        let sy = (y + (r as f32 / k) as u32).min(i.h - 1);
        for c in 0..w {
            let sx = (x + (c as f32 / k) as u32).min(i.w - 1);
            let at = ((sy * i.w + sx) * 4) as usize;
            out.extend_from_slice(&i.bgra[at..at + 4]);
        }
    }
    Pixels { w, h, bgra: out }
}

/// Reports possible wallpaper changes. Slideshow changes are not broadcast reliably, but Windows writes
/// them to this registry key.
pub fn watch(post: Post<()>) {
    thread("desktop", move || unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!(r"Control Panel\Desktop"), None, KEY_NOTIFY, &mut k).is_err() {
            return;
        }
        let Ok(e) = CreateEventW(None, false, false, None) else { return };
        let arm = || RegNotifyChangeKeyValue(k, false, REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_ok();
        if !arm() {
            return;
        }
        while WaitForSingleObject(e, INFINITE) == WAIT_OBJECT_0 {
            // One change is written in several steps, so wait for it to settle.
            loop {
                if !arm() {
                    return;
                }
                if WaitForSingleObject(e, 500) != WAIT_OBJECT_0 {
                    break;
                }
            }
            post(());
        }
    });
}

/// Change the picture of the screen at that point only.
pub fn set(path: &str, x: i32, y: i32) -> bool {
    let change = |d: IDesktopWallpaper| match monitor(&d, x, y) {
        Some(m) => unsafe { d.SetWallpaper(&m, &HSTRING::from(path)) },
        None => unsafe { d.SetWallpaper(PCWSTR::null(), &HSTRING::from(path)) },
    };
    desktop().and_then(change).is_ok()
}

/// Pictures to choose from: next to the current one, in Pictures\Wallpapers, and the ones that come with Windows.
pub fn choices(max: usize) -> Vec<String> {
    let mut dirs = vec![];
    if let Picture::File(f) = still(0, 0) {
        dirs.extend(std::path::Path::new(&f).parent().filter(|p| !p.ends_with("Themes")).map(|p| p.to_path_buf()));
    }
    if let Some(h) = std::env::var_os("USERPROFILE") {
        dirs.push(std::path::Path::new(&h).join(r"Pictures\Wallpapers"));
    }
    if let Some(w) = std::env::var_os("WINDIR") {
        let web = std::path::Path::new(&w).join(r"Web\Wallpaper");
        dirs.extend(std::fs::read_dir(web).into_iter().flatten().flatten().map(|d| d.path()));
    }
    let mut out: Vec<String> = vec![];
    for d in dirs {
        let mut v: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| ["jpg", "jpeg", "png", "bmp", "webp", "jxl"].contains(&e.to_string_lossy().to_lowercase().as_str())))
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        v.sort();
        for p in v {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.truncate(max);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_wallpaper_is_noticed() {
        let (a, b) = (vec![40; 180], vec![90; 180]);
        let mut w = Watch::default();
        assert!(!w.news(a.clone()) && !w.news(a.clone()), "nothing has changed");
        assert!(!w.news(vec![43; 180]), "a little light is no other picture");
        assert!(!w.news(vec![0; 180]), "nothing to see yet");
        assert!(w.news(vec![65; 180]) && w.news(b.clone()) && w.news(b.clone()), "fading, there, and at rest");
        assert!(!w.news(b.clone()));
        // A film does not go on asking.
        let asked = (0..240).filter(|i| w.news(if i % 2 == 0 { a.clone() } else { b.clone() })).count();
        assert!((5..=12).contains(&asked), "{asked}");
    }
    #[test]
    fn a_point_belongs_to_one_screen() {
        // A main screen above two others, as Windows numbers the desktop.
        let screens = [(0, 0, 2560, 1440), (-640, 1440, 1280, 2520), (1280, 1440, 3200, 2520)].map(|(left, top, right, bottom)| RECT { left, top, right, bottom });
        let at = |x, y| screens.iter().enumerate().filter(|(_, r)| holds(r, x, y)).map(|(n, _)| n).collect::<Vec<_>>();
        assert_eq!([at(1280, 720), at(320, 1980), at(2240, 1980)], [[0], [1], [2]]);
        assert_eq!((at(1279, 1440), at(1280, 1440)), (vec![1], vec![2]), "the edge between two screens");
        assert!(at(-700, 0).is_empty());
    }
}
