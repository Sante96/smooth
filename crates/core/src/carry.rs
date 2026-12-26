//! What becomes of files that are copied or moved to where others have the same names, and how long it takes. Nothing here touches a file.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Is {
    Nothing,
    File,
    Folder,
    /// A link, for one. What becomes of these is for Windows to say.
    Other,
}
/// This goes into that folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub from: PathBuf,
    pub into: PathBuf,
}
impl Step {
    /// Where it will be, unless it gets another name.
    pub fn to(&self) -> PathBuf {
        self.from.file_name().map_or_else(|| self.into.clone(), |n| self.into.join(n))
    }
}
/// What was decided about two files with the same name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    Replace,
    Skip,
    Both,
}
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Nothing there has these names.
    pub free: Vec<Step>,
    /// Copies beside what they are copied from: they get other names.
    pub twins: Vec<Step>,
    /// Folders that would go into themselves.
    pub itself: Vec<Step>,
    /// There is a file with this name.
    pub clash: Vec<Step>,
    /// Folders whose contents go into folders that are there already, the innermost first. Once all is moved nothing is left in them.
    pub emptied: Vec<PathBuf>,
}

fn low(p: &Path) -> PathBuf {
    p.to_string_lossy().to_lowercase().into()
}
/// Whether this is that folder or lies in it, however it is written.
pub fn within(p: &Path, folder: &Path) -> bool {
    low(p).starts_with(low(folder))
}

/// Folders that are there already are looked into, so that only files can be in each other's way.
pub fn plan(all: &[PathBuf], into: &Path, moving: bool, is: &dyn Fn(&Path) -> Is, inside: &dyn Fn(&Path) -> Option<Vec<OsString>>) -> Plan {
    let mut p = Plan::default();
    look(all, into, moving, is, inside, &mut p);
    p
}
fn look(all: &[PathBuf], into: &Path, moving: bool, is: &dyn Fn(&Path) -> Is, inside: &dyn Fn(&Path) -> Option<Vec<OsString>>, p: &mut Plan) {
    for from in all {
        let step = Step { from: from.clone(), into: into.into() };
        if from.parent().is_some_and(|d| low(d) == low(into)) {
            if !moving {
                p.twins.push(step);
            }
            continue;
        }
        let to = step.to();
        match (is(from), is(&to)) {
            (Is::File, Is::File) => p.clash.push(step),
            (Is::Folder, _) if within(into, from) => p.itself.push(step),
            (Is::Folder, Is::Folder) if from.file_name().is_some() => {
                // One that cannot be read is not empty.
                let Some(kids) = inside(from) else {
                    p.free.push(step);
                    continue;
                };
                let kids: Vec<_> = kids.iter().map(|n| from.join(n)).collect();
                look(&kids, &to, moving, is, inside, p);
                p.emptied.push(from.clone());
            }
            _ => p.free.push(step),
        }
    }
}

