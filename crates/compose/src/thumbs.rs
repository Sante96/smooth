//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use crate::Glass;
use smooth_shapes::{rect, Rect};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::Matrix3x2;

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

impl Tree {
    fn new(win: HWND) -> Option<Tree> {
        unsafe {
            (|| -> Result<Tree> {
                let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                let _target = dev.CreateTargetForHwnd(win, true)?;
                let host = dev.CreateVisual()?;
                _target.SetRoot(&host)?;
                Ok(Tree { dev, host, _target })
            })()
            .ok()
        }
    }
    fn valid(&self) -> bool {
        unsafe {
            match self.dev.cast::<IDCompositionDevice>() {
                Ok(d) => d.CheckDeviceState().is_ok_and(|ok| ok.as_bool()),
                Err(_) => true,
            }
        }
    }
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// The glass below was on its way when they were shown last, since then.
    riding: Option<Instant>,
    /// The last list applied on the current tree, including windows DWM refused to register.
    wanted: Vec<(isize, Rect)>,
}

struct Pic {
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    id: isize,
    /// Only with rounded corners.
    page: Option<IDCompositionVisual2>,
}

#[derive(Debug, PartialEq)]
enum Recovery {
    /// Committed cleanly, or nothing needed DirectComposition.
    Done,
    /// Device failed on first try: drop it, build a fresh one, and try rounded thumbnails again.
    Rebuild,
    /// Still failing after a rebuild: drop it and fall back to plain DWM thumbnails.
    Plain,
}

fn after_commit(ok: bool, rebuilt: bool) -> Recovery {
    if ok {
        Recovery::Done
    } else if !rebuilt {
        Recovery::Rebuild
    } else {
        Recovery::Plain
    }
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![], riding: None, wanted: vec![] }
    }
    /// Whether the composition device, if created, is still valid.
    pub fn healthy(&self) -> bool {
        self.tree.as_ref().is_none_or(Tree::valid)
    }
    fn tree(&mut self) -> Option<&Tree> {
        if !self.healthy() {
            self.tree = None;
        }
        if self.tree.is_none() {
            self.tree = Tree::new(self.win);
        }
        self.tree.as_ref()
    }
    /// Drop the composition device so the next preview builds a fresh one after a display or DWM reset.
    pub fn recover(&mut self) {
        self.clear();
        self.tree = None;
    }
    /// Show exactly these windows at these places, in pixels of our window. Each is fitted inside its place.
    /// New ones fade in, and all of them travel with the glass they lie on.
    pub fn show(&mut self, list: &[(isize, Rect)], radius: f32, time: Duration, on: Option<&Glass>) {
        if !self.healthy() {
            self.recover();
        }
        let on = on.filter(|g| !g.settled(Instant::now()));
        let since = on.and_then(|g| g.start());
        if since == self.riding && self.wanted == list {
            return;
        }
        // Both set out with this change, however long it took to get here.
        let from = since.filter(|_| since != self.riding).unwrap_or_else(Instant::now);
        self.apply(list, radius, time, true);
        let _ = self.ride(on, from);
        let mut rebuilt = false;
        loop {
            let ok = self.tree.as_ref().is_none_or(|t| unsafe { t.dev.Commit() }.is_ok());
            match after_commit(ok, rebuilt) {
                Recovery::Done => break,
                Recovery::Rebuild => {
                    rebuilt = true;
                    self.recover();
                    self.apply(list, radius, time, true);
                    let _ = self.ride(on, from);
                }
                Recovery::Plain => {
                    self.recover();
                    self.apply(list, radius, time, false);
                    break;
                }
            }
        }
        self.wanted.clear();
        self.wanted.extend_from_slice(list);
        self.riding = since;
    }
    fn apply(&mut self, list: &[(isize, Rect)], radius: f32, time: Duration, rounded: bool) {
        let mut old = std::mem::take(&mut self.shown);
        for (source, at) in list {
            // Starting over makes it blink, so one that has only moved is moved. Rounding to whole
            // pixels may have changed its size by one.
            let same = |p: &Pic| p.source == *source && (p.at.w - at.w).abs() < 1.5 && (p.at.h - at.h).abs() < 1.5;
            let pic = match old.iter().position(same) {
                Some(i) => Some(old.remove(i).moved(*at)),
                None => self.add(*source, *at, radius, rounded).inspect(|p| self.fade_in(p, time)),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.drop_pic(p);
        }
    }
    /// Slowly at first, while the glass below is still opening.
    fn fade_in(&self, p: &Pic, time: Duration) {
        if let (Some(t), Some(v), false) = (&self.tree, &p.page, time.is_zero()) {
            let s = time.as_secs_f32();
            let _ = (|| unsafe {
                let a = t.dev.CreateAnimation()?;
                a.AddCubic(0.0, 0.0, 0.0, 1.0 / (s * s), 0.0)?;
                a.End(s as f64, 1.0)?;
                v.cast::<IDCompositionVisual3>()?.SetOpacity(&a)
            })();
        }
    }
    /// The places given are those where the glass comes to rest. Until then the pictures are as far from
    /// there as it is, and end where it ends. The window manager plays that by itself.
    fn ride(&self, on: Option<&Glass>, from: Instant) -> Result<()> {
        const STEP: Duration = Duration::from_millis(8);
        /// The glass has a compositor of its own, which starts that much later. Measured on screen.
        const LATE: Duration = Duration::from_millis(12);
        let Some(t) = &self.tree else { return Ok(()) };
        unsafe {
            let Some(g) = on else {
                t.host.SetOffsetX2(0.0)?;
                t.host.SetOffsetY2(0.0)?;
                return t.host.SetClip(None::<&IDCompositionClip>);
            };
            let (to, (ax, ay)) = (g.target().rect, g.anchor());
            let from = from - LATE;
            let mut way: Vec<Rect> = (0..250).map(|i| from + STEP * i).take_while(|t| !g.settled(*t)).map(|t| g.shape(t).rect).collect();
            way.push(to);
            let curve = |f: &dyn Fn(&Rect) -> f32| -> Result<IDCompositionAnimation> {
                let a = t.dev.CreateAnimation()?;
                let step = STEP.as_secs_f64();
                for (i, w) in way.windows(2).enumerate() {
                    let (x, y) = (f(&w[0]), f(&w[1]));
                    a.AddCubic(i as f64 * step, x, (y - x) / step as f32, 0.0, 0.0)?;
                }
                a.End((way.len() - 1).max(1) as f64 * step, f(&to))?;
                Ok(a)
            };
            let dx = |r: &Rect| r.x + r.w * ax - to.x - to.w * ax;
            let dy = |r: &Rect| r.y + r.h * ay - to.y - to.h * ay;
            t.host.SetOffsetX(&curve(&dx)?)?;
            t.host.SetOffsetY(&curve(&dy)?)?;
            let clip = t.dev.CreateRectangleClip()?;
            clip.SetLeft(&curve(&|r| r.x - dx(r))?)?;
            clip.SetRight(&curve(&|r| r.right() - dx(r))?)?;
            clip.SetTop(&curve(&|r| r.y - dy(r))?)?;
            clip.SetBottom(&curve(&|r| r.bottom() - dy(r))?)?;
            t.host.SetClip(&clip)
        }
    }
    pub fn clear(&mut self) {
        self.wanted.clear();
        if self.shown.is_empty() {
            if !self.healthy() {
                self.tree = None;
            }
            return;
        }
        for p in std::mem::take(&mut self.shown) {
            self.drop_pic(p);
        }
        if let Some(t) = &self.tree {
            if !t.valid() || unsafe { t.dev.Commit() }.is_err() {
                self.tree = None;
            }
        }
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some(v), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v);
            }
        }
    }
    fn add(&mut self, src: isize, at: Rect, radius: f32, rounded: bool) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let (w, h) = (size.cx as f32, size.cy as f32);
            let k = (at.w / w).min(at.h / h).min(1.0);
            let q = at.center((w * k).round().max(1.0), (h * k).round().max(1.0));
            let q = rect(q.x.round(), q.y.round(), q.w, q.h);
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            if rounded {
                if let (Some(f), Some(t)) = (shared(), self.tree()) {
                    const ENABLE_3D: u32 = 0x400_0000;
                    // Windows makes it small. Shrunk by the compositor, text loses whole rows of pixels.
                    let p = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                        rcDestination: RECT { left: 0, top: 0, right: q.w as i32, bottom: q.h as i32 },
                        rcSource: whole,
                        opacity: 255,
                        fVisible: true.into(),
                        ..Default::default()
                    };
                    let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                    if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                        let v = IUnknown::from_raw(v);
                        if let Ok(page) = place(t, &v, q, radius) {
                            let _ = DwmUnregisterThumbnail(plain);
                            return Some(Pic { source: src, at, fills: q, id, page: Some(page) });
                        }
                        let _ = DwmUnregisterThumbnail(id);
                    }
                }
            }
            let p = Pic { source: src, at, fills: q, id: plain, page: None };
            p.put();
            Some(p)
        }
    }
}

