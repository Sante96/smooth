//! A file seen from inside, over all of the window. It grows out of its place in the list and goes back there.
use crate::ui::{g, Ui};
use smooth_compose::glass::{fade, go, scale, ui_color};
use smooth_compose::parts::{glide, Frame};
use smooth_compose::{Align, Bitmap, Gfx, Layer, Painter, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::glance::{clock, facts, rows, Zoom};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_motion::{Motion, Spring};
use smooth_platform::glance::{Film, Wish};
use smooth_platform::image::Pixels;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Media::Playback::MediaPlayerSurface;
use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN};
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// Below the file: what it is, and what can be done.
const FOOT: f32 = 58.0;
/// Above that, if it plays: where it is.
const BAR: f32 = 40.0;
/// Around the file.
const PAD: f32 = 12.0;
/// One row of text, and what is above the first.
const ROW: f32 = 18.0;
const TOP: f32 = 10.0;
/// So many rows, or one page, are painted at a time.
const TILE: usize = 32;
/// Between pages.
const GAP: f32 = 10.0;
/// How far a file comes from the side when one goes through them.
const SIDE: f32 = 70.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Prev,
    Next,
    Open,
    Close,
    Play,
    Mute,
}
struct Button {
    tool: Tool,
    layer: Layer,
    at: Rect,
    seen: bool,
}
/// What the pointer holds.
#[derive(Clone, Copy)]
enum Grip {
    Tool(Tool),
    /// The picture, from there; and whether it has been moved.
    Pan(f32, f32, bool),
    /// The thumb of the bar for scrolling, so far below its top.
    Rail(f32),
    Seek,
}
/// What the one who has the list has to do.
#[derive(Debug, PartialEq)]
pub enum Wanted {
    Nothing,
    Close,
    Open,
    /// The file that is so many further on.
    Pass(i32),
    /// A picture with more to see in it.
    Closer,
}
/// What there is to see of it.
pub enum Sight {
    Picture(Pixels),
    Icon(Pixels),
    Text(String),
    Pages(Vec<(f32, f32)>, Sender<Wish>),
}

enum Kind {
    /// `fine`: painted with all its pixels, not only as many as are needed. `most`: there are no more to be had.
    Picture { pic: Rc<Bitmap>, icon: bool, layer: Layer, fine: bool, most: bool },
    /// `most`: letters in a row.
    Text { text: String, rows: Vec<(Option<u32>, String)>, most: usize, tiles: BTreeMap<usize, Layer> },
    /// The second of a page is what was painted of it, if it has come already. `wide`: in pixels.
    Pages { sizes: Vec<(f32, f32)>, ask: Sender<Wish>, wide: u32, tiles: BTreeMap<usize, (SpriteVisual, Option<Layer>)> },
}
/// One file. It comes and goes from the side; what is in it moves by itself.
struct Leaf {
    root: ContainerVisual,
    body: ContainerVisual,
    kind: Kind,
}
struct Play {
    film: Film,
    /// Kept for as long as it shows something.
    _screen: Option<MediaPlayerSurface>,
    sprite: SpriteVisual,
    bar: Layer,
    done: Frame,
    /// What the bar says.
    said: String,
    on: bool,
}
/// Something that cuts off what is outside of it, with round corners, and changes its size on a spring.
struct Cut {
    visual: ContainerVisual,
    geo: CompositionRoundedRectangleGeometry,
}
impl Cut {
    fn new(c: &Compositor, (w, h): (f32, f32)) -> Result<Cut> {
        let (visual, geo) = (c.CreateContainerVisual()?, c.CreateRoundedRectangleGeometry()?);
        visual.SetSize(Vector2 { X: w, Y: h })?;
        visual.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        Ok(Cut { visual, geo })
    }
    fn go(&self, r: Rect, radius: f32, on: Option<Spring>) -> Result<()> {
        self.geo.SetCornerRadius(Vector2 { X: radius, Y: radius })?;
        [(h!("Offset.X"), r.x), (h!("Offset.Y"), r.y), (h!("Size.X"), r.w), (h!("Size.Y"), r.h)].into_iter().try_for_each(|(n, v)| go(&self.geo, n, None, v, on, Duration::ZERO))
    }
}

pub struct Peek {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    shade: SpriteVisual,
    /// The card and what is on it.
    hold: ContainerVisual,
    card: Frame,
    edge: Frame,
    skin: Cut,
    pane: Cut,
    foot: Layer,
    rail: Frame,
    tools: Vec<Button>,
    leaf: Option<Leaf>,
    /// The one before, until it cannot be seen any more.
    old: Option<(Leaf, Instant)>,
    play: Option<Play>,
    zoom: Zoom,
    scroll: f32,
    name: String,
    pub path: String,
    facts: Vec<String>,
    /// Which one of how many, beginning with 0; and the way one goes.
    rank: Option<(i32, i32)>,
    way: f32,
    grip: Option<Grip>,
    hot: Option<Tool>,
    /// The window, in units of the interface, and the pixels of one.
    size: (f32, f32),
    k: f32,
    pal: Palette,
    m: Motion,
    /// When it is gone.
    end: Option<Instant>,
}

