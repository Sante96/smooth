//! The names of columns and of groups in a list of Windows, drawn by us. What a click on them does is still up to the list.
use crate::marks::{blend, name, place, role, rule, state, strip, Ink, Mark};
use smooth_core::color::{rgb, Color};
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::IDispatch;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;

const DOWN: &str = "\u{E70D}";
const RIGHT: &str = "\u{E76C}";
const STATE_SYSTEM_COLLAPSED: u32 = 0x400;
const STATE_SYSTEM_FOCUSED: u32 = 0x4;

/// The things in this one, as many as asked for.
pub(crate) fn inside(a: &IAccessible, most: usize) -> Vec<IAccessible> {
    let n = unsafe { a.accChildCount() }.unwrap_or(0).max(0) as usize;
    let mut all = vec![VARIANT::default(); n.min(most)];
    let mut got = 0;
    if all.is_empty() || unsafe { AccessibleChildren(a, 0, &mut all, &mut got) }.is_err() {
        return vec![];
    }
    all.iter().take(got as usize).filter_map(|v| IDispatch::try_from(v).ok()?.cast().ok()).collect()
}
/// The first line of a group, and the part of it that opens and closes the group.
pub(crate) fn group(title: &IAccessible, k: f32) -> Option<(RECT, RECT)> {
    let all = place(title)?;
    let words = inside(title, 4).iter().find(|a| role(a) == ROLE_SYSTEM_TEXT).and_then(place)?;
    let px = |v: f32| (v * k).round() as i32;
    // Our letters are a little wider than those of Windows.
    let right = all.left + px(40.0) + (words.right - words.left) * 21 / 20;
    Some((all, RECT { left: all.left + px(6.0), top: all.top + px(2.0), right: right.min(all.right), bottom: all.bottom - px(2.0) }))
}

/// The part of the name of a column that is marked. It lies in the sheet behind all of them.
pub(crate) fn cell(r: RECT, k: f32) -> RECT {
    let px = |v: f32| (v * k).round() as i32;
    RECT { left: r.left + px(2.0), top: r.top + px(2.0), right: r.right - px(2.0), bottom: r.bottom - px(1.0) }
}

struct Column {
    name: String,
    number: bool,
    /// 1 from the smallest, -1 from the largest, 0 if the files are in another order.
    sort: i32,
}
fn columns(v: &IFolderView2) -> Result<Vec<Column>> {
    unsafe {
        let m: IColumnManager = v.cast()?;
        let mut keys = vec![PROPERTYKEY::default(); m.GetColumnCount(CM_ENUM_VISIBLE)? as usize];
        m.GetColumns(CM_ENUM_VISIBLE, &mut keys)?;
        // Only the first one counts, the others decide between equals.
        let mut by = [SORTCOLUMN::default()];
        let _ = v.GetSortColumns(&mut by);
        let all = keys.iter().map(|k| {
            let mut i = CM_COLUMNINFO { cbSize: size_of::<CM_COLUMNINFO>() as u32, dwMask: CM_MASK_NAME.0 as u32, ..Default::default() };
            let _ = m.GetColumnInfo(k, &mut i);
            let mut p: *mut c_void = std::ptr::null_mut();
            let _ = PSGetPropertyDescription(k, &IPropertyDescription::IID, &mut p);
            let number = !p.is_null() && IPropertyDescription::from_raw(p).GetDisplayType().is_ok_and(|t| t == PDDT_NUMBER);
            Column { name: crate::util::text(&i.wszName), number, sort: if by[0].propkey == *k { by[0].direction.0 } else { 0 } }
        });
        Ok(all.collect())
    }
}

/// Strong and dim letters, and lines.
fn inks(dark: bool) -> (Color, Color, Color) {
    if dark {
        (rgb(0xf6f6f6), rgb(0xa9a6a6), Color::WHITE.alpha(0.10))
    } else {
        (rgb(0x1b1b1b), rgb(0x6a6a6a), Color::BLACK.alpha(0.09))
    }
}
/// The names of the columns, all together.
fn head(list: &IAccessible) -> Option<IAccessible> {
    // The scroll bars may come before them.
    inside(list, 4).into_iter().find(|a| role(a) == ROLE_SYSTEM_LIST)
}
/// From where to where every column goes, in a list that begins at this place on the screen.
pub(crate) fn columns_at(list: &IAccessible, x: i32) -> Vec<[i32; 2]> {
    head(list).map_or(vec![], |h| inside(&h, usize::MAX).iter().filter_map(place).map(|r| [r.left - x, r.right - x]).collect())
}

