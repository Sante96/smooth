//! Files on their way: how far they are, and what has to be decided about them.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::{Align, TextStyle};
use smooth_core::carry::{Answer, Pace};
use smooth_core::color::Color;
use smooth_core::date::{clock, minutes, span, Date};
use smooth_core::i18n::{plural, tr};
use smooth_core::{rect, Rect};
use smooth_platform::boxes::Say;
use smooth_platform::carry::{Kind as Task, Question, Side, Stage};
use smooth_platform::util::to_local;

pub const W: f32 = 460.0;
const PAD: f32 = 20.0;
const HEAD: f32 = 40.0;
const FOOT: f32 = 36.0;
const GAP: f32 = 16.0;
const WAY: f32 = 60.0;
const ROW: f32 = 38.0;
const TALL: f32 = 48.0;
const SIDES: f32 = 112.0;
const CHOICE: f32 = 42.0;
/// Text that Windows wrote gets this much room.
pub const TEXT: f32 = W - 2.0 * PAD;
pub const TITLE: f32 = TEXT - HEAD - 12.0 - 38.0;
/// Whether these buttons are too long for one row. `measure` tells how wide a name is.
pub fn stacked(buttons: &[String], measure: impl Fn(&str) -> f32) -> bool {
    buttons.iter().map(|b| (measure(b) + 32.0).max(96.0) + 8.0).sum::<f32>() > TEXT + 8.0
}

fn items(n: u64) -> String {
    plural(n, "item", "items", ["element", "elementy", "elementów"], ["elemento", "elementi"])
}
/// Whether bytes go somewhere, so that there is a speed.
fn flows(l: &Load) -> bool {
    matches!(l.kind, Task::Copy | Task::Move | Task::Theirs)
}
fn rows(n: usize, shown: usize, each: f32) -> f32 {
    shown as f32 * each + if n > shown { 24.0 } else { 0.0 }
}
fn high(l: &Load) -> f32 {
    let inside = match &l.seen.stage {
        Stage::Asking(Question::Clash(_, _, more)) => SIDES + if *more > 0 { 12.0 + 36.0 } else { 0.0 } + GAP + FOOT,
        Stage::Asking(Question::Bin(n, s) | Question::Erase(n, s)) => rows(*n, s.len(), ROW) + GAP + FOOT,
        Stage::Asking(Question::Over(_)) => SIDES + GAP + FOOT,
        Stage::Asking(Question::Failed(n, s)) => rows(*n, s.len(), TALL) + GAP + FOOT,
        Stage::Asking(Question::Empty(..)) => FOOT,
        Stage::Asking(Question::Box(s)) => {
            let (title, text, stacked) = l.tall;
            let foot = if stacked { s.buttons.len() as f32 * CHOICE } else { FOOT };
            return 2.0 * PAD + title.max(HEAD) + 10.0 + text + if s.check.is_some() { 46.0 } else { 0.0 } + GAP + foot;
        }
        _ if flows(l) => 34.0 + 8.0 + WAY + 10.0 + 18.0,
        _ => 6.0 + 10.0 + 18.0,
    };
    2.0 * PAD + HEAD + GAP + inside
}
pub fn size(st: &State) -> (f32, f32) {
    (W, st.jobs.iter().map(high).sum())
}

