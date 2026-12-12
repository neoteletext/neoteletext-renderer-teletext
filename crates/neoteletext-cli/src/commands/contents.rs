//! `neottx contents FOLDER` (REQ-CLI-008, decision E.70 item 9): writes a
//! channel's `contents.txt` from the author's own folder of page files.
//!
//! The folder is listed and its files read, each within its bound, first;
//! then the sandbox is applied, as for every other command (REQ-SEC-017),
//! and only then is a byte of them checked or decoded, and the titles taken
//! from the decoded pages. Nothing is written but standard output and
//! standard error.
//!
//! Files are decoded one at a time, each into a store sized to what it can
//! hold, and only the listing's entries are kept from each: the memory a
//! folder costs beyond its files' bytes is one file's decoding and the
//! listing (TODO-7982).
//!
//! A page's folder belongs to the channel (REQ-1885): a page held only there
//! is found from its lowest sub-page's file. Any other folder is a channel of
//! its own and is not read.

use super::io_failure;
use super::picture::{MAX_PICTURED_PAGE_FILE, MAX_PICTURED_SUBPAGE_FILE};
use super::sandbox_closed;
use crate::ansi::{MosaicStyle, plain};
use neoteletext_app::bounded_file::read_bounded;
use neoteletext_app::input::{self, Options};
use neoteletext_app::session::Session;
use neoteletext_app::{Failure, exit};
use neoteletext_core::level1::Grid;
use neoteletext_core::types::PageAddress;
use neoteletext_formats::Item;
use neoteletext_web::channel::{self, ChannelFile};
use neoteletext_web::consts::DEFAULT_PAGE_LIMIT;
use neoteletext_web::contents::{MAX_BYTES, MAX_LINES, MAX_TITLE};
use neoteletext_web::subpages::{self, MAX_SUBPAGE_FILE};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The TTI command that gives a page's description (REQ-INP-013).
const DESCRIPTION_COMMAND: &str = "DE,";
/// Seconds in a day.
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

/// A page found, with what titles and dates it.
pub(super) struct Found {
    /// Its title, from its `DE` line or its first row that is not blank.
    pub title: String,
    modified: Option<SystemTime>,
    /// What is shown of it, kept only for the pages the command asked to
    /// keep; `None` also when it has no grid to show.
    pub kept: Option<Kept>,
}

/// What a page shows, kept from its file's decoding for a command that
/// writes it out (`neottx html --public`).
pub(super) struct Kept {
    /// Its grid, as `neottx render` composes it.
    pub grid: Grid,
    /// Its sub-page's ReGIS or NAPLPS picture, if its file carries one (PAR-8).
    pub picture: Option<crate::picture::PictureSource>,
}

/// A file of a channel's folder, read within its bound before the sandbox
/// and not yet looked at (REQ-SEC-017).
struct Unparsed {
    path: PathBuf,
    file: ChannelFile,
    modified: Option<SystemTime>,
    bytes: Vec<u8>,
}

/// A channel's folder, its files read before the sandbox; [`decode_folder`]
/// parses them after it.
pub(super) struct ReadFolder {
    files: Vec<Unparsed>,
    wanted: fn(PageAddress) -> bool,
    skipped: usize,
}

/// A channel's folder, decoded under the sandbox: the pages its command
/// wants, each from its page file, or from the bundle when it has none.
pub(super) struct Folder {
    /// The pages, with their titles.
    pub pages: BTreeMap<PageAddress, Found>,
    skipped: usize,
}

/// A file of the folder, decoded under the sandbox, until its pages are
/// taken from it.
struct Loaded {
    path: PathBuf,
    /// The page its name gives; `None` for `index.t42`.
    page: Option<PageAddress>,
    description: Option<String>,
    modified: Option<SystemTime>,
    /// What it decoded to.
    session: Session,
    /// The pictures its records carry, by page and sub-code (PAR-8).
    pictures: BTreeMap<(PageAddress, u16), crate::picture::PictureSource>,
}

