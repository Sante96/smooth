//! The window for folders, except for the list itself: that is a window of Windows, on top of its card.
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::files::{first_shown, on_disk, parts, status, tab_width, By, Deed, Look, Order, BIN, GALLERY, LINUX, NETWORK, TAB_GAP, THIS_PC};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::places::{Drive, Kind};

/// How high the part is by which the window can be taken, where nothing can be clicked.
pub const HEAD: f32 = 46.0;
const ROUND: f32 = 14.0;
/// Between two pieces of the path.
const GAP: f32 = 16.0;

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let (f, a) = (&st.files, ui.p.area());
    let p = parts(a.w, a.h);
    // Through the list one sees the glass, but it adds this light to it: the rest has to match.
    let light = Color::WHITE.alpha(0.105);
    if !f.home {
        ui.p.fill(p.card, ROUND, if !f.solid { light } else { list_color(c.dark) });
    }

    let mut x = a.x + 12.0;
    for (glyph, label, keys, act) in
        [(g::BACK, tr("Back"), "Alt+\u{2190}", FilesAct::Back), (g::FORWARD, tr("Forward"), "Alt+\u{2192}", FilesAct::Forward), (g::UP, tr("One folder up"), "Alt+\u{2191}", FilesAct::Up)]
    {
        let r = rect(x, p.bar.y, 34.0, p.bar.h);
        x += 36.0;
        let on = !(f.home && act == FilesAct::Up);
        ui.p.icon(glyph, r, 13.0, if on { c.text } else { c.faint });
        if on {
            ui.spot(r, label, 10.0, Act::Files(act)).tip = Some(format!("{label}\n{keys}"));
        }
    }
    let x = p.card.x.max(x + 8.0);
    let wide = if a.w >= 900.0 { 240.0 } else { 170.0 };
    let r = rect(p.bar.right() - wide, p.bar.y, wide, p.bar.h);
    path(ui, rect(x, r.y, r.x - 8.0 - x, r.h));
    search(ui, r);

    tabs(ui, p.tabs);
    let end = a.w - 12.0 - 114.0;
    let max = if f.full { (g::RESTORE, tr("Restore")) } else { (g::MAXIMISE, tr("Maximise")) };
    for (i, (glyph, label, act)) in [(g::MINIMISE, tr("Minimise"), FilesAct::Min), (max.0, max.1, FilesAct::Max), (g::LEAVE, tr("Close"), FilesAct::Close)].into_iter().enumerate() {
        let r = rect(end + i as f32 * 38.0, 9.0, 36.0, 32.0);
        ui.p.icon(glyph, r, 10.0, c.text);
        let bad = act == FilesAct::Close;
        let s = ui.spot(r, label, 10.0, Act::Files(act));
        (s.bad, s.tip) = (bad, Some(label.into()));
    }

    if let Some(side) = p.side {
        ui.p.fill(side, ROUND, if f.solid { c.card } else { light });
        let area = side.inset(6.0, 6.0);
        ui.out.body = Some((area, column(f, area).last().map_or(0.0, |b| b.1.bottom() + 2.0)));
    }

    if f.home {
        // Seen is a layer of its own, that can fade; from here comes only what can be clicked.
        ui.p.clip(Rect::default());
        home(ui);
        ui.p.unclip();
        return;
    }
    let foot = rect(p.card.x + 8.0, p.card.bottom() + 3.0, p.card.w - 8.0, 30.0);
    let views = [(g::TILES, tr("Icons"), Look::default()), (g::LIST, tr("Details"), Look::Details)];
    for (i, (glyph, label, look)) in views.into_iter().enumerate() {
        let r = rect(foot.right() - 72.0 + i as f32 * 37.0, foot.y + 1.0, 35.0, 28.0);
        // The size of the icons does not matter.
        let on = std::mem::discriminant(&f.look) == std::mem::discriminant(&look);
        if on {
            ui.p.fill(r, 9.0, c.track);
        }
        ui.p.icon(glyph, r, 13.0, c.text);
        let s = ui.spot(r, label, 9.0, Act::Files(FilesAct::Look(look)));
        (s.role, s.tip) = (Role::Radio(on), Some(format!("{label}\n{}", tr("Ctrl and the wheel change the view"))));
    }
    let mut words = status(f.count, f.selected);
    if f.busy {
        words = format!("{} {words}", tr("Searching…"));
    }
    ui.text(&words, rect(foot.x, foot.y, (foot.w - 88.0).max(0.0), foot.h), 12.0, 400, c.dim);
    tools(ui, p.tools);
}

/// Light up what files are dragged over.
fn lit(ui: &Ui, r: Rect, q: f32, act: &FilesAct) {
    if ui.st.files.onto.as_ref() == Some(act) {
        ui.p.fill(r, q, ui.c.accent.alpha(0.4));
    }
}

