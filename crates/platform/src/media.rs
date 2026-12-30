//! What is playing, from whichever app plays it.
use crate::audio::Ears;
use crate::image::{self, Pixels};
use crate::wins::Lister;
use crate::Post;
use smooth_core::{players, tasks};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_future::{AsyncStatus, IAsyncOperation};

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Debug)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// Its place among all that offer something to play, and how many these are.
    pub source: Option<usize>,
    pub sources: usize,
}
impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek)
            && (self.source, self.sources) == (o.source, o.sources)
            && (self.now() - o.now()).abs() < 1.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// Title or cover changed.
    Song,
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// Follow the one in this place.
    Source(usize),
    Players,
    Preview(u64, Button),
    /// A program started or stopped making a sound.
    Sound,
    /// Windows came, went or got another title.
    Windows,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous,
    Play,
    Pause,
    Next,
}

/// Window previews need only the transport state, even for players that are not current.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
}

struct Transport {
    key: u64,
    app: String,
    session: Session,
    token: i64,
}
impl Transport {
    fn new(key: u64, session: Session, tx: &Sender<Cmd>) -> Result<Self> {
        let app = session.SourceAppUserModelId()?.to_string();
        let tx = tx.clone();
        let token = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Cmd::Players);
            Ok(())
        }))?;
        Ok(Self { key, app, session, token })
    }

    fn state(&self) -> Result<Player> {
        let info = self.session.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        Ok(Player {
            key: self.key,
            app: self.app.clone(),
            playing,
            can_play_pause: c.IsPlayPauseToggleEnabled()? || if playing { c.IsPauseEnabled()? } else { c.IsPlayEnabled()? },
            can_prev: c.IsPreviousEnabled()?,
            can_next: c.IsNextEnabled()?,
        })
    }

    fn press(&self, button: Button) -> Result<()> {
        let s = &self.session;
        let info = s.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        match button {
            Button::Previous if c.IsPreviousEnabled()? => {
                s.TrySkipPreviousAsync()?;
            }
            Button::Next if c.IsNextEnabled()? => {
                s.TrySkipNextAsync()?;
            }
            Button::Pause if playing && c.IsPauseEnabled()? => {
                s.TryPauseAsync()?;
            }
            Button::Play if !playing && c.IsPlayEnabled()? => {
                s.TryPlayAsync()?;
            }
            Button::Play | Button::Pause if playing == (button == Button::Pause) && c.IsPlayPauseToggleEnabled()? => {
                s.TryTogglePlayPauseAsync()?;
            }
            _ => {}
        }
        Ok(())
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.token);
    }
}

/// `APPCOMMAND_MEDIA_…`, what the keys of a keyboard send.
const NEXT_KEY: isize = 11;
const PREV_KEY: isize = 12;
const PLAY_KEY: isize = 14;
/// They are silent for a moment between two songs. Only what lasts longer is a pause.
const BREATH: Duration = Duration::from_millis(400);

