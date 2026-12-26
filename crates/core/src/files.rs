//! What a window for folders shows, and where.

use crate::i18n::plural;
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};

pub const ID: &str = "Smooth.Files";

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    ThisPc,
    Folder(String),
    Select(String),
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

/// The corners of the list are less round than those of its card, since it starts further in.
pub const LIST_ROUND: f32 = 7.0;

pub struct Parts {
    /// The row of commands.
    pub tools: Rect,
    pub side: Option<Rect>,
    pub card: Rect,
    pub list: Rect,
}

/// Where things are in a window of this size.
pub fn parts(w: f32, h: f32) -> Parts {
    let tools = rect(12.0, 52.0, (w - 24.0).max(0.0), 34.0);
    let top = tools.bottom() + 8.0;
    let side = (w >= 720.0).then(|| rect(12.0, top, 214.0, (h - top - 12.0).max(0.0)));
    let x = if side.is_some() { 238.0 } else { 12.0 };
    // Below the card is the line that counts.
    let card = rect(x, top, (w - x - 12.0).max(0.0), (h - top - 38.0).max(0.0));
    // Files leave it at the edge of the card, not before.
    let list = rect(card.x + 8.0, card.y, (card.w - 16.0).max(0.0), card.h);
    Parts { tools, side, card, list }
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

/// The line at the foot of the window.
pub fn status(items: u32, selected: u32) -> String {
    let all = plural(items.into(), "item", "items", ["element", "elementy", "elementów"], ["elemento", "elementi"]);
    if selected == 0 {
        return all;
    }
    let some = plural(selected.into(), "selected", "selected", ["zaznaczony", "zaznaczone", "zaznaczonych"], ["selezionato", "selezionati"]);
    format!("{all}, {some}")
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

/// What the window remembers. `place` is x, y, width, height.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub looks: Looks,
    /// Folders that somebody sorted. For the others Windows knows best: downloads go by date.
    pub orders: Looks<Option<Order>>,
    pub place: Option<[i32; 4]>,
    pub full: bool,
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
        assert_eq!(p.tools, rect(12.0, 52.0, 1156.0, 34.0));
        assert_eq!(p.side, Some(rect(12.0, 94.0, 214.0, 634.0)));
        assert_eq!(p.card, rect(238.0, 94.0, 930.0, 608.0));
        assert_eq!(p.list, rect(246.0, 94.0, 914.0, 608.0));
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
        assert_eq!((status(16, 2), status(1, 0)), ("16 items, 2 selected".into(), "1 item".into()));
        set(Tongue::It);
        assert_eq!((status(16, 2), status(1, 1)), ("16 elementi, 2 selezionati".into(), "1 elemento, 1 selezionato".into()));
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