/// Every folder that is open here, and room to take the window by.
fn tabs(ui: &mut Ui, row: Rect) {
    let (f, c) = (&ui.st.files, ui.c);
    let w = tab_width(f.tabs.len(), row.w);
    let mut x = row.x;
    for (i, (name, path)) in f.tabs.iter().enumerate() {
        let (r, on) = (rect(x, row.y, w, row.h), i == f.tab);
        x += w + TAB_GAP;
        if on {
            ui.out.slab = Some((r, 10.0));
        }
        lit(ui, r, 10.0, &FilesAct::Tab(i));
        let (wide, cross) = (w >= 80.0, w >= 80.0 || on && w >= 44.0);
        if wide {
            ui.p.icon(if path == THIS_PC { g::HOME } else { g::FOLDER }, rect(r.x + 8.0, r.y, 20.0, r.h), 13.0, if on { c.accent } else { c.dim });
        }
        let from = r.x + if wide { 34.0 } else { 8.0 };
        ui.text(name, rect(from, r.y, (r.right() - if cross { 30.0 } else { 6.0 } - from).max(0.0), r.h), 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        let s = ui.spot(r, name, 10.0, Act::Files(FilesAct::Tab(i)));
        (s.role, s.tip) = (Role::Radio(on), Some(if on_disk(path) { format!("{name}\n{path}") } else { name.clone() }));
        if cross {
            let (r, label) = (rect(r.right() - 28.0, r.y + 7.0, 20.0, 20.0), tr("Close the tab"));
            ui.p.icon(g::LEAVE, r, 8.0, c.dim);
            ui.spot(r, label, 6.0, Act::Files(FilesAct::Shut(i))).tip = Some(format!("{label}\nCtrl+W"));
        }
    }
    let (r, label) = (rect(x, row.y, 34.0, row.h), tr("New tab"));
    ui.p.icon(g::ADD, r, 12.0, c.text);
    ui.spot(r, label, 10.0, Act::Files(FilesAct::NewTab)).tip = Some(format!("{label}\nCtrl+T"));
}

/// New things, what can be done with the selected ones, and how all of them are seen: the row that File Explorer has too.
fn tools(ui: &mut Ui, row: Rect) {
    let (f, c) = (&ui.st.files, ui.c);
    let (real, some) = (on_disk(&f.here) && !f.finding, f.selected > 0);
    // Words only where there is room for them.
    let words = row.w >= 700.0;
    let mut x = row.x;
    let menu = |ui: &mut Ui, x: &mut f32, glyph, label: &str, on: bool, m| {
        let w = if words { ui.p.measure(label, 13.0, 400).ceil() + 58.0 } else { 52.0 };
        let r = rect(*x, row.y, w, row.h);
        *x += w + 2.0;
        ui.p.icon(glyph, rect(r.x + 9.0, r.y, 18.0, r.h), 15.0, if on { c.accent } else { c.faint });
        if words {
            ui.text(label, rect(r.x + 33.0, r.y, w - 54.0, r.h), 13.0, 400, if on { c.text } else { c.faint });
        }
        ui.p.icon(g::DOWN, rect(r.right() - 21.0, r.y, 12.0, r.h), 8.0, if on { c.dim } else { c.faint });
        if on {
            ui.spot(r, label, 10.0, Act::Files(FilesAct::Menu(m))).tip = (!words).then(|| label.into());
        }
    };
    let line = |ui: &Ui, x: &mut f32| {
        ui.p.fill(rect(*x + 5.0, row.y + 8.0, 1.0, row.h - 16.0), 0.0, c.line);
        *x += 11.0;
    };
    menu(ui, &mut x, g::ADD, tr("New"), real, FilesMenu::New);
    line(ui, &mut x);
    for (glyph, label, keys, on, d) in [
        (g::CUT, tr("Cut"), "Ctrl+X", some, Deed::Cut),
        (g::COPY, tr("Copy"), "Ctrl+C", some, Deed::Copy),
        (g::PASTE, tr("Paste"), "Ctrl+V", real && f.paste, Deed::Paste),
        (g::RENAME, tr("Rename"), "F2", some, Deed::Rename),
        (g::DELETE, tr("Delete"), "Del", some, Deed::Delete),
    ] {
        let r = rect(x, row.y, 38.0, row.h);
        x += 40.0;
        ui.p.icon(glyph, r, 15.0, if on { c.text } else { c.faint });
        if on {
            ui.spot(r, label, 10.0, Act::Files(FilesAct::Do(d))).tip = Some(format!("{label}\n{keys}"));
        }
    }
    line(ui, &mut x);
    menu(ui, &mut x, g::SORT, tr("Sort"), true, FilesMenu::Sort);
    menu(ui, &mut x, g::TILES, tr("View"), true, FilesMenu::View);
}

/// A line of a menu: a sign, what it says, and what it does. `None` is a gap.
pub type Line = Option<(char, &'static str, FilesAct)>;
const LINE: f32 = 32.0;
const SPACE: f32 = 9.0;
pub fn lines(f: &FilesView, m: FilesMenu) -> Vec<Line> {
    match m {
        FilesMenu::New => vec![Some((g::FOLDER, tr("Folder"), FilesAct::Do(Deed::NewFolder))), Some((g::FILE, tr("Text document"), FilesAct::Do(Deed::NewText)))],
        FilesMenu::View => [
            (tr("Very large icons"), Look::Icons(256)),
            (tr("Large icons"), Look::Icons(96)),
            (tr("Medium icons"), Look::Icons(48)),
            (tr("Small icons"), Look::Small),
            (tr("List"), Look::List),
            (tr("Details"), Look::Details),
            (tr("Tiles"), Look::Tiles),
            (tr("Content"), Look::Content),
        ]
        .map(|(label, l)| Some((if f.look == l { g::CHECK } else { ' ' }, label, FilesAct::Look(l))))
        .into(),
        FilesMenu::Place(i) => {
            vec![Some((g::ADD, tr("Open in a new tab"), FilesAct::Aside(i))), Some((g::UNPIN, tr("Remove from this list"), FilesAct::Forget(i)))]
        }
        FilesMenu::Sort => {
            let down = f.order.is_some_and(|o| o.down);
            let mark = |on| if on { g::CHECK } else { ' ' };
            let by = |b, label| Some((mark(f.order.is_some_and(|o| o.by == b)), label, FilesAct::Sort(Order { by: b, down })));
            // Sorted by something else, it is the names whose direction one chooses.
            let to = |d, label| Some((mark(f.order.is_some() && down == d), label, FilesAct::Sort(Order { by: f.order.map_or(By::Name, |o| o.by), down: d })));
            vec![by(By::Name, tr("Name")), by(By::Date, tr("Date modified")), by(By::Size, tr("Size")), by(By::Kind, tr("Type")), None, to(false, tr("Ascending")), to(true, tr("Descending"))]
        }
    }
}
pub fn menu_size(sh: &smooth_compose::painter::Shared, all: &[Line]) -> (f32, f32) {
    let w = all.iter().flatten().map(|l| sh.measure(l.1, 13.0, 400, None).0).fold(0.0, f32::max);
    (w.ceil() + 66.0, all.iter().map(|l| if l.is_some() { LINE } else { SPACE }).sum::<f32>() + 10.0)
}
/// Where the lines are in a menu this wide, with their numbers.
fn rows(all: &[Line], w: f32) -> impl Iterator<Item = (usize, Rect)> + '_ {
    all.iter().enumerate().scan(5.0, move |y, (i, l)| {
        let r = rect(5.0, *y, w - 10.0, if l.is_some() { LINE } else { SPACE });
        *y += r.h;
        Some((i, r))
    })
}
/// The line at this point of a menu.
pub fn menu_at(all: &[Line], w: f32, x: f32, y: f32) -> Option<usize> {
    rows(all, w).find(|(i, r)| all[*i].is_some() && r.contains(x, y)).map(|r| r.0)
}
pub fn menu(p: &Painter, pal: &Palette, all: &[Line], hot: Option<usize>) {
    let a = p.area();
    p.fill(a, 12.0, pal.solid.alpha(1.0));
    p.stroke(a.inset(0.5, 0.5), 11.5, 1.0, pal.line);
    for (i, r) in rows(all, a.w) {
        let Some((glyph, label, _)) = &all[i] else {
            p.fill(rect(r.x + 8.0, r.cy(), r.w - 16.0, 1.0), 0.0, pal.line);
            continue;
        };
        if hot == Some(i) {
            p.fill(r, 8.0, pal.accent.alpha(0.22));
        }
        p.icon(*glyph, rect(r.x + 6.0, r.y, 22.0, r.h), 13.0, pal.accent);
        p.text(label, rect(r.x + 36.0, r.y, r.w - 40.0, r.h), Ui::style(13.0, 400, pal.text, Align::Left));
    }
}

/// Why the list is empty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nothing {
    /// Files can be put there.
    Folder,
    /// They cannot.
    Place,
    Search,
}
/// In the middle of an empty list.
pub fn nothing(p: &Painter, pal: &Palette, why: Nothing) {
    let a = p.area();
    let y = (a.h / 2.0 - 78.0).max(28.0);
    let r = rect(a.cx() - 38.0, y, 76.0, 76.0);
    p.fill(r, 38.0, pal.accent.alpha(0.14));
    p.icon(if why == Nothing::Search { g::SEARCH } else { g::FOLDER }, r, 30.0, pal.accent);
    let line = |s, y, h, size, weight, c| p.text(s, rect(8.0, y, (a.w - 16.0).max(0.0), h), Ui::style(size, weight, c, Align::Center));
    line(if why == Nothing::Search { tr("Nothing was found") } else { tr("Nothing here yet") }, y + 90.0, 24.0, 16.0, 600, pal.text);
    if why == Nothing::Folder {
        line(tr("Drop files here, or paste them with Ctrl+V"), y + 115.0, 20.0, 12.5, 400, pal.dim);
    }
}

