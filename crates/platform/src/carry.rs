//! Files are copied, moved and deleted by Windows, but how far it is and what it wants to know is said here: whoever shows it looks at the
//! `Job`, and answers.
use crate::util::{hwnd, take};
use smooth_core::carry::{plan, within, Answer, Is, Step};
use smooth_core::i18n::tr;
use std::cell::RefCell;
use std::ffi::{c_void, OsString};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{OleGetClipboard, ReleaseStgMedium, CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_NONE};
use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;

/// Something Windows knows, wherever it is.
pub struct Thing(*mut ITEMIDLIST);
// It is only memory, which any thread may read and free.
unsafe impl Send for Thing {}
unsafe impl Sync for Thing {}
impl Thing {
    pub(crate) fn new(i: &IShellItem) -> Option<Thing> {
        unsafe { SHGetIDListFromObject(i) }.ok().map(Thing)
    }
    fn item(&self) -> Result<IShellItem> {
        unsafe { SHCreateItemFromIDList(self.0) }
    }
}
impl Drop for Thing {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) }
    }
}

pub enum Task {
    /// `cut`: they were cut, and the clipboard had this number then.
    Carry {
        from: Vec<PathBuf>,
        into: PathBuf,
        moving: bool,
        cut: Option<u32>,
    },
    /// Into the bin.
    Bin(Vec<Thing>),
    /// For ever.
    Erase(Vec<Thing>),
    Empty,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Copy,
    Move,
    Bin,
    Erase,
    Empty,
    /// Not files at all: Windows wants to know something.
    Box,
    /// Something Windows does in its own way, such as taking files out of an archive. `first` says what, and bytes are not counted.
    Theirs,
}
/// One of the files a question is about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub name: String,
    pub path: String,
    pub folder: bool,
    pub size: u64,
    /// Seconds since 1970.
    pub time: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Question {
    /// All of them, and what the first ones are.
    Bin(usize, Vec<Side>),
    Erase(usize, Vec<Side>),
    /// So many things, and how large they are together.
    Empty(u64, u64),
    /// What is to come, what is there, and how many more of these there are.
    Clash(Side, Side, usize),
    /// This is there already, where another program wants to save something.
    Over(Side),
    /// How many files, and what is wrong with the first ones.
    Failed(usize, Vec<(String, String)>),
    /// Something else, in the words of Windows.
    Box(crate::boxes::Say),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply {
    Yes,
    No,
    /// For this one, or for all that are left too.
    Clash(Answer, bool),
    /// This button, and whether the box has a tick.
    Press(usize, bool),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// What is where.
    Looking,
    Asking(Question),
    Working,
    Over,
}
#[derive(Clone, Debug)]
pub struct Seen {
    pub stage: Stage,
    /// The file it is at.
    pub name: String,
    /// Bytes, and files: done, and all of them. `part` is how much of the whole that is.
    pub bytes: (u64, u64),
    pub items: (u64, u64),
    pub part: f32,
}
const RUN: u8 = 0;
const PAUSE: u8 = 1;
const STOP: u8 = 2;
/// How many names a question needs.
const SOME: usize = 5;

pub struct Job {
    pub kind: Kind,
    /// How many things it was asked to do something with, and the name of the first.
    pub count: usize,
    pub first: String,
    /// The folders they come from and go to.
    pub from: String,
    pub into: String,
    owner: isize,
    seen: Mutex<Seen>,
    wish: AtomicU8,
    reply: Mutex<Option<Reply>>,
    told: Condvar,
}
impl Job {
    pub(crate) fn new(kind: Kind, count: usize, first: String, [from, into]: [String; 2], owner: isize, stage: Stage) -> Job {
        let seen = Seen { stage, name: first.clone(), bytes: (0, 0), items: (0, 0), part: 0.0 };
        Job { kind, count, first, from, into, owner, seen: Mutex::new(seen), wish: AtomicU8::new(RUN), reply: Default::default(), told: Default::default() }
    }
    /// It is that far, and at this file.
    pub(crate) fn goes(&self, part: f32, name: String) {
        const ALL: u64 = 1_000_000;
        self.set(|s| (s.stage, s.part, s.bytes, s.name) = (Stage::Working, part, ((part as f64 * ALL as f64) as u64, ALL), name));
    }
    pub(crate) fn over(&self) {
        self.set(|s| s.stage = Stage::Over);
    }
    pub fn seen(&self) -> Seen {
        self.seen.lock().unwrap().clone()
    }
    pub fn answer(&self, r: Reply) {
        *self.reply.lock().unwrap() = Some(r);
        self.told.notify_all();
    }
    pub fn paused(&self) -> bool {
        self.wish.load(SeqCst) == PAUSE
    }
    pub fn pause(&self, on: bool) {
        let (from, to) = if on { (RUN, PAUSE) } else { (PAUSE, RUN) };
        let _ = self.wish.compare_exchange(from, to, SeqCst, SeqCst);
    }
    /// What is done stays done.
    pub fn stop(&self) {
        self.wish.store(STOP, SeqCst);
        self.told.notify_all();
    }
    pub fn stopping(&self) -> bool {
        self.wish.load(SeqCst) == STOP
    }
    fn set(&self, f: impl FnOnce(&mut Seen)) {
        f(&mut self.seen.lock().unwrap());
    }
    /// Nothing if it was stopped instead.
    fn ask(&self, q: Question) -> Option<Reply> {
        self.ask_while(q, || true)
    }
    /// The same, as long as somebody wants to know.
    pub(crate) fn ask_while(&self, q: Question, wanted: impl Fn() -> bool) -> Option<Reply> {
        *self.reply.lock().unwrap() = None;
        self.set(|s| s.stage = Stage::Asking(q));
        let mut r = self.reply.lock().unwrap();
        while r.is_none() && !self.stopping() && wanted() {
            r = self.told.wait_timeout(r, Duration::from_millis(500)).unwrap().0;
        }
        let r = r.take();
        self.set(|s| s.stage = Stage::Looking);
        r.filter(|_| !self.stopping())
    }
    /// Told that there is a pause, Windows gives up with an error: it has to be kept waiting instead.
    fn rest(&self) {
        while self.paused() {
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    fn sure(&self, q: Question) -> bool {
        self.ask(q) == Some(Reply::Yes)
    }
}

type Hands = Rc<dyn Fn(Task)>;
thread_local!(static HANDS: RefCell<Option<Hands>> = const { RefCell::new(None) });
/// Whoever shows it takes over what the lists of this thread are told to do with plain files. Until then all of it is for Windows.
pub fn take_over(f: impl Fn(Task) + 'static) {
    HANDS.set(Some(Rc::new(f)));
}
/// Whether somebody took it.
pub(crate) fn give(t: impl FnOnce() -> Option<Task>) -> bool {
    let hands = HANDS.with_borrow(|h| h.clone());
    hands.is_some_and(|f| t().map(|t| f(t)).is_some())
}

/// Begin, on a thread of its own. `owner`: the window that what Windows still asks itself belongs to.
pub fn begin(t: Task, owner: isize) -> Option<Arc<Job>> {
    let name = |p: &Path| p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
    let (kind, count, first, from, into) = match &t {
        Task::Carry { from, into, moving, .. } => {
            let first = from.first()?;
            (if *moving { Kind::Move } else { Kind::Copy }, from.len(), name(first), first.parent().map(name).unwrap_or_default(), name(into))
        }
        Task::Bin(all) | Task::Erase(all) => {
            let first = side(&all.first()?.item().ok()?);
            let from = Path::new(&first.path).parent().map(name).unwrap_or_default();
            (if matches!(t, Task::Bin(_)) { Kind::Bin } else { Kind::Erase }, all.len(), first.name, from, String::new())
        }
        Task::Empty => (Kind::Empty, 0, String::new(), String::new(), String::new()),
    };
    let job = Arc::new(Job::new(kind, count, first, [from, into], owner, Stage::Looking));
    let what = Box::into_raw(Box::new((job.clone(), t)));
    // In the count of `folder::Work`: the process waits for it.
    let begun = unsafe { SHCreateThread(Some(work), Some(what as _), (CTF_OLEINITIALIZE | CTF_THREAD_REF) as u32, None) }.is_ok();
    if !begun {
        drop(unsafe { Box::from_raw(what) });
        return None;
    }
    Some(job)
}
unsafe extern "system" fn work(what: *mut c_void) -> u32 {
    let (job, t) = *unsafe { Box::from_raw(what as *mut (Arc<Job>, Task)) };
    // A panic cannot cross Windows, and nobody would hear that it is over.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job.run(t)));
    job.over();
    0
}

fn is(p: &Path) -> Is {
    match p.symlink_metadata() {
        Ok(m) if m.is_dir() => Is::Folder,
        Ok(m) if m.is_file() => Is::File,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Is::Nothing,
        _ => Is::Other,
    }
}
fn inside(p: &Path) -> Option<Vec<OsString>> {
    std::fs::read_dir(p).ok()?.map(|e| e.map(|e| e.file_name())).collect::<std::io::Result<_>>().ok()
}
/// Bytes in there. Every file counts for a little more, or many small ones would weigh nothing.
fn weight(p: &Path) -> u64 {
    match is(p) {
        Is::Folder => inside(p).unwrap_or_default().iter().map(|n| weight(&p.join(n))).sum::<u64>() + 1,
        _ => p.symlink_metadata().map_or(0, |m| m.len()) + 1024,
    }
}
pub(crate) fn known(p: &Path) -> Side {
    let m = p.symlink_metadata().ok();
    let time = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    Side {
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        path: p.to_string_lossy().into_owned(),
        folder: m.as_ref().is_some_and(|m| m.is_dir()),
        size: m.map_or(0, |m| m.len()),
        time,
    }
}
/// In the bin a file has another name on the disk than it had before.
fn side(i: &IShellItem) -> Side {
    let name = unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY) }.map(take).unwrap_or_default();
    let path = unsafe { i.GetDisplayName(SIGDN_FILESYSPATH) }.map(take).unwrap_or_default();
    Side { name, ..known(path.as_ref()) }
}

/// Something that did not work.
struct Fault {
    path: PathBuf,
    into: Option<PathBuf>,
    why: HRESULT,
}
/// Several operations one after the other are one for whoever looks: what the ones before did, how much this one is, and all of them.
#[derive(Clone, Copy)]
struct Share {
    before: u64,
    this: u64,
    all: u64,
    /// How many things it is.
    count: u64,
}

const FLAGS: FILEOPERATION_FLAGS = FILEOPERATION_FLAGS(FOF_ALLOWUNDO.0 | FOFX_ADDUNDORECORD.0 | FOF_NOCONFIRMMKDIR.0 | FOF_NOERRORUI.0 | FOFX_SHOWELEVATIONPROMPT.0);
impl Job {
    fn run(self: &Arc<Self>, t: Task) {
        match t {
            Task::Carry { from, into, moving, cut } => {
                self.carry(from, &into, moving);
                // They are not there any more. If something else was copied since, that stays.
                if let Some(n) = cut.filter(|n| *n == unsafe { GetClipboardSequenceNumber() }) {
                    let _ = n;
                    unsafe {
                        if OpenClipboard(None).is_ok() {
                            let _ = EmptyClipboard();
                            let _ = CloseClipboard();
                        }
                    }
                }
            }
            Task::Bin(all) => {
                let gone = |t: &Thing| t.item().map(|i| side(&i)).is_ok_and(|s| no_bin(&s.path));
                // Drives without a bin forget at once.
                let ever = all.iter().take(1).any(gone);
                let some = || self.some(&all);
                if ever && !self.sure(Question::Erase(all.len(), some())) || !ever && asks() && !self.sure(Question::Bin(all.len(), some())) {
                    return;
                }
                // What does not fit into the bin is still asked about by Windows.
                self.delete(all, if ever { FILEOPERATION_FLAGS(0) } else { FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING | FOF_ALLOWUNDO | FOFX_ADDUNDORECORD });
            }
            Task::Erase(all) => {
                if self.sure(Question::Erase(all.len(), self.some(&all))) {
                    self.delete(all, FILEOPERATION_FLAGS(0));
                }
            }
            Task::Empty => {
                let mut q = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
                let _ = unsafe { SHQueryRecycleBinW(None, &mut q) };
                if self.sure(Question::Empty(q.i64NumItems as u64, q.i64Size as u64)) {
                    self.set(|s| s.stage = Stage::Working);
                    let _ = unsafe { SHEmptyRecycleBinW(Some(hwnd(self.owner)), None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI) };
                }
            }
        }
    }
    fn some(&self, all: &[Thing]) -> Vec<Side> {
        all.iter().take(SOME).filter_map(|t| t.item().ok()).map(|i| side(&i)).collect()
    }
    fn delete(self: &Arc<Self>, mut all: Vec<Thing>, how: FILEOPERATION_FLAGS) {
        loop {
            let faults = self.perform(FOF_NOCONFIRMATION | FOF_NOERRORUI | FOFX_SHOWELEVATIONPROMPT | how, Share { before: 0, this: 1, all: 1, count: all.len() as u64 }, |op| {
                all.iter().filter_map(|t| t.item().and_then(|i| unsafe { op.DeleteItem(&i, None) }).err()).map(|e| Fault { path: self.first.clone().into(), into: None, why: e.code() }).collect()
            });
            let Some(again) = self.again(faults) else { return };
            all = again.iter().filter_map(|f| thing(&f.path)).collect();
        }
    }
    fn carry(self: &Arc<Self>, from: Vec<PathBuf>, into: &Path, moving: bool) {
        let mut todo = vec![(from, into.to_path_buf())];
        let mut emptied = vec![];
        loop {
            let (mut free, mut twins, mut clash, mut faults) = (vec![], vec![], vec![], vec![]);
            let looked = |p: &Path| if self.stopping() { None } else { inside(p) };
            for (from, into) in &todo {
                let p = plan(from, into, moving, &is, &looked);
                free.extend(p.free);
                twins.extend(p.twins);
                clash.extend(p.clash);
                faults.extend(p.itself.into_iter().map(|s| Fault { path: s.from, into: Some(s.into), why: COPYENGINE_E_DEST_SUBTREE }));
                emptied.extend(p.emptied);
            }
            let (mut over, mut all) = (vec![], None);
            let asked = clash.len();
            for (i, s) in clash.into_iter().enumerate() {
                let a = match all {
                    Some(a) => a,
                    None => match self.ask(Question::Clash(known(&s.from), known(&s.to()), asked - i - 1)) {
                        Some(Reply::Clash(a, rest)) => {
                            all = rest.then_some(a);
                            a
                        }
                        // Nothing has been done yet.
                        _ => return,
                    },
                };
                match a {
                    Answer::Replace => over.push(s),
                    Answer::Both => twins.push(s),
                    Answer::Skip => {}
                }
            }
            if self.stopping() {
                return;
            }
            // Only what was asked about is replaced: if something with the same name has come since, Windows asks.
            let mut rounds = vec![(free, FILEOPERATION_FLAGS(0)), (over, FOF_NOCONFIRMATION), (twins, FOF_RENAMEONCOLLISION)];
            rounds.retain(|r| !r.0.is_empty());
            let weigh = |s: &Vec<Step>| if rounds.len() > 1 { s.iter().map(|s| weight(&s.from)).sum::<u64>().max(1) } else { 1 };
            let sizes: Vec<_> = rounds.iter().map(|r| weigh(&r.0)).collect();
            let mut before = 0;
            for ((steps, how), this) in rounds.iter().zip(&sizes) {
                faults.extend(self.perform(FLAGS | *how, Share { before, this: *this, all: sizes.iter().sum(), count: steps.len() as u64 }, |op| hand(op, steps, moving)));
                before += this;
                if self.stopping() {
                    break;
                }
            }
            let again = self.again(faults);
            let again = again.map(|all| all.into_iter().filter_map(|f| Some((vec![f.path], f.into?))).collect::<Vec<_>>());
            match again.filter(|a| !a.is_empty()) {
                Some(a) => todo = a,
                None => break,
            }
        }
        if moving {
            // Only empty ones can be removed like this.
            emptied.iter().for_each(|p| drop(std::fs::remove_dir(p)));
        }
    }
    /// Say what went wrong. All of that, if it is to be tried once more.
    fn again(&self, mut faults: Vec<Fault>) -> Option<Vec<Fault>> {
        if faults.is_empty() || self.stopping() {
            return None;
        }
        // A folder fails because something in it does.
        let all: Vec<PathBuf> = faults.iter().map(|f| f.path.clone()).collect();
        faults.retain(|f| !all.iter().any(|p| *p != f.path && within(p, &f.path)));
        let some = faults.iter().take(SOME).map(|f| (known(&f.path).name, why(f.why, f.path.is_dir()))).collect();
        self.sure(Question::Failed(faults.len(), some)).then_some(faults)
    }
    fn perform(self: &Arc<Self>, how: FILEOPERATION_FLAGS, share: Share, hand: impl FnOnce(&IFileOperation) -> Vec<Fault>) -> Vec<Fault> {
        let (faults, refused) = (Arc::new(Mutex::new(vec![])), Arc::new(AtomicU8::new(0)));
        let run = || -> Result<()> {
            unsafe {
                let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                op.SetOwnerWindow(hwnd(self.owner))?;
                op.SetOperationFlags(how)?;
                let eye: IOperationsProgressDialog = Eye { job: self.clone(), share, last: Mutex::new(None) }.into();
                op.SetProgressDialog(&eye)?;
                let ear: IFileOperationProgressSink = Ear { faults: faults.clone(), refused: refused.clone() }.into();
                op.Advise(&ear)?;
                let lost = hand(&op);
                let none = lost.len() as u64 == share.count;
                faults.lock().unwrap().extend(lost);
                if none {
                    return Ok(());
                }
                self.set(|s| s.stage = Stage::Working);
                op.PerformOperations()?;
                // Now and then it gives up without a reason.
                let quiet = op.GetAnyOperationsAborted()?.as_bool() && refused.load(SeqCst) == 0 && !self.stopping();
                if quiet {
                    Err(E_FAIL.into())
                } else {
                    Ok(())
                }
            }
        };
        // With the reasons known there is nothing more in this one.
        let done = run();
        let mut all = std::mem::take(&mut *faults.lock().unwrap());
        if let (Err(e), true) = (done, all.is_empty()) {
            if !gave_up(e.code()) {
                all.push(Fault { path: PathBuf::from(&self.first), into: None, why: e.code() });
            }
        }
        self.set(|s| s.stage = Stage::Looking);
        all
    }
}
pub fn thing(p: &Path) -> Option<Thing> {
    unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None) }.ok().and_then(|i| Thing::new(&i))
}
/// Give Windows these, and say which it does not know any more. Neighbours mostly go into the same folder.
fn hand(op: &IFileOperation, steps: &[Step], moving: bool) -> Vec<Fault> {
    let item = |p: &Path| unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None) };
    let mut last: Option<(PathBuf, IShellItem)> = None;
    let mut one = |s: &Step| -> Result<()> {
        let to = match &last {
            Some((p, to)) if *p == s.into => to.clone(),
            _ => item(&s.into)?,
        };
        last = Some((s.into.clone(), to.clone()));
        let i = item(&s.from)?;
        unsafe {
            if moving {
                op.MoveItem(&i, &to, None, None)
            } else {
                op.CopyItem(&i, &to, None, None)
            }
        }
    };
    steps.iter().filter_map(|s| one(s).err().map(|e| Fault { path: s.from.clone(), into: Some(s.into.clone()), why: e.code() })).collect()
}

