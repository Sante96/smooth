//! Searching below a folder, the way Windows does it: with its index where there is one, and with the words it knows, such as
//! `*.pdf` or `size:>10mb`.
use smooth_core::date::Date;
use smooth_core::files::{by_name, Asked};
use windows::core::*;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Storage::EnhancedStorage::{PKEY_DateModified, PKEY_ItemFolderPathDisplayNarrow, PKEY_ItemNameDisplay, PKEY_Size};
use windows::Win32::System::Com::*;
use windows::Win32::System::Search::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::*;

/// Whether Windows keeps an index of what is in this folder.
fn indexed(base: &IShellItem) -> bool {
    unsafe {
        let p = base.GetDisplayName(SIGDN_FILESYSPATH).map(crate::util::take);
        p.and_then(|p| {
            let all: ISearchManager = CoCreateInstance(&CSearchManager, None, CLSCTX_LOCAL_SERVER)?;
            all.GetCatalog(w!("SystemIndex"))?.GetCrawlScopeManager()?.IncludedInCrawlScope(&HSTRING::from(format!("file:///{}\\", p.trim_end_matches('\\'))))
        })
        .is_ok_and(|b| b.as_bool())
    }
}

/// A folder that is nowhere, with all that fits this in `base` and below.
pub(crate) fn results(base: &IShellItem, what: &Asked) -> Result<IShellItem> {
    unsafe {
        let all: IQueryParserManager = CoCreateInstance(&QueryParserManager, None, CLSCTX_INPROC_SERVER)?;
        let parser: IQueryParser = all.CreateLoadedParser(w!("SystemIndex"), GetUserDefaultUILanguage())?;
        // No whole sentences, but the beginning of a word is enough.
        all.InitializeOptions(false, true, &parser)?;
        // Without an index Windows asks every file for all it knows about itself, which takes ten times as long as its name.
        let words = if indexed(base) { None } else { by_name(&what.words) }.unwrap_or_else(|| what.words.clone());
        let more = what.sift.query(Date::of(crate::util::local_now()));
        let ask = if more.is_empty() || words.is_empty() { words + &more } else { format!("({words}) {more}") };
        // Also its name: to Windows two of the same name are the same, and it stays where it is.
        let ask = HSTRING::from(ask);
        let asked = parser.Parse(&ask, None)?;
        let mut what = None;
        asked.GetQuery(Some(&mut what), None)?;
        // For words like "yesterday".
        let what = asked.Resolve(what.as_ref(), SQRO_DONT_SPLIT_WORDS, Some(&GetLocalTime()))?;
        let f: ISearchFolderItemFactory = CoCreateInstance(&SearchFolderItemFactory, None, CLSCTX_INPROC_SERVER)?;
        f.SetDisplayName(&ask)?;
        f.SetScope(&SHCreateShellItemArrayFromShellItem::<_, IShellItemArray>(base)?)?;
        f.SetCondition(&what)?;
        f.SetVisibleColumns(&[PKEY_ItemNameDisplay, PKEY_ItemFolderPathDisplayNarrow, PKEY_DateModified, PKEY_Size])?;
        f.GetShellItem()
    }
}
