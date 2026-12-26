//! What a file looks like inside, without opening it.
use crate::image::{self, Pixels};
use crate::util::{self, take};
use std::io::Read;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;
use windows::core::*;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Foundation::{Size, TimeSpan, TypedEventHandler};
use windows::Graphics::Imaging::BitmapEncoder;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerSurface};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::UI::Composition::Compositor;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::UI::Shell::Common::{PERCEIVED, PERCEIVED_TYPE_AUDIO, PERCEIVED_TYPE_VIDEO};
use windows::Win32::UI::Shell::*;

pub enum Inside {
    /// The picture, a page, a frame of the film.
    Picture(Pixels),
    Text(String),
    /// Nothing can be seen of it but its icon.
    Icon(Pixels),
}

/// `px`: how large a picture may become. With it comes what Windows has to say about the file, line by line.
pub fn look(path: &str, px: i32) -> (Option<Inside>, String) {
    let Ok(f) = (unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None) }) else { return (None, String::new()) };
    let about = unsafe { f.BindToHandler::<_, IQueryInfo>(None, &BHID_SFUIObject).and_then(|q| q.GetInfoTip(QITIPF_DEFAULT)) }.map(take).unwrap_or_default();
    let inside = text(path).map(Inside::Text);
    // The picture of a folder is a small one in the middle of nothing.
    let folder = std::path::Path::new(path).is_dir();
    let inside = inside.or_else(|| shot(&f, px, SIIGBF_THUMBNAILONLY).filter(|_| !folder).map(Inside::Picture));
    let inside = inside.or_else(|| shot(&f, 256, if folder { SIIGBF_RESIZETOFIT } else { SIIGBF_ICONONLY }).map(Inside::Icon));
    (inside, about)
}
fn shot(f: &IShellItem, px: i32, how: SIIGBF) -> Option<Pixels> {
    unsafe {
        let b = f.cast::<IShellItemImageFactory>().ok()?.GetImage(SIZE { cx: px, cy: px }, how).ok()?;
        let p = image::from_hbitmap(b);
        let _ = DeleteObject(b.into());
        p
    }
}
/// A picture with all there is to see, for somebody who looks closely.
pub fn closer(path: &str) -> Option<Pixels> {
    // shortcut: at most this many pixels on a side, some 60 MB. Larger ones would have to be read in pieces.
    const MOST: i32 = 4096;
    shot(&unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None) }.ok()?, MOST, SIIGBF_THUMBNAILONLY)
}
/// Whether this is a file that can be read at once. One that is only in the cloud would be fetched for it.
fn near(path: &str) -> bool {
    use std::os::windows::fs::MetadataExt;
    // Offline, or recalled when it is opened or read.
    const AWAY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0 && m.file_attributes() & AWAY == 0)
}
/// The beginning of a file, if it is text.
fn text(path: &str) -> Option<String> {
    // shortcut: what comes after this much is not shown. It would have to be read while one scrolls.
    const MOST: u64 = 512 << 10;
    if !near(path) {
        return None;
    }
    let mut b = vec![];
    let mut f = std::fs::File::open(path).ok()?;
    // Most files are something else, and that shows at once.
    f.by_ref().take(4 << 10).read_to_end(&mut b).ok()?;
    readable(&b)?;
    f.take(MOST - b.len() as u64).read_to_end(&mut b).ok()?;
    readable(&b)
}
fn ends(path: &str) -> String {
    std::path::Path::new(path).extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// Which page of a document is wanted, and how wide.
pub type Wish = (u32, u32);
/// Read a document page by page, until nobody can ask for one any more. `first` hears how large the pages are.
pub fn pages(path: &str, first: impl FnOnce(Vec<(f32, f32)>, Sender<Wish>), page: impl Fn(u32, Pixels)) -> Result<()> {
    if ends(path) != ".pdf" || !near(path) {
        return Ok(());
    }
    // shortcut: no more pages than these. Their sizes are asked one by one, that would take long.
    const MOST: u32 = 1000;
    let doc = PdfDocument::LoadFromFileAsync(&StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?)?.join()?;
    let sizes = (0..doc.PageCount()?.min(MOST)).map(|i| doc.GetPage(i)?.Size().map(|s| (s.Width, s.Height))).collect::<Result<Vec<_>>>()?;
    if sizes.is_empty() {
        return Ok(());
    }
    let (ask, asked) = channel::<Wish>();
    first(sizes, ask);
    for (i, w) in asked {
        let draw = || -> Result<Pixels> {
            let (to, how) = (InMemoryRandomAccessStream::new()?, PdfPageRenderOptions::new()?);
            how.SetDestinationWidth(w)?;
            how.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
            doc.GetPage(i)?.RenderWithOptionsToStreamAsync(&to, &how)?.join()?;
            let n = to.Size()? as u32;
            let r = DataReader::CreateDataReader(&to.GetInputStreamAt(0)?)?;
            r.LoadAsync(n)?.join()?;
            let mut b = vec![0; n as usize];
            r.ReadBytes(&mut b)?;
            image::decode(&b, w.max(8192))
        };
        if let Ok(p) = draw() {
            page(i, p);
        }
    }
    Ok(())
}

/// A film or a song that can be played.
pub struct Film {
    player: MediaPlayer,
    /// Nothing if there is only sound.
    pub size: Option<(u32, u32)>,
    /// In seconds.
    pub long: f64,
}
impl Film {
    /// Takes as long as it takes to read its beginning.
    pub fn open(path: &str) -> Option<Film> {
        let kind = unsafe {
            // It writes to the second without asking whether one wants to know.
            let (mut kind, mut how) = (PERCEIVED::default(), 0);
            AssocGetPerceivedType(&HSTRING::from(ends(path)), &mut kind, &mut how, None).ok()?;
            kind
        };
        if !matches!(kind, PERCEIVED_TYPE_AUDIO | PERCEIVED_TYPE_VIDEO) || !near(path) {
            return None;
        }
        let open = || -> Result<Option<Film>> {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
            let player = MediaPlayer::new()?;
            // It is none of the players that the bar and the keys of the keyboard speak to.
            player.CommandManager()?.SetIsEnabled(false)?;
            let (done, end) = channel();
            let fail = done.clone();
            player.MediaOpened(&TypedEventHandler::new(move |_, _| {
                let _ = done.send(true);
                Ok(())
            }))?;
            player.MediaFailed(&TypedEventHandler::new(move |_, _| {
                let _ = fail.send(false);
                Ok(())
            }))?;
            player.SetSource(&MediaSource::CreateFromStorageFile(&file)?)?;
            let mut f = Film { player, size: None, long: 0.0 };
            if end.recv_timeout(Duration::from_secs(10)) != Ok(true) {
                return Ok(None);
            }
            let s = f.player.PlaybackSession()?;
            f.long = s.NaturalDuration()?.Duration as f64 / 1e7;
            f.size = Some((s.NaturalVideoWidth()?, s.NaturalVideoHeight()?)).filter(|s| s.0 > 0 && s.1 > 0);
            Ok(Some(f))
        };
        open().ok().flatten()
    }
    /// What it shows, for as long as this is kept.
    pub fn screen(&self, c: &Compositor) -> Result<MediaPlayerSurface> {
        let (w, h) = self.size.unwrap_or((1, 1));
        self.player.SetSurfaceSize(Size { Width: w as f32, Height: h as f32 })?;
        self.player.GetSurface(c)
    }
    pub fn play(&self, on: bool) {
        let _ = if on { self.player.Play() } else { self.player.Pause() };
    }
    /// Whether it has come to its end and stopped there.
    pub fn over(&self) -> bool {
        self.at() > self.long - 0.3 && self.player.PlaybackSession().and_then(|s| s.PlaybackState()).is_ok_and(|s| s == MediaPlaybackState::Paused)
    }
    /// Where it is, in seconds.
    pub fn at(&self) -> f64 {
        self.player.PlaybackSession().and_then(|s| s.Position()).map_or(0.0, |t| t.Duration as f64 / 1e7)
    }
    pub fn seek(&self, to: f64) {
        let to = TimeSpan { Duration: (to.clamp(0.0, self.long) * 1e7) as i64 };
        let _ = self.player.PlaybackSession().and_then(|s| s.SetPosition(to));
    }
    pub fn muted(&self) -> bool {
        self.player.IsMuted().unwrap_or_default()
    }
    pub fn mute(&self, on: bool) {
        let _ = self.player.SetIsMuted(on);
    }
}
impl Drop for Film {
    fn drop(&mut self) {
        let _ = self.player.Pause();
        let p = self.player.clone();
        // Letting go of the file may take a while.
        util::thread("film", move || drop(p.Close()));
    }
}

fn readable(b: &[u8]) -> Option<String> {
    if let Some(wide) = b.strip_prefix(&[0xff, 0xfe]) {
        return Some(String::from_utf16_lossy(&wide.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()));
    }
    let b = b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b);
    if b.starts_with(b"%PDF") || b.starts_with(b"{\\rtf") || b.iter().any(|c| *c < 32 && !matches!(c, b'\t' | b'\r' | b'\n' | 12 | 27)) {
        return None;
    }
    Some(match std::str::from_utf8(b) {
        Ok(s) => s.into(),
        // The last letter was cut in two.
        Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into(),
        // From the time before: one byte for every letter.
        Err(_) => b.iter().map(|c| *c as char).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::readable;

    #[test]
    fn text_is_told_from_the_rest() {
        let t = |b: &[u8]| readable(b);
        assert_eq!(t(b"one\r\n\ttwo").as_deref(), Some("one\r\n\ttwo"));
        assert_eq!(t("\u{feff}perché".as_bytes()).as_deref(), Some("perché"));
        assert_eq!(t(&"perché".as_bytes()[..6]).as_deref(), Some("perch"));
        assert_eq!(t(b"perch\xe9 no").as_deref(), Some("perché no"));
        assert_eq!(t(&[0xff, 0xfe, b'a', 0, b'b', 0]).as_deref(), Some("ab"));
        assert_eq!((t(b"%PDF-1.7\nabc"), t(b"MZ\x90\0\x03")), (None, None));
    }
}
