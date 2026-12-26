//! What a window for folders shows, and where.

use crate::date::Date;
use crate::i18n::plural;
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};

pub const ID: &str = "Smooth.Files";
/// What Windows calls "This PC". Here it is the first page.
pub const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
/// And what it calls all pictures, the network, Linux and the recycle bin.
pub const GALLERY: &str = "::{E88865EA-0E1C-4E20-9AA6-EDCD0212C87C}";
pub const NETWORK: &str = "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";
pub const LINUX: &str = "::{B2B4A4D1-2754-4140-A2EB-9A76D9D7CDC6}";
pub const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    ThisPc,
    Folder(String),
    Select(String),
}

impl Target {
    /// Whether that is the first page.
    pub fn home(&self) -> bool {
        matches!(self, Target::ThisPc) || matches!(self, Target::Folder(p) if p.eq_ignore_ascii_case(THIS_PC))
    }
}

/// `args` is what follows `--files`.
pub fn target(args: &[String]) -> Target {
    // `"C:\\"` arrives as `C:"`, because to Windows the backslash keeps the quote; and `C:` alone means wherever one was on C.
    let path = |p: &str| {
        let cut = p.strip_suffix('"');
        let p = cut.unwrap_or(p);
        let slash = (cut.is_some() || p.len() == 2 && p.ends_with(':')) && !p.ends_with('\\');
        format!("{p}{}", if slash { "\\" } else { "" })
    };
    match args {
        [a, p, ..] if a == "--select" && !p.is_empty() => Target::Select(path(p)),
        [a, ..] if a != "--select" && !a.is_empty() => Target::Folder(path(a)),
        _ => Target::ThisPc,
    }
}

/// The folders of a window with several, and which of them is in front: `--tab=1 C:\a C:\b`.
pub fn targets(args: &[String]) -> (Vec<Target>, usize) {
    let (on, rest): (Vec<_>, Vec<_>) = args.iter().cloned().partition(|a| a.starts_with("--tab="));
    let all: Vec<_> = if rest.first().is_none_or(|a| a == "--select") { vec![target(&rest)] } else { rest.iter().map(|a| target(std::slice::from_ref(a))).collect() };
    let on = on.first().and_then(|a| a["--tab=".len()..].parse().ok()).unwrap_or(0);
    (all.clone(), on.min(all.len() - 1))
}

/// The folder that Windows hands us, if it is one that we can show. Pages of the settings of Windows and such are folders to it too.
pub fn handed(arg: &str) -> Result<Target, String> {
    // To whoever takes a command apart, the backslash of a drive belongs to the quote behind it.
    let p = arg.strip_suffix('"').map_or(arg.into(), |a| format!("{a}\\"));
    let (low, known) = (p.to_uppercase(), [THIS_PC, GALLERY, NETWORK, LINUX, BIN]);
    if on_disk(&p) || known.iter().any(|k| low.starts_with(k)) {
        Ok(Target::Folder(p))
    } else {
        Err(p)
    }
}

/// Where a window is to stand: `--at=x,y,width,height`.
pub fn standing(arg: &str) -> Option<[i32; 4]> {
    let v: Vec<i32> = arg.strip_prefix("--at=")?.split(',').map_while(|n| n.parse().ok()).collect();
    v.try_into().ok()
}

/// What somebody typed as a path, the way Windows wants it: copied with its quotes, or with the wrong slashes.
pub fn typed(text: &str) -> Target {
    let t = text.trim().trim_matches('"').trim();
    target(&[if t.contains("://") { t.into() } else { t.replace('/', "\\") }])
}

/// The same search in names only, in the words of Windows. `None` if somebody already asks for something particular, such as `size:>10mb`.
pub fn by_name(words: &str) -> Option<String> {
    if words.contains([':', '"', '(', '<', '>', '=']) || words.split(' ').any(|w| matches!(w, "AND" | "OR" | "NOT")) {
        return None;
    }
    // `~` compares with `*` and `?`, `~~` looks for it anywhere.
    let one = |w: &str| format!("System.FileName:{}\"{w}\"", if w.contains(['*', '?']) { "~" } else { "~~" });
    Some(words.split_whitespace().map(one).collect::<Vec<_>>().join(" "))
}