/// The size of a bubble with a name and what there is to say about it. The rest of the drawing is `bubble`.
pub fn bubble_size(sh: &smooth_compose::painter::Shared, title: &str, text: &str) -> (f32, f32) {
    let (w, h) = sh.measure(title, 12.5, 600, Some(BUBBLE));
    let one = sh.measure(title, 12.5, 600, None).0;
    let lines = text.lines().map(|l| sh.measure(l, 12.0, 400, None).0).fold(0.0, f32::max);
    let rows = text.lines().count() as f32;
    (w.max(one.min(BUBBLE)).max(lines.min(BUBBLE)).ceil() + 25.0, h.ceil() + rows * 17.0 + if rows > 0.0 { 3.0 } else { 0.0 } + 15.0)
}
/// How wide its text may be.
const BUBBLE: f32 = 340.0;
pub fn bubble(p: &Painter, pal: &Palette, title: &str, text: &str) {
    let a = p.area();
    p.fill(a, 10.0, pal.solid.alpha(1.0));
    p.stroke(a.inset(0.5, 0.5), 9.5, 1.0, pal.line);
    let mut a = a.inset(12.0, 7.0);
    let mut foot = a.cut_bottom(text.lines().count() as f32 * 17.0);
    p.text(title, a, TextStyle { wrap: true, ..Ui::style(12.5, 600, pal.text, Align::Left) });
    for l in text.lines() {
        p.text(l, foot.cut_top(17.0), Ui::style(12.0, 400, pal.dim, Align::Left));
    }
}

