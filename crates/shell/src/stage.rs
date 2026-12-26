//! What lies above the list of files: the mark that glides, and the words for an empty folder.
use crate::views::files::{self as view, bubble, bubble_size, nothing, Glance, Nothing};
use smooth_compose::glass::fade;
use smooth_compose::parts::Frame;
use smooth_compose::{Gfx, Layer, Painter};
use smooth_core::color::{Color, Palette};
use smooth_core::files::LIST_ROUND;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::util::hwnd;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionRoundedRectangleGeometry, ContainerVisual};
use windows_numerics::{Vector2, Vector3};

pub struct Stage {
    gfx: Rc<Gfx>,
    /// The size of the list; what sticks out is cut off.
    room: ContainerVisual,
    shape: CompositionRoundedRectangleGeometry,
    at: Rect,
    mark: Frame,
    /// The mark is on a folder that files would be dropped into.
    goal: bool,
    words: Layer,
    /// Whether the words are seen, and whether they tell what to do.
    said: Option<Nothing>,
    /// What there is to say about the thing under the pointer. It may stick out of the list.
    tip: Layer,
    tipped: bool,
    /// It hangs from a button.
    menu: Layer,
    /// A file, seen from inside. Over everything.
    glance: Layer,
    _target: DesktopWindowTarget,
}

/// One sees the file through it.
fn shade(accent: Color, goal: bool) -> Color {
    accent.alpha(if goal { 0.45 } else { 0.14 })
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
        let mark = Frame::soft(gfx, (0.0, 0.0), shade(accent, false))?;
        room.Children()?.InsertAtTop(&mark.visual)?;
        let tip = gfx.layer()?;
        tip.visual.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&tip.visual)?;
        let menu = gfx.layer()?;
        menu.visual.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&menu.visual)?;
        let glance = gfx.layer()?;
        glance.visual.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&glance.visual)?;
        Ok(Stage { glance, menu, tip, tipped: false, gfx: gfx.clone(), room, shape, at: rect(0.0, 0.0, 0.0, 0.0), mark, goal: false, words, said: None, _target: target })
    }
    pub fn color(&self, accent: Color) -> Result<()> {
        let col = shade(accent, self.goal);
        // Where files would land is told plainly.
        if self.goal {
            self.mark.color(&self.gfx, col)
        } else {
            self.mark.light(&self.gfx, col)
        }
    }
    /// Where the list is, in pixels of the window, and whether it is empty; the words say what to do if files can be put there.
    pub fn place(&mut self, at: Rect, k: f32, pal: &Palette, empty: Option<Nothing>, m: &Motion) -> Result<()> {
        if self.at != at {
            self.at = at;
            self.room.SetOffset(Vector3 { X: at.x, Y: at.y, Z: 0.0 })?;
            self.room.SetSize(Vector2 { X: at.w, Y: at.h })?;
            self.shape.SetSize(Vector2 { X: at.w, Y: at.h })?;
            self.shape.SetCornerRadius(Vector2 { X: LIST_ROUND * k, Y: LIST_ROUND * k })?;
        }
        if let Some(why) = empty {
            self.words.paint(at.w / k, at.h / k, k, |p| nothing(p, pal, why))?;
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
    /// The pointer is there, in pixels of the window.
    pub fn shine(&self, x: f32, y: f32, k: f32) -> Result<()> {
        self.mark.shine(x - self.at.x, y - self.at.y, crate::surface::REACH * k)
    }
    /// Draw a menu there. `new` if it was not open before.
    pub fn menu(&mut self, r: Rect, new: bool, k: f32, m: &Motion, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        self.menu.paint(r.w, r.h, k, draw)?;
        self.menu.visual.SetOffset(Vector3 { X: (r.x * k).round(), Y: (r.y * k).round(), Z: 0.0 })?;
        if new {
            fade(&self.menu.visual, Some(0.0), 1.0, m.content_in().mul_f32(0.6), Duration::ZERO)?;
        }
        Ok(())
    }
    /// Show what a file looks like inside. `new` if none was shown before.
    pub fn glance(&self, g: &Glance, new: bool, (w, h): (f32, f32), k: f32, pal: &Palette, m: &Motion) -> Result<()> {
        self.glance.paint(w, h, k, |p| view::glance(p, pal, g, k))?;
        if new {
            fade(&self.glance.visual, Some(0.0), 1.0, m.content_in(), Duration::ZERO)?;
        }
        Ok(())
    }
    pub fn no_glance(&self, m: &Motion) -> Result<()> {
        fade(&self.glance.visual, None, 0.0, m.content_out(), Duration::ZERO)
    }
    pub fn no_menu(&mut self, m: &Motion) -> Result<()> {
        fade(&self.menu.visual, None, 0.0, m.content_out(), Duration::ZERO)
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
}
