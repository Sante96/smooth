//! While somebody pulls at the edge of a column, Windows paints all of the list for every step, which takes longer than a picture on a
//! fast screen lasts. Only that column looks different, though, and what is right of it lies elsewhere.
use crate::slide::{paper, Shot};

/// The list as it was painted last, without what fades out.
pub(crate) struct Kept {
    pub shot: Shot,
    /// From where to where every column goes.
    pub cols: Vec<[i32; 2]>,
    /// The rows with the names of groups, which go all the way across.
    pub lines: Vec<[i32; 2]>,
    /// What is selected: left, top, width, height.
    pub picked: Vec<[i32; 4]>,
    /// What must not have changed: sizes, and how far it is scrolled.
    pub same: Vec<i32>,
}

/// Where the column begins that has another width now, where it ended and where it ends. `None` if more than that has changed, or if
/// something comes into sight on the right, where a list this wide ended.
pub(crate) fn pulled(old: &[[i32; 2]], new: &[[i32; 2]], w: i32) -> Option<[i32; 3]> {
    let n = old.iter().zip(new).position(|(a, b)| a != b).filter(|_| old.len() == new.len())?;
    let by = new[n][1] - old[n][1];
    let along = old[n + 1..].iter().zip(&new[n + 1..]).all(|(a, b)| [a[0] + by, a[1] + by] == *b);
    let hidden = by < 0 && old.last()?[1] > w;
    (old[n][0] == new[n][0] && along && !hidden).then_some([if n == 0 { 0 } else { old[n][0] }, old[n][1], new[n][1]])
}

impl Kept {
    /// Bring what is right of this column to its new place, between these two heights.
    pub fn shift(&mut self, [_, was, is]: [i32; 3], [top, end]: [i32; 2], dark: bool) {
        let w = self.shot.w as usize;
        let (was, is) = (was.clamp(0, w as i32) as usize, is.clamp(0, w as i32) as usize);
        for (y, row) in self.shot.px_mut().chunks_exact_mut(w).enumerate().take(end.max(0) as usize).skip(top.max(0) as usize) {
            if self.lines.iter().any(|l| (l[0]..l[1]).contains(&(y as i32))) {
                continue;
            }
            let len = w - was.max(is);
            row.copy_within(was..was + len, is);
            row[is + len..].fill(paper(dark));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_column_is_pulled() {
        let old = [[0, 100], [100, 200], [200, 250]];
        assert_eq!(pulled(&old, &[[0, 100], [100, 230], [230, 280]], 400), Some([100, 200, 230]));
        assert_eq!(pulled(&old, &[[0, 90], [90, 190], [190, 240]], 400), Some([0, 100, 90]));
        // Nothing, or another order, or a list that is scrolled across.
        assert_eq!((pulled(&old, &old, 400), pulled(&old, &[[0, 100], [100, 150], [150, 250]], 400), pulled(&old, &old.map(|c| c.map(|x| x - 9)), 400)), (None, None, None));
        // It ended out of sight.
        assert_eq!((pulled(&old, &[[0, 90], [90, 190], [190, 240]], 220), pulled(&old, &[[0, 110], [110, 210], [210, 260]], 220)), (None, Some([0, 100, 110])));
    }
    #[test]
    fn what_is_right_of_it_moves() {
        let see = |by: [i32; 3]| {
            let mut k = Kept { shot: Shot::new(6, 3).unwrap(), cols: vec![], lines: vec![[1, 2]], picked: vec![], same: vec![] };
            k.shot.px_mut().copy_from_slice(&[1, 2, 3, 4, 5, 6].repeat(3));
            k.shift(by, [0, 3], false);
            let p = k.shot.px();
            assert!(p[6..12] == [1, 2, 3, 4, 5, 6] && p[..6] == p[12..]);
            p[..6].to_vec()
        };
        let no = u32::MAX;
        assert_eq!((see([0, 2, 4]), see([0, 4, 2]), see([0, 2, 9])), (vec![1, 2, 3, 4, 3, 4], vec![1, 2, 5, 6, no, no], vec![1, 2, 3, 4, 5, 6]));
    }
}
