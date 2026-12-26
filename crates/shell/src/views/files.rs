//! The window for folders, except for the list itself: that is a window of Windows, on top of its card.
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::files::{first_shown, on_disk, parts, status, tab_width, By, Deed, Look, Order, TAB_GAP};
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
    ui.p.fill(p.card, ROUND, if !f.solid { light } else { list_color(c.dark) });

    let mut x = a.x + 12.0;
    for (glyph, label, keys, act) in
        [(g::BACK, tr("Back"), "Alt+\u{2190}", FilesAct::Back), (g::FORWARD, tr("Forward"), "Alt+\u{2192}", FilesAct::Forward), (g::UP, tr("One folder up"), "Alt+\u{2191}", FilesAct::Up)]
    {
        let r = rect(x, p.bar.y, 34.0, p.bar.h);
        ui.p.icon(glyph, r, 13.0, c.text);
        ui.spot(r, label, 10.0, Act::Files(act)).tip = Some(format!("{label}\n{keys}"));
        x += 36.0;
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
            ui.p.icon(g::FOLDER, rect(r.x + 8.0, r.y, 20.0, r.h), 13.0, if on { c.accent } else { c.dim });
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

/// What is in the column on the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    /// There are no favourites.
    Hint,
    Place(usize),
    Line,
    Drive(usize),
    Bin,
}
/// What Windows calls the recycle bin.
pub const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// Where everything is in the column, if it is seen through this window. The bin is always at the end.
fn column(f: &FilesView, a: Rect) -> Vec<(Entry, Rect)> {
    let (mut v, mut y) = (vec![], 2.0);
    let mut put = |e, h: f32, gap| {
        v.push((e, rect(0.0, y, a.w, h)));
        y += h + gap;
        y
    };
    if f.places.is_empty() {
        put(Entry::Hint, 36.0, 2.0);
    }
    for i in 0..f.places.len() {
        put(Entry::Place(i), 36.0, 2.0);
    }
    let mut end = put(Entry::Line, 11.0, 2.0);
    for (i, d) in f.drives.iter().enumerate() {
        end = put(Entry::Drive(i), if d.room.is_some() { 52.0 } else { 36.0 }, 2.0);
    }
    let y = (end + 13.0).max(a.h - 38.0);
    v.push((Entry::Line, rect(0.0, y - 13.0, a.w, 11.0)));
    v.push((Entry::Bin, rect(0.0, y, a.w, 36.0)));
    v
}
/// Before which favourite something would come that is let go at this height of the column; `None` if it is on one, or somewhere else.
pub fn between(f: &FilesView, y: f32) -> Option<usize> {
    if f.places.is_empty() {
        return (y < 40.0).then_some(0);
    }
    let (i, part) = (((y - 1.0) / 38.0).max(0.0), ((y - 1.0) / 38.0).max(0.0).fract());
    match (i as usize, part) {
        (i, p) if i < f.places.len() && p < 0.25 => Some(i),
        (i, p) if i < f.places.len() && p > 0.75 => Some(i + 1),
        (i, p) if i == f.places.len() && p < 0.3 => Some(i),
        _ => None,
    }
}
/// Which favourite is at this height, or the nearest one.
pub fn nearest(f: &FilesView, y: f32) -> usize {
    (((y - 1.0) / 38.0).max(0.0) as usize).min(f.places.len().saturating_sub(1))
}

