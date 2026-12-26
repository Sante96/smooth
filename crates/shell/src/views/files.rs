//! The window for folders, except for the list itself: that is a window of Windows, on top of its card.
use crate::popup;
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::files::{first_shown, on_disk, parts, status, tab_width, Age, Bulk, By, Deed, Extra, Genre, Group, Look, Order, Parts, Sift, BIN, GALLERY, LINUX, NETWORK, TAB_GAP, THIS_PC};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::dialogs::How;
use smooth_platform::places::{Drive, Kid, Kind};

/// How high the part is by which the window can be taken, where nothing can be clicked.
pub const HEAD: f32 = 46.0;
const ROUND: f32 = 14.0;
/// Between two pieces of the path.
const GAP: f32 = 16.0;

/// How high the row is where one says what a file is to be called.
pub const PICK: f32 = 64.0;
/// Where things are in a window of this size: above that row, if there is one.
pub fn parts_of(f: &FilesView, w: f32, h: f32) -> Parts {
    parts(w, if f.pick.is_some() { (h - PICK).max(0.0) } else { h })
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let (f, a) = (&st.files, ui.p.area());
    let p = parts_of(f, a.w, a.h);
    // Through the list one sees the glass, but it adds this light to it: the rest has to match.
    let light = Color::WHITE.alpha(0.105);
    if !f.home {
        ui.p.fill(p.card, ROUND, if !f.solid { light } else { list_color(c.dark) });
    }

    let mut x = a.x + 12.0;
    for (glyph, label, keys, act) in [
        (g::BACK, tr("Back"), "Alt+\u{2190}", FilesAct::Back),
        (g::FORWARD, tr("Forward"), "Alt+\u{2192}", FilesAct::Forward),
        (g::ABOVE, tr("One folder up"), "Alt+\u{2191}", FilesAct::Up),
        (g::REFRESH, tr("Reload"), "F5", FilesAct::Reload),
    ] {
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

    // Seen is a picture of their own, in which they glide.
    ui.p.clip(Rect::default());
    tabs(ui);
    ui.p.unclip();
    let end = a.w - 12.0 - 114.0;
    let max = if f.full { (g::RESTORE, tr("Restore")) } else { (g::MAXIMISE, tr("Maximise")) };
    for (i, (glyph, label, act)) in [(g::MINIMISE, tr("Minimise"), FilesAct::Min), (max.0, max.1, FilesAct::Max), (g::LEAVE, tr("Close"), FilesAct::Close)].into_iter().enumerate() {
        if f.pick.is_some() && act != FilesAct::Close {
            continue;
        }
        let r = rect(end + i as f32 * 38.0, 9.0, 36.0, 32.0);
        ui.p.icon(glyph, r, 10.0, c.text);
        let bad = act == FilesAct::Close;
        let s = ui.spot(r, label, 10.0, Act::Files(act));
        (s.bad, s.tip) = (bad, Some(label.into()));
    }

    if let Some(side) = p.side {
        ui.p.fill(side, ROUND, if f.solid { c.card } else { light });
        // The bin stays where it is, however long the rest is.
        let mut area = side.inset(6.0, 6.0);
        let bin = area.cut_bottom(LOW);
        ui.p.fill(rect(bin.x + 10.0, bin.y - 5.0, bin.w - 20.0, 1.0), 0.0, c.line);
        let on = f.here.eq_ignore_ascii_case(BIN).then_some(true);
        row(ui, bin, Row { glyph: g::DELETE, name: tr("Recycle Bin"), path: BIN, on, ..Default::default() }).alt = Act::Files(FilesAct::Native(BIN.into()));
        area.cut_bottom(9.0);
        let all = column(f, area.w);
        ui.out.fold = f.fold.as_ref().and_then(|w| all.iter().find(|e| way(f, &e.0).as_ref() == Some(w))).map(|e| e.1.bottom() + 1.0);
        ui.out.body = Some((area, all.last().map_or(0.0, |b| b.1.bottom() + 2.0)));
    }

    if let Some(q) = &f.pick {
        pick(ui, f, q, rect(12.0, a.h - PICK, a.w - 24.0, PICK - 12.0), if f.solid { c.card } else { light });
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
    let mut words = status(f.count, f.selected, f.size.map(|n| if n < 1000 { format!("{n} B") } else { bytes(n) }));
    if f.busy {
        words = format!("{} {words}", tr("Searching…"));
    }
    ui.text(&words, rect(foot.x, foot.y, (foot.w - 88.0).max(0.0), foot.h), 12.0, 400, c.dim);
    tools(ui, p.tools);
}

/// The parts of the window that Tab goes through, in the order they are read. The keys go up and down in each of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    Tabs,
    Path,
    Tools,
    Side,
    /// The list, or the first page.
    Main,
    Foot,
    /// What a file is to be called.
    Pick,
}
impl Area {
    pub const ALL: [Area; 7] = [Area::Tabs, Area::Path, Area::Tools, Area::Side, Area::Main, Area::Foot, Area::Pick];
    /// Where something is in a window of this size.
    pub fn of((w, h): (f32, f32), f: &FilesView, r: Rect) -> Area {
        let p = parts_of(f, w, h);
        match r.cy() {
            y if f.pick.is_some() && y >= h - PICK => Area::Pick,
            y if y < p.bar.y => Area::Tabs,
            y if y < p.tools.y => Area::Path,
            y if y < p.card.y => Area::Tools,
            _ if p.side.is_some_and(|s| r.cx() < s.right()) => Area::Side,
            y if y >= p.card.bottom() && !f.home => Area::Foot,
            _ => Area::Main,
        }
    }
    /// For whoever has it read aloud.
    pub fn name(self) -> &'static str {
        match self {
            Area::Tabs => tr("Tabs"),
            Area::Path => tr("Path and search"),
            Area::Tools => tr("Commands"),
            Area::Side => tr("Places"),
            Area::Main => tr("Home page"),
            Area::Foot => tr("View"),
            Area::Pick => tr("File name"),
        }
    }
}

/// Light up what files are dragged over.
fn lit(ui: &Ui, r: Rect, q: f32, act: &FilesAct) {
    if ui.st.files.onto.as_ref() == Some(act) {
        ui.p.fill(r, q, ui.c.accent.alpha(0.4));
    }
}

