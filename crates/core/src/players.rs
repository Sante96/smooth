//! Programs that play music and films without telling Windows what they play. Their windows say it in the title.

/// The program's file, its name, and what stands in its title beside the name of what is playing.
const KNOWN: [(&str, &str, &str); 15] = [
    ("mpv", "mpv", "mpv"),
    ("mpvnet", "mpv.net", "mpv"),
    ("vlc", "VLC", "vlc"),
    ("mpc-hc", "MPC-HC", "mpc-hc"),
    ("mpc-hc64", "MPC-HC", "mpc-hc"),
    ("mpc-be", "MPC-BE", "mpc-be"),
    ("mpc-be64", "MPC-BE", "mpc-be"),
    ("mpc-qt", "mpc-qt", "media player classic"),
    ("foobar2000", "foobar2000", "foobar2000"),
    ("potplayer", "PotPlayer", "potplayer"),
    ("potplayermini", "PotPlayer", "potplayer"),
    ("potplayermini64", "PotPlayer", "potplayer"),
    ("aimp", "AIMP", "aimp"),
    ("musicbee", "MusicBee", "musicbee"),
    ("winamp", "Winamp", "winamp"),
];
const ENDINGS: [&str; 24] =
    ["mp3", "flac", "ogg", "opus", "m4a", "wav", "wma", "aac", "aiff", "ape", "mka", "mkv", "mp4", "webm", "avi", "mov", "wmv", "m4v", "mpg", "mpeg", "ts", "m2ts", "flv", "3gp"];

fn known(exe: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let file = exe.rsplit('\\').next()?.to_lowercase();
    let stem = file.strip_suffix(".exe")?;
    KNOWN.iter().find(|k| k.0 == stem)
}
/// A name without the ending of music and films.
fn bare(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((n, end)) if ENDINGS.contains(&end.to_lowercase().as_str()) => n,
        _ => name,
    }
}
/// Whether a file is music or a film.
pub fn is_media(path: &str) -> bool {
    bare(path) != path
}
/// Whether a file, with this title inside it, is what a player calls `shown`.
pub fn same(shown: &str, path: &str, title: &str) -> bool {
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    shown == bare(file).trim() || shown == bare(title.trim())
}
/// The name of a program that may play something without saying so.
pub fn name(exe: &str) -> Option<&'static str> {
    known(exe).map(|k| k.1)
}
/// What such a program plays, going by the title of its window; `None` if nothing is open in it.
pub fn playing(exe: &str, title: &str) -> Option<String> {
    let mark = known(exe)?.2;
    let own = |s: &str| s.to_lowercase().contains(mark);
    let t = title.trim();
    // foobar2000 puts itself in brackets, the others behind a dash, whatever they are called in that language.
    let t = match (t.rfind(" ["), t.rfind(" - ")) {
        (Some(i), _) if t.ends_with(']') && own(&t[i..]) => &t[..i],
        (_, Some(i)) if own(&t[i..]) => &t[..i],
        // Alone, with its version perhaps: nothing is open.
        _ if t.to_lowercase().starts_with(mark) => "",
        _ => t,
    };
    let t = bare(t.trim());
    (!t.is_empty() && t != "No file").then(|| t.to_string())
}

/// Whether to show such a program rather than what Windows knows about. Each is playing or not, or not there at all.
/// Asked when one of them starts or stops, so what is playing comes up, and otherwise nothing changes.
pub fn prefer(quiet: Option<bool>, told: Option<bool>, now: bool) -> bool {
    match (quiet, told) {
        (None, _) => false,
        (_, None) => true,
        (Some(q), Some(t)) if q != t => q,
        _ => now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_say_what_is_playing() {
        let song = |exe: &str, t: &str| playing(&format!(r"C:\Apps\{exe}.exe"), t);
        for (exe, title, want) in [
            ("mpv", "Northern Lights.mp3 - mpv", "Northern Lights"),
            ("mpv", "Episode 1 - The Start.mkv - mpv", "Episode 1 - The Start"),
            ("vlc", "Film.mp4 - Lettore multimediale VLC", "Film"),
            ("VLC", "Vol. 2 - VLC media player", "Vol. 2"),
            ("mpc-hc64", "Film.mkv", "Film"),
            ("mpc-be64", "Film.avi - MPC-BE x64 1.7.2", "Film"),
            ("foobar2000", "The Quiet Hours - [First #01] Dawn  [foobar2000]", "The Quiet Hours - [First #01] Dawn"),
            ("PotPlayerMini64", "Film [1080p].mkv - PotPlayer", "Film [1080p]"),
        ] {
            assert_eq!(song(exe, title).as_deref(), Some(want), "{title}");
        }
        for (exe, title) in
            [("mpv", "No file - mpv"), ("mpv", "mpv"), ("vlc", "VLC media player"), ("foobar2000", "foobar2000 v1.6.16"), ("mpc-be64", "MPC-BE x64 1.7.2"), ("notepad", "Song.mp3 - Notepad")]
        {
            assert_eq!(song(exe, title), None, "{title}");
        }
        assert_eq!((name(r"C:\VLC\vlc.exe"), name("chrome.exe"), name("")), (Some("VLC"), None, None));
    }

    #[test]
    fn the_file_must_be_the_one_that_plays() {
        assert!(same("Dawn", r"D:\Music\Dawn.flac", "") && same("Dawn (Live)", r"D:\Music\03.flac", "Dawn (Live) "));
        assert!(!same("Dusk", r"D:\Music\Dawn.flac", "Dawn") && !same("Dusk", r"D:\Music\Dawn.flac", ""));
        assert!(is_media(r"D:\a.MP3") && !is_media("--fullscreen") && !is_media(r"D:\list.m3u"));
    }

    #[test]
    fn what_plays_comes_up() {
        assert!(prefer(Some(true), Some(false), false) && prefer(Some(false), None, false));
        assert!(!prefer(Some(false), Some(true), true) && !prefer(None, None, true));
        for now in [true, false] {
            assert_eq!((prefer(Some(true), Some(true), now), prefer(Some(false), Some(false), now)), (now, now));
        }
    }
}