/// How fast it goes, over all of the way, and how long it will take.
#[derive(Clone, Debug, Default)]
pub struct Pace {
    /// Seconds of work, and what was done by then; the last second or so.
    past: Vec<(f64, u64)>,
    clock: f64,
    /// The highest speed in every part of the way.
    pub way: Vec<f32>,
    /// The speed at the top of the picture. It follows, so that the line does not jump.
    pub top: f32,
    /// Bytes a second, now and in the long run.
    pub now: f32,
    calm: f32,
}
impl Pace {
    pub const PARTS: usize = 80;
    /// So many seconds later so much is done, which is `part` of the whole.
    pub fn step(&mut self, seconds: f64, done: u64, part: f32) {
        self.clock += seconds;
        self.past.push((self.clock, done));
        let old = self.past.iter().rposition(|p| p.0 < self.clock - 1.0).unwrap_or(0);
        self.past.drain(..old);
        let (t, was) = self.past[0];
        if self.clock - t < 0.2 {
            return;
        }
        self.now = (done.saturating_sub(was) as f64 / (self.clock - t)) as f32;
        let share = (seconds / 4.0).min(1.0) as f32;
        self.calm = if self.calm == 0.0 { self.now } else { self.calm + (self.now - self.calm) * share };
        let i = ((part.clamp(0.0, 1.0) * Self::PARTS as f32) as usize).min(Self::PARTS - 1);
        // Over parts that were passed at one go it became as fast as this.
        let known = self.way.len();
        if i >= known {
            let was = self.way.last().copied().unwrap_or(self.now);
            let all = (i + 1 - known) as f32;
            self.way.extend((1..=i + 1 - known).map(|n| was + (self.now - was) * n as f32 / all));
        } else {
            self.way[i] = self.way[i].max(self.now);
        }
        let top = self.way.iter().copied().fold(1.0, f32::max) * 1.25;
        self.top = if self.top == 0.0 { top } else { self.top + (top - self.top) * (seconds * 5.0).min(1.0) as f32 };
    }
    /// Seconds until so many bytes are done too. Not at the very beginning: the first files say little.
    pub fn left(&self, bytes: u64) -> Option<u64> {
        (self.clock > 1.5 && self.calm > 1.0).then(|| (bytes as f64 / self.calm as f64).ceil() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn disk(p: &Path) -> Is {
        let there = [r"C:\a\x.txt", r"C:\a\pics\1.png", r"C:\a\pics\2.png", r"C:\a\pics\deep\3.png", r"C:\b\X.TXT", r"C:\b\pics\1.png", r"C:\b\pics\deep\other.png", r"C:\b\odd\file"];
        let p = low(p);
        match there.iter().map(|t| low(t.as_ref())).find(|t| t.starts_with(&p)) {
            Some(t) if t == p => Is::File,
            Some(_) => Is::Folder,
            None => Is::Nothing,
        }
    }
    fn inside(p: &Path) -> Option<Vec<OsString>> {
        let all: &[&str] = match p.to_str().unwrap() {
            r"C:\a\pics" => &["1.png", "2.png", "deep"],
            r"C:\a\pics\deep" => &["3.png"],
            _ => return None,
        };
        Some(all.iter().map(OsString::from).collect())
    }
    fn paths(all: &[&str]) -> Vec<PathBuf> {
        all.iter().map(PathBuf::from).collect()
    }
    fn from(all: &[Step]) -> Vec<&str> {
        all.iter().map(|s| s.from.to_str().unwrap()).collect()
    }
    #[test]
    fn only_files_get_in_each_others_way() {
        let p = plan(&paths(&[r"C:\a\x.txt", r"C:\a\pics", r"C:\a\new.txt"]), r"C:\b".as_ref(), true, &disk, &inside);
        assert_eq!(from(&p.clash), [r"C:\a\x.txt", r"C:\a\pics\1.png"]);
        assert_eq!(from(&p.free), [r"C:\a\pics\2.png", r"C:\a\pics\deep\3.png", r"C:\a\new.txt"]);
        assert_eq!(p.free[1].into, Path::new(r"C:\b\pics\deep"));
        assert_eq!(p.emptied, paths(&[r"C:\a\pics\deep", r"C:\a\pics"]));
        let p = plan(&paths(&[r"C:\a\pics"]), r"C:\b".as_ref(), true, &disk, &|_| None);
        assert_eq!((from(&p.free), p.emptied.len()), (vec![r"C:\a\pics"], 0));
    }
    #[test]
    fn beside_itself_and_into_itself() {
        let one = paths(&[r"C:\a\x.txt"]);
        assert_eq!(from(&plan(&one, r"c:\A".as_ref(), false, &disk, &inside).twins), [r"C:\a\x.txt"]);
        assert_eq!(plan(&one, r"c:\A".as_ref(), true, &disk, &inside), Plan::default());
        // There is a folder with this name inside of it.
        let all = |p: &Path| if p.components().count() < 9 { Is::Folder } else { Is::Nothing };
        assert_eq!(from(&plan(&paths(&[r"C:\a"]), r"C:\a\b".as_ref(), false, &all, &inside).itself), [r"C:\a"]);
        assert!(within(r"C:\ab".as_ref(), r"C:\AB".as_ref()) && !within(r"C:\abc".as_ref(), r"C:\ab".as_ref()));
    }
    #[test]
    fn the_time_left_follows_the_speed() {
        let mut p = Pace::default();
        assert_eq!(p.left(100), None);
        for i in 1..=30 {
            p.step(0.1, i * 1000, i as f32 / 100.0);
        }
        assert!((p.now - 10_000.0).abs() < 1000.0, "{}", p.now);
        assert!((9..=11).contains(&p.left(100_000).unwrap()));
        assert_eq!(p.way.len(), 25);
        // It stands still.
        for _ in 0..100 {
            p.step(0.1, 30_000, 0.3);
        }
        assert!(p.now < 1.0 && p.left(100_000).unwrap() > 60);
    }
}
