//! What a file looks like inside, without opening it.
use crate::image::{self, Pixels};
use crate::util::take;
use std::io::Read;
use windows::core::*;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::DeleteObject;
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
    let shot = |px, how| unsafe {
        let b = f.cast::<IShellItemImageFactory>().ok()?.GetImage(SIZE { cx: px, cy: px }, how).ok()?;
        let p = image::from_hbitmap(b);
        let _ = DeleteObject(b.into());
        p
    };
    let inside = text(path).map(Inside::Text).or_else(|| shot(px, SIIGBF_THUMBNAILONLY).map(Inside::Picture)).or_else(|| shot(256, SIIGBF_ICONONLY).map(Inside::Icon));
    (inside, about)
}
/// The beginning of a file, if it is text. One that is only in the cloud would be fetched for it, so not of those.
fn text(path: &str) -> Option<String> {
    use std::os::windows::fs::MetadataExt;
    // Offline, or recalled when it is opened or read.
    const AWAY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    let m = std::fs::metadata(path).ok()?;
    if !m.is_file() || m.len() == 0 || m.file_attributes() & AWAY != 0 {
        return None;
    }
    let mut b = vec![];
    std::fs::File::open(path).ok()?.take(64 << 10).read_to_end(&mut b).ok()?;
    readable(&b)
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