/// The button that opens another tab.
pub const PLUS: u32 = u32::MAX;
/// Every folder that is open here, and room to take the window by. Returns where each of them is.
pub fn tabs(ui: &mut Ui) -> Vec<(u32, Rect)> {
    let (f, c) = (&ui.st.files, ui.c);
    let row = parts(ui.p.area().w, 100.0).tabs;
    let mut all = vec![];
    if let Some(q) = &f.pick {
        // There is one folder, and a question.
        let glyph = match q.how {
            How::Save => g::DOWNLOAD,
            How::Open => g::FILE,
            How::Folder => g::FOLDER,
        };
        ui.p.icon(glyph, rect(row.x + 6.0, row.y, 24.0, row.h), 15.0, c.accent);
        ui.text(&q.title, rect(row.x + 38.0, row.y, row.w - 38.0, row.h), 14.0, 600, c.text);
        return vec![(0, row)];
    }
    let w = tab_width(f.tabs.len(), row.w);
    let mut x = row.x;
    for (i, (name, path)) in f.tabs.iter().enumerate() {
        let (r, on) = (rect(x, row.y, w, row.h), i == f.tab);
        x += w + TAB_GAP;
        all.push((f.ids.get(i).copied().unwrap_or(i as u32), r));
        if on {
            ui.out.slab = (!f.leaving).then_some((r, 10.0));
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
        s.alt = Act::Files(FilesAct::Menu(FilesMenu::Tab(i)));
        if cross {
            let (r, label) = (rect(r.right() - 28.0, r.y + 7.0, 20.0, 20.0), tr("Close the tab"));
            ui.p.icon(g::LEAVE, r, 8.0, c.dim);
            ui.spot(r, label, 6.0, Act::Files(FilesAct::Shut(i))).tip = Some(format!("{label}\nCtrl+W"));
        }
    }
    let (r, label) = (rect(x, row.y, 34.0, row.h), tr("New tab"));
    ui.p.icon(g::ADD, r, 12.0, c.text);
    let s = ui.spot(r, label, 10.0, Act::Files(FilesAct::NewTab));
    s.tip = Some(format!("{label}\nCtrl+T"));
    all.push((PLUS, r));
    all
}

/// What the file is to be called, of what kind it is, and that is all there is to say.
fn pick(ui: &mut Ui, f: &FilesView, q: &Pick, r: Rect, light: Color) {
    use crate::ui::Kind;
    let c = ui.c;
    ui.p.fill(r, ROUND, light);
    let mut r = r.inset(8.0, 8.0);
    let cut = |r: &mut Rect, w| {
        let a = r.cut_right(w);
        r.cut_right(8.0);
        a
    };
    let wide = |s: &str| (ui.p.measure(s, 13.0, 600).ceil() + 36.0).clamp(96.0, 180.0);
    let done = if q.goes(ui.st) { tr("Open") } else { &q.save };
    // It does not jump when it says something else.
    let (save, cancel) = (cut(&mut r, wide(&q.save).max(wide(tr("Open")))), cut(&mut r, wide(&q.cancel)));
    let w = (r.w * 0.36).min(280.0);
    let now = q.kinds.get(q.kind).map(|k| (*k, cut(&mut r, w)));
    // In the order one goes through them.
    let (glyph, empty) = match q.how {
        // Without a name it is the one that is open.
        How::Folder => (g::FOLDER, f.trail.last().filter(|_| on_disk(&f.here)).map_or(tr("Folder"), |t| t)),
        _ => (g::RENAME, tr("File name")),
    };
    ui.field(r, Field::Name, empty, Some(glyph), 13.5);
    if let Some((now, t)) = now {
        ui.p.fill(t, 14.0, c.well);
        ui.text(now, rect(t.x + 14.0, t.y, t.w - 40.0, t.h), 13.0, 400, c.text);
        ui.p.icon(g::DOWN, rect(t.right() - 24.0, t.y, 12.0, t.h), 8.0, c.dim);
        ui.spot(t, &format!("{}: {now}", tr("Type")), 14.0, Act::Files(FilesAct::Menu(FilesMenu::Kinds))).tip = Some(now.to_string());
    }
    ui.button(cancel, None, &q.cancel, Kind::Normal, Act::Files(FilesAct::Close));
    ui.button(save, None, done, if q.busy { Kind::Quiet } else { Kind::Primary }, Act::Files(FilesAct::Take));
}

/// New things, what can be done with the selected ones, and how all of them are seen: the row that File Explorer has too.
fn tools(ui: &mut Ui, row: Rect) {
    let (f, c) = (&ui.st.files, ui.c);
    let (real, some) = (on_disk(&f.here) && !f.finding, f.selected > 0);
    // Words only where there is room for them.
    let words = row.w >= 700.0;
    let mut x = row.x;
    // As soon as one searches there are the ways to narrow it down, instead of what is for the folder.
    let sifting = !f.home && (f.finding || f.sift != Sift::default() || f.seeking);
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
    // Nothing is made in the bin, nor renamed: it is emptied, or things go back to where they were.
    let bin = f.here.eq_ignore_ascii_case(BIN) && !f.finding;
    if bin {
        let back = if some { tr("Restore the selected ones") } else { tr("Restore everything") };
        for (glyph, label, col, d) in [(g::DELETE, tr("Empty the bin"), c.bad, Deed::Empty), (g::UNDO, back, c.accent, Deed::Restore)] {
            let w = if words { ui.p.measure(label, 13.0, 400).ceil() + 45.0 } else { 38.0 };
            let r = rect(x, row.y, w, row.h);
            x += w + 2.0;
            ui.p.icon(glyph, rect(r.x + 10.0, r.y, 18.0, r.h), 15.0, if f.empty { c.faint } else { col });
            if words {
                ui.text(label, rect(r.x + 34.0, r.y, w - 40.0, r.h), 13.0, 400, if f.empty { c.faint } else { c.text });
            }
            if !f.empty {
                ui.spot(r, label, 10.0, Act::Files(FilesAct::Do(d))).tip = (!words).then(|| label.into());
            }
        }
    } else if sifting {
        let words = row.w >= 940.0;
        for (glyph, label, m) in [(g::FILE, tr("Type"), FilesMenu::Genre), (g::CALENDAR, tr("Date"), FilesMenu::Age), (g::DISK, tr("Size"), FilesMenu::Bulk)] {
            // The first line is for everything.
            let now = lines(f, m).into_iter().skip(1).flatten().find(|l| l.0 == g::CHECK).map(|l| l.1);
            let (text, name) = (now.unwrap_or(label), now.map_or(label.into(), |n| format!("{label}: {n}")));
            let w = if words { ui.p.measure(text, 13.0, if now.is_some() { 600 } else { 400 }).ceil() + 58.0 } else { 52.0 };
            let r = rect(x, row.y, w, row.h);
            x += w + 4.0;
            if now.is_some() {
                ui.p.fill(r.inset(0.0, 2.0), 10.0, c.accent.alpha(0.18));
            }
            ui.p.icon(glyph, rect(r.x + 9.0, r.y, 18.0, r.h), 15.0, c.accent);
            if words {
                ui.text(text, rect(r.x + 33.0, r.y, w - 54.0, r.h), 13.0, if now.is_some() { 600 } else { 400 }, c.text);
            }
            ui.p.icon(g::DOWN, rect(r.right() - 21.0, r.y, 12.0, r.h), 8.0, c.dim);
            ui.spot(r, &name, 10.0, Act::Files(FilesAct::Menu(m))).tip = (!words).then(|| name.clone());
        }
    } else {
        menu(ui, &mut x, g::ADD, tr("New"), real, FilesMenu::New);
    }
    line(ui, &mut x);
    for (glyph, label, keys, on, d) in [
        (g::CUT, tr("Cut"), "Ctrl+X", some, Deed::Cut),
        (g::COPY, tr("Copy"), "Ctrl+C", some, Deed::Copy),
        (g::PASTE, tr("Paste"), "Ctrl+V", real && f.paste, Deed::Paste),
        (g::RENAME, tr("Rename"), "F2", some, Deed::Rename),
        (g::DELETE, tr("Delete"), "Del", some, Deed::Delete),
    ] {
        if bin && matches!(d, Deed::Copy | Deed::Paste | Deed::Rename) {
            continue;
        }
        let r = rect(x, row.y, 38.0, row.h);
        x += 40.0;
        ui.p.icon(glyph, r, 15.0, if on { c.text } else { c.faint });
        if on {
            ui.spot(r, label, 10.0, Act::Files(FilesAct::Do(d))).tip = Some(format!("{label}\n{keys}"));
        }
    }
    let extra: &[(char, &str, Deed)] = match f.extra {
        Some(Extra::Archive) if real && !sifting => &[(g::ZIP, tr("Extract all"), Deed::Unpack)],
        Some(Extra::Pictures) if real && !sifting => &[(g::UNDO, tr("Rotate left"), Deed::Left), (g::REDO, tr("Rotate right"), Deed::Right), (g::BRUSH, tr("Set as the background"), Deed::Wallpaper)],
        _ => &[],
    };
    if !extra.is_empty() {
        line(ui, &mut x);
    }
    for (glyph, label, d) in extra {
        // There is one background.
        if *d == Deed::Wallpaper && f.selected > 1 {
            continue;
        }
        let r = rect(x, row.y, 38.0, row.h);
        x += 40.0;
        ui.p.icon(*glyph, r, 15.0, c.accent);
        ui.spot(r, label, 10.0, Act::Files(FilesAct::Do(*d))).tip = Some(label.to_string());
    }
    line(ui, &mut x);
    menu(ui, &mut x, g::SORT, tr("Sort"), true, FilesMenu::Sort);
    menu(ui, &mut x, g::TILES, tr("View"), true, FilesMenu::View);
}

/// A line of a menu: a sign, what it says, and what it does. `None` is a gap.
pub type Line = Option<(char, &'static str, FilesAct)>;
pub fn lines(f: &FilesView, m: FilesMenu) -> Vec<Line> {
    match m {
        FilesMenu::New => vec![Some((g::FOLDER, tr("Folder"), FilesAct::Do(Deed::NewFolder))), Some((g::FILE, tr("Text document"), FilesAct::Do(Deed::NewText)))],
        FilesMenu::Genre => {
            let to = |genre, label| Some((if f.sift.genre == genre { g::CHECK } else { ' ' }, label, FilesAct::Sift(Sift { genre, ..f.sift })));
            let mut all = vec![to(None, tr("Everything")), None];
            let some = [
                (Genre::Folder, tr("Folders")),
                (Genre::Document, tr("Documents")),
                (Genre::Picture, tr("Pictures")),
                (Genre::Music, tr("Music")),
                (Genre::Video, tr("Videos")),
                (Genre::Archive, tr("Archives")),
                (Genre::Program, tr("Programs")),
            ];
            all.extend(some.map(|(g, l)| to(Some(g), l)));
            all
        }
        FilesMenu::Age => {
            let to = |age, label| Some((if f.sift.age == age { g::CHECK } else { ' ' }, label, FilesAct::Sift(Sift { age, ..f.sift })));
            let mut all = vec![to(None, tr("Any time")), None];
            all.extend(
                [(Age::Today, tr("Today")), (Age::Week, tr("Last 7 days")), (Age::Month, tr("Last 30 days")), (Age::Year, tr("This year")), (Age::Older, tr("Before this year"))]
                    .map(|(a, l)| to(Some(a), l)),
            );
            all
        }
        FilesMenu::Bulk => {
            let to = |bulk, label| Some((if f.sift.bulk == bulk { g::CHECK } else { ' ' }, label, FilesAct::Sift(Sift { bulk, ..f.sift })));
            let mut all = vec![to(None, tr("Any size")), None];
            all.extend([(Bulk::Small, tr("Under 1 MB")), (Bulk::Medium, tr("1 to 100 MB")), (Bulk::Large, tr("100 MB to 1 GB")), (Bulk::Huge, tr("Over 1 GB"))].map(|(b, l)| to(Some(b), l)));
            all
        }
        FilesMenu::Group => {
            let now = match f.group {
                Group::Usual if f.grouped.is_some() => Group::Same,
                Group::Usual => Group::Off,
                g => g,
            };
            let to = |g, label| Some((if g == now { g::CHECK } else { ' ' }, label, FilesAct::Group(g)));
            let mut all = vec![to(Group::Off, tr("No groups")), to(Group::Same, tr("As they are sorted")), None];
            all.extend([(By::Name, tr("Name")), (By::Date, tr("Date modified")), (By::Size, tr("Size")), (By::Kind, tr("Type"))].map(|(b, l)| to(Group::By(b), l)));
            all
        }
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
        .map(|(label, l)| {
            // With Ctrl and the wheel there are sizes in between. Windows counts them like this too.
            let now = match f.look {
                Look::Icons(n) => Look::Icons(if n < 96 {
                    48
                } else if n < 256 {
                    96
                } else {
                    256
                }),
                l => l,
            };
            Some((if now == l { g::CHECK } else { ' ' }, label, FilesAct::Look(l)))
        })
        .into_iter()
        .chain({
            let (ends, hidden) = f.shown;
            let mark = |on| if on { g::CHECK } else { ' ' };
            [
                None,
                Some((mark(ends), tr("File name endings"), FilesAct::Show(!ends, hidden))),
                Some((mark(hidden), tr("Hidden files"), FilesAct::Show(ends, !hidden))),
                None,
                Some((' ', tr("Select all"), FilesAct::Do(Deed::All))),
                Some((' ', tr("Invert the selection"), FilesAct::Do(Deed::Others))),
            ]
        })
        .collect(),
        FilesMenu::Place(i) => {
            vec![Some((g::ADD, tr("Open in a new tab"), FilesAct::Aside(i))), Some((g::UNPIN, tr("Remove from this list"), FilesAct::Forget(i)))]
        }
        FilesMenu::Tab(i) => {
            let mut all = vec![Some((g::COPY, tr("Duplicate the tab"), FilesAct::Twin(i)))];
            if f.tabs.len() > 1 {
                all.push(Some((g::WINDOW, tr("Move to a new window"), FilesAct::Alone(i))));
            }
            if f.shut {
                all.push(Some((g::UNDO, tr("Reopen the closed tab"), FilesAct::Reopen)));
            }
            all.extend([None, Some((g::CLOSE, tr("Close the tab"), FilesAct::Shut(i)))]);
            if f.tabs.len() > 1 {
                all.push(Some((' ', tr("Close the other tabs"), FilesAct::Rest(i))));
            }
            all
        }
        FilesMenu::Kinds => {
            let Some(q) = &f.pick else { return vec![] };
            q.kinds.iter().enumerate().map(|(i, k)| Some((if i == q.kind { g::CHECK } else { ' ' }, *k, FilesAct::Kind(i)))).collect()
        }
        FilesMenu::Sort => {
            let down = f.order.is_some_and(|o| o.down);
            let mark = |on| if on { g::CHECK } else { ' ' };
            let by = |b, label| Some((mark(f.order.is_some_and(|o| o.by == b)), label, FilesAct::Sort(Order { by: b, down })));
            // Sorted by something else, it is the names whose direction one chooses.
            let to = |d, label| Some((mark(f.order.is_some() && down == d), label, FilesAct::Sort(Order { by: f.order.map_or(By::Name, |o| o.by), down: d })));
            vec![
                by(By::Name, tr("Name")),
                by(By::Date, tr("Date modified")),
                by(By::Size, tr("Size")),
                by(By::Kind, tr("Type")),
                None,
                to(false, tr("Ascending")),
                to(true, tr("Descending")),
                None,
                Some((' ', tr("Groups"), FilesAct::Menu(FilesMenu::Group))),
            ]
        }
    }
}
/// The same as a page of a menu. The numbers are those of the lines, counted from `first`.
pub fn page(all: &[Line], first: usize) -> popup::Page {
    let item = |(i, l): (usize, &Line)| {
        let sub = |a: &FilesAct| matches!(a, FilesAct::Menu(_));
        l.as_ref().map(|l| popup::Item { id: first + i, glyph: Some(l.0).filter(|c| *c != ' '), label: l.1.into(), sub: sub(&l.2), ..Default::default() })
    };
    popup::Page { tools: vec![], lines: all.iter().enumerate().map(item).collect() }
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
    let on = !ui.st.draft(Field::Find).is_empty() || ui.st.files.sift != Sift::default();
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
/// Returns the parts it consists of: they come one after another.
pub fn home(ui: &mut Ui) -> Vec<Rect> {
    let (st, c, f) = (ui.st, ui.c, &ui.st.files);
    let p = parts_of(f, ui.p.area().w, ui.p.area().h);
    let mut a = rect(p.card.x, p.card.y, p.card.w, (p.card.h + 26.0).max(0.0));
    ui.text(&super::bar::greeting(st), rect(a.x + 6.0, p.tools.y, a.w - 12.0, p.tools.h), 20.0, 600, c.text);
    let mut all = vec![p.tools];
    let mut card = |ui: &Ui, r| {
        all.push(r);
        ui.p.fill(r, ROUND, if f.solid { c.card } else { Color::WHITE.alpha(0.105) })
    };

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
        return all;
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
    all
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
#[derive(Clone, Debug, PartialEq)]
pub enum Entry<'a> {
    Home,
    /// What the next ones are.
    Head(&'static str),
    /// There are no favourites.
    Hint,
    Place(usize),
    Tree(usize),
    Drive(usize),
    /// A folder in one of these, or in another folder: the way to it, and how many are above it.
    Kid(&'a Kid, String, usize),
    /// There are more of them, so many, in this folder.
    Rest(&'a str, usize, usize),
}
const LOW: f32 = 32.0;
/// A folder in another one, and how much further to the right it is.
const SMALL: f32 = 28.0;
const IN: f32 = 14.0;
/// More folders of one folder are not listed.
const MOST: usize = 500;
type Column<'a> = Vec<(Entry<'a>, Rect)>;

/// The end of a way: the folder itself.
pub fn end(way: &str) -> &str {
    way.rsplit('>').next().unwrap_or_default()
}
/// Where the folders of the one at `x` begin.
fn inside(depth: usize) -> f32 {
    // Further in there would be no room left for names.
    26.0 + (depth.min(7) - 1) as f32 * IN
}
/// All that is open below this one. No folder has a `>` in its name.
fn under<'a>(f: &'a FilesView, way: &str, depth: usize, put: &mut impl FnMut(Entry<'a>, f32, f32)) {
    if !f.open.iter().any(|o| o == way) && f.going.as_deref() != Some(way) {
        return;
    }
    let Some((path, all)) = f.kids.get_key_value(end(way)) else { return };
    for k in all.iter().take(MOST) {
        let next = format!("{way}>{}", k.path);
        put(Entry::Kid(k, next.clone(), depth), inside(depth), SMALL);
        under(f, &next, depth + 1, put);
    }
    if all.len() > MOST {
        put(Entry::Rest(path, all.len() - MOST, depth), inside(depth), SMALL);
    }
}
/// Where everything is in the column.
fn column(f: &FilesView, wide: f32) -> Column<'_> {
    let (mut v, mut y) = (vec![], 2.0);
    let mut put = |e, x: f32, h: f32| {
        v.push((e, rect(x, y, (wide - x).max(0.0), h)));
        y += h + 1.0;
    };
    let is = |i: &usize, all: &[&str]| all.iter().any(|p| f.tree[*i].path.eq_ignore_ascii_case(p));
    let (top, rest): (Vec<_>, Vec<_>) = (0..f.tree.len()).partition(|i| is(i, &[GALLERY]));
    let (last, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|i| is(i, &[NETWORK, LINUX]));
    let (phones, clouds): (Vec<_>, Vec<_>) = rest.into_iter().partition(|i| f.tree[*i].path.starts_with(THIS_PC));
    put(Entry::Home, 0.0, LOW);
    top.into_iter().for_each(|i| put(Entry::Tree(i), 0.0, LOW));
    put(Entry::Head(tr("Favourites")), 0.0, 23.0);
    if f.places.is_empty() {
        put(Entry::Hint, 0.0, LOW);
    }
    for (i, p) in f.places.iter().enumerate() {
        put(Entry::Place(i), 0.0, LOW);
        under(f, &p.path, 1, &mut put);
    }
    if !clouds.is_empty() {
        put(Entry::Head(tr("Cloud")), 0.0, 23.0);
    }
    for i in clouds {
        put(Entry::Tree(i), 0.0, LOW);
        under(f, &f.tree[i].path, 1, &mut put);
    }
    put(Entry::Head(tr("This PC")), 0.0, 23.0);
    for (i, d) in f.drives.iter().enumerate() {
        put(Entry::Drive(i), 0.0, if d.room.is_some() { 40.0 } else { LOW });
        under(f, &root(d), 1, &mut put);
    }
    for i in phones.into_iter().chain(last) {
        put(Entry::Tree(i), 0.0, LOW);
        under(f, &f.tree[i].path, 1, &mut put);
    }
    v
}
fn root(d: &Drive) -> String {
    format!("{}:\\", d.letter)
}
/// The way to a folder of the column, if it is one that can have others in it.
fn way(f: &FilesView, e: &Entry) -> Option<String> {
    match e {
        Entry::Place(i) => Some(f.places[*i].path.clone()),
        Entry::Tree(i) => Some(f.tree[*i].path.clone()),
        Entry::Drive(i) => Some(root(&f.drives[*i])),
        Entry::Kid(_, way, _) => Some(way.clone()),
        _ => None,
    }
}
/// Whether there are folders in it, as far as anybody knows.
fn more(f: &FilesView, e: &Entry, way: &str) -> bool {
    let told = match e {
        Entry::Kid(k, ..) => k.more,
        _ => !way.eq_ignore_ascii_case(GALLERY),
    };
    told && f.kids.get(end(way)).is_none_or(|k| !k.is_empty())
}
/// What is at this height: the way to it, and whether it could be opened, which it is not.
pub fn at(f: &FilesView, y: f32) -> Option<(String, bool)> {
    let e = column(f, 0.0).into_iter().find(|e| (e.1.y..e.1.bottom() + 1.0).contains(&y))?.0;
    let w = way(f, &e)?;
    let shut = more(f, &e, &w) && !f.open.contains(&w);
    Some((w, shut))
}
/// Where one is: the open folder, or the nearest one above it that is seen. And whether it is that folder itself.
fn here(f: &FilesView, all: &Column) -> Option<(usize, bool)> {
    let above = |p: &str| f.here.get(..p.len()).is_some_and(|h| h.eq_ignore_ascii_case(p)) && (p.ends_with('\\') || f.here[p.len()..].starts_with('\\') || p.len() == f.here.len());
    let ways = all.iter().enumerate().filter_map(|(i, e)| Some((i, way(f, &e.0)?))).filter(|w| above(end(&w.1)));
    let best = ways.max_by_key(|(i, w)| (end(w).len(), *w == f.picked, std::cmp::Reverse(*i)))?;
    Some((best.0, end(&best.1).len() == f.here.len()))
}
/// Where the favourites are, each with all that is open in it.
fn blocks(f: &FilesView) -> Vec<(Rect, f32)> {
    let mut v: Vec<(Rect, f32)> = vec![];
    let mut on = false;
    for (e, r) in column(f, 0.0) {
        match e {
            Entry::Place(_) | Entry::Hint => {
                v.push((r, r.bottom()));
                on = true;
            }
            Entry::Kid(..) | Entry::Rest(..) if on => v.last_mut().unwrap().1 = r.bottom(),
            _ => on = false,
        }
    }
    v
}
/// Before which favourite something would come that is let go at this height of the column; `None` if it is on one, or somewhere else.
pub fn between(f: &FilesView, y: f32) -> Option<usize> {
    let all = blocks(f);
    if f.places.is_empty() {
        return all.first().is_some_and(|b| (b.0.y..b.0.bottom()).contains(&y)).then_some(0);
    }
    // The upper quarter of one is before it, the lower one after it, if nothing is open there.
    let near = |y0: f32, up: f32, down: f32| (y0 - up..y0 + down).contains(&y);
    let before = all.iter().position(|(r, _)| near(r.y, 9.0, 8.0));
    before.or_else(|| all.iter().position(|(r, last)| near(*last, if *last == r.bottom() { 8.0 } else { 0.0 }, 9.0)).map(|i| i + 1))
}
/// Which favourite is at this height, or the nearest one.
pub fn nearest(f: &FilesView, y: f32) -> usize {
    blocks(f).iter().rposition(|b| b.0.y <= y).unwrap_or(0).min(f.places.len().saturating_sub(1))
}

pub fn body(ui: &mut Ui) {
    let (f, c) = (&ui.st.files, ui.c);
    let native = |p: &str| Act::Files(FilesAct::Native(p.into()));
    let all = column(f, ui.p.area().w);
    let now = here(f, &all);
    // The line along the folders beside the one that is open.
    let beside = now.and_then(|(i, _)| match &all[i].0 {
        Entry::Kid(_, w, depth) => w.rfind('>').map(|n| (w[..=n].to_string(), *depth)),
        _ => None,
    });
    for (i, (e, r)) in all.iter().enumerate() {
        let (r, way) = (*r, way(f, e));
        // Opened, shut, or nothing to open.
        let twig = way.as_ref().filter(|w| more(f, e, w)).map(|w| (w.as_str(), f.open.contains(w)));
        let on = now.filter(|n| n.0 == i).map(|n| n.1);
        match e {
            Entry::Home => {
                let on = f.here.eq_ignore_ascii_case(THIS_PC).then_some(true);
                row(ui, r, Row { glyph: g::HOME, name: tr("Home page"), path: THIS_PC, on, ..Default::default() }).alt = native(THIS_PC);
            }
            Entry::Head(name) => ui.text(name, rect(r.x + 10.0, r.y + 3.0, r.w - 20.0, r.h - 3.0), 11.5, 600, c.dim),
            Entry::Hint => ui.center(tr("Drag folders here"), r, 12.0, 400, c.faint),
            Entry::Place(i) => {
                let p = &f.places[*i];
                row(ui, r, Row { glyph: p.glyph, name: &p.name, path: &p.path, on, twig, ..Default::default() }).alt = Act::Files(FilesAct::Menu(FilesMenu::Place(*i)));
            }
            Entry::Tree(i) => {
                let p = &f.tree[*i];
                row(ui, r, Row { glyph: p.glyph, name: &p.name, path: &p.path, on, twig, ..Default::default() }).alt = native(&p.path);
            }
            Entry::Drive(i) => {
                let d = &f.drives[*i];
                let (name, path) = (called(d), root(d));
                let end = d.room.map(|r| bytes(r.0)).unwrap_or_default();
                let s = row(ui, r, Row { glyph: glyph(d), name: &name, path: &path, end: &end, on, twig, ..Default::default() });
                (s.alt, s.detail) = (native(&path), room(d));
                s.tip = d.room.map(|_| format!("{name}\n{}", room(d)));
                if let Some(v) = d.room {
                    load(ui, rect(r.x + 38.0, r.y + 32.0, r.w - 46.0, 3.0), v);
                }
            }
            Entry::Kid(k, w, depth) => {
                if ui.p.sees(r) {
                    guides(ui, r, *depth, all.get(i + 1).map(|n| &n.0), beside.as_ref().filter(|b| w.starts_with(&b.0)).map(|b| b.1));
                }
                let s = row(ui, r, Row { glyph: g::FOLDER, name: &k.name, path: &k.path, on, twig, small: true, ..Default::default() });
                (s.alt, s.tip) = (native(&k.path), Some(if on_disk(&k.path) { format!("{}\n{}", k.name, k.path) } else { k.name.clone() }));
            }
            Entry::Rest(path, n, depth) => {
                guides(ui, r, *depth, None, None);
                row(ui, r, Row { glyph: g::MORE, name: &format!("{} {n}", tr("And others:")), path, small: true, ..Default::default() });
            }
        }
    }
    if let Some(i) = f.gap {
        let all = blocks(f);
        let y = all.get(i).map(|b| b.0.y).or(all.last().map(|b| b.1 + 1.0)).unwrap_or_default();
        ui.p.fill(rect(8.0, y - 1.5, ui.p.area().w - 16.0, 2.0), 1.0, c.accent);
    }
}
/// The lines that lead down from a folder to those in it. `lit`: which one belongs to where one is.
fn guides(ui: &Ui, r: Rect, depth: usize, next: Option<&Entry>, lit: Option<usize>) {
    let next = match next {
        Some(Entry::Kid(_, _, d) | Entry::Rest(_, _, d)) => *d,
        _ => 0,
    };
    for l in 1..=depth.min(7) {
        // Under the middle of the sign of the folder they come from.
        let x = inside(l) - 7.0;
        let end = if next < l { r.bottom() - 7.0 } else { r.bottom() + 1.0 };
        let (w, col) = if lit == Some(l) { (2.0, ui.c.accent.alpha(0.75)) } else { (1.0, ui.c.line) };
        ui.p.fill(rect(x - w / 2.0, r.y, w, end - r.y), 0.0, col);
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
#[derive(Default)]
struct Row<'a> {
    glyph: char,
    name: &'a str,
    path: &'a str,
    /// On the right.
    end: &'a str,
    /// One is there, or somewhere in it.
    on: Option<bool>,
    /// The way to it if it has folders, and whether they are shown.
    twig: Option<(&'a str, bool)>,
    small: bool,
}
/// The sign and the name are at the top, whatever is below them.
fn row<'u>(ui: &'u mut Ui, r: Rect, w: Row) -> &'u mut Spot {
    let (c, act, exact) = (ui.c, FilesAct::Place(w.path.into()), w.on == Some(true));
    let (q, high) = if w.small { (8.0, SMALL) } else { (10.0, LOW) };
    if ui.p.sees(r) {
        if exact {
            ui.p.fill(r, q, c.slab());
        }
        lit(ui, r, q, &act);
        if w.on == Some(false) {
            ui.p.fill(rect(r.x + 1.0, r.y + high / 2.0 - 7.0, 3.0, 14.0), 1.5, c.accent);
        }
        let (at, size, from, text) = if w.small { (6.0, 13.0, 30.0, 12.5) } else { (8.0, 15.0, 38.0, 13.0) };
        ui.p.icon(w.glyph, rect(r.x + at, r.y, 22.0, high), size, if exact { c.text } else { c.accent });
        let mut right = r.right() - 8.0;
        if let Some((_, open)) = w.twig {
            right -= 18.0;
            ui.p.icon(if open { g::DOWN } else { g::RIGHT }, rect(right, r.y, 18.0, high), 8.5, if open { c.text } else { c.dim });
        }
        let wide = if w.end.is_empty() { 0.0 } else { ui.p.measure(w.end, 11.0, 400).ceil() + 8.0 };
        ui.text(w.name, rect(r.x + from, r.y, (right - wide - r.x - from).max(0.0), high), text, if exact { 600 } else { 400 }, c.text);
        ui.right(w.end, rect(right - wide - 2.0, r.y, wide, high), 11.0, 400, c.dim);
    }
    let n = ui.out.spots.len();
    ui.spot(r, w.name, q, Act::Files(act));
    if let Some((way, open)) = w.twig {
        let label = format!("{}: {}", w.name, if open { tr("hide the folders in it") } else { tr("show the folders in it") });
        ui.spot(rect(r.right() - 27.0, r.y + high / 2.0 - 11.0, 22.0, 22.0), &label, 7.0, Act::Files(FilesAct::Fold(way.into())));
    }
    &mut ui.out.spots[n]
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
        let p = page(&all, 0);
        assert_eq!(p.lines.iter().map(|l| l.as_ref().map(|i| (i.id, i.glyph.is_some()))).collect::<Vec<_>>()[3..7], [Some((3, false)), None, Some((5, false)), Some((6, true))]);
        assert!(p.lines.last().unwrap().as_ref().is_some_and(|i| i.sub) && p.lines[0].as_ref().is_some_and(|i| !i.sub));
        // Nobody chose anything, and Windows has put them in groups.
        let on = |f| lines(&f, FilesMenu::Group).into_iter().flatten().filter(|l| l.0 == g::CHECK).map(|l| l.2).collect::<Vec<_>>();
        assert_eq!(on(FilesView { grouped: Some(None), ..Default::default() }), [FilesAct::Group(Group::Same)]);
        assert_eq!(on(FilesView::default()), [FilesAct::Group(Group::Off)]);
    }
    fn apart(a: Rect, b: Rect) -> bool {
        a.right() <= b.x + 0.01 || b.right() <= a.x + 0.01 || a.bottom() <= b.y + 0.01 || b.bottom() <= a.y + 0.01
    }
    /// What can be clicked around the list, and in the column.
    fn drawn(w: f32, h: f32, home: bool) -> (Vec<Spot>, Vec<Spot>) {
        let mut st = crate::render::demo(true, None, None);
        crate::render::folders(&mut st, false);
        st.files.home = home;
        spots(&st, w, h)
    }
    #[test]
    fn a_search_can_be_narrowed_down() {
        let _queue = crate::render::queue().unwrap();
        let mut st = crate::render::demo(true, None, None);
        crate::render::folders(&mut st, false);
        st.files.sift = Sift { genre: Some(Genre::Document), age: Some(Age::Month), bulk: Some(Bulk::Large) };
        for w in [560.0, 720.0, 965.0, 1180.0] {
            let (all, _) = spots(&st, w, 600.0);
            let row: Vec<_> = all
                .iter()
                .filter(|s| matches!(&s.act, Act::Files(FilesAct::Menu(m)) if !matches!(m, FilesMenu::Tab(_) | FilesMenu::Place(_))) || matches!(s.act, Act::Files(FilesAct::Do(_))))
                .collect();
            let names: Vec<_> = row.iter().map(|s| s.label.as_str()).collect();
            assert_eq!(names[..3], ["Type: Documents", "Date: Last 30 days", "Size: 100 MB to 1 GB"], "{w}");
            assert!(!names.contains(&"New"));
            for (a, b) in row.iter().zip(&row[1..]) {
                assert!(a.r.right() <= b.r.x && b.r.right() <= w - 12.0, "{} {} {w}", a.label, b.label);
            }
            // The cross ends it, also without words.
            assert_eq!(all.iter().filter(|s| matches!(s.act, Act::Files(FilesAct::Clear))).count(), 1);
        }
        // One thing is chosen at a time, and the others stay.
        let to = lines(&st.files, FilesMenu::Genre).into_iter().flatten().next().unwrap().2;
        assert_eq!(to, FilesAct::Sift(Sift { genre: None, ..st.files.sift }));
    }
    fn spots(st: &State, w: f32, h: f32) -> (Vec<Spot>, Vec<Spot>) {
        let gfx = Gfx::new().unwrap();
        let (mut out, mut inner) = (Out::default(), Out::default());
        gfx.offscreen(w as u32, h as u32, 1.0, |p| {
            let mut ui = Ui::new(p, st, Ctx { apps: 0, monitor: 0, w, h });
            draw(&mut ui);
            out = ui.out;
        })
        .unwrap();
        if let Some((a, total)) = out.body {
            let draw = |p: &mut Painter| {
                let mut ui = Ui::new(p, st, Ctx { apps: 0, monitor: 0, w, h });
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
        let open = std::mem::take(&mut f.open);
        assert!(column(f, 200.0).windows(2).all(|p| p[0].1.bottom() <= p[1].1.y));
        fn find(f: &FilesView, i: usize) -> Rect {
            column(f, 200.0).into_iter().find(|e| e.0 == Entry::Place(i)).unwrap().1
        }
        let at = |i: usize| find(f, i);
        assert_eq!((between(f, at(0).y + 1.0), between(f, at(0).cy()), between(f, at(1).y - 1.0), between(f, at(5).bottom() + 1.0)), (Some(0), None, Some(1), Some(6)));
        assert_eq!((between(f, at(0).y - 3.0), between(f, at(0).y - 40.0), between(f, at(5).bottom() + 40.0)), (Some(0), None, None));
        assert_eq!((nearest(f, -9.0), nearest(f, at(2).cy()), nearest(f, 999.0)), (0, 2, 5));
        // With folders open in the fourth nothing can be put between it and them, only after the last of them.
        let (shut, fifth) = (at(3).bottom() - 2.0, at(4).y);
        assert_eq!(between(f, shut), Some(4));
        f.open = open;
        let low = find(f, 4).y;
        assert_eq!(low - fifth, 5.0 * (SMALL + 1.0));
        assert_eq!((between(f, shut), between(f, fifth + 5.0), between(f, low - 5.0), between(f, low + 2.0)), (None, None, Some(4), Some(4)));
        assert_eq!((nearest(f, low - 5.0), nearest(f, low + 5.0)), (3, 4));
        f.places.clear();
        let y = blocks(f)[0].0.y;
        assert_eq!((between(f, y + 10.0), between(f, y + 60.0), between(f, 5.0)), (Some(0), None, None));
    }
    #[test]
    fn the_column_says_where_one_is() {
        let mut st = crate::render::demo(true, None, None);
        crate::render::folders(&mut st, false);
        let f = &mut st.files;
        let now = |f: &FilesView| {
            let all = column(f, 200.0);
            here(f, &all).map(|(i, exact)| (way(f, &all[i].0).unwrap(), exact))
        };
        let pictures = r"C:\Users\ada\Pictures";
        assert_eq!(now(f), Some((pictures.into(), true)));
        f.here = format!(r"{pictures}\holiday\Harbour\Night");
        assert_eq!(now(f), Some((format!(r"{pictures}>{pictures}\Holiday>{pictures}\Holiday\Harbour"), false)));
        f.open.truncate(1);
        assert_eq!(now(f), Some((format!(r"{pictures}>{pictures}\Holiday"), false)));
        // Not one whose name only begins like it.
        f.here = r"C:\Users\ada\Pictures old".into();
        assert_eq!(now(f), Some(("C:\\".into(), false)));
        // Of the same folder in two places it is the one that was clicked.
        f.here = "C:\\".into();
        f.places[0].path = "C:\\".into();
        f.kids.insert("D:\\".into(), vec![Kid { name: "C".into(), path: "C:\\".into(), more: false }]);
        f.open.push("D:\\".into());
        assert_eq!(now(f), Some(("C:\\".into(), true)));
        f.picked = "D:\\>C:\\".into();
        assert_eq!(now(f), Some((f.picked.clone(), true)));
    }
    #[test]
    fn everything_is_in_one_of_the_areas() {
        let _queue = crate::render::queue().unwrap();
        for home in [false, true] {
            let size = (1180.0, 740.0);
            let v = FilesView { home, ..Default::default() };
            let of = |s: &Spot| Area::of(size, &v, s.r);
            let (spots, _) = drawn(size.0, size.1, home);
            let area = |t: fn(&FilesAct) -> bool| spots.iter().filter(|s| matches!(&s.act, Act::Files(a) if t(a))).map(of).collect::<Vec<_>>();
            assert!(area(|a| matches!(a, FilesAct::Tab(_) | FilesAct::NewTab | FilesAct::Close)).iter().all(|a| *a == Area::Tabs));
            assert!(area(|a| matches!(a, FilesAct::Back | FilesAct::Crumb(_) | FilesAct::Write)).iter().all(|a| *a == Area::Path));
            assert!(area(|a| matches!(a, FilesAct::Do(_) | FilesAct::Menu(_))).iter().all(|a| *a == Area::Tools));
            assert_eq!(area(|a| matches!(a, FilesAct::Place(p) if p == BIN)), [Area::Side]);
            assert_eq!(area(|a| matches!(a, FilesAct::Look(_))), if home { vec![] } else { vec![Area::Foot; 2] });
            assert!(area(|a| matches!(a, FilesAct::Open(_))).iter().all(|a| *a == Area::Main));
        }
    }
    /// Where another program saves something there is a row more, and none of the tabs.
    #[test]
    fn a_file_gets_its_name_below_the_list() {
        let _queue = crate::render::queue().unwrap();
        let mut st = crate::render::demo(true, None, None);
        crate::render::folders(&mut st, false);
        crate::render::asking(&mut st, How::Save);
        for (w, h) in [(980.0, 640.0), (640.0, 420.0)] {
            for home in [false, true] {
                st.files.home = home;
                let (all, _) = spots(&st, w, h);
                let list = parts_of(&st.files, w, h).list;
                assert!(home || all.iter().all(|s| apart(s.r, list)));
                assert!(list.h > 100.0 && all.iter().all(|s| s.r.x >= 0.0 && s.r.right() <= w && s.r.bottom() <= h));
                let row: Vec<_> = all.iter().filter(|s| Area::of((w, h), &st.files, s.r) == Area::Pick).collect();
                assert_eq!(row.len(), 4, "name, kind, save, cancel");
                assert!(row.iter().enumerate().all(|(i, s)| s.r.w > 90.0 && row[..i].iter().all(|o| apart(o.r, s.r))));
                assert!(row.iter().any(|s| s.role == Role::Field) && row.iter().any(|s| matches!(s.act, Act::Files(FilesAct::Take))));
                assert!(!all.iter().any(|s| matches!(s.act, Act::Files(FilesAct::Tab(_) | FilesAct::NewTab | FilesAct::Min | FilesAct::Max))));
            }
        }
        // One goes into a folder that is selected, but whoever writes a name means a file.
        let into = |st: &State| spots(st, 980.0, 640.0).0.iter().any(|s| s.label == tr("Open") && matches!(s.act, Act::Files(FilesAct::Take)));
        st.files.pick.as_mut().unwrap().into = Some("D:\\a".into());
        assert!(into(&st));
        st.field = Some(Field::Name);
        assert!(!into(&st));
        let kinds = lines(&st.files, FilesMenu::Kinds);
        assert_eq!(kinds.iter().flatten().filter(|l| l.0 == g::CHECK).count(), 1);
    }
    #[test]
    fn the_bin_is_emptied_and_gives_back() {
        let has = |empty: bool| {
            let gfx = Gfx::new().unwrap();
            let mut st = crate::render::demo(true, None, None);
            crate::render::folders(&mut st, false);
            (st.files.here, st.files.empty) = (BIN.into(), empty);
            let mut all = vec![];
            gfx.offscreen(1180, 740, 1.0, |p| {
                let mut ui = Ui::new(p, &st, Ctx { apps: 0, monitor: 0, w: 1180.0, h: 740.0 });
                draw(&mut ui);
                all = ui.out.spots;
            })
            .unwrap();
            [Deed::Empty, Deed::Restore, Deed::Rename].map(|d| all.iter().filter(|s| matches!(&s.act, Act::Files(FilesAct::Do(a)) if *a == d)).count())
        };
        let _queue = crate::render::queue().unwrap();
        assert_eq!((has(false), has(true)), ([1, 1, 0], [0, 0, 0]));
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
        // Everything at once in a large one, and the bin.
        let (spots, _) = drawn(1180.0, 740.0, true);
        let n = |t: fn(&FilesAct) -> bool| spots.iter().filter(|s| matches!(&s.act, Act::Files(a) if t(a)) && !matches!(s.alt, Act::None)).count();
        assert_eq!((n(|a| matches!(a, FilesAct::Place(_))), n(|a| matches!(a, FilesAct::Open(_)))), (6 + 4 + 3 + 1, 6));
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
            count(|a| matches!(a, FilesAct::Reload)),
            count(|a| matches!(a, FilesAct::Place(p) if p == BIN)),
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
        // The first page, the favourites, the drives, the rest and what is open. All of them have a menu.
        assert_eq!(inner.iter().filter(|s| matches!(s.act, Act::Files(FilesAct::Place(_))) && !matches!(s.alt, Act::None)).count(), 1 + 6 + 4 + 3 + 5);
        // Neither the gallery nor what has no folders can be opened.
        assert_eq!(inner.iter().filter(|s| matches!(s.act, Act::Files(FilesAct::Fold(_)))).count(), 6 + 4 + 2 + 2);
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