/// What this one does, in words.
pub fn title(l: &Load) -> String {
    let what = if l.count == 1 { l.first.clone() } else { items(l.count as u64) };
    let one = |s: &'static str| tr(s).replace("{}", &what);
    match &l.seen.stage {
        Stage::Asking(q) => match q {
            Question::Bin(..) => one("Move {} to the bin?"),
            Question::Erase(..) => one("Delete {} for ever?"),
            Question::Empty(..) => tr("Empty the bin?").into(),
            Question::Clash(..) | Question::Over(_) => tr("A file with this name is there already").into(),
            Question::Box(s) => s.title.clone(),
            Question::Failed(n, _) => tr("This did not work for {}").replace("{}", &items(*n as u64)),
        },
        _ => match l.kind {
            Task::Copy => one("Copying {}"),
            Task::Move => one("Moving {}"),
            Task::Bin => one("Moving {} to the bin"),
            Task::Erase => one("Deleting {}"),
            Task::Empty => tr("Emptying the bin").into(),
            Task::Box => String::new(),
            Task::Theirs => l.first.clone(),
        },
    }
}
pub fn sub(l: &Load) -> String {
    match &l.seen.stage {
        Stage::Asking(q) => match q {
            Question::Bin(..) => tr("They can be brought back from there").into(),
            Question::Erase(..) => tr("There is no way back").into(),
            Question::Empty(0, _) => tr("There is nothing in it").into(),
            Question::Empty(n, size) => format!("{}, {}. {}", items(*n), bytes(*size), tr("There is no way back")),
            Question::Clash(new, _, _) | Question::Over(new) => tr("{1} in {2}").replace("{1}", &new.name).replace("{2}", &folder(&l.now_in())),
            Question::Box(s) => s.text.clone(),
            Question::Failed(..) => tr("What worked is done").into(),
        },
        Stage::Over => tr("Finished").into(),
        _ if l.stopping => tr("Stopping…").into(),
        _ if l.paused => tr("Paused").into(),
        _ if l.kind == Task::Theirs => String::new(),
        _ if flows(l) => tr("From {1} to {2}").replace("{1}", &l.from).replace("{2}", &l.into),
        _ if l.from.is_empty() => String::new(),
        _ => tr("From {}").replace("{}", &l.from),
    }
}
fn folder(path: &str) -> String {
    path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path).into()
}
impl Load {
    /// The folder with the file that is in the way.
    fn now_in(&self) -> String {
        match &self.seen.stage {
            Stage::Asking(Question::Clash(_, old, _) | Question::Over(old)) => old.path.rsplit_once('\\').map_or(String::new(), |p| p.0.into()),
            _ => String::new(),
        }
    }
}
fn when(st: &State, utc: i64) -> String {
    let t = to_local(utc);
    let d = Date::of(t);
    format!("{:02}/{:02}/{}, {}", d.d, d.m, d.y, clock(minutes(t), st.look.h24))
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    for (i, l) in st.jobs.iter().enumerate() {
        let r = a.cut_top(high(l));
        if i > 0 {
            ui.p.fill(rect(r.x + PAD, r.y, r.w - 2.0 * PAD, 1.0), 0.0, ui.c.line);
        }
        one(ui, l, r.inset(PAD, PAD));
    }
}
fn one(ui: &mut Ui, l: &Load, mut a: Rect) {
    let c = ui.c;
    if let Stage::Asking(Question::Box(s)) = &l.seen.stage {
        return said(ui, l, s, a);
    }
    let asking = matches!(l.seen.stage, Stage::Asking(_));
    let mut head = a.cut_top(HEAD);
    a.cut_top(GAP);
    let (glyph, ink) = match (&l.seen.stage, l.kind) {
        (Stage::Asking(Question::Failed(..)), _) => (g::INFO, c.warn),
        (Stage::Asking(Question::Clash(..) | Question::Over(_)), _) => (g::COPY, c.accent),
        (Stage::Over, _) => (g::CHECK, c.good),
        (_, Task::Copy | Task::Theirs) => (g::COPY, c.accent),
        (_, Task::Move) => (g::FORWARD, c.accent),
        (_, Task::Bin) => (g::DELETE, c.accent),
        _ => (g::DELETE, c.bad),
    };
    let tile = head.cut_left(HEAD);
    ui.p.fill(tile, 12.0, ink.alpha(0.16));
    ui.p.icon(glyph, tile, 18.0, ink);
    head.cut_left(12.0);
    let close = head.cut_right(30.0);
    ui.icon_button(rect(close.x, head.y - 2.0, 30.0, 30.0), g::CLOSE, tr("Cancel"), Act::Jobs(l.id, JobAct::Stop)).tip = Some(tr("Cancel").into());
    if !asking && l.kind != Task::Empty && l.seen.stage != Stage::Over {
        let r = head.cut_right(32.0);
        let (glyph, name) = if l.paused { (g::PLAY, tr("Go on")) } else { (g::PAUSE, tr("Pause")) };
        ui.icon_button(rect(r.x, head.y - 2.0, 30.0, 30.0), glyph, name, Act::Jobs(l.id, JobAct::Pause));
    }
    head.cut_right(8.0);
    let under = sub(l);
    let long = title(l);
    if under.is_empty() && ui.p.measure(&long, 15.0, 600) > head.w {
        // Windows says all of it in one sentence.
        let style = TextStyle { size: 14.0, weight: 600, align: Align::Left, color: c.text, wrap: true };
        let room = if ui.p.measure(&long, 14.0, 600) > head.w { HEAD } else { 20.0 };
        ui.p.text(&long, head.center(head.w, room), style);
    } else {
        let top = if under.is_empty() { head.center(head.w, 22.0) } else { rect(head.x, head.y, head.w, 22.0) };
        ui.text(&long, top, 15.0, 600, c.text);
    }
    ui.text(&under, rect(head.x, head.y + 21.0, head.w, 18.0), 12.5, 400, c.dim);
    match &l.seen.stage {
        Stage::Asking(q) => ask(ui, l, q, a),
        _ => way(ui, l, a),
    }
}