/// The civil date of a day count since 1970-01-01 (H. Hinnant's
/// days-from-civil inverse, proleptic Gregorian calendar).
///
/// Every step is exact for any day count a file's time gives; the
/// saturating forms only bound a day count near `u64::MAX`, which no file
/// has, so the algorithm cannot panic on a hostile timestamp.
fn civil_date(days: u64) -> (u64, u64, u64) {
    // Shift the epoch to 0000-03-01, so leap days fall at the end of a
    // year: 719 468 days lie between that day and 1970-01-01.
    let shifted = days.saturating_add(719_468);
    // An era is 400 years of 146 097 days.
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era = day_of_era
        .saturating_sub(day_of_era / 1460)
        .saturating_add(day_of_era / 36_524)
        .saturating_sub(day_of_era / 146_096)
        / 365;
    let day_of_year = day_of_era.saturating_sub(
        year_of_era.saturating_mul(365).saturating_add(year_of_era / 4).saturating_sub(year_of_era / 100),
    );
    // Months counted from March, of 153 days per 5 months.
    let month_index = day_of_year.saturating_mul(5).saturating_add(2) / 153;
    let day = day_of_year.saturating_sub(month_index.saturating_mul(153).saturating_add(2) / 5).saturating_add(1);
    let month = if month_index < 10 { month_index.saturating_add(3) } else { month_index.saturating_sub(9) };
    let year = year_of_era.saturating_add(era.saturating_mul(400)).saturating_add(u64::from(month <= 2));
    (year, month, day)
}