/// What a file looks like inside, over all of the window.
#[derive(Default)]
pub struct Glance {
    pub name: String,
    pub path: String,
    /// What Windows says about it, in one line.
    pub about: String,
    pub text: Option<String>,
    /// And whether it is only the icon.
    pub picture: Option<(std::rc::Rc<smooth_compose::Bitmap>, bool)>,
}
/// `k`: pixels for one unit.
pub fn glance(p: &Painter, pal: &Palette, g: &Glance, k: f32) {
    let a = p.area();
    p.fill(a, 0.0, Color::BLACK.alpha(if pal.dark { 0.55 } else { 0.35 }));
    const FOOT: f32 = 58.0;
    let most = a.inset((a.w * 0.06).max(12.0), 28.0);
    let room = (most.w - 24.0, most.h - 12.0 - FOOT);
    if room.0 < 80.0 || room.1 < 60.0 {
        return;
    }
    let (w, h) = match &g.picture {
        _ if g.text.is_some() => (room.0.min(760.0), room.1),
        Some((_, true)) | None => (400.0f32.min(room.0), 170.0f32.min(room.1)),
        Some((b, _)) => {
            let (w, h) = (b.w as f32 / k, b.h as f32 / k);
            let s = (room.0 / w).min(room.1 / h).min(1.0);
            ((w * s).max(400.0f32.min(room.0)), h * s)
        }
    };
    let card = a.center(w + 24.0, h + 12.0 + FOOT);
    p.fill(card, 18.0, pal.solid.alpha(1.0));
    p.stroke(card.inset(0.5, 0.5), 17.5, 1.0, pal.line);
    let inside = rect(card.x + 12.0, card.y + 12.0, w, h);
    if let Some(t) = &g.text {
        // shortcut: the beginning only, it does not scroll. When somebody wants to read there, it should.
        p.fill(inside, 10.0, pal.well);
        let mut page = inside.inset(14.0, 10.0);
        for l in t.lines().take((page.h / 18.0) as usize) {
            p.text(&l.chars().take(400).collect::<String>().replace('\t', "    "), page.cut_top(18.0), Ui::style(12.5, 400, pal.text, Align::Left));
        }
    } else if let Some((b, icon)) = &g.picture {
        if *icon {
            p.image_fit(b, inside.center(112.0, 112.0), 1.0);
        } else {
            let s = (inside.w / b.w as f32).min(inside.h / b.h as f32).min(1.0 / k);
            p.image(b, inside.center(b.w as f32 * s, b.h as f32 * s), 10.0, 1.0);
        }
    }
    let line = |y, h| rect(card.x + 16.0, card.bottom() - FOOT + y, card.w - 32.0, h);
    p.text(&g.name, line(9.0, 21.0), Ui::style(14.0, 600, pal.text, Align::Center));
    p.text(&g.about, line(30.0, 18.0), Ui::style(12.0, 400, pal.dim, Align::Center));
}

/// What the list lies on where nothing shines through.
pub fn list_color(dark: bool) -> Color {
    if dark {
        rgb(0x191919)
    } else {
        Color::WHITE
    }
}

/// The path, or a field to write one.
fn path(ui: &mut Ui, bar: Rect) {
    if ui.st.field == Some(Field::Path) {
        ui.field(bar, Field::Path, tr("Write the path"), None, 13.5);
        return;
    }
    let (f, c) = (&ui.st.files, ui.c);
    ui.p.fill(bar, 14.0, c.well);
    let (mut at, end) = (bar.x + 4.0, bar.right() - 4.0);
    let x = &mut at;
    let widths: Vec<f32> = f.trail.iter().map(|s| ui.p.measure(s, 14.0, 600).ceil() + 20.0).collect();
    // Some room is always left to click beside it.
    for i in first_shown(&widths, GAP, end - *x - 30.0)..widths.len() {
        let last = i + 1 == widths.len();
        let r = rect(*x, bar.y + 3.0, widths[i].min(end - *x - 30.0).max(24.0), bar.h - 6.0);
        lit(ui, r, 10.0, &FilesAct::Crumb(i));
        ui.center(&f.trail[i], r.inset(8.0, 0.0), 14.0, if last { 600 } else { 400 }, if last { c.text } else { c.dim });
        ui.spot(r, &f.trail[i], 10.0, Act::Files(FilesAct::Crumb(i)));
        *x = r.right();
        if !last {
            ui.p.icon(g::RIGHT, rect(*x, bar.y, GAP, bar.h), 9.0, c.faint);
            *x += GAP;
        }
    }
    let label = tr("Write the path");
    let s = ui.spot(rect(*x, bar.y, bar.right() - *x, bar.h), label, 0.0, Act::Files(FilesAct::Write));
    (s.glow, s.tip) = (None, Some(format!("{label}\nCtrl+L")));
}

fn search(ui: &mut Ui, mut r: Rect) {
    let on = !ui.st.draft(Field::Find).is_empty();
    ui.field(r, Field::Find, tr("Search here"), Some(g::SEARCH), 13.0);
    let label = tr("End the search");
    let s = ui.out.spots.last_mut().unwrap();
    s.tip = (!on).then(|| format!("{}\nCtrl+F", tr("Search here")));
    if on {
        let x = r.cut_right(30.0);
        s.r = r;
        ui.p.fill(x.inset(3.0, 4.0), 9.0, ui.c.raised);
        ui.p.icon(g::LEAVE, x, 9.0, ui.c.dim);
        ui.spot(x.inset(3.0, 4.0), label, 9.0, Act::Files(FilesAct::Clear)).tip = Some(format!("{label}\nEsc"));
    }
}