/// What Windows would have asked in a box of its own.
fn said(ui: &mut Ui, l: &Load, s: &Say, mut a: Rect) {
    let c = ui.c;
    let act = |a| Act::Jobs(l.id, a);
    let (title, text, stacked) = l.tall;
    let mut head = a.cut_top(title.max(HEAD));
    let tile = head.cut_left(HEAD);
    let tile = rect(tile.x, tile.y, HEAD, HEAD);
    ui.p.fill(tile, 12.0, c.warn.alpha(0.16));
    ui.p.icon(g::INFO, tile, 18.0, c.warn);
    head.cut_left(12.0);
    let close = head.cut_right(30.0);
    ui.icon_button(rect(close.x, head.y - 2.0, 30.0, 30.0), g::CLOSE, tr("Cancel"), act(JobAct::Stop)).tip = Some(tr("Cancel").into());
    let wrapped = |r: Rect, t: &str, size, weight, color| ui.p.text(t, r, TextStyle { size, weight, align: Align::Left, color, wrap: true });
    wrapped(rect(head.x, tile.y + (HEAD - title).max(0.0) / 2.0, TITLE, title + 1.0), &s.title, 15.0, 600, c.text);
    a.cut_top(10.0);
    wrapped(rect(a.x, a.y, TEXT, text + 1.0), &s.text, 13.0, 400, c.dim);
    a.cut_top(text);
    if let Some((label, _)) = &s.check {
        a.cut_top(10.0);
        let r = a.cut_top(36.0);
        ui.text(label, rect(r.x + 4.0, r.y, r.w - 60.0, r.h), 13.0, 400, c.text);
        ui.toggle(r, 4.0, 10.0, l.all, label, act(JobAct::All));
    }
    a.cut_top(GAP);
    if stacked {
        for (i, b) in s.buttons.iter().enumerate() {
            let r = a.cut_top(CHOICE);
            ui.button(rect(r.x, r.y, r.w, CHOICE - 6.0), None, b, if i == s.usual { Kind::Primary } else { Kind::Normal }, act(JobAct::Press(i)));
        }
        return;
    }
    // The first one is at the right, like in all of our questions.
    let mut foot = a.cut_top(FOOT);
    for (i, b) in s.buttons.iter().enumerate() {
        choice(ui, &mut foot, b, if i == s.usual { Kind::Primary } else { Kind::Normal }, false, act(JobAct::Press(i)));
    }
}