/// What a search is asked for: words, and what else has to be true of a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub words: String,
    pub sift: Sift,
}
impl Asked {
    pub fn nothing(&self) -> bool {
        self.words.is_empty() && self.sift == Sift::default()
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sift {
    pub genre: Option<Genre>,
    pub age: Option<Age>,
    pub bulk: Option<Bulk>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Genre {
    Folder,
    Document,
    Picture,
    Music,
    Video,
    Archive,
    Program,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Age {
    Today,
    Week,
    Month,
    Year,
    Older,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bulk {
    Small,
    Medium,
    Large,
    Huge,
}
impl Sift {
    /// The same in the words of Windows, those that are the same in all languages.
    pub fn query(&self, today: Date) -> String {
        const KIND: &str = "System.Kind:=System.Kind#";
        // To its kinds an archive would be a folder too.
        const FOLDER: &str = "System.ItemType:=\"Directory\"";
        const ARCHIVES: [&str; 11] = ["zip", "rar", "7z", "tar", "gz", "tgz", "xz", "bz2", "zst", "cab", "iso"];
        let mut all = vec![];
        all.extend(self.genre.map(|g| match g {
            Genre::Folder => FOLDER.into(),
            Genre::Document => format!("{KIND}Document"),
            Genre::Picture => format!("{KIND}Picture"),
            Genre::Music => format!("{KIND}Music"),
            Genre::Video => format!("{KIND}Video"),
            Genre::Program => format!("{KIND}Program"),
            Genre::Archive => format!("({})", ARCHIVES.map(|e| format!("System.FileExtension:=\".{e}\"")).join(" OR ")),
        }));
        // Without the time it would be read in the way of the country.
        let day = |d: Date| format!("{:04}-{:02}-{:02}T00:00:00", d.y, d.m, d.d);
        all.extend(self.age.map(|a| {
            let year = Date::new(today.y, 1, 1);
            let from = match a {
                Age::Today => today,
                // With this one.
                Age::Week => today.add(-6),
                Age::Month => today.add(-29),
                Age::Year => year,
                Age::Older => return format!("System.DateModified:<{}", day(year)),
            };
            format!("System.DateModified:>={}", day(from))
        }));
        const MB: u64 = 1 << 20;
        let (from, to) = match self.bulk {
            None => (None, None),
            Some(Bulk::Small) => (None, Some(MB)),
            Some(Bulk::Medium) => (Some(MB), Some(100 * MB)),
            Some(Bulk::Large) => (Some(100 * MB), Some(1024 * MB)),
            Some(Bulk::Huge) => (Some(1024 * MB), None),
        };
        all.extend(from.map(|n| format!("System.Size:>={n}")));
        all.extend(to.map(|n| format!("System.Size:<{n}")));
        if self.bulk.is_some() && self.genre.is_none() {
            // They have no size, which would be less than any.
            all.push(format!("NOT {FOLDER}"));
        }
        all.join(" ")
    }
}

/// The corners of the list are less round than those of its card, since it starts further in.
pub const LIST_ROUND: f32 = 7.0;

pub struct Parts {
    pub tabs: Rect,
    /// Where one is, and where else one can go.
    pub bar: Rect,
    /// The row of commands.
    pub tools: Rect,
    pub side: Option<Rect>,
    pub card: Rect,
    pub list: Rect,
}

/// Where things are in a window of this size.
pub fn parts(w: f32, h: f32) -> Parts {
    // The buttons of the window are beside them.
    let tabs = rect(12.0, 8.0, (w - 24.0 - 122.0).max(0.0), 34.0);
    let bar = rect(12.0, 48.0, (w - 24.0).max(0.0), 32.0);
    let tools = rect(12.0, 84.0, (w - 24.0).max(0.0), 34.0);
    let top = tools.bottom() + 8.0;
    let side = (w >= 720.0).then(|| rect(12.0, top, 214.0, (h - top - 12.0).max(0.0)));
    let x = if side.is_some() { 238.0 } else { 12.0 };
    // Below the card is the line that counts.
    let card = rect(x, top, (w - x - 12.0).max(0.0), (h - top - 38.0).max(0.0));
    // Files leave it at the edge of the card, not before.
    let list = rect(card.x + 8.0, card.y, (card.w - 16.0).max(0.0), card.h);
    Parts { tabs, bar, tools, side, card, list }
}
/// Between two tabs.
pub const TAB_GAP: f32 = 4.0;
/// How wide each of `n` tabs is, with room for the button that opens another.
pub fn tab_width(n: usize, room: f32) -> f32 {
    let n = n.max(1) as f32;
    // shortcut: they only get narrower, down to a few pixels with dozens of them. Then they would have to scroll.
    (((room - 38.0 + TAB_GAP) / n) - TAB_GAP).clamp(8.0, 200.0)
}

/// The first piece of a path that is shown: as many from the end as there is room for, and always the last.
pub fn first_shown(widths: &[f32], gap: f32, room: f32) -> usize {
    let mut used = -gap;
    for (i, w) in widths.iter().enumerate().rev() {
        used += w + gap;
        if used > room {
            return (i + 1).min(widths.len() - 1);
        }
    }
    0
}

/// The line at the foot of the window. `size` is that of the selected ones, in words, where it is known.
pub fn status(items: u32, selected: u32, size: Option<String>) -> String {
    let all = plural(items.into(), "item", "items", ["element", "elementy", "elementów"], ["elemento", "elementi"]);
    if selected == 0 {
        return all;
    }
    let some = plural(selected.into(), "selected", "selected", ["zaznaczony", "zaznaczone", "zaznaczonych"], ["selezionato", "selezionati"]);
    format!("{all}, {some}{}", size.map(|s| format!(" ({s})")).unwrap_or_default())
}

/// How the files of a folder are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Look {
    /// Pictures of this size, with the name below.
    Icons(u32),
    /// Small pictures beside the names, in rows or in columns.
    Small,
    List,
    Details,
    Tiles,
    Content,
}
impl Default for Look {
    fn default() -> Self {
        Look::Icons(80)
    }
}
impl Look {
    /// The next one with Ctrl and the wheel, in the order that Windows has.
    pub fn step(self, larger: bool) -> Look {
        const ALL: [Look; 5] = [Look::Content, Look::Tiles, Look::Details, Look::List, Look::Small];
        const SIZES: [u32; 7] = [48, 64, 80, 96, 128, 192, 256];
        match (self, ALL.iter().position(|l| *l == self)) {
            (Look::Icons(n), _) if larger => Look::Icons(SIZES.into_iter().find(|s| *s > n).unwrap_or(n)),
            (Look::Icons(n), _) => SIZES.into_iter().rev().find(|s| *s < n).map_or(Look::Small, Look::Icons),
            (_, Some(i)) if larger => ALL.get(i + 1).copied().unwrap_or(Look::Icons(SIZES[0])),
            (_, i) => ALL[i.unwrap_or(0).saturating_sub(1)],
        }
    }
}
/// What the files of a folder are sorted by.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum By {
    Name,
    Date,
    Size,
    Kind,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub by: By,
    /// From the last to the first.
    pub down: bool,
}
/// How the files of a folder stand together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Group {
    /// As Windows has it: downloads in groups, others not. The groups follow the order.
    #[default]
    Usual,
    /// Not at all.
    Off,
    /// By what they are sorted by.
    Same,
    By(By),
}
impl Group {
    /// What the groups are made of, `None` for no groups; `now` is what they are made of already.
    pub fn by(self, now: bool, order: By) -> Option<By> {
        match self {
            Group::Usual => now.then_some(order),
            Group::Off => None,
            Group::Same => Some(order),
            Group::By(b) => Some(b),
        }
    }
}
/// What else can be done with files that are all of one kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Extra {
    Archive,
    Pictures,
}
pub fn extra<'a>(mut names: impl Iterator<Item = &'a str>) -> Option<Extra> {
    let one = |n: &str| match n.rsplit_once('.')?.1.to_lowercase().as_str() {
        "zip" => Some(Extra::Archive),
        "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff" => Some(Extra::Pictures),
        _ => None,
    };
    let first = one(names.next()?)?;
    names.all(|n| one(n) == Some(first)).then_some(first)
}