/// The first page: where one can go from here, and what was used last. It takes the place of the list.
pub fn home(ui: &mut Ui) {
    let (st, c, f) = (ui.st, ui.c, &ui.st.files);
    let p = parts(ui.p.area().w, ui.p.area().h);
    let mut a = rect(p.card.x, p.card.y, p.card.w, (ui.p.area().h - p.card.y - 12.0).max(0.0));
    ui.text(&super::bar::greeting(st), rect(a.x + 6.0, p.tools.y, a.w - 12.0, p.tools.h), 20.0, 600, c.text);
    let card = |ui: &Ui, r| ui.p.fill(r, ROUND, if f.solid { c.card } else { Color::WHITE.alpha(0.105) });

    // shortcut: what there is no room for is left out, the page does not scroll. With many drives in a small window it should.
    let across = ((a.w + GUTTER) / 157.0).max(1.0) as usize;
    let rows = f.drives.len().div_ceil(across).min(if a.h < 400.0 { 1 } else { 2 });
    if a.h >= 500.0 && !f.places.is_empty() {
        let r = a.cut_top(112.0);
        a.cut_top(GUTTER);
        card(ui, r);
        let r = r.inset(8.0, 8.0);
        let n = f.places.len().min((r.w / 96.0) as usize);
        let w = (r.w / n as f32).min(152.0);
        for (i, p) in f.places[..n].iter().enumerate() {
            let t = rect(r.x + i as f32 * w, r.y, w, r.h);
            let act = FilesAct::Place(p.path.clone());
            lit(ui, t, 10.0, &act);
            picture(ui, &p.path, p.glyph, rect(t.x, t.y + 9.0, t.w, 48.0).center(48.0, 48.0));
            ui.center(&p.name, rect(t.x + 6.0, t.y + 64.0, t.w - 12.0, 22.0), 12.5, 400, c.text);
            thing(ui, t, &p.name, &p.path, act);
        }
    }
    if rows > 0 {
        let cols = across.min(f.drives.len());
        let w = (a.w + GUTTER) / cols as f32 - GUTTER;
        for line in f.drives.chunks(cols).take(rows) {
            let y = a.cut_top(78.0).y;
            a.cut_top(GUTTER);
            for (i, d) in line.iter().enumerate() {
                let r = rect(a.x + i as f32 * (w + GUTTER), y, w, 78.0);
                card(ui, r);
                let (name, path) = (called(d), format!("{}:\\", d.letter));
                let act = FilesAct::Place(path.clone());
                lit(ui, r, ROUND, &act);
                // Nearly full is not to be overlooked: the whole card says so, not only the bar.
                let v = d.room.map_or(0.0, used);
                let (col, low) = (super::bar::load_color(&c, v), v > super::bar::MUCH);
                if low {
                    ui.p.fill_gradient(r, ROUND, &[(0.0, col.alpha(if col == c.bad { 0.22 } else { 0.08 })), (1.0, col.alpha(0.02))], true);
                }
                let sign = rect(r.x + 12.0, r.y + 13.0, 34.0, 34.0);
                ui.p.fill(sign, 10.0, col.alpha(0.16));
                ui.p.icon(glyph(d), sign, 16.0, col);
                let t = rect(sign.right() + 10.0, r.y, r.right() - sign.right() - 20.0, r.h);
                ui.text(&name, rect(t.x, r.y + 12.0, t.w, 19.0), 13.0, 600, c.text);
                let detail = room(d);
                ui.text(&detail, rect(t.x, r.y + 30.0, t.w, 17.0), 11.5, 400, c.dim);
                if let Some(v) = d.room {
                    load(ui, rect(r.x + 12.0, r.bottom() - 17.0, r.w - 24.0, 5.0), v);
                }
                let s = thing(ui, r, &name, &path, act);
                (s.glow, s.detail) = (Some(ROUND), detail);
            }
        }
    }
    if a.h < HEADING + ROW + 8.0 {
        return;
    }
    let (n, mut left) = (((a.h - HEADING - 8.0) / ROW) as usize, a);
    if !f.often.is_empty() && a.w >= 560.0 {
        let r = left.cut_right((a.w * 0.36).round());
        left.cut_right(GUTTER);
        card(ui, r);
        ui.text(tr("Used often"), rect(r.x + 16.0, r.y + 6.0, r.w - 32.0, HEADING - 8.0), 13.0, 600, c.text);
        for (i, o) in f.often.iter().take(n).enumerate() {
            let r = rect(r.x + 8.0, r.y + HEADING + i as f32 * ROW, r.w - 16.0, ROW);
            let act = FilesAct::Place(o.path.clone());
            lit(ui, r, 10.0, &act);
            let up = o.path.rsplit('\\').nth(1).unwrap_or_default();
            entry(ui, r, (&o.path, o.glyph), &o.name, up, "");
            thing(ui, r, &o.name, &o.path, act);
        }
    }
    card(ui, left);
    ui.text(tr("Used last"), rect(left.x + 16.0, left.y + 6.0, left.w - 32.0, HEADING - 8.0), 13.0, 600, c.text);
    if f.recent.is_empty() {
        ui.center(tr("Nothing here yet"), left, 12.5, 400, c.faint);
    }
    for (i, o) in f.recent.iter().take(n).enumerate() {
        let r = rect(left.x + 8.0, left.y + HEADING + i as f32 * ROW, left.w - 16.0, ROW);
        entry(ui, r, (&o.path, g::FILE), &o.name, &o.from, &super::home::ago(st, o.at));
        thing(ui, r, &o.name, &o.path, FilesAct::Open(o.path.clone()));
    }
}
/// Between two cards.
const GUTTER: f32 = 12.0;
/// A card with lines: how high the space for its name is, and each line.
const HEADING: f32 = 40.0;
const ROW: f32 = 44.0;
/// Something with a menu of Windows, that says where it is.
fn thing<'u>(ui: &'u mut Ui, r: Rect, name: &str, path: &str, act: FilesAct) -> &'u mut Spot {
    let s = ui.spot(r, name, 10.0, Act::Files(act));
    (s.alt, s.tip) = (Act::Files(FilesAct::Native(path.into())), Some(if on_disk(path) { format!("{name}\n{path}") } else { name.into() }));
    s
}
/// What the file looks like, or a sign until that is known.
fn picture(ui: &Ui, path: &str, glyph: char, r: Rect) {
    match ui.st.icon(path) {
        Some(b) => ui.p.image_fit(&b, r, 1.0),
        None => ui.p.icon(glyph, r, r.h * 0.6, ui.c.accent),
    }
}
fn entry(ui: &Ui, r: Rect, (path, glyph): (&str, char), name: &str, from: &str, when: &str) {
    let c = ui.c;
    picture(ui, path, glyph, rect(r.x + 8.0, r.y, 30.0, r.h).center(30.0, 30.0));
    let end = if when.is_empty() { 0.0 } else { 72.0 };
    let t = rect(r.x + 50.0, r.y, (r.w - 58.0 - end).max(0.0), r.h);
    ui.text(name, rect(t.x, r.y + 5.0, t.w, 18.0), 13.0, 400, c.text);
    ui.text(from, rect(t.x, r.y + 22.0, t.w, 16.0), 11.5, 400, c.dim);
    ui.right(when, rect(r.right() - 8.0 - end, r.y, end, r.h), 11.5, 400, c.dim);
}