fn px(r: Rect, k: f32) -> Rect {
    crate::surface::px(r, k)
}
fn inside(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

impl Peek {
    pub fn new(gfx: &Rc<Gfx>, size: (f32, f32), k: f32, pal: &Palette, m: Motion) -> Result<Peek> {
        let c = &gfx.compositor;
        let all = (size.0 * k, size.1 * k);
        let root = c.CreateContainerVisual()?;
        let shade = c.CreateSpriteVisual()?;
        root.Children()?.InsertAtTop(&shade)?;
        let hold = c.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&hold)?;
        let (card, edge) = (Frame::new(gfx, all, 0.0, pal.solid.alpha(1.0))?, Frame::new(gfx, all, k, pal.line)?);
        let (skin, pane) = (Cut::new(c, all)?, Cut::new(c, all)?);
        let (foot, rail) = (gfx.layer()?, Frame::new(gfx, all, 0.0, pal.text.alpha(0.35))?);
        for v in [card.visual.cast::<Visual>()?, skin.visual.cast()?, edge.visual.cast()?] {
            hold.Children()?.InsertAtTop(&v)?;
        }
        for v in [pane.visual.cast::<Visual>()?, rail.visual.cast()?, foot.visual.cast()?] {
            skin.visual.Children()?.InsertAtTop(&v)?;
        }
        let mut tools = vec![];
        for tool in [Tool::Prev, Tool::Next, Tool::Open, Tool::Close, Tool::Play, Tool::Mute] {
            let layer = gfx.layer()?;
            layer.visual.SetOpacity(0.0)?;
            let to = if matches!(tool, Tool::Prev | Tool::Next) { &root } else { &skin.visual };
            to.Children()?.InsertAtTop(&layer.visual)?;
            tools.push(Button { tool, layer, at: rect(0.0, 0.0, 0.0, 0.0), seen: false });
        }
        let p = Peek {
            gfx: gfx.clone(),
            root,
            shade,
            hold,
            card,
            edge,
            skin,
            pane,
            foot,
            rail,
            tools,
            leaf: None,
            old: None,
            play: None,
            zoom: Zoom::default(),
            scroll: 0.0,
            name: String::new(),
            path: String::new(),
            facts: vec![],
            rank: None,
            way: 0.0,
            grip: None,
            hot: None,
            size,
            k,
            pal: *pal,
            m,
            end: None,
        };
        fade(&p.root, Some(0.0), 1.0, m.content_in(), Duration::ZERO)?;
        Ok(p)
    }

    /// Where the file may be, without what is below it.
    fn room(&self) -> Rect {
        let (w, h) = self.size;
        let side = if w > 700.0 { 64.0f32.max(w * 0.06) } else { 12.0 };
        let below = FOOT + if self.play.is_some() { BAR } else { 0.0 };
        rect(side + PAD, 28.0 + PAD, (w - 2.0 * (side + PAD)).max(80.0), (h - 56.0 - PAD - below).max(60.0))
    }
    /// A picture as large as it can be, but not larger than it is.
    fn fit(&self) -> (f32, f32) {
        let r = self.room();
        let film = self.play.as_ref().and_then(|p| p.film.size);
        let (w, h) = match (film, self.leaf.as_ref().map(|l| &l.kind)) {
            (Some(s), _) => s,
            (_, Some(Kind::Picture { icon: true, .. })) => return (112.0, 112.0),
            (_, Some(Kind::Picture { pic, .. })) => (pic.w, pic.h),
            _ => return (0.0, 0.0),
        };
        let (w, h) = (w as f32 / self.k, h as f32 / self.k);
        let s = (r.w / w).min(r.h / h).min(1.0);
        (w * s, h * s)
    }
    /// Where the file is seen.
    fn inside(&self) -> Rect {
        let r = self.room();
        let (w, h) = match self.leaf.as_ref().map(|l| &l.kind) {
            Some(Kind::Text { rows, .. }) => (760.0, (rows.len() as f32 * ROW + 2.0 * TOP).max(120.0)),
            Some(Kind::Pages { .. }) => (820.0, r.h),
            None | Some(Kind::Picture { icon: true, .. }) if self.play.as_ref().is_none_or(|p| p.film.size.is_none()) => (400.0, 170.0),
            _ => {
                let f = self.fit();
                ((f.0 * self.zoom.by).max(400.0), f.1 * self.zoom.by)
            }
        };
        let (w, h) = (w.min(r.w), h.min(r.h));
        rect(r.cx() - w / 2.0, r.cy() - h / 2.0, w, h)
    }
    fn card(&self) -> Rect {
        let i = self.inside();
        rect(i.x - PAD, i.y - PAD, i.w + 2.0 * PAD, i.h + PAD + self.size.1 - 28.0 - self.room().bottom())
    }
    /// How high all of it is, where one can scroll.
    fn high(&self) -> f32 {
        let i = self.inside();
        match self.leaf.as_ref().map(|l| &l.kind) {
            Some(Kind::Text { rows, .. }) => rows.len() as f32 * ROW + 2.0 * TOP,
            Some(Kind::Pages { sizes, .. }) => sizes.iter().map(|s| s.1 / s.0 * paper(i) + GAP).sum::<f32>() + GAP,
            _ => 0.0,
        }
    }
    pub fn scrolls(&self) -> bool {
        self.high() > self.inside().h
    }
    fn track(&self) -> Rect {
        let i = self.inside();
        rect(i.x + 42.0, i.bottom() + 5.0, i.w - 84.0 - 92.0, BAR - 5.0)
    }

    /// Another file. What there is to see of the last one stays until something is known of this one.
    pub fn name(&mut self, name: String, path: String, rank: Option<(i32, i32)>) {
        if let Some((a, b)) = self.rank.zip(rank) {
            self.way = (b.0 - a.0).signum() as f32;
        }
        (self.name, self.path, self.rank) = (name, path, rank);
        self.facts.clear();
        if let Some(p) = &self.play {
            p.film.play(false);
        }
        self.grip = None;
        let _ = self.sign();
    }
    /// It has come. `about` is what Windows says about the file.
    pub fn show(&mut self, sight: Option<Sight>, about: Option<&str>) -> Result<()> {
        if let Some(a) = about {
            self.facts = facts(a);
        }
        if let Some(p) = self.play.take() {
            // Its picture goes with the leaf it is on.
            p.bar.visual.Parent()?.Children()?.Remove(&p.bar.visual)?;
            p.done.visual.Parent()?.Children()?.Remove(&p.done.visual)?;
        }
        (self.zoom, self.scroll, self.grip) = (Zoom::default(), 0.0, None);
        let c = &self.gfx.compositor;
        // Nothing is anywhere yet the first time.
        let (time, on) = (self.m.content_in(), self.m.panel().filter(|_| self.card.at().is_some()));
        if let Some(l) = self.leaf.take() {
            fade(&l.root, None, 0.0, time, Duration::ZERO)?;
            go(&l.root, h!("Offset.X"), None, -self.way * SIDE * self.k, on, Duration::ZERO)?;
            if let Some((older, _)) = self.old.replace((l, Instant::now() + time)) {
                self.pane.visual.Children()?.Remove(&older.root)?;
            }
        }
        if let Some(s) = sight {
            let (root, body) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
            let bitmap = |p: Pixels| Bitmap::new(p.w, p.h, p.bgra);
            let picture = |p: Pixels, icon| -> Result<Kind> {
                let layer = self.gfx.layer()?;
                layer.stretch()?;
                body.Children()?.InsertAtTop(&layer.visual)?;
                Ok(Kind::Picture { pic: bitmap(p), icon, layer, fine: false, most: icon })
            };
            let kind = match s {
                Sight::Picture(p) => picture(p, false)?,
                Sight::Icon(p) => picture(p, true)?,
                Sight::Text(text) => Kind::Text { text, rows: vec![], most: 0, tiles: BTreeMap::new() },
                Sight::Pages(sizes, ask) => Kind::Pages { sizes, ask, wide: 0, tiles: BTreeMap::new() },
            };
            if !matches!(kind, Kind::Picture { .. }) {
                let well = c.CreateSpriteVisual()?;
                well.SetBrush(&c.CreateColorBrushWithColor(ui_color(self.pal.well))?)?;
                well.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
                root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
                root.Children()?.InsertAtTop(&well)?;
            }
            root.Children()?.InsertAtTop(&body)?;
            self.pane.visual.Children()?.InsertAtTop(&root)?;
            fade(&root, Some(0.0), 1.0, time, Duration::ZERO)?;
            go(&root, h!("Offset.X"), Some(self.way * SIDE * self.k), 0.0, on, Duration::ZERO)?;
            self.leaf = Some(Leaf { root, body, kind });
            // Its contents do not come from where those of the last one were.
            self.lie(None)?;
        }
        self.way = 0.0;
        self.lay(on)?;
        self.sign()
    }
    /// This file can be played.
    pub fn plays(&mut self, film: Film) -> Result<()> {
        let c = &self.gfx.compositor;
        let sprite = c.CreateSpriteVisual()?;
        let screen = if film.size.is_some() {
            let s = film.screen(c)?;
            let b = c.CreateSurfaceBrushWithSurface(&s.CompositionSurface()?)?;
            b.SetStretch(CompositionStretch::Fill)?;
            sprite.SetBrush(&b)?;
            if let Some(l) = &self.leaf {
                l.body.Children()?.InsertAtTop(&sprite)?;
            }
            Some(s)
        } else {
            None
        };
        let (bar, done) = (self.gfx.layer()?, Frame::new(&self.gfx, (self.size.0 * self.k, self.size.1 * self.k), 0.0, self.pal.accent)?);
        self.skin.visual.Children()?.InsertAtTop(&bar.visual)?;
        self.skin.visual.Children()?.InsertAtTop(&done.visual)?;
        fade(&bar.visual, Some(0.0), 1.0, self.m.content_in(), Duration::ZERO)?;
        film.play(true);
        self.play = Some(Play { film, _screen: screen, sprite, bar, done, said: String::new(), on: true });
        self.lay(self.m.panel())
    }
    /// The same picture with more to see in it.
    pub fn finer(&mut self, p: Option<Pixels>) -> Result<()> {
        if let Some(Leaf { kind: Kind::Picture { pic, most, .. }, .. }) = &mut self.leaf {
            *most = true;
            if let Some(p) = p.filter(|p| p.w > pic.w) {
                // What was as large as it is on the screen stays so.
                let was = self.fit();
                if let Some(Leaf { kind: Kind::Picture { pic, fine, .. }, .. }) = &mut self.leaf {
                    (*pic, *fine) = (Bitmap::new(p.w, p.h, p.bgra), false);
                }
                let by = self.zoom.by * was.0 / self.fit().0;
                self.zoom = Zoom { by, ..self.zoom };
            }
        }
        self.lie(None)
    }
    /// A page has been painted.
    pub fn page(&mut self, i: u32, p: Pixels) -> Result<()> {
        let layer = self.gfx.layer()?;
        layer.stretch()?;
        if let Some(Leaf { kind: Kind::Pages { tiles, .. }, .. }) = &mut self.leaf {
            if let Some((sheet, was)) = tiles.get_mut(&(i as usize)) {
                let b = Bitmap::new(p.w, p.h, p.bgra);
                layer.paint(b.w as f32, b.h as f32, 1.0, |p| p.image_fit(&b, p.area(), 1.0))?;
                layer.visual.SetSize(Vector2::default())?;
                layer.visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
                sheet.Children()?.InsertAtTop(&layer.visual)?;
                fade(&layer.visual, Some(0.0), 1.0, self.m.content_in(), Duration::ZERO)?;
                if let Some(w) = was.replace(layer) {
                    sheet.Children()?.Remove(&w.visual)?;
                }
            }
        }
        Ok(())
    }

    /// The window has another size, or everything another colour.
    pub fn dress(&mut self, size: (f32, f32), k: f32, pal: &Palette, m: Motion) -> Result<()> {
        if self.pal != *pal || self.k != k {
            self.card.color(&self.gfx, pal.solid.alpha(1.0))?;
            self.edge.color(&self.gfx, pal.line)?;
            self.rail.color(&self.gfx, pal.text.alpha(0.35))?;
            if let Some(Leaf { kind: Kind::Text { most, .. }, .. }) = &mut self.leaf {
                *most = 0;
            }
        }
        (self.size, self.k, self.pal, self.m) = (size, k, *pal, m);
        self.lay(None)?;
        self.sign()
    }
    /// Put everything where it belongs.
    fn lay(&mut self, on: Option<Spring>) -> Result<()> {
        let k = self.k;
        let all = Vector2 { X: self.size.0 * k, Y: self.size.1 * k };
        self.shade.SetSize(all)?;
        self.shade.SetBrush(&self.gfx.compositor.CreateColorBrushWithColor(ui_color(Color::BLACK.alpha(if self.pal.dark { 0.6 } else { 0.42 })))?)?;
        for v in [self.card.visual.cast::<Visual>()?, self.edge.visual.cast()?, self.rail.visual.cast()?, self.skin.visual.cast()?, self.pane.visual.cast()?] {
            v.SetSize(all)?;
        }
        let (card, i) = (self.card(), self.inside());
        self.card.go(px(card, k), 18.0 * k, on, Duration::ZERO)?;
        self.edge.go(px(card, k), 18.0 * k, on, Duration::ZERO)?;
        self.skin.go(px(card, k), 18.0 * k, on)?;
        self.pane.go(px(i, k), 10.0 * k, on)?;
        glide(&self.foot.visual, (card.x * k).round(), ((card.bottom() - FOOT) * k).round(), on)?;
        self.lie(on)?;
        // The buttons.
        let word = self.gfx.shared.measure(tr("Open"), 13.0, 500, None).0 + 28.0;
        let foot = card.bottom() - FOOT + (FOOT - 32.0) / 2.0;
        let mid = self.size.1 / 2.0 - 22.0;
        let (at, n) = self.rank.unwrap_or_default();
        let bar = i.bottom() + 6.0;
        for t in 0..self.tools.len() {
            let tool = self.tools[t].tool;
            let (r, seen) = match tool {
                Tool::Prev => (rect(12.0, mid, 44.0, 44.0), at > 0),
                Tool::Next => (rect(self.size.0 - 56.0, mid, 44.0, 44.0), at + 1 < n),
                Tool::Close => (rect(card.right() - PAD - 32.0, foot, 32.0, 32.0), true),
                Tool::Open => (rect(card.right() - PAD - 40.0 - word, foot, word, 32.0), true),
                Tool::Play => (rect(i.x, bar, 32.0, 32.0), self.play.is_some()),
                Tool::Mute => (rect(i.right() - 32.0, bar, 32.0, 32.0), self.play.is_some()),
            };
            let b = &mut self.tools[t];
            let was = std::mem::replace(&mut b.at, r);
            let shown = std::mem::replace(&mut b.seen, seen);
            glide(&b.layer.visual, (r.x * k).round(), (r.y * k).round(), on.filter(|_| was.w > 0.0 && shown))?;
            if shown != seen {
                fade(&b.layer.visual, None, seen as u8 as f32, self.m.content_in(), Duration::ZERO)?;
            }
            self.paint(tool)?;
        }
        self.time(on)
    }
    /// The same for what is in the file.
    fn lie(&mut self, on: Option<Spring>) -> Result<()> {
        let k = self.k;
        self.scroll = self.scroll.clamp(0.0, (self.high() - self.inside().h).max(0.0));
        let (fit, r) = (self.fit(), self.room());
        self.zoom = self.zoom.held(fit, (r.w, r.h));
        let z = self.zoom;
        // Text is broken anew when it has more room or less.
        let wide = self.inside().w;
        let code = self.gfx.shared.code().map_or(7.0, |c| c.1);
        let sprite = self.play.as_ref().map(|p| p.sprite.clone());
        let Some(l) = &mut self.leaf else { return self.scrolled(on) };
        match &mut l.kind {
            Kind::Picture { pic, layer, fine, .. } => {
                let size = Vector2 { X: fit.0 * k, Y: fit.1 * k };
                let sharp = z.by > 1.01;
                // As many pixels as are seen, or all there are. Fewer than that would be made up.
                let need = if sharp { (pic.w as f32, pic.h as f32) } else { (size.X.round().max(1.0), size.Y.round().max(1.0)) };
                if *fine != sharp || layer.visual.Size()? != size || layer.stale() {
                    let pic = pic.clone();
                    layer.paint(need.0, need.1, 1.0, |p| p.image_fit(&pic, p.area(), 1.0))?;
                    layer.visual.SetSize(size)?;
                    *fine = sharp;
                }
                if let Some(s) = sprite {
                    s.SetSize(size)?;
                }
                scale(&l.body, None, z.by, on, Duration::ZERO)?;
                let (x, y) = (r.cx() + z.x - fit.0 * z.by / 2.0, r.cy() + z.y - fit.1 * z.by / 2.0);
                glide(&l.body, (x * k).round(), (y * k).round(), on)?;
            }
            Kind::Text { text, rows: all, most, tiles } => {
                let room = ((wide - 28.0 - gutter(text)) / code).max(10.0) as usize;
                if *most != room {
                    *most = room;
                    *all = rows(text, room);
                    for (_, t) in std::mem::take(tiles) {
                        l.body.Children()?.Remove(&t.visual)?;
                    }
                    // It is as high as its text, and only now is that known.
                    return self.lay(on);
                }
            }
            Kind::Pages { wide: was, tiles, .. } => {
                let need = (paper(rect(0.0, 0.0, wide, 0.0)) * k).round() as u32;
                if *was != need {
                    *was = need;
                    for (_, t) in std::mem::take(tiles) {
                        l.body.Children()?.Remove(&t.0)?;
                    }
                }
            }
        }
        self.scrolled(on)
    }
    /// Paint what has come into view, and let go of what is far away.
    fn scrolled(&mut self, on: Option<Spring>) -> Result<()> {
        let (i, k, high, scroll) = (self.inside(), self.k, self.high(), self.scroll);
        if high > i.h {
            let long = (i.h * i.h / high).max(28.0);
            let y = i.y + 4.0 + (i.h - 8.0 - long) * scroll / (high - i.h);
            self.rail.go(px(rect(i.right() - 9.0, y, 5.0, long), k), 2.5 * k, on, self.m.content_in())?;
        } else {
            self.rail.hide(self.m.content_out())?;
        }
        let (gfx, pal) = (&self.gfx, &self.pal);
        let Some(l) = &mut self.leaf else { return Ok(()) };
        // One and a half times what is seen: a turn of the wheel must not show anything empty.
        let (from, to) = (scroll - i.h * 0.5, scroll + i.h * 1.5);
        let child = |v: &Visual, y: f32| {
            v.SetOffset(windows_numerics::Vector3 { X: 0.0, Y: (y * k).round(), Z: 0.0 })?;
            l.body.Children()?.InsertAtTop(v)
        };
        match &mut l.kind {
            Kind::Picture { .. } => return Ok(()),
            Kind::Text { text, rows, tiles, .. } => {
                let one = TILE as f32 * ROW;
                let near = |t: usize| t as f32 * one < to && (t + 1) as f32 * one > from;
                for t in tiles.keys().copied().filter(|t| !near(*t)).collect::<Vec<_>>() {
                    if let Some(t) = tiles.remove(&t) {
                        l.body.Children()?.Remove(&t.visual)?;
                    }
                }
                let gutter = gutter(text);
                for (t, some) in rows.chunks(TILE).enumerate().filter(|(t, _)| near(*t)) {
                    if tiles.contains_key(&t) {
                        continue;
                    }
                    let layer = gfx.layer()?;
                    layer.paint(i.w, some.len() as f32 * ROW, k, |p| {
                        for (n, (number, s)) in some.iter().enumerate() {
                            let y = n as f32 * ROW;
                            if let Some(n) = number {
                                p.text(&n.to_string(), rect(0.0, y, gutter - 6.0, ROW), Ui::style(11.0, 400, pal.faint, Align::Right));
                            }
                            p.code(s, rect(gutter + 6.0, y, i.w, ROW), pal.text);
                        }
                    })?;
                    child(&layer.visual.cast()?, TOP + t as f32 * one)?;
                    tiles.insert(t, layer);
                }
            }
            Kind::Pages { sizes, ask, wide, tiles } => {
                let w = paper(i);
                let mut y = GAP;
                for (n, s) in sizes.iter().enumerate() {
                    let h = s.1 / s.0 * w;
                    let near = y < to && y + h > from;
                    if near && !tiles.contains_key(&n) {
                        let sheet = gfx.compositor.CreateSpriteVisual()?;
                        sheet.SetBrush(&gfx.compositor.CreateColorBrushWithColor(ui_color(Color::WHITE))?)?;
                        sheet.SetSize(Vector2 { X: w * k, Y: (h * k).round() })?;
                        child(&sheet.cast()?, y)?;
                        sheet.SetOffset(windows_numerics::Vector3 { X: ((i.w - w) / 2.0 * k).round(), Y: (y * k).round(), Z: 0.0 })?;
                        tiles.insert(n, (sheet, None));
                        let _ = ask.send((n as u32, *wide));
                    } else if !near {
                        if let Some(t) = tiles.remove(&n) {
                            l.body.Children()?.Remove(&t.0)?;
                        }
                    }
                    y += h + GAP;
                }
            }
        }
        glide(&l.body, (i.x * k).round(), ((i.y - scroll) * k).round(), on)
    }
    /// What the file is.
    fn sign(&self) -> Result<()> {
        let (card, pal) = (self.card(), &self.pal);
        let room = self.tools.iter().find(|t| t.tool == Tool::Open).map_or(card.w, |t| t.at.x - card.x);
        self.foot.paint(card.w, FOOT, self.k, |p| {
            let w = room - 16.0 - 12.0;
            p.text(&self.name, rect(16.0, 8.0, w, 21.0), Ui::style(14.0, 600, pal.text, Align::Left));
            let count = self.rank.filter(|r| r.1 > 1).map(|(a, n)| tr("{} of {}").replacen("{}", &(a + 1).to_string(), 1).replacen("{}", &n.to_string(), 1));
            let mut x = 16.0;
            for s in count.iter().chain(&self.facts) {
                let one = p.measure(s, 11.5, 400) + 14.0;
                if x + one > 16.0 + w {
                    break;
                }
                p.fill(rect(x, 32.0, one, 18.0), 6.0, pal.track);
                p.text(s, rect(x, 32.0, one, 18.0), Ui::style(11.5, 400, pal.dim, Align::Center));
                x += one + 5.0;
            }
        })
    }
    fn paint(&self, tool: Tool) -> Result<()> {
        let Some(b) = self.tools.iter().find(|b| b.tool == tool && b.seen) else { return Ok(()) };
        let (pal, hot) = (&self.pal, self.hot == Some(tool));
        let sign = match tool {
            Tool::Prev => g::LEFT,
            Tool::Next => g::RIGHT,
            Tool::Close => g::CLOSE,
            Tool::Play if self.play.as_ref().is_some_and(|p| p.on) => g::PAUSE,
            Tool::Play => g::PLAY,
            Tool::Mute if self.play.as_ref().is_some_and(|p| p.film.muted()) => g::MUTE,
            _ => g::VOLUME[3],
        };
        b.layer.paint(b.at.w, b.at.h, self.k, |p: &mut Painter| {
            let a = p.area();
            match tool {
                Tool::Prev | Tool::Next => {
                    p.fill(a, a.h / 2.0, pal.solid.alpha(if hot { 1.0 } else { 0.8 }));
                    p.stroke(a, a.h / 2.0, 1.0, pal.line);
                }
                Tool::Open => p.fill(a, a.h / 2.0, pal.track),
                _ => {}
            }
            if hot {
                p.fill(a, a.h / 2.0, pal.glow);
            }
            if tool == Tool::Open {
                p.text(tr("Open"), a, TextStyle { ..Ui::style(13.0, 500, pal.text, Align::Center) });
            } else {
                p.icon(sign, a, if matches!(tool, Tool::Prev | Tool::Next) { 16.0 } else { 14.0 }, pal.text);
            }
        })
    }
    /// How far the film is.
    fn time(&mut self, on: Option<Spring>) -> Result<()> {
        let (t, k, i) = (self.track(), self.k, self.inside());
        let Some(p) = &mut self.play else { return Ok(()) };
        let at = p.film.at().min(p.film.long);
        let said = format!("{} / {}", clock(at), clock(p.film.long));
        if p.said != said || p.bar.stale() || on.is_some() || p.bar.visual.Size()?.X != (i.w * k).ceil() {
            p.bar.paint(i.w, t.h, k, |q| {
                q.fill(rect(t.x - i.x, t.h / 2.0 - 2.0, t.w, 4.0), 2.0, self.pal.track);
                q.text(&said, rect(t.right() - i.x + 8.0, 0.0, 84.0, t.h), Ui::style(11.5, 400, self.pal.dim, Align::Center));
            })?;
            p.said = said;
        }
        if on.is_some() || p.done.at().is_none() || p.on {
            glide(&p.bar.visual, (i.x * k).round(), (t.y * k).round(), on)?;
        }
        let far = if p.film.long > 0.0 { (at / p.film.long) as f32 } else { 0.0 };
        p.done.go(px(rect(t.x, t.cy() - 2.0, (t.w * far).max(4.0), 4.0), k), 2.0 * k, on, Duration::ZERO)?;
        if p.on && p.film.over() {
            p.on = false;
            self.paint(Tool::Play)?;
        }
        Ok(())
    }

    /// Grow out of there, in units of the interface.
    pub fn come(&self, from: Option<Rect>) -> Result<()> {
        let (s, x, y) = self.small(from);
        let on = self.m.panel();
        scale(&self.hold, Some(s), 1.0, on, Duration::ZERO)?;
        go(&self.hold, h!("Offset.X"), Some(x), 0.0, on, Duration::ZERO)?;
        go(&self.hold, h!("Offset.Y"), Some(y), 0.0, on, Duration::ZERO)
    }
    /// Go back there.
    pub fn leave(&mut self, to: Option<Rect>) -> Result<()> {
        // The room gets light at once, and the card is seen for most of its way.
        let (time, wait) = (self.m.content_in(), self.m.content_out());
        self.end = Some(Instant::now() + time + wait);
        if let Some(p) = &self.play {
            p.film.play(false);
        }
        let (s, x, y) = self.small(to);
        let on = self.m.retreat();
        scale(&self.hold, None, s, on, Duration::ZERO)?;
        go(&self.hold, h!("Offset.X"), None, x, on, Duration::ZERO)?;
        go(&self.hold, h!("Offset.Y"), None, y, on, Duration::ZERO)?;
        fade(&self.shade, None, 0.0, time + wait, Duration::ZERO)?;
        for b in self.tools.iter().filter(|b| matches!(b.tool, Tool::Prev | Tool::Next)) {
            fade(&b.layer.visual, None, 0.0, wait, Duration::ZERO)?;
        }
        fade(&self.hold, None, 0.0, time, wait)
    }
    /// How small the card is there, and how far it is moved for that. Without a place it only shrinks a little.
    fn small(&self, at: Option<Rect>) -> (f32, f32, f32) {
        let (c, k) = (self.card(), self.k);
        let Some(r) = at else { return (0.92, c.cx() * 0.08 * k, c.cy() * 0.08 * k) };
        // A row of the list begins with its picture.
        let r = if r.w > r.h * 3.0 { rect(r.x, r.y, r.h * 1.5, r.h) } else { r };
        let s = (r.w / c.w).min(r.h / c.h).max(0.02);
        (s, (r.cx() - c.cx() * s) * k, (r.cy() - c.cy() * s) * k)
    }
    /// Whether the pointer holds something of it.
    pub fn held(&self) -> bool {
        self.grip.is_some()
    }
    pub fn leaving(&self) -> bool {
        self.end.is_some()
    }
    /// Whether it is gone, and otherwise when to look again.
    pub fn tick(&mut self) -> (bool, Option<Duration>) {
        let now = Instant::now();
        if let Some(e) = self.end {
            return (now >= e, Some(e.saturating_duration_since(now)));
        }
        if self.old.as_ref().is_some_and(|o| now >= o.1) {
            if let Some((l, _)) = self.old.take() {
                let _ = self.pane.visual.Children().and_then(|c| c.Remove(&l.root));
            }
        }
        let old = self.old.as_ref().map(|o| o.1.saturating_duration_since(now));
        if self.play.is_some() && !matches!(self.grip, Some(Grip::Seek)) {
            let _ = self.time(None);
        }
        let runs = self.play.as_ref().is_some_and(|p| p.on).then_some(Duration::from_millis(100));
        (false, old.into_iter().chain(runs).min())
    }

    /// `by`: how far the wheel was turned.
    pub fn mouse(&mut self, m: u32, at: (f32, f32), by: f32) -> Wanted {
        let (card, i) = (self.card(), self.inside());
        let on = self.tools.iter().find(|b| b.seen && inside(b.at, at)).map(|b| b.tool);
        let picture = matches!(self.leaf, Some(Leaf { kind: Kind::Picture { icon: false, .. }, .. }));
        match m {
            WM_MOUSEMOVE => match self.grip {
                Some(Grip::Pan(x, y, moved)) => {
                    let (dx, dy) = (at.0 - x, at.1 - y);
                    if moved || dx.abs().max(dy.abs()) > 3.0 {
                        self.grip = Some(Grip::Pan(at.0, at.1, true));
                        self.zoom = Zoom { x: self.zoom.x + dx, y: self.zoom.y + dy, ..self.zoom };
                        let _ = self.lie(None);
                    }
                }
                Some(Grip::Rail(off)) => {
                    let long = self.rail.at().map_or(28.0, |r| r.h / self.k);
                    let far = (at.1 - off - i.y - 4.0) / (i.h - 8.0 - long).max(1.0);
                    self.scroll = far * (self.high() - i.h);
                    let _ = self.lie(None);
                }
                Some(Grip::Seek) => self.seek(at.0),
                _ => {
                    if self.hot != on {
                        let was = std::mem::replace(&mut self.hot, on);
                        let _ = was.into_iter().chain(on).try_for_each(|t| self.paint(t));
                    }
                }
            },
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let rail = self.rail.at().map(|r| rect(r.x / self.k - 6.0, r.y / self.k, r.w / self.k + 12.0, r.h / self.k)).filter(|r| inside(*r, at));
                self.grip = match (on, rail) {
                    (Some(t), _) => {
                        let _ = self.press(t, true);
                        Some(Grip::Tool(t))
                    }
                    (_, Some(r)) => Some(Grip::Rail(at.1 - r.y)),
                    _ if !inside(card, at) => return Wanted::Close,
                    _ if self.play.is_some() && inside(self.track(), at) => {
                        self.seek(at.0);
                        Some(Grip::Seek)
                    }
                    _ if !picture || !inside(i, at) => None,
                    _ if m == WM_LBUTTONDBLCLK && self.play.is_none() => return self.closer(if self.zoom.by > 1.01 { 1.0 } else { self.real().max(2.5) }, at),
                    _ => Some(Grip::Pan(at.0, at.1, false)),
                };
            }
            WM_LBUTTONUP => match self.grip.take() {
                Some(Grip::Tool(t)) => {
                    let _ = self.press(t, false);
                    if on == Some(t) {
                        return self.act(t);
                    }
                }
                Some(Grip::Pan(_, _, false)) if self.play.is_some() => return self.act(Tool::Play),
                _ => {}
            },
            WM_RBUTTONDOWN | WM_MBUTTONDOWN if !inside(card, at) => return Wanted::Close,
            WM_MOUSEWHEEL if picture && inside(card, at) => return self.closer(self.zoom.by * 1.25f32.powf(by), at),
            WM_MOUSEWHEEL => self.scroll(-by * 100.0),
            _ => {}
        }
        Wanted::Nothing
    }
    fn act(&mut self, t: Tool) -> Wanted {
        match t {
            Tool::Prev => return Wanted::Pass(-1),
            Tool::Next => return Wanted::Pass(1),
            Tool::Open => return Wanted::Open,
            Tool::Close => return Wanted::Close,
            Tool::Play => {
                if let Some(p) = &mut self.play {
                    if !p.on && p.film.over() {
                        p.film.seek(0.0);
                    }
                    p.on = !p.on;
                    p.film.play(p.on);
                }
            }
            Tool::Mute => {
                if let Some(p) = &self.play {
                    p.film.mute(!p.film.muted());
                }
            }
        }
        let _ = self.paint(t);
        Wanted::Nothing
    }
    /// The button gives way under the pointer.
    fn press(&self, t: Tool, down: bool) -> Result<()> {
        let Some(b) = self.tools.iter().find(|b| b.tool == t) else { return Ok(()) };
        b.layer.visual.SetCenterPoint(windows_numerics::Vector3 { X: b.at.w * self.k / 2.0, Y: b.at.h * self.k / 2.0, Z: 0.0 })?;
        scale(&b.layer.visual, None, if down { 0.92 } else { 1.0 }, self.m.feedback(), Duration::ZERO)
    }
    fn seek(&mut self, x: f32) {
        let t = self.track();
        if let Some(p) = &self.play {
            p.film.seek(((x - t.x) / t.w).clamp(0.0, 1.0) as f64 * p.film.long);
        }
        let _ = self.time(None);
    }
    /// How much larger it is with one pixel for each of its own.
    fn real(&self) -> f32 {
        match &self.leaf {
            Some(Leaf { kind: Kind::Picture { pic, .. }, .. }) => pic.w as f32 / self.k / self.fit().0.max(1.0),
            _ => 1.0,
        }
    }
    /// See it so much larger than it fits, around this point.
    fn closer(&mut self, by: f32, at: (f32, f32)) -> Wanted {
        let r = self.room();
        let by = by.clamp(1.0, (self.real() * 8.0).max(4.0));
        self.zoom = if by == 1.0 { Zoom::default() } else { self.zoom.to(by, (at.0 - r.cx(), at.1 - r.cy())) };
        let _ = self.lay(self.m.follow());
        let _ = self.sign();
        match &self.leaf {
            Some(Leaf { kind: Kind::Picture { most: false, .. }, .. }) if by > 1.0 && self.play.is_none() => Wanted::Closer,
            _ => Wanted::Nothing,
        }
    }
    /// So much further down.
    pub fn scroll(&mut self, by: f32) {
        if self.scrolls() {
            self.scroll += by;
            let _ = self.lie(self.m.follow());
        }
    }
    /// How much of it is seen at a time.
    pub fn sheet(&self) -> f32 {
        self.inside().h - 2.0 * ROW
    }
}

/// How much room the numbers of the lines take.
fn gutter(text: &str) -> f32 {
    text.lines().count().max(100).ilog10() as f32 * 7.0 + 26.0
}
/// How wide a page is in this.
fn paper(i: Rect) -> f32 {
    i.w - 2.0 * GAP - 14.0
}