/// How far it is.
fn way(ui: &mut Ui, l: &Load, mut a: Rect) {
    let (c, s) = (ui.c, &l.seen);
    let part = s.part.clamp(0.0, 1.0);
    let over = s.stage == Stage::Over;
    let ink = if l.paused { c.dim } else { c.accent };
    let live = !l.paused && s.stage != Stage::Looking;
    if flows(l) {
        let mut top = a.cut_top(34.0);
        ui.text(&format!("{}%", (part * 100.0).floor()), top.cut_left(110.0), 28.0, 600, c.text);
        let left = match l.pace.left(s.bytes.1.saturating_sub(s.bytes.0)) {
            Some(t) if !l.paused && s.stage == Stage::Working => tr("About {} left").replace("{}", &span(t as i64)),
            _ => String::new(),
        };
        ui.right(&left, rect(top.x, top.y + 17.0, top.w, 17.0), 12.5, 400, c.dim);
        if l.pace.now > 0.0 && !l.paused && !over && l.kind != Task::Theirs {
            ui.right(&format!("{}/s", bytes(l.pace.now as u64)), rect(top.x, top.y - 1.0, top.w, 18.0), 13.0, 600, c.text);
        }
        a.cut_top(8.0);
        let r = a.cut_top(WAY);
        ui.p.fill(r, 10.0, c.well);
        let mut line: Vec<f32> = l.pace.way.iter().map(|v| v / l.pace.top.max(1.0)).collect();
        if over || line.is_empty() {
            // To the end. And there always is a line, or all would be filled.
            line.resize(if over { Pace::PARTS } else { 1 }, line.last().copied().unwrap_or(0.0));
        }
        ui.out.ways.push(Way { id: l.id, r, radius: 10.0, part, col: ink, live, over, line });
        a.cut_top(10.0);
    } else {
        let r = a.cut_top(6.0);
        ui.p.fill(r, 3.0, c.track);
        ui.out.ways.push(Way { id: l.id, r, radius: 3.0, part, col: ink, live, over, line: vec![] });
        a.cut_top(10.0);
    }
    let mut foot = a.cut_top(18.0);
    let (of, count) = (tr("{} of {}"), s.items.1 > 1);
    let two = |a: String, b: String| of.replacen("{}", &a, 1).replacen("{}", &b, 1);
    let mut far = vec![];
    if count {
        far.push(two(s.items.0.to_string(), items(s.items.1)));
    }
    if flows(l) && s.bytes.1 > 0 && l.kind != Task::Theirs {
        far.push(two(bytes(s.bytes.0), bytes(s.bytes.1)));
    }
    let far = far.join(" · ");
    let w = ui.p.measure(&far, 12.0, 400).ceil() + 2.0;
    ui.right(&far, foot.cut_right(w), 12.0, 400, c.dim);
    foot.cut_right(12.0);
    let name = if s.stage == Stage::Looking { tr("Having a look…") } else { &s.name };
    ui.text(name, foot, 12.0, 400, c.faint);
}