impl Pic {
    fn moved(mut self, at: Rect) -> Pic {
        let q = at.center(self.fills.w, self.fills.h);
        // Between two pixels it would be blurred.
        self.fills = rect(q.x.round(), q.y.round(), q.w, q.h);
        self.at = at;
        self.put();
        self
    }
    fn put(&self) {
        let q = self.fills;
        unsafe {
            let _ = match &self.page {
                Some(v) => v.SetTransform2(&Matrix3x2::translation(q.x, q.y)),
                None => {
                    let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
                    DwmUpdateThumbnailProperties(self.id, &p)
                }
            };
        }
    }
}

fn place(t: &Tree, v: &IUnknown, at: Rect, radius: f32) -> Result<IDCompositionVisual2> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(at.w)?;
        clip.SetBottom2(at.h)?;
        clip.SetTopLeftRadiusX2(radius)?;
        clip.SetTopLeftRadiusY2(radius)?;
        clip.SetTopRightRadiusX2(radius)?;
        clip.SetTopRightRadiusY2(radius)?;
        clip.SetBottomLeftRadiusX2(radius)?;
        clip.SetBottomLeftRadiusY2(radius)?;
        clip.SetBottomRightRadiusX2(radius)?;
        clip.SetBottomRightRadiusY2(radius)?;
        let page = t.dev.CreateVisual()?;
        page.SetTransform2(&Matrix3x2::translation(at.x, at.y))?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        t.host.AddVisual(&page, false, None)?;
        Ok(page)
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_failure_rebuilds_once_then_falls_back_to_plain() {
        assert_eq!(after_commit(true, false), Recovery::Done);
        assert_eq!(after_commit(true, true), Recovery::Done);
        assert_eq!(after_commit(false, false), Recovery::Rebuild);
        assert_eq!(after_commit(false, true), Recovery::Plain);
    }
}