/// A player that does not tell Windows what it plays: a known program that made a sound, and its window.
#[derive(Clone)]
struct Untold {
    hwnd: isize,
    app: String,
    exe: String,
    title: String,
    playing: bool,
    /// From the file: who plays it, and its picture.
    about: (String, Option<Arc<Pixels>>),
    /// When this title was first seen. Where in it they are, they do not say.
    at: Instant,
}
impl Untold {
    /// Not a number a session could have.
    fn key(&self) -> u64 {
        self.hwnd as u64 | 1 << 63
    }
    /// The same as the key of a keyboard would do, but only for this program.
    fn press(&self, key: isize) {
        unsafe {
            let _ = PostMessageW(Some(crate::util::hwnd(self.hwnd)), WM_APPCOMMAND, WPARAM(self.hwnd as usize), LPARAM(key << 16));
        }
    }
    fn player(&self) -> Player {
        Player { key: self.key(), app: self.app.clone(), playing: self.playing, can_play_pause: true, can_prev: true, can_next: true }
    }
    /// `sources`: how many there are with this one, which is the last of them.
    fn track(&self, sources: usize) -> Track {
        Track {
            app: self.app.clone(),
            title: self.title.clone(),
            artist: if self.about.0.is_empty() { players::name(&self.exe).unwrap_or_default().into() } else { self.about.0.clone() },
            cover: self.about.1.clone(),
            playing: self.playing,
            position: 0.0,
            duration: 0.0,
            at: self.at,
            can_next: true,
            can_prev: true,
            can_seek: false,
            source: sources.checked_sub(1),
            sources,
        }
    }
}
/// The artist and the picture of what a player shows as `title`, from the file it was started with, or one beside that.
/// shortcut: a file opened later in a player that already runs is not found, then it shows the icon of the player.
fn about(window: isize, title: &str) -> (String, Option<Arc<Pixels>>) {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(crate::util::hwnd(window), Some(&mut pid)) };
    let given: Vec<PathBuf> = crate::util::arguments(pid).into_iter().map(PathBuf::from).filter(|p| p.is_absolute()).take(50).collect();
    let name = |p: &Path| p.to_string_lossy().into_owned();
    // What a player goes on to is most often in the same folder.
    let dir = given.first().map(|p| if p.is_dir() { p.clone() } else { p.parent().unwrap_or(p).to_path_buf() });
    let beside = dir.iter().flat_map(std::fs::read_dir).flatten().flatten().map(|f| f.path()).filter(|p| players::same(title, &name(p), "")).take(1);
    for p in given.iter().cloned().chain(beside).filter(|p| players::is_media(&name(p)) && p.is_file()) {
        let (inside, artist, pic) = crate::apps::about(&name(&p));
        if players::same(title, &name(&p), &inside) {
            let near = || ["cover", "folder", "front"].iter().flat_map(|n| ["jpg", "png"].map(|e| p.with_file_name(format!("{n}.{e}")))).find_map(|f| image::load(&name(&f), 400).ok());
            return (artist, pic.or_else(near).map(Arc::new));
        }
    }
    Default::default()
}
/// Look at them again. `loud`: the programs that make a sound now; `told`: who tells Windows by itself. The one that
/// started last comes first, and one that stopped stays as long as something is open in it.
fn untold(was: &[Untold], loud: &[String], told: &[String], list: &Lister) -> Vec<Untold> {
    let loud: Vec<_> = loud.iter().filter(|e| players::name(e).is_some()).collect();
    if loud.is_empty() && was.is_empty() {
        return vec![];
    }
    let mut out: Vec<Untold> = vec![];
    for (w, _) in list.list(false) {
        let playing = loud.contains(&&w.exe);
        let mine = |t: &String| tasks::media_owner(t, [("it", w.aumid.as_str(), w.exe.as_str())].into_iter()).is_some();
        if !(playing || was.iter().any(|q| q.hwnd == w.hwnd)) || out.iter().any(|q| q.exe == w.exe) || told.iter().any(mine) {
            continue;
        }
        // From one song to the next it may have no title for a moment.
        let old = || was.iter().find(|q| playing && q.hwnd == w.hwnd).map(|q| q.title.clone());
        let Some(title) = players::playing(&w.exe, &w.title).or_else(old) else { continue };
        let same = was.iter().find(|q| q.hwnd == w.hwnd && q.title == title);
        let (at, about) = same.map_or_else(|| (Instant::now(), about(w.hwnd, &title)), |q| (q.at, q.about.clone()));
        out.push(Untold { at, about, hwnd: w.hwnd, app: if w.aumid.is_empty() { w.exe.clone() } else { w.aumid }, exe: w.exe, title, playing });
    }
    let place = |q: &Untold| was.iter().position(|o| o.hwnd == q.hwnd && (o.playing || !q.playing)).map_or(0, |i| i + 1);
    out.sort_by_key(|q| (!q.playing, place(q)));
    out
}

/// What Windows announced since the last look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct News {
    sessions: bool,
    players: bool,
    song: bool,
    sound: bool,
    windows: bool,
}
/// Players announce every change several times over, and Windows does it on threads of its own that are still busy with the session
/// when the first word arrives. So let it finish before asking the same session about it.
const SETTLE: Duration = Duration::from_millis(40);

/// All the news of a moment, up to the first thing the user wants, which does not wait.
fn gather(first: Cmd, rx: &Receiver<Cmd>) -> (News, Option<Cmd>) {
    let (mut news, mut next, until) = (News::default(), first, Instant::now() + SETTLE);
    loop {
        match next {
            Cmd::Sessions => news.sessions = true,
            Cmd::Players => news.players = true,
            Cmd::Song => news.song = true,
            Cmd::Sound => news.sound = true,
            Cmd::Windows => news.windows = true,
            Cmd::Changed => {}
            wish => return (news, Some(wish)),
        }
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(c) => next = c,
            Err(_) => return (news, None),
        }
    }
}