/// What is in the column on the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Home,
    /// What the next ones are.
    Head(&'static str),
    /// There are no favourites.
    Hint,
    Place(usize),
    Tree(usize),
    Drive(usize),
    Line,
    Bin,
}
const LOW: f32 = 32.0;
/// From one favourite to the next.
const STEP: f32 = LOW + 1.0;
/// Where everything is in the column, if it is seen through this window. The bin is always at the end.
fn column(f: &FilesView, a: Rect) -> Vec<(Entry, Rect)> {
    let (mut v, mut y) = (vec![], 2.0);
    let mut put = |e, h: f32| {
        v.push((e, rect(0.0, y, a.w, h)));
        y += h + 1.0;
    };
    let is = |i: &usize, all: &[&str]| all.iter().any(|p| f.tree[*i].path.eq_ignore_ascii_case(p));
    let (top, rest): (Vec<_>, Vec<_>) = (0..f.tree.len()).partition(|i| is(i, &[GALLERY]));
    let (end, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|i| is(i, &[NETWORK, LINUX]));
    let (phones, clouds): (Vec<_>, Vec<_>) = rest.into_iter().partition(|i| f.tree[*i].path.starts_with(THIS_PC));
    put(Entry::Home, LOW);
    top.into_iter().for_each(|i| put(Entry::Tree(i), LOW));
    put(Entry::Head(tr("Favourites")), 23.0);
    if f.places.is_empty() {
        put(Entry::Hint, LOW);
    }
    (0..f.places.len()).for_each(|i| put(Entry::Place(i), LOW));
    if !clouds.is_empty() {
        put(Entry::Head(tr("Cloud")), 23.0);
        clouds.into_iter().for_each(|i| put(Entry::Tree(i), LOW));
    }
    put(Entry::Head(tr("This PC")), 23.0);
    for (i, d) in f.drives.iter().enumerate() {
        put(Entry::Drive(i), if d.room.is_some() { 40.0 } else { LOW });
    }
    phones.into_iter().chain(end).for_each(|i| put(Entry::Tree(i), LOW));
    let y = (y + 8.0).max(a.h - LOW - 2.0);
    v.push((Entry::Line, rect(0.0, y - 8.0, a.w, 7.0)));
    v.push((Entry::Bin, rect(0.0, y, a.w, LOW)));
    v
}
/// Where the favourites begin.
fn first(f: &FilesView) -> f32 {
    column(f, Rect::default()).iter().find(|e| matches!(e.0, Entry::Place(0) | Entry::Hint)).map_or(0.0, |e| e.1.y)
}
/// Before which favourite something would come that is let go at this height of the column; `None` if it is on one, or somewhere else.
pub fn between(f: &FilesView, y: f32) -> Option<usize> {
    let at = (y - first(f)) / STEP;
    if f.places.is_empty() {
        return (0.0..1.0).contains(&at).then_some(0);
    }
    let (i, part) = (at.floor(), at - at.floor());
    match (i as isize, part, f.places.len() as isize) {
        (-1, p, _) if p > 0.7 => Some(0),
        (i, p, n) if (0..n).contains(&i) && p < 0.25 => Some(i as usize),
        (i, p, n) if (0..n).contains(&i) && p > 0.75 => Some(i as usize + 1),
        (i, p, n) if i == n && p < 0.3 => Some(n as usize),
        _ => None,
    }
}
/// Which favourite is at this height, or the nearest one.
pub fn nearest(f: &FilesView, y: f32) -> usize {
    (((y - first(f)) / STEP).max(0.0) as usize).min(f.places.len().saturating_sub(1))
}