/// Draw the names of the groups that lie in `fresh`, and say between which heights. `z` is where the list is on the screen.
pub(crate) fn groups(dc: HDC, list: &IAccessible, [z, fresh]: [&RECT; 2], (k, dark, accent): (f32, bool, Color)) -> Vec<[i32; 2]> {
    let (strong, dim, line) = inks(dark);
    let mut lines = vec![];
    let px = |v: f32| (v * k).round() as i32;
    // In pixels of the list.
    let here = |r: RECT| RECT { left: r.left - z.left, top: r.top - z.top, right: r.right - z.left, bottom: r.bottom - z.top };
    let seen = |r: &RECT| r.right > fresh.left && r.left < fresh.right && r.bottom > fresh.top && r.top < fresh.bottom;
    if inside(list, 4).iter().any(|a| role(a) == ROLE_SYSTEM_GROUPING) {
        for g in inside(list, usize::MAX).iter().filter(|a| role(a) == ROLE_SYSTEM_GROUPING) {
            if !place(g).is_some_and(|r| seen(&here(r))) {
                continue;
            }
            let Some(t) = inside(g, 1).pop().filter(|t| role(t) == ROLE_SYSTEM_GROUPING) else { continue };
            let Some((all, pill)) = group(&t, k).map(|(a, p)| (here(a), here(p))).filter(|r| seen(&r.0)) else { continue };
            let is = |s| state(&t) & s != 0;
            // Windows draws a frame around the whole line then.
            let focused = is(STATE_SYSTEM_FOCUSED);
            // Otherwise only the words: a frame that is drawn around files goes on behind the line.
            strip(dc, RECT { left: all.left, right: if focused { all.right } else { pill.right }, ..all }, dark, |ink: &Ink| {
                let (x, h) = (pill.left - all.left, all.bottom - all.top);
                ink.icon(if is(STATE_SYSTEM_COLLAPSED) { RIGHT } else { DOWN }, RECT { left: x + px(5.0), top: 0, right: x + px(21.0), bottom: h }, 10.0 * k, if focused { accent } else { dim });
                ink.text(&name(&t), RECT { left: x + px(26.0), top: 0, right: pill.right - all.left, bottom: h }, 13.0 * k, true, false, strong);
            });
            rule(dc, pill.right + px(8.0), all.right - px(18.0), (all.top + all.bottom) / 2, px(1.0).max(1), line);
            lines.push([all.top, all.bottom]);
        }
    }
    lines
}

/// Draw the names of the columns, above the files that are scrolled halfway out, and say where they end. `on` is what the pointer is on.
pub(crate) fn columns_of(dc: HDC, list: &IAccessible, view: Option<&IFolderView2>, [z, fresh]: [&RECT; 2], (k, dark, accent): (f32, bool, Color), on: Option<(RECT, Mark)>) -> i32 {
    let (strong, dim, line) = inks(dark);
    let px = |v: f32| (v * k).round() as i32;
    let here = |r: RECT| RECT { left: r.left - z.left, top: r.top - z.top, right: r.right - z.left, bottom: r.bottom - z.top };
    let Some(head) = head(list) else { return 0 };
    // The scroll bar begins below them.
    let Some(all) = place(&head).map(|r| RECT { right: z.right - z.left, ..here(r) }) else { return 0 };
    if all.bottom <= fresh.top || all.top >= fresh.bottom {
        return all.bottom;
    }
    let cols = view.and_then(|v| columns(v).ok()).unwrap_or_default();
    strip(dc, all, dark, |ink: &Ink| {
        // One sheet for all of them, from edge to edge. What the files are sorted by only stands out: a box is what lies
        // under the pointer, here as everywhere.
        let (top, h) = (px(2.0), all.bottom - all.top - px(3.0));
        let sheet = if dark { Color::WHITE.alpha(0.06) } else { Color::BLACK.alpha(0.045) };
        let names = inside(&head, usize::MAX);
        let left = names.iter().filter_map(place).map(|r| here(r).left).min().unwrap_or(0) + px(2.0);
        unsafe { blend(ink.dc, [left, top, all.right - all.left - px(2.0) - left, h], 7.0 * k, sheet, dark) };
        for (n, b) in names.iter().enumerate() {
            let Some(r) = place(b) else { continue };
            let on = on.is_some_and(|(o, m)| m == Mark::Column && o == cell(r, k));
            let (all, words) = (here(r), name(b));
            let c = cols.iter().find(|c| c.name == words);
            let (number, sort) = c.map_or((false, 0), |c| (c.number, c.sort));
            // The first one stands over the names, which have a picture before them.
            let mut r = RECT { left: all.left + px(if n == 0 { 38.0 } else { 8.0 }), top, right: all.right - px(8.0), bottom: top + h };
            if on {
                // There is a menu here.
                let end = r.right + px(4.0);
                ink.icon(DOWN, RECT { left: end - px(12.0), right: end, ..r }, 10.0 * k, dim);
                r.right = end - px(16.0);
            }
            let arrow = px(14.0) * (sort != 0) as i32;
            let room = RECT { right: r.right - if number { 0 } else { arrow }, ..r };
            // Something between it and the next one.
            let x = all.right - px(1.0);
            rule(ink.dc, x, x + px(1.0).max(1), top + (h - px(9.0)) / 2, px(9.0), line);
            if sort == 0 {
                ink.text(&words, room, 12.0 * k, false, number, if on { strong } else { dim });
                continue;
            }
            let end = r.left + ink.wide(&words, 12.0 * k, true).min(room.right - r.left);
            let x = if number { (r.right - (end - r.left) - arrow).max(r.left - arrow) } else { end + px(4.0) };
            ink.text(&words, room, 12.0 * k, true, number, strong);
            ink.text(if sort > 0 { "\u{2191}" } else { "\u{2193}" }, RECT { left: x, right: x + px(12.0), ..r }, 12.0 * k, true, false, accent);
        }
    });
    all.bottom
}