/// What Windows would show in its own window.
#[implement(IOperationsProgressDialog)]
struct Eye {
    job: Arc<Job>,
    share: Share,
    /// When a name was asked for.
    last: Mutex<Option<Instant>>,
}
impl IOperationsProgressDialog_Impl for Eye_Impl {
    fn StartProgressDialog(&self, _: HWND, _: u32) -> Result<()> {
        Ok(())
    }
    fn StopProgressDialog(&self) -> Result<()> {
        Ok(())
    }
    fn SetOperation(&self, _: SPACTION) -> Result<()> {
        Ok(())
    }
    fn SetMode(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, at: u64, of: u64, bytes: u64, size: u64, items: u64, count: u64) -> Result<()> {
        let s = self.share;
        let part = (at as f64 / of.max(1) as f64).min(1.0);
        self.job.set(|n| {
            n.part = ((s.before as f64 + s.this as f64 * part) / s.all as f64) as f32;
            (n.bytes, n.items) = ((bytes, size), (items, count));
        });
        self.job.rest();
        Ok(())
    }
    fn UpdateLocations(&self, _: Ref<IShellItem>, _: Ref<IShellItem>, item: Ref<IShellItem>) -> Result<()> {
        let now = Instant::now();
        let mut last = self.last.lock().unwrap();
        // Nobody can read them faster.
        if last.is_some_and(|t| now - t < Duration::from_millis(40)) {
            return Ok(());
        }
        *last = Some(now);
        drop(last);
        if let Some(i) = item.as_ref() {
            let name = unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY) }.map(take).unwrap_or_default();
            self.job.set(|s| s.name = name);
        }
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
    fn GetMilliseconds(&self, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetOperationStatus(&self) -> Result<PDOPSTATUS> {
        self.job.rest();
        Ok(if self.job.stopping() { PDOPS_CANCELLED } else { PDOPS_RUNNING })
    }
}

