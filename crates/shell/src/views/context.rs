//! What the right button shows: the menu of Windows in an order of ours. What is needed most stands at the top as buttons, what hardly
//! anybody needs behind one line, and what other programs added in between.
use crate::popup::{Item, Page};
use crate::ui::g;
use smooth_compose::Bitmap;
use smooth_core::i18n::tr;
use smooth_platform::menus::{Entry, Line};

/// The line with the rest behind it. Windows has no such number.
pub const MORE: usize = 0x10000;

const TOOLS: [&str; 5] = ["cut", "copy", "rename", "windows.modernshare", "delete"];
const FIRST: [&str; 10] = ["open", "opennewtab", "opennewwindow", "openas", "edit", "print", "runas", "explore", "empty", "eject"];
const VIEW: [&str; 4] = ["view", "arrange", "groupby", "refresh"];
const MAKE: [&str; 5] = ["new", "paste", "pastelink", "undo", "redo"];
const PATH: [&str; 3] = ["pintohomefile", "pintohome", "copyaspath"];
const RARE: [&str; 6] = ["sendto", "link", "windows.share", "previousversions", "pintostartscreen", "viewcustomwizard"];

fn sign(verb: &str) -> Option<char> {
    Some(match verb {
        "open" | "explore" | "opennewwindow" => g::WINDOW,
        "opennewtab" | "new" => g::ADD,
        "openas" => g::APPS,
        "edit" => g::EDIT,
        "print" => g::PRINT,
        "runas" => g::SHIELD,
        "eject" => g::EJECT,
        "cut" => g::CUT,
        "copy" => g::COPY,
        "rename" => g::RENAME,
        "windows.modernshare" => g::SHARE,
        "delete" | "empty" => g::DELETE,
        "view" => g::TILES,
        "arrange" => g::SORT,
        "groupby" => g::LIST,
        "refresh" => g::REFRESH,
        "paste" => g::PASTE,
        "pastelink" | "link" | "copyaspath" => g::LINK,
        "undo" => g::UNDO,
        "redo" => g::REDO,
        "pintohomefile" | "pintohome" | "pintostartscreen" => g::PIN,
        "sendto" => g::SEND,
        "windows.share" => g::PERSON,
        "previousversions" => g::CLOCK,
        "properties" => g::INFO,
        "viewcustomwizard" => g::EDIT,
        "display" => g::SCREEN,
        "personalize" => g::BRUSH,
        _ => return None,
    })
}
fn item(e: Entry) -> Item {
    // What is chosen has a mark, and what we know a sign of ours, whatever picture they have.
    let pic = e.pic.filter(|_| !e.on && sign(&e.verb).is_none()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
    Item {
        id: e.id as usize,
        glyph: if e.on { Some(g::CHECK) } else { sign(&e.verb) },
        pic,
        label: e.text,
        letter: e.letter,
        off: e.off,
        bad: matches!(e.verb.as_str(), "delete" | "empty" | "format"),
        main: e.main,
        sub: e.sub.is_some(),
    }
}
/// A menu as it comes: one that lies behind an entry.
pub fn plain(all: Vec<Line>) -> Page {
    Page { tools: vec![], lines: all.into_iter().map(|l| l.map(item)).collect() }
}
/// The first one, and what is behind `MORE`.
pub fn arrange(all: Vec<Line>) -> (Page, Page) {
    let mut all: Vec<Entry> = all.into_iter().flatten().collect();
    let mut take = |verbs: &[&str]| -> Vec<Entry> { verbs.iter().filter_map(|v| all.iter().position(|e| e.verb == *v).map(|i| all.remove(i))).collect() };
    let mut tools = take(&TOOLS);
    // One or two buttons alone would look lost.
    let few = if tools.len() < 3 { std::mem::take(&mut tools) } else { vec![] };
    let mut first = take(&FIRST);
    first.sort_by_key(|e| !e.main);
    let (view, make, path, mut rare, last) = (take(&VIEW), take(&MAKE), take(&PATH), take(&RARE), take(&["display", "personalize", "properties"]));
    let mut path: Vec<_> = path.into_iter().chain(few).collect();
    if rare.len() < 2 {
        path.append(&mut rare);
    }
    let more = (!rare.is_empty()).then(|| Item { id: MORE, glyph: Some(g::MORE), label: tr("More").into(), sub: true, ..Default::default() });
    let mut lines: Vec<Option<Item>> = vec![];
    let end = more.into_iter().chain(last.into_iter().map(item)).collect();
    for part in [first, view, make, all, path].into_iter().map(|p| p.into_iter().map(item).collect::<Vec<_>>()).chain([end]) {
        if !lines.is_empty() && !part.is_empty() {
            lines.push(None);
        }
        lines.extend(part.into_iter().map(Some));
    }
    let short = |mut i: Item| {
        i.pic = None;
        i
    };
    (Page { tools: tools.into_iter().map(|e| short(item(e))).collect(), lines }, plain(rare.into_iter().map(Some).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn menu(verbs: &[&str]) -> Vec<Line> {
        verbs.iter().enumerate().map(|(i, v)| (*v != "-").then(|| Entry { id: i as u32 + 1, verb: v.to_string(), text: v.to_string(), main: *v == "open", ..Default::default() })).collect()
    }
    fn names(p: &Page) -> Vec<&str> {
        p.lines.iter().map(|l| l.as_ref().map_or("-", |i| &i.label)).collect()
    }
    #[test]
    fn a_file_has_buttons_and_nothing_is_lost() {
        let all = ["winrar", "edit", "open", "-", "openas", "sendto", "-", "cut", "copy", "-", "link", "delete", "rename", "-", "properties"];
        let (p, more) = arrange(menu(&all));
        assert_eq!(p.tools.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["cut", "copy", "rename", "delete"]);
        assert_eq!(names(&p), ["open", "openas", "edit", "-", "winrar", "-", tr("More"), "properties"]);
        assert_eq!(names(&more), ["sendto", "link"]);
    }
    #[test]
    fn a_folder_has_none() {
        let (p, more) = arrange(menu(&["view", "arrange", "refresh", "-", "paste", "-", "term", "windows.share", "-", "new", "properties"]));
        assert_eq!((p.tools.len(), more.lines.len()), (0, 0));
        assert_eq!(names(&p), ["view", "arrange", "refresh", "-", "new", "paste", "-", "term", "-", "windows.share", "-", "properties"]);
    }
}
