//! Pictures of a list that goes to another folder, or in which a group opens or closes. A window before the list shows them. The
//! compositor could move them as well, but for a moment they would lie on the list or on a picture of it, and what lets the glass
//! through is brighter twice.
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Gdi::*;

/// A picture as Windows keeps it.
pub(crate) struct Shot {
    pub pic: HBITMAP,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}
impl Shot {
    pub fn new(w: i32, h: i32) -> Option<Shot> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let pic = unsafe { CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
        Some(Shot { pic, bits: bits as _, w, h })
    }
    pub fn px(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) }
    }
    pub fn px_mut(&mut self) -> &mut [u32] {
        unsafe {
            // Windows may still be reading it.
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize)
        }
    }
}
impl Drop for Shot {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.pic.into()) };
    }
}

/// Where the next folder is, seen from the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Way {
    /// In it.
    In,
    /// Above it.
    Out,
    #[default]
    Elsewhere,
    /// The same one, but a group in it was opened or closed: where its files begin, and by how much all below them moves.
    /// Nothing if the list had to scroll as well.
    Fold(i32, i32),
}

/// What a list has between its files.
pub(crate) fn paper(dark: bool) -> u32 {
    if dark {
        0x0019_1919
    } else {
        0xffff_ffff
    }
}
/// So much of 256 of the second one, the rest is the first.
fn mix(a: u32, b: u32, part: u32) -> u32 {
    let two = |a: u32, b: u32| (((a & 0xff_00ff) * (256 - part) + (b & 0xff_00ff) * part + 0x80_0080) >> 8) & 0xff_00ff;
    two(a, b) | two(a >> 8, b >> 8) << 8
}
/// Let these rows fade out upwards or downwards, as far as this column.
pub(crate) fn soften(bits: &mut [u32], w: usize, cols: usize, down: bool, paper: u32) {
    let high = bits.len() / w.max(1);
    for (n, row) in bits.chunks_exact_mut(w.max(1)).enumerate() {
        let n = if down { high - 1 - n } else { n };
        let part = ((2 * n + 1) * 128 / high) as u32;
        row[..cols.min(w)].iter_mut().for_each(|p| *p = mix(paper, *p, part));
    }
}

/// The files begin and end at these heights, and fade out so far at the top and at the bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Edge {
    pub head: i32,
    pub end: i32,
    pub soft: [i32; 2],
}
impl Edge {
    /// Where that is: from this row, so many, and whether downwards.
    pub fn strips(&self) -> [(i32, i32, bool); 2] {
        [(self.head, self.soft[0], false), (self.end - self.soft[1], self.soft[1], true)]
    }
    fn melt(&self, px: &mut [u32], w: usize, cols: usize, dark: bool) {
        for (y, high, down) in self.strips() {
            if let Some(rows) = px.get_mut(y.max(0) as usize * w..(y + high).max(0) as usize * w) {
                soften(rows, w, cols, down, paper(dark));
            }
        }
    }
}

/// A list as it was painted, without what fades out.
pub(crate) struct Still {
    pub shot: Shot,
    pub edge: Edge,
}
impl Still {
    fn melt(&mut self, dark: bool) {
        let w = self.shot.w as usize;
        self.edge.melt(self.shot.px_mut(), w, w, dark);
    }
}

/// What the window before the list shows.
pub(crate) struct Slide {
    pub board: Shot,
    old: Still,
    /// The new one, where it is, since when and how long it comes.
    new: Option<(Still, Way, Instant, Duration, crate::wheel::Beat)>,
    dark: bool,
    k: f32,
}
impl Slide {
    /// Stays as it is until there is a new one.
    pub fn new(old: Still, dark: bool, k: f32) -> Option<Slide> {
        let mut board = Shot::new(old.shot.w, old.shot.h)?;
        board.px_mut().copy_from_slice(old.shot.px());
        old.edge.melt(board.px_mut(), old.shot.w as usize, old.shot.w as usize, dark);
        Some(Slide { board, old, new: None, dark, k })
    }
    /// False if the two do not fit together.
    pub fn begin(&mut self, mut new: Still, way: Way, time: Duration, beat: crate::wheel::Beat) -> bool {
        if (new.shot.w, new.shot.h) != (self.board.w, self.board.h) {
            return false;
        }
        if !matches!(way, Way::Fold(..)) {
            new.melt(self.dark);
            self.old.melt(self.dark);
        }
        self.new = Some((new, way, Instant::now(), time, beat));
        true
    }
    /// The next picture. False if nothing moves.
    pub fn go_on(&mut self) -> bool {
        let Some((new, way, since, time, beat)) = &self.new else { return false };
        beat.heard();
        let left = 1.0 - (since.elapsed().as_secs_f32() / time.as_secs_f32().max(0.001)).min(1.0);
        let size = [self.board.w as usize, self.board.h as usize];
        between(self.board.px_mut(), [(self.old.shot.px(), self.old.edge), (new.shot.px(), new.edge)], size, *way, 1.0 - left * left * left, (self.k, self.dark));
        true
    }
}