/// Hears what does not work.
#[implement(IFileOperationProgressSink)]
struct Ear {
    faults: Arc<Mutex<Vec<Fault>>>,
    /// Whether somebody said no to a question of Windows.
    refused: Arc<AtomicU8>,
}
impl Ear {
    fn hear(&self, why: HRESULT, item: Ref<IShellItem>, into: Option<&IShellItem>) {
        if gave_up(why) {
            self.refused.store(1, SeqCst);
        }
        if why.is_ok() || gave_up(why) {
            return;
        }
        let path = |i: &IShellItem| unsafe { i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) }.map(take).unwrap_or_default().into();
        let Some(i) = item.as_ref() else { return };
        self.faults.lock().unwrap().push(Fault { path: path(i), into: into.map(path), why });
    }
}
/// Somebody said no.
fn gave_up(why: HRESULT) -> bool {
    [COPYENGINE_E_USER_CANCELLED, COPYENGINE_E_CANCELLED, E_ABORT, HRESULT::from_win32(ERROR_CANCELLED.0), HRESULT::from_win32(ERROR_REQUEST_ABORTED.0)].contains(&why)
}
impl IFileOperationProgressSink_Impl for Ear_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, i: Ref<IShellItem>, to: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        self.hear(r, i, to.as_ref());
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, i: Ref<IShellItem>, to: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        self.hear(r, i, to.as_ref());
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, i: Ref<IShellItem>, r: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        self.hear(r, i, None);
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// The reasons people meet, in words; the rest in those of Windows.
fn why(r: HRESULT, folder: bool) -> String {
    let from = |e: WIN32_ERROR| HRESULT::from_win32(e.0);
    let open = [COPYENGINE_E_SHARING_VIOLATION_SRC, COPYENGINE_E_SHARING_VIOLATION_DEST, from(ERROR_SHARING_VIOLATION), from(ERROR_LOCK_VIOLATION)];
    let text = match r {
        _ if open.contains(&r) && folder => "Something in it is open in another program",
        _ if open.contains(&r) => "It is open in another program",
        _ if r == from(ERROR_FILE_NOT_FOUND) || r == from(ERROR_PATH_NOT_FOUND) => "It is not there any more",
        COPYENGINE_E_ACCESS_DENIED_SRC | COPYENGINE_E_ACCESS_DENIED_DEST | COPYENGINE_E_ACCESSDENIED_READONLY | COPYENGINE_E_REQUIRES_ELEVATION | E_ACCESSDENIED => "You are not allowed to do this",
        COPYENGINE_E_DISK_FULL | COPYENGINE_E_DISK_FULL_CLEAN | COPYENGINE_E_REMOVABLE_FULL => "There is not enough room",
        _ if r == from(ERROR_DISK_FULL) => "There is not enough room",
        COPYENGINE_E_DEST_SUBTREE | COPYENGINE_E_DEST_SAME_TREE => "A folder cannot go into itself",
        COPYENGINE_E_FILE_TOO_LARGE => "It is too large for this drive",
        COPYENGINE_E_FLD_IS_FILE_DEST | COPYENGINE_E_FILE_IS_FLD_DEST => "There is a file and a folder with the same name",
        COPYENGINE_E_PATH_NOT_FOUND_SRC | COPYENGINE_E_PATH_NOT_FOUND_DEST | COPYENGINE_E_CANT_REACH_SOURCE => "It is not there any more",
        COPYENGINE_E_PATH_TOO_DEEP_SRC | COPYENGINE_E_PATH_TOO_DEEP_DEST | COPYENGINE_E_NEWFILE_NAME_TOO_LONG | COPYENGINE_E_NEWFOLDER_NAME_TOO_LONG => "Its path would be too long",
        COPYENGINE_E_NET_DISCONNECT_SRC | COPYENGINE_E_NET_DISCONNECT_DEST => "The network is gone",
        _ => {
            let m = r.message();
            return if m.is_empty() { format!("{} (0x{:08X})", tr("Windows could not do it"), r.0) } else { m };
        }
    };
    tr(text).into()
}
/// Whether Windows was told to ask before something goes into the bin.
fn asks() -> bool {
    // `fNoConfirmRecycle` in `SHELLSTATE`.
    let mut s = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut s), SSF_NOCONFIRMRECYCLE, false) };
    s._bitfield1 & 4 == 0
}
/// Only disks that stay in the computer have a bin.
fn no_bin(path: &str) -> bool {
    const FIXED: u32 = 3;
    let root = if path.starts_with(r"\\") { return true } else { path.get(..3) };
    root.is_some_and(|r| unsafe { GetDriveTypeW(&HSTRING::from(r)) } != FIXED)
}