/// What can be done to files here. Windows does it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Copy,
    Cut,
    Paste,
    Rename,
    Delete,
    NewFolder,
    NewText,
    /// Of the bin: all of it for good, or everything back to where it was; if something is selected, only that.
    Empty,
    Restore,
    /// Select everything, or what is not selected.
    All,
    Others,
    /// What `Extra` files have.
    Unpack,
    Left,
    Right,
    Wallpaper,
}

/// Whether this is a folder on a disk, where files can be made.
pub fn on_disk(path: &str) -> bool {
    path.starts_with(r"\\") || path.get(1..3) == Some(r":\")
}
/// This name, or the first one with a number that nothing has yet. `end` is what comes after the number.
pub fn unused(name: &str, end: &str, taken: impl Fn(&str) -> bool) -> String {
    let all = std::iter::once(format!("{name}{end}")).chain((2..).map(|n| format!("{name} ({n}){end}")));
    all.into_iter().find(|n| !taken(n)).unwrap_or_default()
}

/// The path in what Windows says about the bar with the path: `Address: C:\\a`.
pub fn address(text: &str) -> &str {
    text.split_once(": ").map_or(text, |t| t.1)
}
/// Files the way Windows wants several of them written.
pub fn quoted<S: AsRef<str>>(all: &[S]) -> String {
    match all {
        [one] => one.as_ref().into(),
        _ => all.iter().map(|n| format!("\"{}\"", n.as_ref())).collect::<Vec<_>>().join(" "),
    }
}
/// The other way round, with where they are: what is not a whole path is in `here`. Nothing if that is no folder.
pub fn unquoted(text: &str, here: &str) -> Option<Vec<String>> {
    let text = text.trim();
    let all: Vec<&str> = if text.contains('"') { text.split('"').map(str::trim).filter(|n| !n.is_empty()).collect() } else { vec![text] };
    let whole = |n: &str| match n {
        _ if on_disk(n) || n.contains("://") => Some(n.into()),
        _ if on_disk(here) => Some(format!("{}\\{}", here.trim_end_matches('\\'), n.trim_start_matches('\\'))),
        _ => None,
    };
    all.into_iter().map(whole).collect()
}
/// A pattern that no file has: where a folder is chosen, only folders are seen.
pub const NO_FILE: &str = "\\";
/// The names that go with a kind of file, as programs write it: `Pictures (*.png;*.jpg)`. None for all of them.
pub fn patterns(kind: &str) -> Vec<String> {
    let all = kind.rfind('(').and_then(|i| kind[i + 1..].split(')').next()).unwrap_or_default();
    let all: Vec<String> = all.split([';', ',']).map(|p| p.trim().to_lowercase()).filter(|p| p.contains(['*', '?'])).collect();
    if all.iter().any(|p| p == "*" || p == "*.*") {
        return vec![];
    }
    all
}
/// Whether this name is one of them.
pub fn fits(all: &[String], name: &str) -> bool {
    fn one(p: &[char], n: &[char]) -> bool {
        match (p.first(), n.first()) {
            (Some('*'), _) => one(&p[1..], n) || !n.is_empty() && one(p, &n[1..]),
            (Some('?'), Some(_)) => one(&p[1..], &n[1..]),
            (Some(a), Some(b)) => a == b && one(&p[1..], &n[1..]),
            (None, None) => true,
            _ => false,
        }
    }
    let name: Vec<char> = name.to_lowercase().chars().collect();
    all.is_empty() || all.iter().any(|p| one(&p.chars().collect::<Vec<_>>(), &name))
}
/// How many letters of a name come before its ending: what one wants to change of it.
pub fn stem(name: &str) -> usize {
    match name.rfind('.') {
        Some(i) if i > 0 => name[..i].chars().count(),
        _ => name.chars().count(),
    }
}

/// The folders for which something is not the usual, the last one changed at the end.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Looks<T = Look>(Vec<(String, T)>);
impl<T: Copy + Default + PartialEq> Looks<T> {
    pub fn of(&self, path: &str) -> T {
        self.0.iter().find(|l| l.0.eq_ignore_ascii_case(path)).map_or(T::default(), |l| l.1)
    }
    pub fn set(&mut self, path: &str, look: T) {
        self.0.retain(|l| !l.0.eq_ignore_ascii_case(path));
        if look != T::default() {
            self.0.push((path.into(), look));
        }
        let old = self.0.len().saturating_sub(500);
        self.0.drain(..old);
    }
}

/// The folders on the left, as long as nobody has changed them. Windows knows these by name, wherever they are.
pub const KNOWN: [&str; 6] = ["shell:Desktop", "shell:Downloads", "shell:Personal", "shell:My Pictures", "shell:My Music", "shell:My Video"];
/// Put a folder there, or move it there if it is in the list already. `at` is counted before anything moves.
pub fn put(list: &mut Vec<String>, key: &str, mut at: usize) {
    if let Some(i) = list.iter().position(|k| k.eq_ignore_ascii_case(key)) {
        list.remove(i);
        at -= (i < at) as usize;
    }
    list.insert(at.min(list.len()), key.into());
}

/// What the window remembers. `place` is x, y, width, height.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub looks: Looks,
    /// Folders that somebody sorted. For the others Windows knows best: downloads go by date.
    pub orders: Looks<Option<Order>>,
    pub groups: Looks<Group>,
    /// The folders on the left. `None`: those of Windows.
    pub places: Option<Vec<String>>,
    pub place: Option<[i32; 4]>,
    pub full: bool,
    /// How large it is where another program saves something, in units of the interface.
    pub pick: Option<[f32; 2]>,
    /// The folders on the left whose folders are shown too, each by the way to it.
    pub open: Vec<String>,
}

