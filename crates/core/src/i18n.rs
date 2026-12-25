//! English is the source language; the key is the English text itself.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tongue {
    #[default]
    En,
    Pl,
    It,
}
static TONGUE: AtomicU8 = AtomicU8::new(Tongue::En as u8);

pub fn set(t: Tongue) {
    TONGUE.store(t as u8, Ordering::Relaxed);
}
pub fn tongue() -> Tongue {
    [Tongue::En, Tongue::Pl, Tongue::It][TONGUE.load(Ordering::Relaxed) as usize]
}
impl Tongue {
    /// From the name of a language or a locale: `it`, `it-IT`.
    pub fn of(name: &str) -> Option<Tongue> {
        [Tongue::En, Tongue::Pl, Tongue::It].into_iter().find(|t| name.split('-').next() == Some(t.code()))
    }
    pub fn code(self) -> &'static str {
        match self {
            Tongue::En => "en",
            Tongue::Pl => "pl",
            Tongue::It => "it",
        }
    }
}

type Table = HashMap<&'static str, &'static str>;
fn table(t: Tongue) -> Option<&'static Table> {
    static PL: OnceLock<Table> = OnceLock::new();
    static IT: OnceLock<Table> = OnceLock::new();
    let (table, text) = match t {
        Tongue::En => return None,
        Tongue::Pl => (&PL, include_str!("pl.txt")),
        Tongue::It => (&IT, include_str!("it.txt")),
    };
    Some(table.get_or_init(|| text.lines().filter_map(|l| l.split_once(" = ")).collect()))
}

pub fn tr(en: &'static str) -> &'static str {
    table(tongue()).and_then(|t| t.get(en).copied()).unwrap_or(en)
}
/// Whether every language has it.
pub fn known(en: &str) -> bool {
    [Tongue::Pl, Tongue::It].into_iter().filter_map(table).all(|t| t.contains_key(en))
}
/// A number the way it is written here: `1.5` or `1,5`.
pub fn decimal(s: String) -> String {
    if tongue() == Tongue::En {
        s
    } else {
        s.replace('.', ",")
    }
}

/// `n` of something, with Polish and Italian plural forms: `plural(5, "app", "apps", ["aplikacja", "aplikacje", "aplikacji"], ["app", "app"])`.
pub fn plural(n: u64, one: &str, many: &str, pl: [&str; 3], it: [&str; 2]) -> String {
    let word = match (tongue(), n) {
        (Tongue::Pl, 1) => pl[0],
        (Tongue::Pl, _) if matches!(n % 10, 2..=4) && !(12..=14).contains(&(n % 100)) => pl[1],
        (Tongue::Pl, _) => pl[2],
        (Tongue::It, 1) => it[0],
        (Tongue::It, _) => it[1],
        (Tongue::En, 1) => one,
        (Tongue::En, _) => many,
    };
    format!("{n} {word}")
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_PL: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
const MONTHS_PL_NOM: [&str; 12] = ["Styczeń", "Luty", "Marzec", "Kwiecień", "Maj", "Czerwiec", "Lipiec", "Sierpień", "Wrzesień", "Październik", "Listopad", "Grudzień"];
const MONTHS_IT: [&str; 12] = ["Gennaio", "Febbraio", "Marzo", "Aprile", "Maggio", "Giugno", "Luglio", "Agosto", "Settembre", "Ottobre", "Novembre", "Dicembre"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_PL: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const DAYS_IT: [&str; 7] = ["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"];
const SHORT_PL: [&str; 7] = ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."];

pub fn weekday(w: usize) -> &'static str {
    match tongue() {
        Tongue::En => DAYS[w % 7],
        Tongue::Pl => DAYS_PL[w % 7],
        Tongue::It => DAYS_IT[w % 7],
    }
}
pub fn weekday_short(w: usize) -> &'static str {
    match tongue() {
        Tongue::En => &DAYS[w % 7][..3],
        Tongue::Pl => SHORT_PL[w % 7],
        Tongue::It => &DAYS_IT[w % 7][..3],
    }
}
pub fn month(m: u8) -> &'static str {
    let i = (m.max(1) as usize - 1) % 12;
    match tongue() {
        Tongue::En => MONTHS[i],
        Tongue::Pl => MONTHS_PL_NOM[i],
        Tongue::It => MONTHS_IT[i],
    }
}
/// Polish and Italian names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `czwartek, 24 grudnia` / `giovedì 24 dicembre`.
pub fn long_date(d: crate::date::Date) -> String {
    let i = (d.m.max(1) as usize - 1) % 12;
    let day = weekday(d.weekday());
    match tongue() {
        Tongue::En => format!("{day}, {} {}", MONTHS[i], d.d),
        Tongue::Pl => format!("{day}, {} {}", d.d, MONTHS_PL[i]),
        Tongue::It => format!("{day} {} {}", d.d, MONTHS_IT[i].to_lowercase()),
    }
}

/// The language is one for the whole process: tests that change it, or count on it, take turns.
#[cfg(test)]
pub(crate) static SPEAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plurals_and_dates() {
        let _turn = SPEAKING.lock();
        let p = ["plik", "pliki", "plików"];
        let f = |n| plural(n, "file", "files", p, ["documento", "documenti"]);
        assert_eq!((f(1), f(2)), ("1 file".into(), "2 files".into()));
        set(Tongue::Pl);
        assert_eq!((0..7).map(|d| capital(weekday(d))).collect::<String>(), "PoniedziałekWtorekŚrodaCzwartekPiątekSobotaNiedziela");
        assert_eq!([f(1), f(3), f(5), f(12), f(22)], ["1 plik", "3 pliki", "5 plików", "12 plików", "22 pliki"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "czwartek, 24 grudnia");
        set(Tongue::It);
        assert_eq!([f(0), f(1), f(21)], ["0 documenti", "1 documento", "21 documenti"].map(String::from));
        assert_eq!((0..7).map(weekday_short).collect::<String>(), "lunmarmergiovensabdom");
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "giovedì 24 dicembre");
        assert_eq!((month(5), tr("Close"), decimal("1.5".into())), ("Maggio", "Chiudi", "1,5".into()));
        set(Tongue::En);
        assert_eq!((tr("Close"), decimal("1.5".into())), ("Close", "1.5".into()));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "Thursday, December 24");
    }
    #[test]
    fn languages() {
        assert_eq!(["it-IT", "it", "pl-PL", "en-GB", "de-DE", ""].map(Tongue::of), [Some(Tongue::It), Some(Tongue::It), Some(Tongue::Pl), Some(Tongue::En), None, None]);
        let holes = |s: &str| s.matches("{}").count();
        for t in [Tongue::Pl, Tongue::It] {
            for (en, own) in table(t).unwrap() {
                assert!(!own.is_empty() && holes(en) == holes(own), "{en} = {own}");
            }
        }
        assert_eq!(table(Tongue::Pl).unwrap().len(), table(Tongue::It).unwrap().len());
    }
}