/// Whether this is a folder on a disk, and not an archive that only looks like one.
pub(crate) fn real_folder(i: &IShellItem) -> Option<PathBuf> {
    let want = SFGAO_FLAGS(SFGAO_FOLDER.0 | SFGAO_FILESYSTEM.0 | SFGAO_STREAM.0);
    let is = unsafe { i.GetAttributes(want) }.ok()?.0 & want.0 == SFGAO_FOLDER.0 | SFGAO_FILESYSTEM.0;
    let p = unsafe { i.GetDisplayName(SIGDN_FILESYSPATH) }.map(take).ok().filter(|p| is && smooth_core::files::on_disk(p))?;
    Some(p.into())
}
/// The bytes of this kind in what is dragged or was copied.
unsafe fn read<T>(d: &IDataObject, format: u16, f: impl FnOnce(*mut c_void, usize) -> T) -> Option<T> {
    let want = FORMATETC { cfFormat: format, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let mut m = d.GetData(&want).ok()?;
    let g = m.u.hGlobal;
    let p = GlobalLock(g);
    let out = (!p.is_null()).then(|| f(p, GlobalSize(g)));
    let _ = GlobalUnlock(g);
    ReleaseStgMedium(&mut m);
    out
}
/// The files in it, if all it has are files that lie on a disk and stay there. Anything else is for Windows.
pub(crate) fn plain(d: &IDataObject) -> Option<Vec<PathBuf>> {
    unsafe {
        let ids = RegisterClipboardFormatW(CFSTR_SHELLIDLIST) as u16;
        let has = FORMATETC { cfFormat: ids, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        // Programs that unpack files only to give them away do not have this, and delete them as soon as they were taken.
        if d.QueryGetData(&has) != S_OK {
            return None;
        }
        let all = read(d, CF_HDROP.0, |p, _| {
            let d = HDROP(p);
            let n = DragQueryFileW(d, u32::MAX, None);
            (0..n)
                .map(|i| {
                    let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
                    DragQueryFileW(d, i, Some(&mut b));
                    b.pop();
                    use std::os::windows::ffi::OsStringExt;
                    PathBuf::from(OsString::from_wide(&b))
                })
                .collect::<Vec<_>>()
        })?;
        let temp = std::env::temp_dir();
        (!all.is_empty() && all.iter().all(|p| p.is_absolute() && !within(p, &temp))).then_some(all)
    }
}
/// What was dropped, to be put into this folder.
pub(crate) fn dropped(d: &IDataObject, into: PathBuf, effect: DROPEFFECT) -> Option<Task> {
    let moving = match effect {
        DROPEFFECT_MOVE => true,
        DROPEFFECT_COPY => false,
        _ => return None,
    };
    let from = plain(d)?;
    // Where it is already it only gets another place in the list.
    let stays = moving && from.iter().all(|p| p.parent() == Some(&into));
    (!stays).then_some(Task::Carry { from, into, moving, cut: None })
}
/// What the program is told that the files came from: they are where they belong, and it has nothing left to delete.
pub(crate) fn done(effect: DROPEFFECT) -> DROPEFFECT {
    if effect == DROPEFFECT_MOVE {
        DROPEFFECT_NONE
    } else {
        effect
    }
}
/// What is on the clipboard, to be put into this folder.
pub(crate) fn pasted(into: PathBuf) -> Option<Task> {
    unsafe {
        let d = OleGetClipboard().ok()?;
        let from = plain(&d)?;
        let how = read(&d, RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) as u16, |p, n| if n >= 4 { std::ptr::read_unaligned(p as *const u32) } else { 0 });
        // `DROPEFFECT_MOVE`, and not `DROPEFFECT_COPY` as well.
        let moving = how.is_some_and(|h| h & 3 == 2);
        Some(Task::Carry { from, into, moving, cut: moving.then(|| GetClipboardSequenceNumber()) })
    }
}

/// These go into the bin, or for ever. `bin`: they are in it already, and can only do the latter.
pub(crate) fn erased(all: &IShellItemArray, ever: bool, bin: bool) -> Option<Task> {
    unsafe {
        // Phones and what is in archives have ways of their own.
        let want = SFGAO_FLAGS(SFGAO_FILESYSTEM.0 | windows::Win32::System::SystemServices::SFGAO_CANDELETE.0);
        if !bin && all.GetAttributes(SIATTRIBFLAGS_AND, want).ok()?.0 & want.0 != want.0 {
            return None;
        }
        let all: Vec<_> = (0..all.GetCount().ok()?).map(|i| all.GetItemAt(i).ok()).collect::<Option<_>>()?;
        let on_disk = |i: &IShellItem| i.GetDisplayName(SIGDN_FILESYSPATH).map(take).is_ok_and(|p| smooth_core::files::on_disk(&p));
        if !bin && !all.iter().all(on_disk) {
            return None;
        }
        let all: Vec<_> = all.iter().map(Thing::new).collect::<Option<_>>()?;
        (!all.is_empty()).then_some(if bin || ever { Task::Erase(all) } else { Task::Bin(all) })
    }
}

/// Put what is in these archives into folders of their names beside them. Windows would open an assistant for it.
pub(crate) fn unpack(all: &IShellItemArray, owner: isize) -> Result<()> {
    unsafe {
        let all: Vec<_> = (0..all.GetCount()?).filter_map(|i| Thing::new(&all.GetItemAt(i).ok()?)).collect();
        let what = Box::into_raw(Box::new((all, owner)));
        // In the count of `folder::Work`: the process waits for it.
        SHCreateThread(Some(unpacking), Some(what as _), (CTF_OLEINITIALIZE | CTF_THREAD_REF) as u32, None).inspect_err(|_| drop(Box::from_raw(what)))
    }
}
unsafe extern "system" fn unpacking(what: *mut c_void) -> u32 {
    let (all, owner) = *unsafe { Box::from_raw(what as *mut (Vec<Thing>, isize)) };
    for i in all.iter().filter_map(|t| t.item().ok()) {
        if unpack_one(&i, owner).is_err() {
            // Whatever is the matter with it, the assistant can say.
            let menu = unsafe { i.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) };
            let _ = menu.and_then(|m| crate::folder::order(&m, hwnd(owner), s!("extract")));
        }
    }
    0
}
fn unpack_one(archive: &IShellItem, owner: isize) -> Result<()> {
    unsafe {
        let all: IEnumShellItems = archive.BindToHandler(None, &BHID_EnumItems)?;
        let p = PathBuf::from(take(archive.GetDisplayName(SIGDN_FILESYSPATH)?));
        let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let into = (1..).map(|n| p.with_file_name(if n == 1 { name.clone() } else { format!("{name} ({n})") })).find(|p| !p.exists()).unwrap_or_default();
        std::fs::create_dir(&into)?;
        let done: Result<bool> = (|| {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOwnerWindow(hwnd(owner))?;
            op.CopyItems(&all, &SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(into.as_os_str()), None)?)?;
            op.PerformOperations()?;
            Ok(op.GetAnyOperationsAborted().is_ok_and(|a| a.as_bool()))
        })();
        // Only if nothing came out: a folder with something in it stays.
        let empty = std::fs::remove_dir(&into).is_ok();
        // Somebody who stopped it does not want an assistant.
        match done {
            Ok(stopped) if stopped || !empty => Ok(()),
            Ok(_) => Err(E_FAIL.into()),
            Err(e) if gave_up(e.code()) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    /// `tar` is a part of Windows, and makes archives of this kind too.
    #[test]
    #[ignore = "Windows unpacks an archive in a folder of its own"]
    fn an_archive_is_unpacked_beside_it() {
        let t = Temp::new("unpack");
        t.put("in/a.txt", "a");
        t.put("in/deep/b.txt", "b");
        let zip = |n: &str| std::process::Command::new(r"C:\Windows\System32\tar.exe").args(["-a", "-cf", n, "-C", "in", "a.txt", "deep"]).current_dir(&t.0).status().unwrap();
        assert!(zip("pack.zip").success());
        std::thread::spawn({
            let p = t.0.join("pack.zip");
            move || {
                unsafe { windows::Win32::System::Ole::OleInitialize(None).unwrap() };
                let i = thing(&p).unwrap().item().unwrap();
                unpack_one(&i, 0).unwrap();
                unpack_one(&i, 0).unwrap();
            }
        })
        .join()
        .unwrap();
        for d in ["pack", "pack (2)"] {
            assert_eq!((t.read(&format!("{d}/a.txt")), t.read(&format!("{d}/deep/b.txt"))), ("a".into(), "b".into()));
        }
    }
    use std::os::windows::fs::OpenOptionsExt;

    /// A folder of our own, gone at the end however the test ends.
    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Temp {
            let p = std::env::temp_dir().join(format!("smooth-carry-{name}-{}", std::process::id()));
            fs::create_dir(&p).unwrap();
            Temp(p)
        }
        fn put(&self, name: &str, text: &str) -> PathBuf {
            let p = self.0.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            p
        }
        fn read(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(name)).unwrap_or_default()
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    /// To the end, with these answers. What was asked.
    fn go(t: Task, answers: &[Reply]) -> Vec<Question> {
        let job = begin(t, 0).unwrap();
        let (mut asked, mut answers) = (vec![], answers.iter());
        let t = Instant::now();
        loop {
            assert!(t.elapsed() < Duration::from_secs(20), "{:?}", job.seen());
            match job.seen().stage {
                Stage::Over => return asked,
                Stage::Asking(q) if asked.last() != Some(&q) => {
                    asked.push(q);
                    job.answer(*answers.next().expect("one question too many"));
                }
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }
    fn carry(from: &[PathBuf], into: &Path, moving: bool) -> Task {
        Task::Carry { from: from.to_vec(), into: into.into(), moving, cut: None }
    }

    #[test]
    #[ignore = "Windows copies and deletes files in a folder of its own"]
    fn files_are_carried_as_was_said() {
        let _work = crate::folder::Work::watch();
        let t = Temp::new("said");
        for f in ["1.txt", "2.txt", "3.txt"] {
            t.put(&format!(r"a\dir\{f}"), "new");
            t.put(&format!(r"b\dir\{f}"), "old");
        }
        t.put(r"a\dir\deep\four.txt", "new");
        let (dir, b) = (t.0.join(r"a\dir"), t.0.join("b"));
        // Folders become one, and every file is asked about.
        let asked = go(carry(std::slice::from_ref(&dir), &b, true), &[Reply::Clash(Answer::Replace, false), Reply::Clash(Answer::Both, false), Reply::Clash(Answer::Skip, false)]);
        assert!(matches!(&asked[..], [Question::Clash(a, b, 2), Question::Clash(_, _, 1), Question::Clash(_, _, 0)] if a.name == "1.txt" && a.path != b.path));
        let two = |s| fs::read_dir(t.0.join(r"b\dir")).unwrap().filter(|e| fs::read_to_string(e.as_ref().unwrap().path()).is_ok_and(|x| x == s)).count();
        assert_eq!((t.read(r"b\dir\1.txt"), t.read(r"b\dir\3.txt"), t.read(r"b\dir\deep\four.txt")), ("new".into(), "old".into(), "new".into()));
        assert_eq!((two("new"), two("old")), (2, 2), "the second is there twice");
        // The one that was skipped stays, and with it its folder.
        assert_eq!((t.read(r"a\dir\3.txt"), dir.join("1.txt").exists(), dir.join("deep").exists()), ("new".into(), false, false));

        // Beside itself, and into itself.
        let one = t.0.join(r"b\dir\1.txt");
        assert!(go(carry(std::slice::from_ref(&one), &b.join("dir"), false), &[]).is_empty());
        assert_eq!(two("new"), 3);
        let asked = go(carry(std::slice::from_ref(&b), &b.join("dir"), false), &[Reply::No]);
        assert!(matches!(&asked[..], [Question::Failed(1, w)] if w[0].0 == "b"), "{asked:?}");

        // For ever, but not without a word.
        assert!(matches!(&go(Task::Erase(vec![thing(&one).unwrap()]), &[Reply::No])[..], [Question::Erase(1, s)] if s[0].name == "1.txt"));
        assert!(one.exists());
        go(Task::Erase(vec![thing(&one).unwrap(), thing(&dir).unwrap()]), &[Reply::Yes]);
        assert!(!one.exists() && !dir.exists());
    }
    #[test]
    #[ignore = "Windows copies files in a folder of its own"]
    fn what_fails_is_said_and_tried_again() {
        let _work = crate::folder::Work::watch();
        let t = Temp::new("fails");
        let (held, _) = (t.put(r"a\dir\held.txt", "held"), t.put(r"a\dir\free.txt", "free"));
        fs::create_dir(t.0.join("b")).unwrap();
        let open = fs::OpenOptions::new().read(true).write(true).share_mode(0).open(&held).unwrap();
        let job = begin(carry(&[t.0.join(r"a\dir")], &t.0.join("b"), true), 0).unwrap();
        let until = |f: &dyn Fn(&Stage) -> bool| {
            let t = Instant::now();
            while !f(&job.seen().stage) {
                assert!(t.elapsed() < Duration::from_secs(20), "{:?}", job.seen());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until(&|s| matches!(s, Stage::Asking(_)));
        let Stage::Asking(Question::Failed(n, all)) = job.seen().stage else { panic!("{:?}", job.seen()) };
        assert_eq!((n, all), (1, vec![("dir".into(), tr("Something in it is open in another program").to_string())]));
        drop(open);
        job.answer(Reply::Yes);
        until(&|s| *s == Stage::Over);
        assert_eq!((t.read(r"b\dir\held.txt"), t.read(r"b\dir\free.txt"), t.0.join(r"a\dir").exists()), ("held".into(), "free".into(), false));
    }
    #[test]
    #[ignore = "Windows copies 600 MB in a folder of its own"]
    fn a_copy_waits_and_stops() {
        let _work = crate::folder::Work::watch();
        let t = Temp::new("waits");
        let big = t.0.join("big.bin");
        fs::write(&big, vec![7u8; 300 << 20]).unwrap();
        fs::copy(&big, t.0.join("big2.bin")).unwrap();
        fs::create_dir(t.0.join("to")).unwrap();
        let job = begin(carry(&[big, t.0.join("big2.bin")], &t.0.join("to"), false), 0).unwrap();
        let start = Instant::now();
        while job.seen().bytes.0 == 0 {
            assert!(start.elapsed() < Duration::from_secs(10) && job.seen().stage != Stage::Over, "{:?}", job.seen());
            std::thread::sleep(Duration::from_millis(2));
        }
        job.pause(true);
        std::thread::sleep(Duration::from_millis(500));
        let one = job.seen();
        std::thread::sleep(Duration::from_millis(700));
        let two = job.seen();
        assert_eq!((one.bytes, &two.stage), (two.bytes, &Stage::Working), "it does not wait");
        assert!(two.bytes.1 == 600 << 20 && two.items.1 == 2 && two.part > 0.0 && two.part < 1.0, "{two:?}");
        job.stop();
        let t = Instant::now();
        while job.seen().stage != Stage::Over {
            assert!(t.elapsed() < Duration::from_secs(5), "it does not stop");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
