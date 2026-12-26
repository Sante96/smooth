//! What lies above the list of files: the mark that glides, the pictures of lists that come and go, and the words for an empty folder.
use crate::views::files::{bubble, bubble_size, nothing};
use smooth_compose::glass::{fade, go};
use smooth_compose::parts::Frame;
use smooth_compose::{Bitmap, Gfx, Layer};
use smooth_core::color::{Color, Palette};
use smooth_core::files::LIST_ROUND;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::folder::{Way, PAUSE};
use smooth_platform::image::Pixels;
use smooth_platform::util::hwnd;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionRoundedRectangleGeometry, ContainerVisual, Visual};
use windows_numerics::{Vector2, Vector3};

/// The part of a list where its scroll bars are.
const BAR: f32 = 18.0;

pub struct Stage {
    gfx: Rc<Gfx>,
    /// The size of the list; what sticks out is cut off.
    room: ContainerVisual,
    shape: CompositionRoundedRectangleGeometry,
    at: Rect,
    mark: Frame,
    /// The mark is on a folder that files would be dropped into.
    goal: bool,
    /// Pictures of lists, while they move.
    shown: Vec<Layer>,
    words: Layer,
    /// Whether the words are seen, and whether they tell what to do.
    said: Option<bool>,
    /// What there is to say about the thing under the pointer. It may stick out of the list.
    tip: Layer,
    tipped: bool,
    _target: DesktopWindowTarget,
}

/// One sees the file through it.
fn shade(accent: Color, goal: bool) -> Color {
    accent.alpha(if goal { 0.45 } else { 0.18 })
}
/// How long a new list needs to arrive.
pub fn time(m: &Motion) -> Duration {
    m.content_in().mul_f32(1.4)
}