impl Prefs {
    pub fn places(&self) -> Vec<String> {
        self.places.clone().unwrap_or_else(|| KNOWN.map(String::from).into())
    }
}

/// Where the window opens. `screens` are x, y, width, height, and `here` is the one in use.
pub fn placed(p: &Prefs, screens: &[[i32; 4]], here: usize) -> [i32; 4] {
    let saved = p.place.filter(|r| r[2] > 0 && r[3] > 0);
    let [x, y, w, h] = saved.unwrap_or([0, 0, 1180, 740]);
    // How much of the top strip, by which the window is dragged, a screen shows.
    let seen = |s: &[i32; 4]| {
        let across = x.saturating_add(w).min(s[0] + s[2]).saturating_sub(x.max(s[0]));
        let down = y.saturating_add(h.min(40)).min(s[1] + s[3]).saturating_sub(y.max(s[1]));
        across >= 100 && down >= 40
    };
    let on = saved.and_then(|_| screens.iter().find(|s| seen(s)));
    let Some(&[sx, sy, sw, sh]) = on.or_else(|| screens.get(here)).or_else(|| screens.first()) else {
        return [x, y, w, h];
    };
    let (fw, fh) = (w.min(sw), h.min(sh));
    if on.is_none() {
        return [sx + (sw - fw) / 2, sy + (sh - fh) / 2, fw, fh];
    }
    // One that had to be made smaller starts where its screen does.
    [if w > sw { sx } else { x }, if h > sh { sy } else { y }, fw, fh]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{set, Tongue};
    #[test]
    fn a_kind_of_file_has_its_names() {
        let all = patterns("Pictures (JPEG) (*.JPG; *.jpeg)");
        assert_eq!(all, ["*.jpg", "*.jpeg"]);
        assert!(fits(&all, "Sea.JPEG") && fits(&all, "a.b.jpg") && !fits(&all, "jpg") && !fits(&all, "a.jpg.txt"));
        assert!(fits(&patterns("Reports (report-??.*)"), "report-07.txt") && !fits(&patterns("Reports (report-??.*)"), "report-7.txt"));
        for every in ["Everything (*.*)", "Everything (*)", "Pictures", "Text (old)", ""] {
            assert!(patterns(every).is_empty() && fits(&patterns(every), "a"), "{every}");
        }
        assert_eq!(["a.txt", "a.tar.gz", ".git", "è à.png", "none"].map(stem), [1, 5, 4, 3, 4]);
        assert!(!fits(&[NO_FILE.into()], "a") && !fits(&[NO_FILE.into()], "a.b"));
        assert_eq!((quoted(&["a b.png"]), quoted(&["a b.png", "c"])), ("a b.png".into(), "\"a b.png\" \"c\"".to_string()));
        let named = |t: &str| unquoted(t, "D:\\").map(|n| n.join("|"));
        assert_eq!(named(" a b.png ").as_deref(), Some(r"D:\a b.png"));
        assert_eq!(named("\"a b.png\" \"C:\\x\\c\"").as_deref(), Some(r"D:\a b.png|C:\x\c"));
        assert_eq!((unquoted("a", "This PC"), unquoted(r"C:\a", "This PC")), (None, Some(vec![r"C:\a".to_string()])));
        assert_eq!((address(r"Indirizzo: C:\a: b"), address("Download")), (r"C:\a: b", "Download"));
    }
    #[test]
    fn what_windows_hands_us_is_a_folder() {
        let ok = |a: &str, p: &str| assert_eq!(handed(a), Ok(Target::Folder(p.into())));
        ok(r"C:\a b", r"C:\a b");
        ok("E:\"", "E:\\");
        ok(r"\\server\share", r"\\server\share");
        ok(BIN, BIN);
        ok(&format!(r"{THIS_PC}\\\?\usb#phone"), &format!(r"{THIS_PC}\\\?\usb#phone"));
        let panel = "::{26EE0668-A00A-44D7-9371-BEB064C98683}";
        assert_eq!(handed(panel), Err(panel.into()));
    }
    #[test]
    fn a_search_is_sifted() {
        let q = |genre, age, bulk| Sift { genre, age, bulk }.query(Date::new(2026, 3, 4));
        assert_eq!(q(None, None, None), "");
        assert_eq!(q(Some(Genre::Picture), Some(Age::Week), None), "System.Kind:=System.Kind#Picture System.DateModified:>=2026-02-26T00:00:00");
        assert_eq!(q(None, Some(Age::Older), None), "System.DateModified:<2026-01-01T00:00:00");
        assert_eq!(q(None, None, Some(Bulk::Medium)), "System.Size:>=1048576 System.Size:<104857600 NOT System.ItemType:=\"Directory\"");
        assert!(q(Some(Genre::Archive), None, None).starts_with("(System.FileExtension:=\".zip\" OR "));
    }
    #[test]
    fn a_window_with_several_folders() {
        let all = |a: &[&str]| targets(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let f = |p: &str| Target::Folder(p.into());
        assert_eq!(all(&[]), (vec![Target::ThisPc], 0));
        assert_eq!(all(&["--tab=1", r"C:\a", r"C:\b"]), (vec![f(r"C:\a"), f(r"C:\b")], 1));
        assert_eq!(all(&["--tab=9", r"C:\a"]), (vec![f(r"C:\a")], 0));
        assert_eq!((standing("--at=-5,6,700,800"), standing("--at=1,2,3"), standing(r"C:\a")), (Some([-5, 6, 700, 800]), None, None));
        assert_eq!(all(&["--select", r"C:\a\b.txt"]), (vec![Target::Select(r"C:\a\b.txt".into())], 0));
    }
    #[test]
    fn groups_and_what_else_can_be_done() {
        assert_eq!((Group::Usual.by(false, By::Name), Group::Usual.by(true, By::Size)), (None, Some(By::Size)));
        assert_eq!((Group::Off.by(true, By::Name), Group::Same.by(false, By::Kind), Group::By(By::Date).by(false, By::Name)), (None, Some(By::Kind), Some(By::Date)));
        let of = |n: &[&'static str]| extra(n.iter().copied());
        assert_eq!((of(&["a.JPG", "b.png"]), of(&["a.zip"]), of(&["a.zip", "b.png"]), of(&["zip"]), of(&[])), (Some(Extra::Pictures), Some(Extra::Archive), None, None, None));
        // Written by an older one of ours.
        assert!(serde_json::from_str::<Prefs>("{\"looks\":[]}").unwrap().groups == Looks::default());
    }
    #[test]
    fn tabs_fit_in_their_row() {
        assert_eq!((tab_width(1, 1034.0), tab_width(3, 1034.0)), (200.0, 200.0));
        for n in 1..20 {
            assert!((tab_width(n, 494.0) + TAB_GAP) * n as f32 + 34.0 <= 494.01, "{n}");
        }
    }
    #[test]
    fn favourites_are_added_and_moved() {
        let mut l: Vec<String> = Prefs::default().places();
        put(&mut l, r"D:\new", 1);
        assert_eq!((l.len(), l[1].as_str(), l[2].as_str()), (7, r"D:\new", KNOWN[1]));
        put(&mut l, r"d:\NEW", 3);
        assert_eq!((l.len(), l[2].as_str(), l[3].as_str()), (7, r"d:\NEW", KNOWN[2]));
        put(&mut l, r"d:\new", 0);
        assert_eq!((l.len(), l[0].as_str()), (7, r"d:\new"));
        put(&mut l, r"d:\new", 99);
        assert_eq!(l[6], r"d:\new");
    }
    #[test]
    fn a_search_by_name() {
        assert_eq!(by_name("two  words").as_deref(), Some(r#"System.FileName:~~"two" System.FileName:~~"words""#));
        assert_eq!(by_name("*.pdf").as_deref(), Some(r#"System.FileName:~"*.pdf""#));
        for w in ["size:>10mb", "\"a b\"", "this OR that"] {
            assert_eq!(by_name(w), None);
        }
    }
    #[test]
    fn a_typed_path() {
        let is = |t, p: &str| assert_eq!(typed(t), Target::Folder(p.into()));
        is(" \"C:\\Program Files\" ", r"C:\Program Files");
        is("d:", r"d:\");
        is("C:/Users/ada", r"C:\Users\ada");
        is(r"\\server\share", r"\\server\share");
        assert_eq!(typed(" "), Target::ThisPc);
        assert!(typed(" ").home() && typed(THIS_PC).home() && !typed("d:").home());
    }
    #[test]
    fn where_to_go() {
        let t = |a: &[&str]| target(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(t(&[]), Target::ThisPc);
        assert_eq!(t(&[r"D:\A b\ż #1"]), Target::Folder(r"D:\A b\ż #1".into()));
        assert_eq!(t(&["C:\""]), Target::Folder(r"C:\".into())); // `"C:\"` after the rules of Windows
        assert_eq!(t(&["C:"]), Target::Folder(r"C:\".into()));
        assert_eq!(t(&["--select", r"C:\a\b.txt"]), Target::Select(r"C:\a\b.txt".into()));
        assert_eq!(t(&["--select"]), Target::ThisPc);
    }
    #[test]
    fn the_parts_of_the_window() {
        let p = parts(1180.0, 740.0);
        assert_eq!(p.tabs, rect(12.0, 8.0, 1034.0, 34.0));
        assert_eq!(p.tools, rect(12.0, 84.0, 1156.0, 34.0));
        assert_eq!(p.side, Some(rect(12.0, 126.0, 214.0, 602.0)));
        assert_eq!(p.card, rect(238.0, 126.0, 930.0, 576.0));
        assert_eq!(p.list, rect(246.0, 126.0, 914.0, 576.0));
        let small = parts(640.0, 420.0); // under 720 the column hides
        assert_eq!((small.side, small.card.x), (None, 12.0));
        let none = parts(0.0, 0.0);
        assert!([none.card, none.list].iter().all(|r| r.w >= 0.0 && r.h >= 0.0));
    }
    #[test]
    fn the_end_of_a_long_path_is_seen() {
        assert_eq!(first_shown(&[50.0, 50.0, 50.0], 16.0, 200.0), 0);
        assert_eq!(first_shown(&[50.0, 50.0, 50.0], 16.0, 120.0), 1);
        assert_eq!(first_shown(&[50.0, 500.0], 16.0, 120.0), 1); // the last one is always there
        assert_eq!(first_shown(&[], 16.0, 120.0), 0);
    }
    #[test]
    fn a_window_is_never_off_screen() {
        let two = [[0, 0, 1920, 1080], [1920, 0, 1920, 1080]];
        let at = |place| placed(&Prefs { place, ..Default::default() }, &two, 0);
        assert_eq!(at(None), [370, 170, 1180, 740]);
        assert_eq!(at(Some([2000, 100, 900, 600])), [2000, 100, 900, 600]);
        assert_eq!(at(Some([5000, 100, 900, 600])), [510, 240, 900, 600]); // same size, centred on `here`
        assert_eq!(at(Some([10, 10, 5000, 5000])), [0, 0, 1920, 1080]);
        // A file on disk can say anything, and there may be no screen to go by.
        assert_eq!(at(Some([i32::MAX, i32::MIN, -5, 0])), [370, 170, 1180, 740]);
        assert_eq!(at(Some([i32::MAX, i32::MAX, 900, 600])), [510, 240, 900, 600]);
        assert_eq!(placed(&Prefs::default(), &two, 9), [370, 170, 1180, 740]);
        assert_eq!(placed(&Prefs::default(), &[], 0), [0, 0, 1180, 740]);
    }
    #[test]
    fn what_the_foot_says() {
        let _turn = crate::i18n::SPEAKING.lock();
        assert_eq!((status(16, 2, None), status(1, 0, None)), ("16 items, 2 selected".into(), "1 item".into()));
        assert_eq!(status(16, 2, Some("3 MB".into())), "16 items, 2 selected (3 MB)");
        set(Tongue::It);
        assert_eq!((status(16, 2, None), status(1, 1, None)), ("16 elementi, 2 selezionati".into(), "1 elemento, 1 selezionato".into()));
        set(Tongue::En);
    }
    #[test]
    fn the_wheel_goes_through_all_looks_and_back() {
        let go = |larger| std::iter::successors(Some(if larger { Look::Content } else { Look::Icons(256) }), move |l: &Look| Some(l.step(larger)).filter(|n| n != l)).collect::<Vec<_>>();
        let (up, mut down) = (go(true), go(false));
        down.reverse();
        assert_eq!((up.len(), up[0], up[5], up[11]), (12, Look::Content, Look::Icons(48), Look::Icons(256)));
        assert_eq!(up, down);
        // A size that Windows chose.
        assert_eq!((Look::Icons(100).step(true), Look::Icons(100).step(false)), (Look::Icons(128), Look::Icons(96)));
    }
    #[test]
    fn a_new_name_is_not_taken() {
        let has = ["New.txt", "New (2).txt"];
        assert_eq!(unused("New", ".txt", |n| has.contains(&n)), "New (3).txt");
        assert_eq!(unused("New", "", |n| has.contains(&n)), "New");
    }
    #[test]
    fn where_files_can_be_made() {
        assert!(on_disk(r"C:\") && on_disk(r"\\server\share"));
        assert!(!on_disk("") && !on_disk("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}") && !on_disk("ż:"));
    }
    #[test]
    fn a_folder_keeps_its_order() {
        let mut p = Prefs::default();
        let o = Some(Order { by: By::Date, down: true });
        p.orders.set(r"C:\A", o);
        let p: Prefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!((p.orders.of(r"c:\a"), p.orders.of(r"C:\B")), (o, None));
    }
    #[test]
    fn a_folder_keeps_its_look() {
        // The way it was written before every folder had its own.
        let mut p: Prefs = serde_json::from_str(r#"{"details": true, "icon": 80, "full": true}"#).unwrap();
        assert_eq!((p.looks.of(r"C:\A"), p.full), (Look::Icons(80), true));
        p.looks.set(r"C:\A", Look::Details);
        p.looks.set(r"C:\B", Look::Icons(48));
        let mut p: Prefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!((p.looks.of(r"c:\a"), p.looks.of(r"C:\B"), p.looks.of(r"C:\C")), (Look::Details, Look::Icons(48), Look::default()));
        p.looks.set(r"C:\a", Look::default());
        assert_eq!(p.looks.0.len(), 1);
        (0..600).for_each(|n| p.looks.set(&n.to_string(), Look::List));
        assert_eq!((p.looks.0.len(), p.looks.of("599")), (500, Look::List));
    }
}