/// A modification time as `YYYY-MM-DD` in UTC.
fn date(time: SystemTime) -> Option<String> {
    let seconds = time.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let (year, month, day) = civil_date(seconds / SECONDS_PER_DAY);
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

/// Text as a title: printable ASCII only, spaces collapsed, at most
/// [`MAX_TITLE`] characters.
fn title_text(text: &str) -> String {
    let printable: String = text.chars().map(|c| if c.is_ascii_graphic() { c } else { ' ' }).collect();
    let words = printable.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(MAX_TITLE).collect()
}

/// The first row of rows 1 to 23 of a grid that is not blank.
fn first_line(grid: &Grid) -> Option<String> {
    let text = plain(grid, false, MosaicStyle::Unicode16);
    text.lines().skip(1).take(23).map(title_text).find(|line| !line.is_empty())
}

/// The description of a TTI file, from its first `DE` line.
fn description(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let line = text.lines().find(|line| line.starts_with(DESCRIPTION_COMMAND))?;
    let title = title_text(line.get(DESCRIPTION_COMMAND.len()..)?);
    (!title.is_empty()).then_some(title)
}

/// The largest a file of a channel may be (REQ-1904): a page's or a
/// sub-page's T42 file with room for a picture's records after its
/// teletext packets (PAR-8).
const fn largest(file: ChannelFile) -> usize {
    match file {
        ChannelFile::SubPage { t42: true, .. } => MAX_PICTURED_SUBPAGE_FILE,
        ChannelFile::Page { t42: true, .. } => MAX_PICTURED_PAGE_FILE,
        _ => DEFAULT_PAGE_LIMIT,
    }
}

/// The most bytes of teletext packets a T42 file of a channel may hold,
/// whatever picture records follow them (REQ-1904, PAR-8); `None` for a
/// file that is not one.
const fn teletext_bound(file: ChannelFile) -> Option<usize> {
    match file {
        ChannelFile::SubPage { t42: true, .. } => Some(MAX_SUBPAGE_FILE),
        ChannelFile::Page { t42: true, .. } => Some(DEFAULT_PAGE_LIMIT),
        _ => None,
    }
}

/// Reads one file of the folder within its bound, before the sandbox; `None`,
/// with a diagnostic, when it cannot be read or is larger than it may be
/// (REQ-1904).
fn read_file(path: &Path, file: ChannelFile, modified: Option<SystemTime>) -> Option<Unparsed> {
    match read_bounded(path, largest(file)) {
        Ok(bytes) => Some(Unparsed { path: path.to_path_buf(), file, modified, bytes }),
        Err((_, message)) => {
            eprintln!("neottx: {}: skipped: {message}", path.display());
            None
        }
    }
}

/// The page slots a session needs to decode `bytes` without giving any page
/// way: no more than the packets they make, since every stored page is
/// begun by a header packet of its own, and no more than `options.pages`
/// (`--pages`), which bounds the store as it bounds every other command's.
///
/// A small file then costs a store of a few slots rather than `--pages` of
/// them, 4,096 by default, which is about 10 MB to empty for every file
/// (TODO-7982). The count is rounded up to a power of two, so that sessions
/// of a folder's files take back each other's storage (`Session::new`) from
/// at most one store of each of a few sizes, whose slots together are at
/// most twice the largest.
fn slots_for(options: &Options, bytes: &[u8]) -> Result<usize, Failure> {
    let mut packets = 0usize;
    input::pump(&mut &*bytes, input::reader(options, true).as_mut(), &mut |item| {
        if matches!(item, Item::Packet { .. }) {
            packets = packets.saturating_add(1);
        }
    })?;
    Ok(packets.max(1).checked_next_power_of_two().unwrap_or(usize::MAX).min(options.pages))
}

/// Checks and decodes one file read before the sandbox; `None`, with a
/// diagnostic, when it fails the check for its format (REQ-WEB-027) or
/// cannot be decoded.
fn decode(options: &Options, unparsed: Unparsed) -> Option<Loaded> {
    let Unparsed { path, file, modified, bytes } = unparsed;
    let report = |why: &str| eprintln!("neottx: {}: skipped: {why}", path.display());
    let (page, t42) = match file {
        ChannelFile::Page { page, t42 } | ChannelFile::SubPage { page, t42, .. } => (Some(page), t42),
        _ => (None, true),
    };
    let valid = if t42 { channel::is_t42(&bytes) } else { channel::is_tti(&bytes) };
    if !valid {
        report(if t42 { "not whole T42 packets" } else { "not a TTI page file" });
        return None;
    }
    if let Some(bound) = teletext_bound(file)
        && subpages::teletext_bytes(&bytes) > bound
    {
        report(&format!("its teletext packets are larger than {bound} bytes"));
        return None;
    }
    let file_options = Options { input: path.to_string_lossy().into_owned(), ..options.clone() };
    let file_options = match slots_for(&file_options, &bytes) {
        Ok(pages) => Options { pages, ..file_options },
        Err((_, message)) => {
            report(&message);
            return None;
        }
    };
    match input::load_from(&file_options, &mut bytes.as_slice()) {
        Ok(session) => {
            // A retired picture record is reported, and the page is kept
            // without its picture (DEC-7716 item 8, DEC-7792 item 8).
            let pictures = if t42 { crate::picture::pictures_in_t42(&bytes) } else { Ok(BTreeMap::new()) };
            let pictures = pictures.unwrap_or_else(|why| {
                report(&why);
                BTreeMap::new()
            });
            let description = if t42 { None } else { description(&bytes) };
            Some(Loaded { path, page, description, modified, session, pictures })
        }
        Err((_, message)) => {
            report(&message);
            None
        }
    }
}

/// The file of a page's folder that stands for the page: its lowest sub-page's.
/// Only the lowest is kept, so a folder of any length costs no memory.
fn first_sub_page(folder: &Path, number: &str) -> Option<(PathBuf, ChannelFile, Option<SystemTime>)> {
    let lowest = |file: ChannelFile| match file {
        ChannelFile::SubPage { subcode, t42, .. } => Some((subcode, !t42)),
        _ => None,
    };
    let mut first: Option<(PathBuf, ChannelFile, Option<SystemTime>)> = None;
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(|file| format!("{number}/{file}")) else { continue };
        let Some(file) = ChannelFile::from_name(&name).filter(|&file| lowest(file).is_some()) else { continue };
        if first.as_ref().is_none_or(|(_, held, _)| lowest(file) < lowest(*held)) {
            first = Some((entry.path(), file, entry.metadata().and_then(|metadata| metadata.modified()).ok()));
        }
    }
    first
}