pub fn body(ui: &mut Ui) {
    let (f, c) = (&ui.st.files, ui.c);
    for (e, r) in column(f, ui.p.area()) {
        match e {
            Entry::Hint => ui.center(tr("Drag folders here"), r, 12.0, 400, c.faint),
            Entry::Line => ui.p.fill(rect(r.x + 10.0, r.cy(), r.w - 20.0, 1.0), 0.0, c.line),
            Entry::Place(i) => {
                let p = &f.places[i];
                row(ui, r, p.glyph, &p.name, &p.path).alt = Act::Files(FilesAct::Menu(FilesMenu::Place(i)));
            }
            Entry::Bin => {
                row(ui, r, g::DELETE, tr("Recycle Bin"), BIN).alt = Act::Files(FilesAct::Native(BIN.into()));
            }
            Entry::Drive(i) => drive(ui, r, &f.drives[i]),
        }
    }
    if let Some(i) = f.gap {
        ui.p.fill(rect(8.0, 38.0 * i as f32, ui.p.area().w - 16.0, 2.0), 1.0, c.accent);
    }
}
fn drive(ui: &mut Ui, r: Rect, d: &Drive) {
    let c = ui.c;
    let glyph = match d.kind {
        Kind::Fixed => g::DISK,
        Kind::Stick => g::STICK,
        Kind::Disc => g::DISC,
        Kind::Far => g::NETWORK,
    };
    let name = match d.label.as_str() {
        "" if d.kind == Kind::Far => format!("{}:", d.letter),
        "" => format!("{} ({}:)", tr("Disk"), d.letter),
        l => format!("{l} ({}:)", d.letter),
    };
    let path = format!("{}:\\", d.letter);
    let detail = d.room.map(|(free, _)| format!("{} {}", bytes(free), tr("free"))).unwrap_or_default();
    let s = row(ui, r, glyph, &name, &path);
    (s.alt, s.detail) = (Act::Files(FilesAct::Native(path)), detail.clone());
    if let Some((free, total)) = d.room {
        let t = rect(r.x + 38.0, r.y + 24.0, r.w - 46.0, 14.0);
        ui.text(&detail, t, 10.5, 400, c.dim);
        let v = 1.0 - free as f32 / total.max(1) as f32;
        let b = rect(t.x, r.y + 42.0, t.w, 3.0);
        ui.p.fill(b, 1.5, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(3.0), b.h), 1.5, super::bar::load_color(&c, v));
    }
}
/// The sign and the name are at the top, whatever is below them.
fn row<'u>(ui: &'u mut Ui, r: Rect, glyph: char, name: &str, path: &str) -> &'u mut Spot {
    let (c, act) = (ui.c, FilesAct::Place(path.into()));
    let on = !path.is_empty() && ui.st.files.here.eq_ignore_ascii_case(path);
    if on {
        ui.p.fill(r, 10.0, c.slab());
    }
    lit(ui, r, 10.0, &act);
    let h = r.h.min(if r.h > 36.0 { 32.0 } else { 36.0 });
    ui.p.icon(glyph, rect(r.x + 8.0, r.y, 22.0, h), 15.0, if on { c.text } else { c.accent });
    ui.text(name, rect(r.x + 38.0, r.y, r.w - 44.0, h), 13.0, if on { 600 } else { 400 }, c.text);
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
    /// What can be clicked around the list, and in the column.
    fn drawn(w: f32, h: f32) -> (Vec<Spot>, Vec<Spot>) {
        let gfx = Gfx::new().unwrap();
        let mut st = crate::render::demo(true, None, None);
        crate::render::folders(&mut st, false);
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
        let at = |i: usize| column(f, rect(0.0, 0.0, 200.0, 100.0))[i].1;
        assert_eq!((between(f, at(0).y + 1.0), between(f, at(0).cy()), between(f, at(1).y - 1.0), between(f, at(5).bottom() + 1.0)), (Some(0), None, Some(1), Some(6)));
        assert_eq!((between(f, at(7).cy()), nearest(f, -9.0), nearest(f, at(2).cy()), nearest(f, 999.0)), (None, 0, 2, 5));
        f.places.clear();
        assert_eq!((between(f, 10.0), between(f, 60.0)), (Some(0), None));
    }
    #[test]
    fn everything_can_be_clicked_and_the_list_is_free() {
        let _queue = crate::render::queue().unwrap();
        let (spots, inner) = drawn(1180.0, 740.0);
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
        // The favourites, the drives and the bin. All of them have a menu.
        assert_eq!(inner.iter().filter(|s| matches!(s.act, Act::Files(FilesAct::Place(_))) && !matches!(s.alt, Act::None)).count(), 6 + 4 + 1);
        let apart = |a: Rect, b: Rect| a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
        for s in &spots {
            assert!(!s.label.is_empty() && apart(s.r, parts(1180.0, 740.0).list), "{}", s.label);
        }
        // Only the cross lies on something else, its tab.
        let free = |s: &Spot, o: &Spot| apart(o.r, s.r) || matches!((&s.act, &o.act), (Act::Files(FilesAct::Shut(a)), Act::Files(FilesAct::Tab(b))) if a == b);
        for (i, s) in spots.iter().enumerate() {
            assert!(spots[..i].iter().all(|o| free(s, o)), "{}", s.label);
        }

        let (small, none) = drawn(640.0, 420.0);
        assert!(none.is_empty());
        assert!(small.iter().any(|s| matches!(s.act, Act::Files(FilesAct::Crumb(3)))));
        for (i, s) in small.iter().enumerate() {
            assert!(s.r.x >= 0.0 && s.r.right() <= 640.0 && small[..i].iter().all(|o| free(s, o)), "{}", s.label);
        }
    }
}