/// The answer of a player or of Windows. One that hangs must not keep this thread for ever.
fn answer<T: RuntimeType + 'static>(asked: Result<IAsyncOperation<T>>) -> Result<T> {
    let (asked, until) = (asked?, Instant::now() + Duration::from_secs(3));
    while asked.Status()? == AsyncStatus::Started {
        if Instant::now() > until {
            let _ = asked.Cancel();
            return Err(Error::from_hresult(windows::Win32::Foundation::E_ABORT));
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    asked.GetResults()
}
/// Windows refuses while players come and go. Without another try there would be no music until the next start.
fn manager() -> Option<Manager> {
    [0, 1, 2, 5, 15, 60, 300].into_iter().find_map(|wait| {
        std::thread::sleep(Duration::from_secs(wait));
        answer(Manager::RequestAsync()).ok()
    })
}

const TICKS: f64 = 1e7;

fn cover(r: &IRandomAccessStreamReference) -> Option<Pixels> {
    let s = answer(r.OpenReadAsync()).ok()?;
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    // Some players do not know the size beforehand, or hand it over in pieces.
    let mut b = vec![];
    loop {
        let (at, n) = (b.len(), answer::<u32>(rd.LoadAsync(1 << 16).and_then(|a| a.cast())).ok()? as usize);
        if n == 0 {
            return image::decode(&b, 400).ok();
        }
        if at + n > 20_000_000 {
            return None;
        }
        b.resize(at + n, 0);
        rd.ReadBytes(&mut b[at..]).ok()?;
    }
}

static QUIET: Mutex<Vec<String>> = Mutex::new(vec![]);
/// These players only come up when no other one plays. `Cmd::Sessions` makes it count at once.
pub fn quiet(players: &[String]) {
    *QUIET.lock().unwrap() = players.to_vec();
}
/// Whose music to follow. Windows says who is `current`; if that is a quiet one, whoever plays comes first, or the one `before`.
fn follow<'a>(current: &'a str, before: &'a str, players: &'a [Player], quiet: &[String]) -> &'a str {
    let loud = |p: &&Player| !quiet.contains(&p.app);
    if !quiet.iter().any(|q| q == current) {
        return current;
    }
    let plays = players.iter().filter(loud).find(|p| p.playing);
    plays.or_else(|| players.iter().filter(loud).find(|p| p.app == before)).map_or(current, |p| &p.app)
}

struct Watch {
    session: Session,
    tokens: [i64; 3],
}
impl Watch {
    fn new(session: Session, tx: &Sender<Cmd>) -> Result<Watch> {
        let send = |c: Cmd| {
            let tx = tx.clone();
            move || {
                let _ = tx.send(c);
                Ok(())
            }
        };
        let (a, b, c) = (send(Cmd::Song), send(Cmd::Changed), send(Cmd::Changed));
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?,
        ];
        Ok(Watch { session, tokens })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn name(s: &Session) -> String {
    s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default()
}
/// The place of a player among all of them. Windows may hand out another object for the same one; then its name tells, if it is
/// the only one of that name. A browser can have several.
fn place<T: PartialEq>(all: &[T], one: &T, app: &str, name: impl Fn(&T) -> String) -> Option<usize> {
    all.iter().position(|x| x == one).or_else(|| {
        let mut same = (0..all.len()).filter(|i| name(&all[*i]) == app);
        same.next().filter(|_| same.next().is_none())
    })
}

fn read(s: &Session, song: &(String, String, Option<Arc<Pixels>>), all: &[Session], sources: usize) -> Result<Track> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let t = s.GetTimelineProperties()?;
    let playing = i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let end = t.EndTime()?.Duration as f64 / TICKS - t.StartTime()?.Duration as f64 / TICKS;
    // The position is as old as its timestamp says.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let age = if playing && stamp > 1e9 { (now - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    Ok(Track {
        app: name(s),
        title: song.0.clone(),
        artist: song.1.clone(),
        cover: song.2.clone(),
        playing,
        position: (t.Position()?.Duration as f64 / TICKS + age).max(0.0),
        duration: end.max(0.0),
        at: Instant::now(),
        can_next: c.IsNextEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_seek: c.IsPlaybackPositionEnabled()? && end > 0.0,
        source: place(all, s, &name(s), name),
        sources,
    })
}