/// Reads, without parsing, the page files of `wanted` and the bundle of
/// `options.input`, the channel's folder, each within its bound. Only the
/// folder's own files and its pages' folders count: any other folder is a
/// channel of its own.
pub(super) fn read_folder(options: &Options, wanted: fn(PageAddress) -> bool) -> Result<ReadFolder, Failure> {
    let folder = Path::new(&options.input);
    let listing = std::fs::read_dir(folder).map_err(|error| io_failure(folder, error))?;
    let mut files: Vec<(PathBuf, ChannelFile, Option<SystemTime>)> = Vec::new();
    let mut page_folders: Vec<(PathBuf, PageAddress)> = Vec::new();
    for entry in listing.flatten() {
        let name = entry.file_name();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            if let Some(page) = name.to_str().and_then(channel::page_folder).filter(|&page| wanted(page)) {
                page_folders.push((entry.path(), page));
            }
            continue;
        }
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let file = match name.to_str().and_then(ChannelFile::from_name) {
            Some(file @ ChannelFile::Page { page, .. }) if wanted(page) => file,
            Some(file @ ChannelFile::Bundle) => file,
            _ => continue,
        };
        let modified = entry.metadata().and_then(|metadata| metadata.modified()).ok();
        files.push((entry.path(), file, modified));
    }
    // A page file wins over its folder: it holds the page, or its first sub-page.
    let held: BTreeSet<PageAddress> = files
        .iter()
        .filter_map(|(_, file, _)| match file {
            ChannelFile::Page { page, .. } => Some(*page),
            _ => None,
        })
        .collect();
    for (path, page) in page_folders.iter().filter(|(_, page)| !held.contains(page)) {
        files.extend(first_sub_page(path, &String::from_utf8_lossy(&page.ascii())));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut read = ReadFolder { files: Vec::new(), wanted, skipped: 0 };
    for (path, file, modified) in &files {
        match read_file(path, *file, *modified) {
            Some(unparsed) => read.files.push(unparsed),
            None => read.skipped = read.skipped.saturating_add(1),
        }
    }
    Ok(read)
}

/// Checks and decodes the files [`read_folder`] read, one at a time, and
/// takes from each the pages `wanted` names, with their titles, and what
/// `keep` names is shown of them. Called under the sandbox, since this is
/// where outside bytes are first parsed (REQ-SEC-017).
pub(super) fn decode_folder(options: &Options, read: ReadFolder, keep: &dyn Fn(PageAddress) -> bool) -> Folder {
    let ReadFolder { files, wanted, skipped } = read;
    let mut folder = Folder { pages: BTreeMap::new(), skipped };
    for unparsed in files {
        // Each file's decoding, and its bytes, end before the next begins.
        match decode(options, unparsed) {
            Some(mut file) => take_pages(&mut folder, &mut file, wanted, keep),
            None => folder.skipped = folder.skipped.saturating_add(1),
        }
    }
    folder
}

/// Takes into `folder` the pages `file` holds that `wanted` names: a page
/// file gives its own page, and the bundle every page it holds that no page
/// file gives.
fn take_pages(
    folder: &mut Folder,
    file: &mut Loaded,
    wanted: fn(PageAddress) -> bool,
    keep: &dyn Fn(PageAddress) -> bool,
) {
    let held: Vec<PageAddress> = if let Some(page) = file.page {
        vec![page]
    } else {
        let mut all: Vec<PageAddress> = file.session.pages().iter().map(|stored| stored.key.address).collect();
        all.dedup();
        all
    };
    for page in held.into_iter().filter(|&page| wanted(page)) {
        // A page file wins over the bundle for its own page.
        if file.page.is_none() && folder.pages.contains_key(&page) {
            continue;
        }
        let Some(key) = file.session.pages().iter().find(|stored| stored.key.address == page).map(|stored| stored.key)
        else {
            eprintln!("neottx: {}: skipped: it does not hold its page", file.path.display());
            folder.skipped = folder.skipped.saturating_add(1);
            continue;
        };
        let grid = file.session.grid(key, None);
        let line = grid.as_ref().and_then(first_line);
        let title = file
            .description
            .clone()
            .or(line)
            .unwrap_or_else(|| format!("Page {}", String::from_utf8_lossy(&page.ascii())));
        let kept = grid.filter(|_| keep(page)).map(|grid| {
            // Only this page's pictures: the bundle carries every page's.
            let own = file.pictures.iter().filter(|((address, _), _)| *address == page);
            let pictures = own.map(|(at, source)| (*at, source.clone())).collect();
            Kept { grid, picture: super::picture::picture_of(pictures, page, key.subcode) }
        });
        folder.pages.insert(page, Found { title, modified: file.modified, kept });
    }
}

