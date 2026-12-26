//! The frame that one draws around files. Windows paints it blue into the list and offers no other colour, so here it is taken out of
//! what was painted, and ours goes in.
use crate::marks::retouch;
use smooth_core::color::Color;
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Where it was begun, how far the list was scrolled then, and whether that corner has been seen since.
#[derive(Default)]
pub(crate) struct Band(Cell<Option<(POINT, [i32; 2])>>);

/// The rectangles a region consists of.
pub(crate) fn pieces(r: HRGN) -> Vec<RECT> {
    unsafe {
        let n = GetRegionData(r, 0, None) as usize;
        let mut b = vec![0u64; n.div_ceil(8)];
        if n == 0 || GetRegionData(r, n as u32, Some(b.as_mut_ptr() as _)) == 0 {
            return vec![];
        }
        let d = b.as_ptr() as *const RGNDATA;
        std::slice::from_raw_parts((*d).Buffer.as_ptr() as *const RECT, (*d).rdh.nCount as usize).to_vec()
    }
}
/// How far a list is scrolled, across and down. Only good for telling that it was scrolled: the units are its own.
fn scrolled(h: HWND) -> [i32; 2] {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> windows::core::BOOL {
        if crate::wins::class(h) == "ScrollBar" {
            let mut s = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, ..Default::default() };
            let _ = GetScrollInfo(h, SB_CTL, &mut s);
            (*(to.0 as *mut [i32; 2]))[(GetWindowLongW(h, GWL_STYLE) & SBS_VERT != 0) as usize] = s.nPos;
        }
        true.into()
    }
    let mut all = [0; 2];
    let _ = unsafe { EnumChildWindows(Some(h), Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all
}
/// The colours of the edge and of what is inside, of which a third is mixed in.
fn blue() -> [[i32; 3]; 2] {
    [COLOR_HIGHLIGHT, COLOR_HOTLIGHT].map(|c| {
        let [r, g, b, _] = unsafe { GetSysColor(c) }.to_le_bytes();
        [b, g, r].map(i32::from)
    })
}
fn is(p: u32, c: [i32; 3]) -> bool {
    let b = p.to_le_bytes();
    (0..3).all(|n| b[n] as i32 == c[n])
}
/// Before a third of `c` was mixed in.
fn before(p: u32, c: [i32; 3]) -> u32 {
    let b = p.to_le_bytes().map(i32::from);
    let was = |v: i32, c: i32| ((3 * v - c) / 2).clamp(0, 255) as u8;
    u32::from_le_bytes([was(b[0], c[0]), was(b[1], c[1]), was(b[2], c[2]), was(b[3], 0)])
}

impl Band {
    pub fn begin(&self, h: HWND, at: POINT) {
        self.0.set(Some((at, scrolled(h))));
    }
    pub fn end(&self) {
        self.0.set(None);
    }
    /// Take the blue one out of the parts that were painted just now. Where it is, if there is one.
    pub unsafe fn lift(&self, h: HWND, dc: HDC, at: POINT, parts: &[RECT], dark: bool) -> Option<RECT> {
        let (mut from, was) = self.0.get()?;
        let mut all = RECT::default();
        GetClientRect(h, &mut all).ok()?;
        let (w, high) = (all.right, all.bottom);
        let now = scrolled(h);
        let mut found = None;
        retouch(dc, [0, 0, w, high], |_, bits| {
            let [edge, fill] = blue();
            let px = |x: i32, y: i32| bits[(y * w + x) as usize];
            let fresh = |x: i32, y: i32| parts.iter().any(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
            // The corner it was begun at has moved with the files. A line that is the edge has its colour all along.
            if now != was {
                let (l, r) = (from.x.min(at.x).max(0), from.x.max(at.x).min(w - 1));
                let (t, b) = (from.y.min(at.y).max(0), from.y.max(at.y).min(high - 1));
                if now[1] != was[1] {
                    let row = |y: &i32| (y - at.y).abs() > 2 && (1..8).all(|n| is(px(l + (r - l) * n / 8, *y), edge));
                    from.y = (0..high).find(row).unwrap_or(if now[1] > was[1] { -9999 } else { 9999 + high });
                }
                if now[0] != was[0] {
                    let column = |x: &i32| (x - at.x).abs() > 2 && (1..8).all(|n| is(px(*x, t + (b - t) * n / 8), edge));
                    from.x = (0..w).find(column).unwrap_or(if now[0] > was[0] { -9999 } else { 9999 + w });
                }
            }
            let r = RECT { left: from.x.min(at.x), top: from.y.min(at.y), right: from.x.max(at.x) + 1, bottom: from.y.max(at.y) + 1 };
            let on_edge = |x: i32, y: i32| x == r.left || x == r.right - 1 || y == r.top || y == r.bottom - 1;
            let (mut yes, mut no) = (0, 0);
            let mut count = |x: i32, y: i32| {
                if x >= 0 && x < w && y >= 0 && y < high && fresh(x, y) {
                    *(if is(px(x, y), edge) { &mut yes } else { &mut no }) += 1;
                }
            };
            for x in r.left.max(0)..r.right.min(w) {
                count(x, r.top);
                count(x, r.bottom - 1);
            }
            for y in r.top.max(0)..r.bottom.min(high) {
                count(r.left, y);
                count(r.right - 1, y);
            }
            // The names of the columns may lie on a part of it.
            if yes < 3 * no || yes == 0 {
                return;
            }
            for p in parts {
                for y in p.top.max(r.top).max(0)..p.bottom.min(r.bottom).min(high) {
                    for x in p.left.max(r.left).max(0)..p.right.min(r.right).min(w) {
                        let p = &mut bits[(y * w + x) as usize];
                        *p = if !on_edge(x, y) {
                            before(*p, fill)
                        } else if dark {
                            0x0019_1919
                        } else {
                            0xffff_ffff
                        };
                    }
                }
            }
            found = Some(r);
        });
        if found.is_some() {
            self.0.set(Some((from, now)));
        }
        found
    }
}
/// Ours, on top of all but the names of the columns, which end at `head`.
pub(crate) unsafe fn frame(dc: HDC, h: HWND, r: RECT, head: i32, c: Color, dark: bool) {
    let mut all = RECT::default();
    let _ = GetClientRect(h, &mut all);
    let (x, y, right, bottom) = (r.left.max(0), r.top.max(head), r.right.min(all.right), r.bottom.min(all.bottom));
    let w = right - x;
    retouch(dc, [x, y, w, bottom - y], |_, bits| {
        for (i, p) in bits.iter_mut().enumerate() {
            let (a, b) = (x + i as i32 % w, y + i as i32 / w);
            let (side, end) = (a == r.left || a == r.right - 1, b == r.top || b == r.bottom - 1);
            let a = match (side, end) {
                // Round, as far as one pixel can be.
                (true, true) => 0.0,
                (false, false) => 0.16,
                _ => 0.75,
            };
            let was = p.to_le_bytes().map(|v| v as f32);
            let new = [c.b, c.g, c.r, 1.0].map(|v| v * a * 255.0);
            // Between its files a dark list is light added to the glass.
            let keep = if dark && was[3] == 0.0 { 1.0 } else { 1.0 - a };
            *p = u32::from_le_bytes(std::array::from_fn(|n| (was[n] * keep + new[n]).round().min(255.0) as u8));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_was_mixed_in_comes_out_again() {
        let c = [204, 102, 0];
        for was in [0u32, 0x0019_1919, 0xff80_4020, 0xffff_ffff] {
            let b = was.to_le_bytes().map(i32::from);
            let mixed = |n: usize| ((2 * b[n] + c.get(n).unwrap_or(&0)) as f32 / 3.0).round() as u8;
            let back = before(u32::from_le_bytes([mixed(0), mixed(1), mixed(2), mixed(3)]), c).to_le_bytes();
            assert!((0..4).all(|n| (back[n] as i32 - b[n]).abs() <= 1), "{was:x} {back:x?}");
        }
    }
}