/// A list between two sizes: both arrangements of its files, each on a sheet that is large enough for the other one too.
pub(crate) struct Morph {
    pub board: Shot,
    old: Shot,
    new: Shot,
    done: u32,
}
impl Morph {
    fn sheet(mut s: Still, w: i32, h: i32, dark: bool) -> Option<Shot> {
        s.melt(dark);
        let mut to = Shot::new(w, h)?;
        to.px_mut().fill(paper(dark));
        let (w, cols) = (w as usize, s.shot.w as usize);
        for (row, from) in to.px_mut().chunks_exact_mut(w).zip(s.shot.px().chunks_exact(cols)) {
            row[..cols].copy_from_slice(from);
        }
        Some(to)
    }
    /// Shows the old one until there is another. It has to be large enough for both.
    pub fn new(old: Still, (w, h): (i32, i32), dark: bool) -> Option<Morph> {
        let (w, h) = (w.max(old.shot.w), h.max(old.shot.h));
        let old = Morph::sheet(old, w, h, dark)?;
        let (mut board, mut new) = (Shot::new(w, h)?, Shot::new(w, h)?);
        board.px_mut().copy_from_slice(old.px());
        new.px_mut().copy_from_slice(old.px());
        Some(Morph { board, old, new, done: 0 })
    }
    pub fn to(&mut self, new: Still, dark: bool) {
        if new.shot.w <= self.board.w && new.shot.h <= self.board.h {
            if let Some(s) = Morph::sheet(new, self.board.w, self.board.h, dark) {
                self.new = s;
            }
        }
    }
    /// So much of the new one, from 0 to 1.
    pub fn mix(&mut self, done: f32) {
        let part = (done * 256.0).round() as u32;
        if self.done != part {
            self.done = part;
            let (old, new) = (self.old.px(), self.new.px());
            self.board.px_mut().iter_mut().zip(old.iter().zip(new)).for_each(|(p, (a, b))| *p = if a == b { *a } else { mix(*a, *b, part) });
        }
    }
}

