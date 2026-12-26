//! What is worked out for looking into a file without opening it.

/// Text broken into rows of at most so many letters, where there is a gap if possible. The first row of a line comes with its number.
pub fn rows(text: &str, most: usize) -> Vec<(Option<u32>, String)> {
    const TAB: usize = 4;
    let mut all = vec![];
    for (n, line) in text.lines().enumerate() {
        let mut row: Vec<char> = vec![];
        for c in line.chars() {
            match c {
                '\t' => row.extend(std::iter::repeat_n(' ', TAB - row.len() % TAB)),
                c if c.is_control() => {}
                c => row.push(c),
            }
        }
        let mut number = Some(n as u32 + 1);
        let mut left = &row[..];
        while left.len() > most {
            // A gap in the first part would leave most of the row empty.
            let cut = left[..most].iter().rposition(|c| *c == ' ').filter(|i| *i > most / 2).map_or(most, |i| i + 1);
            all.push((number.take(), left[..cut].iter().collect()));
            left = &left[cut..];
        }
        all.push((number, left.iter().collect()));
    }
    all
}

/// The labels Windows writes before what it knows about a file say what one sees anyway.
pub fn facts(about: &str) -> Vec<String> {
    // Which of the two depends on the version of Windows.
    let end = |l: &str| [": ", " - "].iter().filter_map(|s| l.find(s).map(|i| i + s.len())).min().unwrap_or(0);
    let bare = |l: &str| l[end(l)..].trim().to_string();
    about.lines().map(bare).filter(|l| !l.is_empty()).collect()
}

/// Seconds, the way players write them.
pub fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A picture seen from closer: how much larger, and how far its middle is from the middle of the room it is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    pub by: f32,
    pub x: f32,
    pub y: f32,
}
impl Default for Zoom {
    fn default() -> Zoom {
        Zoom { by: 1.0, x: 0.0, y: 0.0 }
    }
}
impl Zoom {
    /// So much larger, while what is at this point stays there; it is measured from the middle of the room.
    pub fn to(self, by: f32, (px, py): (f32, f32)) -> Zoom {
        let k = by / self.by;
        Zoom { by, x: px + (self.x - px) * k, y: py + (self.y - py) * k }
    }
    /// Never leave the room half empty. `size`: of the picture when it is not enlarged.
    pub fn held(self, size: (f32, f32), room: (f32, f32)) -> Zoom {
        let hold = |v: f32, size: f32, room: f32| {
            let over = ((size * self.by - room) / 2.0).max(0.0);
            v.clamp(-over, over)
        };
        Zoom { x: hold(self.x, size.0, room.0), y: hold(self.y, size.1, room.1), ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_go_on_below() {
        let r = |t, n| rows(t, n).into_iter().map(|(n, s)| (n.unwrap_or(0), s)).collect::<Vec<_>>();
        let s = |all: &[(u32, &str)]| all.iter().map(|(n, s)| (*n, s.to_string())).collect::<Vec<_>>();
        assert_eq!(r("one two three\r\n\n\tx", 9), s(&[(1, "one two "), (0, "three"), (2, ""), (3, "    x")]));
        assert_eq!(r("ab\tc\u{1b}d", 9), s(&[(1, "ab  cd")]));
        // Without a gap, or with one far too early.
        assert_eq!(r("abcdefghij", 4), s(&[(1, "abcd"), (0, "efgh"), (0, "ij")]));
        assert_eq!(r("a bcdefghij", 6), s(&[(1, "a bcde"), (0, "fghij")]));
        assert_eq!(r("", 4), s(&[]));
    }
    #[test]
    fn what_is_known_about_a_file() {
        assert_eq!(facts("Tipo di elemento: File PNG\r\nDimensioni - 800 x 600\n\nDimensione: 20 KB"), ["File PNG", "800 x 600", "20 KB"]);
        assert_eq!(facts("no label"), ["no label"]);
        assert_eq!((clock(7.9), clock(62.0), clock(3723.0), clock(-1.0)), ("0:07".into(), "1:02".into(), "1:02:03".into(), "0:00".into()));
    }
    #[test]
    fn a_picture_from_closer() {
        let z = Zoom::default().to(2.0, (10.0, 0.0));
        // What was at 10 is still there: 10 from the middle of the picture became 20.
        assert_eq!((z.by, z.x, z.y), (2.0, -10.0, 0.0));
        assert_eq!(z.to(1.0, (10.0, 0.0)), Zoom::default());
        // 200 wide in a room of 160: 20 on either side. Its height fits.
        assert_eq!(Zoom { by: 2.0, x: 50.0, y: 9.0 }.held((100.0, 20.0), (160.0, 60.0)), Zoom { by: 2.0, x: 20.0, y: 0.0 });
    }
}