/// A button as wide as its name, from the right.
fn choice(ui: &mut Ui, foot: &mut Rect, label: &str, kind: Kind, bad: bool, act: Act) {
    let w = (ui.p.measure(label, 13.0, 600) + 32.0).max(96.0);
    let r = foot.cut_right(w);
    foot.cut_right(8.0);
    if bad {
        // White on this red in both themes.
        ui.p.fill(r, 14.0, smooth_core::color::rgb(0xc42b1c));
        ui.center(label, r.inset(8.0, 0.0), 13.0, 600, Color::WHITE);
        ui.spot(r, label, 14.0, act);
    } else {
        ui.button(r, None, label, kind, act);
    }
}
fn ask(ui: &mut Ui, l: &Load, q: &Question, mut a: Rect) {
    let act = |a| Act::Jobs(l.id, a);
    let mut foot = a.cut_bottom(FOOT);
    match q {
        Question::Clash(new, old, more) => {
            a.cut_bottom(GAP);
            let mut r = a.cut_top(SIDES);
            let half = (r.w - 10.0) / 2.0;
            side(ui, tr("The new one"), new, old, r.cut_left(half));
            r.cut_left(10.0);
            side(ui, tr("The one there now"), old, new, r);
            if *more > 0 {
                let label = tr("Do this for the other {} too").replace("{}", &more.to_string());
                let r = a.cut_bottom(36.0);
                ui.text(&label, rect(r.x + 4.0, r.y, r.w - 60.0, r.h), 13.0, 400, ui.c.text);
                ui.toggle(r, 4.0, 10.0, l.all, &label, act(JobAct::All));
            }
            choice(ui, &mut foot, tr("Replace"), Kind::Primary, false, act(JobAct::Clash(Answer::Replace)));
            choice(ui, &mut foot, tr("Keep both"), Kind::Normal, false, act(JobAct::Clash(Answer::Both)));
            choice(ui, &mut foot, tr("Skip"), Kind::Normal, false, act(JobAct::Clash(Answer::Skip)));
        }
        Question::Bin(n, some) | Question::Erase(n, some) => {
            for s in some {
                file(ui, s, a.cut_top(ROW));
            }
            others(ui, *n, some.len(), a);
            let ever = matches!(q, Question::Erase(..));
            choice(ui, &mut foot, if ever { tr("Delete") } else { tr("Move to the bin") }, Kind::Primary, ever, act(JobAct::Yes));
            choice(ui, &mut foot, tr("Cancel"), Kind::Normal, false, act(JobAct::No));
        }
        Question::Over(old) => {
            side(ui, tr("The one there now"), old, old, a.cut_top(SIDES));
            choice(ui, &mut foot, tr("Keep both"), Kind::Primary, false, act(JobAct::Clash(Answer::Both)));
            choice(ui, &mut foot, tr("Replace"), Kind::Normal, false, act(JobAct::Yes));
            choice(ui, &mut foot, tr("Cancel"), Kind::Normal, false, act(JobAct::No));
        }
        Question::Empty(n, _) => {
            if *n > 0 {
                choice(ui, &mut foot, tr("Empty"), Kind::Primary, true, act(JobAct::Yes));
            }
            choice(ui, &mut foot, if *n > 0 { tr("Cancel") } else { tr("Close") }, Kind::Normal, false, act(JobAct::No));
        }
        Question::Box(_) => {}
        Question::Failed(n, some) => {
            let c = ui.c;
            for (name, why) in some {
                let r = a.cut_top(TALL);
                ui.p.fill(rect(r.x, r.y, r.w, r.h - 4.0), 10.0, c.card);
                ui.text(name, rect(r.x + 12.0, r.y + 4.0, r.w - 24.0, 18.0), 13.0, 600, c.text);
                ui.text(why, rect(r.x + 12.0, r.y + 22.0, r.w - 24.0, 17.0), 12.0, 400, c.dim);
            }
            others(ui, *n, some.len(), a);
            choice(ui, &mut foot, tr("Try again"), Kind::Primary, false, act(JobAct::Yes));
            choice(ui, &mut foot, tr("Skip"), Kind::Normal, false, act(JobAct::No));
        }
    }
}
fn others(ui: &Ui, n: usize, shown: usize, mut a: Rect) {
    if n > shown {
        ui.text(&tr("and {} more").replace("{}", &(n - shown).to_string()), a.cut_top(24.0).inset(12.0, 0.0), 12.0, 400, ui.c.dim);
    }
}
/// What a file looks like. Until that is known, just that it is a file.
fn picture(ui: &Ui, s: &Side, r: Rect) {
    match ui.st.icon(&s.path) {
        Some(b) => ui.p.image_fit(&b, r, 1.0),
        None => ui.p.icon(if s.folder { g::FOLDER } else { g::FILE }, r, r.h * 0.6, ui.c.faint),
    }
}
fn file(ui: &Ui, s: &Side, r: Rect) {
    let c = ui.c;
    let mut r = rect(r.x, r.y, r.w, r.h - 4.0);
    ui.p.fill(r, 10.0, c.card);
    r.cut_left(8.0);
    picture(ui, s, r.cut_left(24.0).center(24.0, 24.0));
    r.cut_left(10.0);
    r.cut_right(12.0);
    if !s.folder {
        let size = bytes(s.size);
        let w = ui.p.measure(&size, 12.0, 400).ceil() + 2.0;
        ui.right(&size, r.cut_right(w), 12.0, 400, c.dim);
        r.cut_right(10.0);
    }
    ui.text(&s.name, r, 13.0, 400, c.text);
}
/// One of two files with the same name, and what it has more of than the other one.
fn side(ui: &Ui, head: &str, s: &Side, other: &Side, r: Rect) {
    let c = ui.c;
    ui.p.fill(r, 12.0, c.card);
    let mut a = r.inset(12.0, 10.0);
    ui.text(head, a.cut_top(18.0), 12.5, 600, c.text);
    a.cut_top(8.0);
    let pic = a.cut_left(56.0);
    picture(ui, s, rect(pic.x, pic.y, 56.0, 56.0));
    a.cut_left(12.0);
    let line = |y: f32, text: &str, more: bool, says: &str| {
        ui.text(text, rect(a.x, a.y + y, a.w, 16.0), 12.0, if more { 600 } else { 400 }, if more { c.text } else { c.dim });
        if more {
            ui.text(says, rect(a.x, a.y + y + 14.0, a.w, 14.0), 10.5, 600, c.good);
        }
    };
    // Within two seconds is the same time: some drives count no finer.
    line(0.0, &when(ui.st, s.time), s.time > other.time + 2, tr("newer"));
    line(31.0, &bytes(s.size), s.size > other.size, tr("larger"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_question_has_its_answers() {
        use JobAct::*;
        let _queue = crate::render::queue().unwrap();
        let gfx = smooth_compose::Gfx::new().unwrap();
        let clash = [Stop, Clash(Answer::Skip), Clash(Answer::Both), Clash(Answer::Replace), All];
        for (what, all) in [
            ("clash", &clash[..]),
            ("erase", &[Stop, No, Yes]),
            ("failed", &[Stop, No, Yes]),
            ("over", &[Stop, No, Yes, Clash(Answer::Both)]),
            ("box", &[Stop, All, Press(0), Press(1)]),
            ("empty", &[Stop, No, Yes]),
            ("", &[Stop, Pause, Stop, Pause]),
        ] {
            let mut st = crate::render::demo(true, None, None);
            crate::render::loads(&mut st, what);
            let (w, h) = size(&st);
            let mut spots = vec![];
            gfx.offscreen(w as u32, h as u32, 1.0, |p| {
                let mut ui = Ui::new(p, &st, Ctx { apps: 0, monitor: 0, w, h });
                draw(&mut ui);
                spots = ui.out.spots;
            })
            .unwrap();
            assert_eq!(spots.len(), all.len(), "{what}");
            assert!(all.iter().all(|a| spots.iter().any(|s| matches!(&s.act, Act::Jobs(_, b) if a == b))), "{what}");
            for (i, s) in spots.iter().enumerate() {
                assert!(s.r.x >= PAD - 0.1 && s.r.right() <= w - PAD + 0.1 && s.r.bottom() <= h - PAD + 0.1, "{what} {}", s.label);
                assert!(spots[..i].iter().all(|o| o.r.right() <= s.r.x || s.r.right() <= o.r.x || o.r.bottom() <= s.r.y || s.r.bottom() <= o.r.y), "{what} {}", s.label);
            }
        }
    }
}
