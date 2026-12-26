//! What is playing, from whichever app plays it.
use crate::audio::Ears;
use crate::image::{self, Pixels};
use crate::wins::Lister;
use crate::Post;
use smooth_core::{players, tasks};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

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
    /// How many apps offer something to play.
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
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek, self.sources)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek, o.sources)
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
    /// Follow the next app that has something to play.
    Other,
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
struct Quiet {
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
impl Quiet {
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
fn quiet(was: &[Quiet], loud: &[String], told: &[String], list: &Lister) -> Vec<Quiet> {
    let loud: Vec<_> = loud.iter().filter(|e| players::name(e).is_some()).collect();
    if loud.is_empty() && was.is_empty() {
        return vec![];
    }
    let mut out: Vec<Quiet> = vec![];
    for w in list.list() {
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
        out.push(Quiet { at, about, hwnd: w.hwnd, app: if w.aumid.is_empty() { w.exe.clone() } else { w.aumid }, exe: w.exe, title, playing });
    }
    let place = |q: &Quiet| was.iter().position(|o| o.hwnd == q.hwnd && (o.playing || !q.playing)).map_or(0, |i| i + 1);
    out.sort_by_key(|q| (!q.playing, place(q)));
    out
}

const TICKS: f64 = 1e7;

fn cover(r: &IRandomAccessStreamReference) -> Option<Pixels> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    rd.LoadAsync(n as u32).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    image::decode(&b, 400).ok()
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

fn read(s: &Session, song: &(String, String, Option<Arc<Pixels>>), sources: usize) -> Result<Track> {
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
        app: s.SourceAppUserModelId()?.to_string(),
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
        sources,
    })
}

pub fn start(post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("media", move || {
        let Ok(m) = Manager::RequestAsync().and_then(|a| a.join()) else { return };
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
        let mut picked: Option<String> = None;
        let mut song = (String::new(), String::new(), None);
        let mut last: Option<Track> = None;
        let mut cmd = Cmd::Sessions;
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
            if cmd == Cmd::Sessions {
                all = m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
                // A stale preview click must never control a replacement session.
                transports = all
                    .iter()
                    .filter_map(|s| {
                        sequence += 1;
                        Transport::new(sequence, s.clone(), &own).ok()
                    })
                    .collect();
            }
            let name = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            if look || cmd == Cmd::Sessions {
                silent = quiet(&silent, &loud, &all.iter().map(name).collect::<Vec<_>>(), &list);
            }
            if let Cmd::Preview(key, button) = cmd {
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
            if look || matches!(cmd, Cmd::Sessions | Cmd::Players) {
                let next: Vec<_> = transports.iter().filter_map(|p| p.state().ok()).chain(silent.iter().map(Quiet::player)).collect();
                if players != next {
                    players = next;
                    post_players(players.clone());
                }
            }
            let sources = all.len() + !silent.is_empty() as usize;
            let mut chose = false;
            if cmd == Cmd::Other && !silent.is_empty() && !all.is_empty() {
                // They come after the last of the others, and after them it starts again.
                let last = watch.as_ref().is_none_or(|w| all.last().is_some_and(|s| name(s) == name(&w.session)));
                chose = true;
                if aside {
                    (aside, picked) = (false, Some(name(&all[0])));
                } else if last {
                    aside = true;
                } else {
                    chose = false;
                }
            }
            if cmd == Cmd::Other && all.len() > 1 && !chose {
                let at = watch.as_ref().and_then(|w| all.iter().position(|s| name(s) == name(&w.session))).unwrap_or(0);
                picked = Some(name(&all[(at + 1) % all.len()]));
            }
            if matches!(cmd, Cmd::Sessions | Cmd::Other) || watch.is_none() {
                let chosen = picked.as_ref().and_then(|p| all.iter().find(|s| name(s) == *p).cloned()).or_else(|| m.GetCurrentSession().ok());
                let same = matches!((&watch, &chosen), (Some(w), Some(c)) if w.session == *c);
                if !same {
                    watch = chosen.and_then(|c| Watch::new(c, &own).ok());
                    cmd = Cmd::Song;
                }
            }
            let key = match cmd {
                Cmd::Toggle => Some(PLAY_KEY),
                Cmd::Next => Some(NEXT_KEY),
                Cmd::Prev => Some(PREV_KEY),
                _ => None,
            };
            if let (true, Some(q), Some(key)) = (aside, silent.first(), key) {
                q.press(key);
                stay = cmd == Cmd::Toggle && q.playing;
            }
            if let Some(w) = &watch {
                let s = &w.session;
                let _ = match cmd {
                    _ if aside => Ok(()),
                    Cmd::Toggle => s.TryTogglePlayPauseAsync().map(|_| ()),
                    Cmd::Next => s.TrySkipNextAsync().map(|_| ()),
                    Cmd::Prev => s.TrySkipPreviousAsync().map(|_| ()),
                    Cmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                    _ => Ok(()),
                };
                if cmd == Cmd::Song {
                    if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
                        let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
                        let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
                        let new = p.Thumbnail().ok().and_then(|t| cover(&t));
                        // Keep the same picture object when nothing changed, so nothing is redrawn.
                        let keep = song.0 == title && song.1 == artist && song.2.as_deref() == new.as_ref();
                        if !keep {
                            song = (title, artist, new.map(Arc::new));
                        }
                    }
                }
            } else {
                song = Default::default();
            }
            let now = watch.as_ref().and_then(|w| read(&w.session, &song, sources).ok()).filter(|t| !t.title.is_empty());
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
            cmd = match next {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => Cmd::Sound,
                Err(_) => break,
            };
            // Players announce every change several times over.
            let mut heard = false;
            look = false;
            while matches!(cmd, Cmd::Changed | Cmd::Sound | Cmd::Windows) {
                heard |= cmd == Cmd::Sound;
                look |= cmd != Cmd::Changed;
                match rx.try_recv() {
                    Ok(c) => cmd = c,
                    Err(_) => break,
                }
            }
            if heard {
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