/// The failure of a command that skipped files, if it did.
pub(super) fn skipped_files(folder: &Folder) -> Result<(), Failure> {
    if folder.skipped > 0 {
        return Err((exit::CHECK_ERRORS, format!("{} file(s) skipped", folder.skipped)));
    }
    Ok(())
}

/// `neottx contents FOLDER`.
pub fn contents(options: &Options) -> Result<(), Failure> {
    let read = read_folder(options, |page| page.page.is_decimal())?;
    sandbox_closed(options.no_sandbox)?;
    let folder = decode_folder(options, read, &|_| false);
    let pages = &folder.pages;
    let mut listing = Listing::default();
    let mut magazine = None;
    for (page, found) in pages {
        let heading = if magazine == Some(page.magazine) {
            String::new()
        } else {
            let title = PageAddress::from_mpp(u16::from(page.magazine.number()) << 8)
                .and_then(|first| pages.get(&first))
                .map_or_else(|| format!("Magazine {}", page.magazine.number()), |first| first.title.clone());
            format!("s\t{title}\n")
        };
        let number = String::from_utf8_lossy(&page.ascii()).into_owned();
        let dated = found.modified.and_then(date).map(|date| format!("\t{date}")).unwrap_or_default();
        let entry = format!("{heading}p\t{number}\t{}{dated}\n", found.title);
        if !listing.push(&entry) {
            eprintln!(
                "contents stopped before page {number}: listing it would pass the {MAX_BYTES} bytes or {MAX_LINES} \
                 lines a contents file may hold (REQ-WEB-025)"
            );
            listing.write();
            return Err((exit::CHECK_ERRORS, format!("contents stopped before page {number}")));
        }
        magazine = Some(page.magazine);
    }
    listing.write();
    skipped_files(&folder)
}

/// The contents written so far, kept within what the contents reader of
/// REQ-WEB-025 takes whole: a larger file would be refused entire.
#[derive(Default)]
struct Listing {
    text: String,
    lines: usize,
}

impl Listing {
    /// Adds `entry`, whole lines, unless it would take the file past the
    /// reader's limits; false when it would.
    fn push(&mut self, entry: &str) -> bool {
        let lines = self.lines.saturating_add(entry.matches('\n').count());
        if self.text.len().saturating_add(entry.len()) > MAX_BYTES || lines > MAX_LINES {
            return false;
        }
        self.text.push_str(entry);
        self.lines = lines;
        true
    }

    fn write(&self) {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(self.text.as_bytes());
        let _ = out.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_civil() {
        assert_eq!(civil_date(0), (1970, 1, 1));
        // 2000-02-29, a leap day in a year divisible by 400.
        assert_eq!(civil_date(11_016), (2000, 2, 29));
        assert_eq!(civil_date(20_738), (2026, 10, 12));
    }

    #[test]
    fn titles_are_printable_and_short() {
        assert_eq!(title_text("  NEWS \u{1fb00} INDEX  "), "NEWS INDEX");
        assert_eq!(title_text(&"x".repeat(MAX_TITLE + 8)).len(), MAX_TITLE);
        assert_eq!(description(b"DE,  Weather today \r\nPN,10000\r\n").as_deref(), Some("Weather today"));
    }
}
