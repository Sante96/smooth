//! What the wheel does to a list of Windows. On its own it jumps by three rows, however large they are; here it glides by as many pixels
//! as a page elsewhere. A list counts a hundred for every row, high or low, and stops anywhere between two of them.
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How long until about two thirds of the way are done.
const PACE: f32 = 0.07;
/// How far a row of text is, in units of the interface: Windows is told how many of them a notch is.
const ROW: f32 = 34.0;

/// Where a list is, in rows, once it has gone on from `at` by this many pixels. `high` tells how high the row is that comes next, this
/// many pixels below what was the top.
fn along(mut at: f32, by: f32, high: impl Fn(f32) -> f32) -> f32 {
    let (way, mut left, mut y) = (by.signum(), by.abs(), 0.0);
    loop {
        let part = if way > 0.0 { 1.0 - at.fract() } else { 1.0 - (1.0 - at.fract()).fract() };
        let h = high(y).max(1.0);
        if left <= part * h {
            return (at + way * left / h).max(0.0);
        }
        left -= part * h;
        y += way * part * h;
        at = (at + way * part).round();
        if at <= 0.0 && way < 0.0 {
            return 0.0;
        }
    }
}

/// Says this to a window for every picture on the screen, as long as it is kept. A timer is not in step with the screen.
pub(crate) struct Beat {
    run: Arc<AtomicBool>,
    /// Whether one waits in the queue.
    waits: Arc<AtomicBool>,
}
impl Beat {
    pub fn new(to: HWND, what: u32) -> Beat {
        let b = Beat { run: Arc::new(AtomicBool::new(true)), waits: Default::default() };
        let (to, run, waits) = (to.0 as isize, b.run.clone(), b.waits.clone());
        std::thread::spawn(move || {
            while run.load(Relaxed) {
                if unsafe { DwmFlush() }.is_err() {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if !waits.swap(true, Relaxed) && unsafe { PostMessageW(Some(HWND(to as _)), what, WPARAM(0), LPARAM(0)) }.is_err() {
                    break;
                }
            }
        });
        b
    }
    pub fn heard(&self) {
        self.waits.store(false, Relaxed);
    }
}
impl Drop for Beat {
    fn drop(&mut self) {
        self.run.store(false, Relaxed);
    }
}

struct Way {
    bar: HWND,
    /// Where it is, in rows, and how many pixels are left to go.
    at: f32,
    left: f32,
    /// What the bar counted up to when this began.
    most: i32,
    shown: f32,
    last: Instant,
    beat: Beat,
}
#[derive(Default)]
pub(crate) struct Wheel {
    way: RefCell<Option<Way>>,
}
/// Said to the list for every picture on the screen, while it glides.
pub(crate) fn step() -> u32 {
    thread_local!(static STEP: u32 = unsafe { RegisterWindowMessageW(w!("Smooth.Step")) });
    STEP.with(|s| *s)
}
/// How many pixels a turn of the wheel is, in a list that shows this many.
fn far(turn: i32, k: f32, shown: f32) -> f32 {
    let mut lines = 3u32;
    let _ = unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut lines as *mut _ as _), Default::default()) };
    let notch = if lines == u32::MAX { shown } else { (lines as f32 * ROW * k).min(shown) };
    -turn as f32 / 120.0 * notch
}
fn moves() -> bool {
    let mut b = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut b as *mut _ as _), Default::default()) };
    b.as_bool()
}

impl Wheel {
    /// The wheel was turned over a list that shows this many pixels of its rows. False if this bar has nothing to scroll.
    pub fn turn(&self, h: HWND, bar: HWND, turn: i32, k: f32, shown: impl FnOnce() -> f32) -> bool {
        let Some(s) = crate::scrollbar::numbers(bar) else { return false };
        let mut way = self.way.borrow_mut();
        if way.as_ref().is_none_or(|w| w.bar != bar || w.most != s.nMax) {
            *way = Some(Way { bar, at: (s.nPos - s.nMin) as f32 / 100.0, left: 0.0, most: s.nMax, shown: shown(), last: Instant::now(), beat: Beat::new(h, step()) });
        }
        if let Some(w) = way.as_mut() {
            let by = far(turn, k, w.shown);
            // Whoever turns back does not want the rest.
            w.left = if w.left * by < 0.0 { by } else { w.left + by };
        }
        true
    }
    /// One picture further. `high` tells how high the row is that lies this many pixels below the top, if it can be seen. True when the
    /// list has just come to rest.
    pub fn go_on(&self, high: impl Fn(f32) -> Option<f32>) -> bool {
        let Some(mut w) = self.way.take() else { return false };
        w.beat.heard();
        // Somebody else moves it, or it is another list by now.
        let Some(s) = crate::scrollbar::numbers(w.bar).filter(|s| s.nMax == w.most && !crate::scrollbar::held(w.bar)) else { return true };
        let ends = if w.left > 0.0 { s.nPos + s.nPage as i32 > s.nMax } else { s.nPos <= s.nMin };
        if ends {
            return true;
        }
        let t = w.last.elapsed().as_secs_f32().min(0.05);
        w.last = Instant::now();
        let by = if w.left.abs() < 1.0 || !moves() { w.left } else { w.left * (1.0 - (-t / PACE).exp()) };
        w.left -= by;
        let usual = 100.0 * w.shown / s.nPage.max(1) as f32;
        w.at = along(w.at, by, |y| if (0.0..w.shown).contains(&y) { high(y) } else { None }.unwrap_or(usual)).min(w.most as f32 / 100.0);
        let (bar, pos, done) = (w.bar, s.nMin + (w.at * 100.0).round() as i32, w.left == 0.0);
        if !done {
            self.way.replace(Some(w));
        }
        crate::scrollbar::lead(bar, pos);
        done
    }
    /// Leave the list where it is.
    pub fn stop(&self) {
        self.way.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rows_of_any_height_go_by_at_the_same_pace() {
        let same = |_| 50.0;
        assert_eq!((along(0.0, 25.0, same), along(1.5, 100.0, same), along(2.0, -75.0, same), along(0.5, -99.0, same)), (0.5, 3.5, 0.5, 0.0));
        // The name of a group, then files.
        let rows = |y: f32| if y < 20.0 { 20.0 } else { 100.0 };
        assert_eq!((along(0.0, 10.0, rows), along(0.0, 70.0, rows), along(0.0, 0.0, rows)), (0.5, 1.5, 0.0));
    }
}