pub fn body(ui: &mut Ui) {
    let (f, c) = (&ui.st.files, ui.c);
    let native = |p: &str| Act::Files(FilesAct::Native(p.into()));
    for (e, r) in column(f, ui.p.area()) {
        match e {
            Entry::Home => {
                row(ui, r, g::HOME, tr("Home page"), THIS_PC, "").alt = native(THIS_PC);
            }
            Entry::Head(name) => ui.text(name, rect(r.x + 10.0, r.y + 3.0, r.w - 20.0, r.h - 3.0), 11.5, 600, c.dim),
            Entry::Hint => ui.center(tr("Drag folders here"), r, 12.0, 400, c.faint),
            Entry::Line => ui.p.fill(rect(r.x + 10.0, r.cy(), r.w - 20.0, 1.0), 0.0, c.line),
            Entry::Place(i) => {
                let p = &f.places[i];
                row(ui, r, p.glyph, &p.name, &p.path, "").alt = Act::Files(FilesAct::Menu(FilesMenu::Place(i)));
            }
            Entry::Tree(i) => {
                let p = &f.tree[i];
                row(ui, r, p.glyph, &p.name, &p.path, "").alt = native(&p.path);
            }
            Entry::Bin => {
                row(ui, r, g::DELETE, tr("Recycle Bin"), BIN, "").alt = native(BIN);
            }
            Entry::Drive(i) => {
                let d = &f.drives[i];
                let (name, path) = (called(d), format!("{}:\\", d.letter));
                let s = row(ui, r, glyph(d), &name, &path, &d.room.map(|r| bytes(r.0)).unwrap_or_default());
                (s.alt, s.detail) = (native(&path), room(d));
                s.tip = d.room.map(|_| format!("{name}\n{}", room(d)));
                if let Some(v) = d.room {
                    load(ui, rect(r.x + 38.0, r.y + 32.0, r.w - 46.0, 3.0), v);
                }
            }
        }
    }
    if let Some(i) = f.gap {
        ui.p.fill(rect(8.0, first(f) + STEP * i as f32 - 1.5, ui.p.area().w - 16.0, 2.0), 1.0, c.accent);
    }
}
fn glyph(d: &Drive) -> char {
    match d.kind {
        Kind::Fixed => g::DISK,
        Kind::Stick => g::STICK,
        Kind::Disc => g::DISC,
        Kind::Far => g::NETWORK,
    }
}
fn called(d: &Drive) -> String {
    match d.label.as_str() {
        "" if d.kind == Kind::Far => format!("{}:", d.letter),
        "" => format!("{} ({}:)", tr("Disk"), d.letter),
        l => format!("{l} ({}:)", d.letter),
    }
}
/// How much room is left on it.
fn room(d: &Drive) -> String {
    d.room.map(|(free, total)| format!("{} {} {} {}", bytes(free), tr("free"), tr("of"), bytes(total))).unwrap_or_default()
}
fn used((free, total): (u64, u64)) -> f32 {
    1.0 - free as f32 / total.max(1) as f32
}
/// How full it is.
fn load(ui: &Ui, r: Rect, (free, total): (u64, u64)) {
    let v = used((free, total));
    ui.p.fill(r, r.h / 2.0, ui.c.track);
    ui.p.fill(rect(r.x, r.y, (r.w * v).max(r.h), r.h), r.h / 2.0, super::bar::load_color(&ui.c, v));
}
/// The sign and the name are at the top, whatever is below them. `end` is on the right.
fn row<'u>(ui: &'u mut Ui, r: Rect, glyph: char, name: &str, path: &str, end: &str) -> &'u mut Spot {
    let (c, act) = (ui.c, FilesAct::Place(path.into()));
    let on = !path.is_empty() && ui.st.files.here.eq_ignore_ascii_case(path);
    if on {
        ui.p.fill(r, 10.0, c.slab());
    }
    lit(ui, r, 10.0, &act);
    ui.p.icon(glyph, rect(r.x + 8.0, r.y, 22.0, LOW), 15.0, if on { c.text } else { c.accent });
    let w = if end.is_empty() { 0.0 } else { ui.p.measure(end, 11.0, 400).ceil() + 8.0 };
    ui.text(name, rect(r.x + 38.0, r.y, r.w - 44.0 - w, LOW), 13.0, if on { 600 } else { 400 }, c.text);
    ui.right(end, rect(r.right() - 8.0 - w, r.y, w, LOW), 11.0, 400, c.dim);
    ui.spot(r, name, 10.0, Act::Files(act))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;

    #[test]
    fn a_menu_knows_its_lines() {
        let f = FilesView { order: Some(Order { by: By::Date, down: true }), ..Default::default() };
        let all = lines(&f, FilesMenu::Sort);
        assert_eq!(all.iter().flatten().filter(|l| l.0 == g::CHECK).map(|l| l.2.clone()).collect::<Vec<_>>(), [FilesAct::Sort(f.order.unwrap()), FilesAct::Sort(f.order.unwrap())]);
        let at = |y| menu_at(&all, 200.0, 100.0, y);
        assert_eq!((at(2.0), at(6.0), at(5.0 + 32.0 * 4.0 + 4.0), at(5.0 + 32.0 * 4.0 + 10.0), at(900.0)), (None, Some(0), None, Some(5), None));
        assert_eq!(menu_at(&all, 200.0, 199.0, 6.0), None);
    }
    fn apart(a: Rect, b: Rect) -> bool {
        a.right() <= b.x + 0.01 || b.right() <= a.x + 0.01 || a.bottom() <= b.y + 0.01 || b.bottom() <= a.y + 0.01
    }
    /// What can be clicked around the list, and in the column.
    fn drawn(w: f32, h: f32, home: bool) -> (Vec<Spot>, Vec<Spot>) {
        let gfx = Gfx::new().unwrap();
        let mut st = crate::render::demo(true, None, None);
        crate::render::folders(&mut st, false);
        st.files.home = home;
        let (mut out, mut inner) = (Out::default(), Out::default());
        gfx.offscreen(w as u32, h as u32, 1.0, |p| {
            let mut ui = Ui::new(p, &st, Ctx { apps: 0, monitor: 0, w, h });
            draw(&mut ui);
            out = ui.out;
        })
        .unwrap();
        if let Some((a, total)) = out.body {
            let draw = |p: &mut Painter| {
                let mut ui = Ui::new(p, &st, Ctx { apps: 0, monitor: 0, w, h });
                body(&mut ui);
                inner = ui.out;
            };
            gfx.offscreen(a.w as u32, total as u32, 1.0, draw).unwrap();
        }
        (out.spots, inner.spots)
    }
    #[test]
    fn the_column_has_everything_and_an_end() {
        let mut st = crate::render::demo(true, None, None);
        crate::render::folders(&mut st, false);
        let f = &mut st.files;
        for h in [100.0, 900.0] {
            let all = column(f, rect(0.0, 0.0, 200.0, h));
            assert!(all.windows(2).all(|p| p[0].1.bottom() <= p[1].1.y), "{h}");
            let (last, r) = all.last().unwrap();
            assert!(*last == Entry::Bin && r.bottom() + 2.0 >= h);
            // The same again when only its whole height is known.
            assert_eq!(all, column(f, rect(0.0, 0.0, 200.0, r.bottom() + 2.0)));
        }
        let at = |i: usize| column(f, rect(0.0, 0.0, 200.0, 100.0)).into_iter().find(|e| e.0 == Entry::Place(i)).unwrap().1;
        assert_eq!((between(f, at(0).y + 1.0), between(f, at(0).cy()), between(f, at(1).y - 1.0), between(f, at(5).bottom() + 1.0)), (Some(0), None, Some(1), Some(6)));
        assert_eq!((between(f, at(0).y - 3.0), between(f, at(0).y - 40.0), between(f, at(5).bottom() + 40.0)), (Some(0), None, None));
        assert_eq!((nearest(f, -9.0), nearest(f, at(2).cy()), nearest(f, 999.0)), (0, 2, 5));
        f.places.clear();
        assert_eq!((between(f, first(f) + 10.0), between(f, first(f) + 60.0), between(f, 5.0)), (Some(0), None, None));
    }
    #[test]
    fn the_first_page_fits_and_leads_somewhere() {
        let _queue = crate::render::queue().unwrap();
        for (w, h) in [(1180.0, 740.0), (640.0, 420.0), (720.0, 500.0), (2560.0, 1400.0)] {
            let (spots, _) = drawn(w, h, true);
            let has = |t: fn(&FilesAct) -> bool| spots.iter().filter(|s| matches!(&s.act, Act::Files(a) if t(a))).count();
            assert_eq!((has(|a| matches!(a, FilesAct::Do(_) | FilesAct::Look(_) | FilesAct::Up)), has(|a| *a == FilesAct::NewTab)), (0, 1));
            assert!(has(|a| matches!(a, FilesAct::Open(_))) > 1 && has(|a| matches!(a, FilesAct::Place(p) if p == "D:\\")) == 1, "{w}");
            for (i, s) in spots.iter().enumerate().filter(|s| matches!(&s.1.act, Act::Files(FilesAct::Place(_) | FilesAct::Open(_)))) {
                assert!(s.r.x >= 12.0 && s.r.right() <= w - 11.9 && s.r.bottom() <= h - 11.9, "{} {:?} {w}", s.label, s.r);
                assert!(spots[..i].iter().all(|o| apart(o.r, s.r)), "{} {w}", s.label);
            }
        }
        // Everything at once in a large one.
        let (spots, _) = drawn(1180.0, 740.0, true);
        let n = |t: fn(&FilesAct) -> bool| spots.iter().filter(|s| matches!(&s.act, Act::Files(a) if t(a)) && !matches!(s.alt, Act::None)).count();
        assert_eq!((n(|a| matches!(a, FilesAct::Place(_))), n(|a| matches!(a, FilesAct::Open(_)))), (6 + 4 + 3, 6));
    }
    #[test]
    fn everything_can_be_clicked_and_the_list_is_free() {
        let _queue = crate::render::queue().unwrap();
        let (spots, inner) = drawn(1180.0, 740.0, false);
        let count = |t: fn(&FilesAct) -> bool| spots.iter().filter(|s| matches!(&s.act, Act::Files(a) if t(a))).count();
        for one in [
            count(|a| matches!(a, FilesAct::Back)),
            count(|a| matches!(a, FilesAct::Write)),
            spots.iter().filter(|s| matches!(s.act, Act::Field(Field::Find))).count(),
            count(|a| matches!(a, FilesAct::Forward)),
            count(|a| matches!(a, FilesAct::Up)),
            count(|a| matches!(a, FilesAct::Look(Look::Details))),
            count(|a| matches!(a, FilesAct::Look(Look::Icons(_)))),
            count(|a| matches!(a, FilesAct::Menu(FilesMenu::View))),
            count(|a| matches!(a, FilesAct::Menu(FilesMenu::New))),
            count(|a| matches!(a, FilesAct::Menu(FilesMenu::Sort))),
            count(|a| matches!(a, FilesAct::Do(Deed::Paste))),
            count(|a| matches!(a, FilesAct::Do(Deed::Delete))),
            count(|a| matches!(a, FilesAct::Min)),
            count(|a| matches!(a, FilesAct::Max)),
            count(|a| matches!(a, FilesAct::Close)),
        ] {
            assert_eq!(one, 1);
        }
        assert_eq!(count(|a| matches!(a, FilesAct::Crumb(_))), 4);
        assert_eq!((count(|a| matches!(a, FilesAct::Tab(_))), count(|a| matches!(a, FilesAct::Shut(_))), count(|a| matches!(a, FilesAct::NewTab))), (3, 3, 1));
        // The first page, the favourites, the drives, the rest and the bin. All of them have a menu.
        assert_eq!(inner.iter().filter(|s| matches!(s.act, Act::Files(FilesAct::Place(_))) && !matches!(s.alt, Act::None)).count(), 1 + 6 + 4 + 3 + 1);
        for s in &spots {
            assert!(!s.label.is_empty() && apart(s.r, parts(1180.0, 740.0).list), "{}", s.label);
        }
        // Only the cross lies on something else, its tab.
        let free = |s: &Spot, o: &Spot| apart(o.r, s.r) || matches!((&s.act, &o.act), (Act::Files(FilesAct::Shut(a)), Act::Files(FilesAct::Tab(b))) if a == b);
        for (i, s) in spots.iter().enumerate() {
            assert!(spots[..i].iter().all(|o| free(s, o)), "{}", s.label);
        }

        let (small, none) = drawn(640.0, 420.0, false);
        assert!(none.is_empty());
        assert!(small.iter().any(|s| matches!(s.act, Act::Files(FilesAct::Crumb(3)))));
        for (i, s) in small.iter().enumerate() {
            assert!(s.r.x >= 0.0 && s.r.right() <= 640.0 && small[..i].iter().all(|o| free(s, o)), "{}", s.label);
        }
    }
}