/// The part of a list where its scroll bar is.
const BAR: f32 = 18.0;
/// Put together what is seen when so much of the way is done, from 0 to 1.
fn between(to: &mut [u32], [(old, a), (new, b)]: [(&[u32], Edge); 2], [w, h]: [usize; 2], way: Way, done: f32, (k, dark): (f32, bool)) {
    let part = (done * 256.0).round() as u32;
    let left = |far: f32| (far * k * (1.0 - done)).round() as i32;
    let (dx, dy) = match way {
        Way::In => (left(36.0), 0),
        Way::Out => (left(-36.0), 0),
        Way::Elsewhere => (0, left(28.0)),
        Way::Fold(y, by) => {
            let y = (y.max(0) as usize).min(h);
            // No further than one sees.
            let far = (by.unsigned_abs() as usize).min(h - y);
            // The scroll bar stays where it is.
            let cols = w - ((BAR * k).round() as usize).min(w);
            let edge = Edge { soft: std::array::from_fn(|n| a.soft[n] + ((b.soft[n] - a.soft[n]) as f32 * done).round() as i32), ..b };
            if far > 0 {
                // What is below the group moves up over its files, or down from them.
                let (files, below, at) = if by > 0 { (new, old, y as f32 + far as f32 * done) } else { (old, new, y as f32 + far as f32 * (1.0 - done)) };
                let at = at.round() as usize;
                for (d, row) in to.chunks_exact_mut(w).enumerate() {
                    let (from, s) = if d < y {
                        (new, d)
                    } else if d < at {
                        (files, d)
                    } else {
                        (below, y + d - at)
                    };
                    row[..cols].copy_from_slice(&from[s * w..][..cols]);
                    for x in cols..w {
                        row[x] = mix(old[d * w + x], new[d * w + x], part);
                    }
                }
                return edge.melt(to, w, cols, dark);
            }
            to.iter_mut().zip(old.iter().zip(new)).for_each(|(p, (a, b))| *p = mix(*a, *b, part));
            return edge.melt(to, w, cols, dark);
        }
    };
    // The old one is gone first, or one would read both.
    let gone = ((done / 0.75).min(1.0) * 256.0).round() as u32;
    for (d, row) in to.chunks_exact_mut(w).enumerate() {
        let from = usize::try_from(d as i32 - dy).ok().and_then(|s| new.get(s * w..(s + 1) * w));
        for (x, (p, was)) in row.iter_mut().zip(&old[d * w..]).enumerate() {
            let is = from.and_then(|r| r.get(usize::try_from(x as i32 - dx).ok()?)).copied().unwrap_or(paper(dark));
            *p = mix(mix(*was, paper(dark), gone), is, part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_pixels_are_mixed() {
        assert_eq!((mix(0x0019_1919, 0xff12_3456, 256), mix(0x0019_1919, 0xff12_3456, 0), mix(0xff00_0000, u32::MAX, 128)), (0xff12_3456, 0x0019_1919, 0xff80_8080));
    }
    /// One row for every number, with a narrow scroll bar.
    fn rows(all: [u32; 6]) -> Vec<u32> {
        all.iter().flat_map(|n| [*n; 3]).collect()
    }
    #[test]
    fn a_group_opens_and_closes_like_a_curtain() {
        // The name of the group is the first row, 7 is the next group.
        let (shut, open) = (rows([1, 7, 8, 9, 10, 11]), rows([2, 3, 4, 7, 8, 9]));
        let see = |a: &[u32], b: &[u32], by, done| {
            let mut to = vec![0; 18];
            between(&mut to, [(a, Edge::default()), (b, Edge::default())], [3, 6], Way::Fold(1, by), done, (0.05, true));
            to.iter().step_by(3).copied().collect::<Vec<_>>()
        };
        assert_eq!((see(&shut, &open, 2, 0.0), see(&shut, &open, 2, 0.5), see(&shut, &open, 2, 1.0)), (vec![2, 7, 8, 9, 10, 11], vec![2, 3, 7, 8, 9, 10], vec![2, 3, 4, 7, 8, 9]));
        assert_eq!((see(&open, &shut, -2, 0.5), see(&open, &shut, -2, 1.0)), (vec![1, 3, 7, 8, 9, 10], vec![1, 7, 8, 9, 10, 11]));
        // More than fits.
        assert_eq!(see(&shut, &open, 99, 1.0), vec![2, 3, 4, 7, 8, 9]);
    }
    #[test]
    fn a_list_changes_its_size() {
        let still = |w: i32, h: i32, n: u32| {
            let mut shot = Shot::new(w, h).unwrap();
            shot.px_mut().fill(n);
            Still { shot, edge: Edge::default() }
        };
        let mut m = Morph::new(still(2, 1, 0xff00_0000), (3, 2), true).unwrap();
        let none = paper(true);
        assert_eq!(m.board.px(), [0xff00_0000, 0xff00_0000, none, none, none, none]);
        m.to(still(3, 2, u32::MAX), true);
        m.mix(0.5);
        assert_eq!((m.board.px()[0], m.board.px()[2]), (0xff80_8080, mix(none, u32::MAX, 128)));
        m.mix(1.0);
        assert_eq!(m.board.px(), [u32::MAX; 6]);
    }
    #[test]
    fn it_ends_with_the_new_one() {
        let (a, b) = (rows([1, 2, 3, 4, 5, 6]), rows([9, 8, 7, 6, 5, 4]));
        for way in [Way::In, Way::Out, Way::Elsewhere, Way::Fold(2, 0), Way::Fold(2, 3), Way::Fold(6, -1)] {
            let mut to = vec![0; 18];
            between(&mut to, [(&a, Edge::default()), (&b, Edge::default())], [3, 6], way, 1.0, (1.0, true));
            assert!(to == b || matches!(way, Way::Fold(2, 3)), "{way:?}");
        }
    }
    #[test]
    fn the_edge_stays_where_it_is() {
        let e = Edge { head: 1, end: 6, soft: [0, 2] };
        let (a, b) = (vec![u32::MAX; 18], vec![u32::MAX; 18]);
        let mut to = vec![0; 18];
        between(&mut to, [(&a, e), (&b, e)], [3, 6], Way::Fold(1, 2), 0.4, (0.05, true));
        assert!(to[3 * 3] == u32::MAX && to[4 * 3] < u32::MAX && to[5 * 3] < to[4 * 3], "{to:x?}");
    }
}