impl Stage {
    pub fn new(h: isize, gfx: &Rc<Gfx>, accent: Color) -> Result<Stage> {
        let c = &gfx.compositor;
        // Above the windows inside this one, so above the list.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(h), true)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let room = c.CreateContainerVisual()?;
        let shape = c.CreateRoundedRectangleGeometry()?;
        room.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
        root.Children()?.InsertAtTop(&room)?;
        let words = gfx.layer()?;
        words.visual.SetOpacity(0.0)?;
        room.Children()?.InsertAtTop(&words.visual)?;
        let mark = Frame::new(gfx, (0.0, 0.0), 0.0, shade(accent, false))?;
        room.Children()?.InsertAtTop(&mark.visual)?;
        let tip = gfx.layer()?;
        tip.visual.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&tip.visual)?;
        Ok(Stage { tip, tipped: false, gfx: gfx.clone(), room, shape, at: rect(0.0, 0.0, 0.0, 0.0), mark, goal: false, shown: vec![], words, said: None, _target: target })
    }
    pub fn color(&self, accent: Color) -> Result<()> {
        self.mark.color(&self.gfx, shade(accent, self.goal))
    }
    /// Where the list is, in pixels of the window, and whether it is empty; the words say what to do if files can be put there.
    pub fn place(&mut self, at: Rect, k: f32, pal: &Palette, empty: Option<bool>, m: &Motion) -> Result<()> {
        if self.at != at {
            self.at = at;
            self.room.SetOffset(Vector3 { X: at.x, Y: at.y, Z: 0.0 })?;
            self.room.SetSize(Vector2 { X: at.w, Y: at.h })?;
            self.shape.SetSize(Vector2 { X: at.w, Y: at.h })?;
            self.shape.SetCornerRadius(Vector2 { X: LIST_ROUND * k, Y: LIST_ROUND * k })?;
            // These have the old size.
            self.still()?;
        }
        if let Some(hint) = empty {
            self.words.paint(at.w / k, at.h / k, k, |p| nothing(p, pal, hint))?;
        }
        if self.said != empty {
            fade(&self.words.visual, None, empty.is_some() as u8 as f32, if empty.is_some() { m.content_in() } else { m.content_out() }, Duration::ZERO)?;
            self.said = empty;
        }
        Ok(())
    }
    /// Move the mark there, in pixels of the window.
    pub fn mark(&mut self, r: Option<[i32; 4]>, goal: bool, k: f32, accent: Color, m: &Motion) -> Result<()> {
        let time = m.content_in().mul_f32(0.6);
        let Some(r) = r else { return self.mark.hide(time) };
        if self.goal != goal {
            self.goal = goal;
            self.color(accent)?;
        }
        let [a, b, c, d] = r.map(|v| v as f32);
        self.mark.visual.SetSize(Vector2 { X: self.at.w, Y: self.at.h })?;
        self.mark.go(rect(a - self.at.x, b - self.at.y, c - a, d - b), 6.0 * k, m.feedback(), time)
    }
    /// Say this below `[x, top, bottom]`, or above if there is no room, in a window of this size. All in units of the interface. The
    /// first line is the name.
    pub fn tip(&mut self, say: Option<(&str, [f32; 3])>, (w, h): (f32, f32), k: f32, pal: &Palette, m: &Motion) -> Result<()> {
        let Some((words, [x, top, bottom])) = say else {
            if std::mem::take(&mut self.tipped) {
                fade(&self.tip.visual, None, 0.0, m.content_out(), Duration::ZERO)?;
            }
            return Ok(());
        };
        let (title, text) = words.split_once('\n').unwrap_or((words, ""));
        let (tw, th) = bubble_size(&self.gfx.shared, title, text);
        let x = x.min(w - tw - 8.0).max(8.0);
        let y = if bottom + th + 8.0 <= h { bottom } else { (top - th).max(8.0) };
        self.tip.paint(tw, th, k, |p| bubble(p, pal, title, text))?;
        self.tip.visual.SetOffset(Vector3 { X: (x * k).round(), Y: (y * k).round(), Z: 0.0 })?;
        self.tipped = true;
        fade(&self.tip.visual, Some(0.0), 1.0, m.content_in().mul_f32(0.6), Duration::ZERO)
    }
    /// A part of a picture, where it was in it.
    fn show(&mut self, b: &Rc<Bitmap>, r: Rect) -> Result<Visual> {
        let l = self.gfx.layer()?;
        l.paint(r.w, r.h, 1.0, |p| p.image_fit(b, rect(-r.x, -r.y, b.w as f32, b.h as f32), 1.0))?;
        self.room.Children()?.InsertBelow(&l.visual, &self.mark.visual)?;
        l.visual.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        let v = l.visual.cast()?;
        self.shown.push(l);
        Ok(v)
    }
    /// The list changed: this is what it was, and what it is. A folder comes from the right, the one above it from the left, any
    /// other from below.
    pub fn came(&mut self, old: Pixels, new: Pixels, way: Way, k: f32, m: &Motion) -> Result<()> {
        self.still()?;
        let (old, new) = (Bitmap::new(old.w, old.h, old.bgra), Bitmap::new(new.w, new.h, new.bgra));
        let all = rect(0.0, 0.0, old.w.min(new.w) as f32, old.h.min(new.h) as f32);
        let (name, from) = match way {
            Way::In => (h!("Offset.X"), 36.0 * k),
            Way::Out => (h!("Offset.X"), -36.0 * k),
            Way::Elsewhere => (h!("Offset.Y"), 28.0 * k),
            Way::Fold(y, by) => return self.fold([&old, &new], (y as f32).clamp(1.0, all.h - 1.0), by as f32, all, k, m),
        };
        fade(&self.show(&old, all)?, Some(1.0), 0.0, m.content_out(), PAUSE)?;
        let v = self.show(&new, all)?;
        go(&v, name, Some(from), 0.0, m.feedback(), PAUSE)?;
        fade(&v, Some(0.0), 1.0, m.content_in(), PAUSE)
    }
    /// The files of a group go in under its name, or make room to come out, and what is below follows. Of the new picture only the
    /// name is of use yet.
    fn fold(&mut self, [old, new]: [&Rc<Bitmap>; 2], y: f32, by: f32, all: Rect, k: f32, m: &Motion) -> Result<()> {
        // No further than one sees.
        let far = by.abs().min(all.h - y);
        if far == 0.0 {
            return fade(&self.show(old, all)?, Some(1.0), 0.0, m.content_out(), PAUSE);
        }
        // The scroll bars stay where they are.
        let (w, bottom) = (all.w - BAR * k, all.h - BAR * k);
        self.show(new, rect(0.0, 0.0, all.w, y))?;
        self.show(new, rect(w, y, BAR * k, all.h - y))?;
        let (from, to) = if by > 0.0 { (y, y + far) } else { (y + far, y) };
        if from < bottom {
            go(&self.show(old, rect(0.0, from, w, bottom - from))?, h!("Offset.Y"), Some(from), to, m.feedback(), PAUSE)?;
        }
        if by < 0.0 {
            let files = self.show(old, rect(0.0, y, w, far))?;
            let clip = self.gfx.compositor.CreateInsetClip()?;
            files.SetClip(&clip)?;
            go(&clip, h!("BottomInset"), Some(0.0), far, m.feedback(), PAUSE)?;
            fade(&files, Some(1.0), 0.0, m.content_out(), PAUSE)?;
        }
        Ok(())
    }
    /// What could not be seen before: the files that came out, or what came up from further below.
    pub fn settled(&mut self, new: Pixels, y: i32, by: i32, k: f32, m: &Motion) -> Result<()> {
        let (w, high, new) = (new.w as f32, new.h as f32, Bitmap::new(new.w, new.h, new.bgra));
        let y = (y as f32).clamp(1.0, high - 1.0);
        let far = (by.abs() as f32).min(high - y);
        let part = match by {
            0 => rect(0.0, 0.0, w, high),
            1.. => rect(0.0, y, w - BAR * k, far),
            _ => {
                let top = (high - far - BAR * k).max(y);
                rect(0.0, top, w - BAR * k, high - top)
            }
        };
        fade(&self.show(&new, part)?, Some(0.0), 1.0, m.content_in(), Duration::ZERO)
    }
    /// The list itself is there again.
    pub fn still(&mut self) -> Result<()> {
        let all = self.room.Children()?;
        self.shown.drain(..).try_for_each(|l| all.Remove(&l.visual))
    }
}