pub fn start(post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("media", move || {
        let Some(m) = manager() else { return };
        let send = own.clone();
        let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let send = own.clone();
        let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let mut watch: Option<Watch> = None;
        let mut picked: Option<(Session, String)> = None;
        let mut song = (String::new(), String::new(), None);
        // Has a missing cover been asked for a second time?
        let mut again = false;
        let mut last: Option<Track> = None;
        let (mut news, mut wish) = (News { sessions: true, ..Default::default() }, None);
        let mut transports = Vec::new();
        let mut players = Vec::new();
        let mut sequence = 0;
        let mut all: Vec<Session> = vec![];
        let send = own.clone();
        let mut ears = Ears::new(true, move || _ = send.send(Cmd::Sound)).ok();
        let (list, mut loud, mut silent) = (Lister::default(), ears.as_mut().map(Ears::active).unwrap_or_default(), vec![]);
        // Whether one of those is shown, and which of the two sides played when that was decided.
        let (mut aside, mut sides) = (false, (None, None));
        // Paused from here: it stays, so that it can go on from here too.
        let mut stay = false;
        let (mut look, mut pause) = (true, None::<Instant>);
        loop {
            if news.sessions {
                all = m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
                // Windows also says so when only the current player changes: a session that is still there keeps its key
                // and its subscription. A stale preview click must never control a replacement session.
                let mut old = std::mem::take(&mut transports);
                transports = all
                    .iter()
                    .filter_map(|s| match old.iter().position(|t: &Transport| t.session == *s) {
                        Some(i) => Some(old.swap_remove(i)),
                        None => {
                            sequence += 1;
                            Transport::new(sequence, s.clone(), &own).ok()
                        }
                    })
                    .collect();
            }
            if look || news.sessions {
                silent = untold(&silent, &loud, &all.iter().map(name).collect::<Vec<_>>(), &list);
            }
            if let Some(Cmd::Preview(key, button)) = wish {
                if let Some(q) = silent.iter().find(|q| q.key() == key) {
                    match button {
                        Button::Previous => q.press(PREV_KEY),
                        Button::Next => q.press(NEXT_KEY),
                        Button::Play | Button::Pause if q.playing == (button == Button::Pause) => q.press(PLAY_KEY),
                        _ => {}
                    }
                }
                if let Some(p) = transports.iter().find(|p| p.key == key) {
                    let _ = p.press(button);
                }
            }
            if look || news.sessions || news.players {
                let next: Vec<_> = transports.iter().filter_map(|p| p.state().ok()).chain(silent.iter().map(Untold::player)).collect();
                if players != next {
                    players = next;
                    post_players(players.clone());
                }
            }
            let other = match wish {
                Some(Cmd::Source(i)) => all.get(i).map(|s| (s.clone(), name(s))),
                _ => None,
            };
            let turn = other.is_some();
            // They come after all the others.
            let sources = all.len() + !silent.is_empty() as usize;
            let chose = matches!(wish, Some(Cmd::Source(i)) if i < sources);
            if chose {
                aside = !turn;
            }
            picked = other.or(picked);
            let quiet = QUIET.lock().unwrap().clone();
            if news.sessions || turn || watch.is_none() || news.players && !quiet.is_empty() {
                let of = |app: &str| all.iter().find(|s| name(s) == app).cloned();
                let before = watch.as_ref().map(|w| name(&w.session)).unwrap_or_default();
                let chosen = picked.as_ref().and_then(|(s, app)| Some(all[place(&all, s, app, name)?].clone())).or_else(|| {
                    let current = m.GetCurrentSession().ok()?;
                    let id = name(&current);
                    let app = follow(&id, &before, &players, &quiet);
                    if app == id {
                        Some(current)
                    } else {
                        of(app)
                    }
                });
                // Without news of sessions they are the ones they were, whatever object Windows hands out for them.
                let same = matches!((&watch, &chosen), (Some(w), Some(c)) if w.session == *c || !news.sessions && !turn && name(c) == before);
                if !same {
                    watch = chosen.and_then(|c| Watch::new(c, &own).ok());
                    news.song = true;
                }
            }
            let key = match wish {
                Some(Cmd::Toggle) => Some(PLAY_KEY),
                Some(Cmd::Next) => Some(NEXT_KEY),
                Some(Cmd::Prev) => Some(PREV_KEY),
                _ => None,
            };
            if let (true, Some(q), Some(key)) = (aside, silent.first(), key) {
                q.press(key);
                stay = key == PLAY_KEY && q.playing;
            }
            if let Some(w) = &watch {
                let s = &w.session;
                let _ = match wish {
                    _ if aside => Ok(()),
                    Some(Cmd::Toggle) => s.TryTogglePlayPauseAsync().map(|_| ()),
                    Some(Cmd::Next) => s.TrySkipNextAsync().map(|_| ()),
                    Some(Cmd::Prev) => s.TrySkipPreviousAsync().map(|_| ()),
                    Some(Cmd::Seek(t)) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                    _ => Ok(()),
                };
                if !(news.song || again || song.0.is_empty()) && song.2.is_none() {
                    (news.song, again) = (true, true);
                }
                if news.song {
                    if let Ok(p) = answer(s.TryGetMediaPropertiesAsync()) {
                        let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
                        let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
                        let new = p.Thumbnail().ok().and_then(|t| cover(&t));
                        // Keep the same picture object when nothing changed, so nothing is redrawn.
                        let keep = song.0 == title && song.1 == artist && song.2.as_deref() == new.as_ref();
                        if !keep {
                            again &= song.0 == title && song.1 == artist;
                            song = (title, artist, new.map(Arc::new));
                        }
                    }
                }
            } else {
                song = Default::default();
            }
            let now = watch.as_ref().and_then(|w| read(&w.session, &song, &all, sources).ok()).filter(|t| !t.title.is_empty());
            let play = (silent.first().map(|q| q.playing), now.as_ref().map(|t| t.playing));
            if play != sides && !chose && !(std::mem::take(&mut stay) && play.0.is_some()) {
                aside = players::prefer(play.0, play.1, aside);
            }
            sides = play;
            let now = if aside { silent.first().map(|q| q.track(sources)) } else { now };
            if now != last {
                last = now.clone();
                post(now);
            }
            let next = match pause {
                Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            (news, wish) = match next {
                Ok(c) => gather(c, &rx),
                Err(RecvTimeoutError::Timeout) => (News { sound: true, ..Default::default() }, None),
                Err(_) => break,
            };
            look = news.sound || news.windows;
            if news.sound {
                let mut now = ears.as_mut().map(Ears::active).unwrap_or_default();
                let stopped: Vec<_> = silent.iter().filter(|q| q.playing && !now.contains(&q.exe)).map(|q| q.exe.clone()).collect();
                if stopped.is_empty() || pause.is_some_and(|t| t <= Instant::now()) {
                    pause = None;
                } else {
                    pause.get_or_insert(Instant::now() + BREATH);
                    now.extend(stopped);
                }
                loud = now;
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_quiet_player_leaves_the_place_to_another() {
        let player = |app: &str, playing| Player { key: 0, app: app.into(), playing, can_play_pause: true, can_prev: true, can_next: true };
        let quiet = ["video".to_string()];
        let both = [player("video", true), player("songs", true)];
        assert_eq!(follow("video", "", &both, &[]), "video");
        assert_eq!(follow("video", "", &both, &quiet), "songs");
        assert_eq!(follow("songs", "", &both, &quiet), "songs");
        // Paused, it stays until something else plays.
        let paused = [player("video", true), player("songs", false), player("radio", false)];
        assert_eq!(follow("video", "songs", &paused, &quiet), "songs");
        assert_eq!(follow("video", "", &paused, &quiet), "video");
    }
    #[test]
    fn a_player_is_found_by_its_name_only_if_that_is_its_own() {
        let name = |s: &(i32, &str)| s.1.to_string();
        let all = [(1, "browser"), (2, "browser"), (3, "songs")];
        assert_eq!(place(&all, &(2, "browser"), "browser", name), Some(1));
        assert_eq!(place(&all, &(7, "songs"), "songs", name), Some(2));
        assert_eq!(place(&all, &(7, "browser"), "browser", name), None);
        assert_eq!(place(&all, &(7, "radio"), "radio", name), None);
    }
    #[test]
    fn news_come_together_and_wishes_at_once() {
        let (tx, rx) = channel();
        [Cmd::Players, Cmd::Changed, Cmd::Song, Cmd::Changed].iter().for_each(|c| tx.send(*c).unwrap());
        assert_eq!(gather(Cmd::Changed, &rx), (News { players: true, song: true, ..Default::default() }, None));
        [Cmd::Toggle, Cmd::Changed].iter().for_each(|c| tx.send(*c).unwrap());
        assert_eq!(gather(Cmd::Sessions, &rx), (News { sessions: true, ..Default::default() }, Some(Cmd::Toggle)));
        assert_eq!(rx.try_recv(), Ok(Cmd::Changed), "what came later is still there");
    }
}
