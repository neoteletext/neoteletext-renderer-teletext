//! Channels: a channel is a folder on a web server (decision E.70,
//! REQ-WEB-018, REQ-WEB-019, REQ-WEB-023, REQ-WEB-027).
//!
//! A channel's address is an `http` or `https` address whose path ends in
//! `/`. Its files have fixed names in that folder. This module holds the
//! rules every part of the program shares: which addresses name a channel,
//! which file names a channel has, whether an address lies inside a
//! channel, and the checks a channel's file must pass for the format its
//! name says.
//!
//! The folder rules are checked on the address as written, before the
//! strict parser of REQ-WEB-016 removes `.` and `..` segments, because an
//! address that needs repairing is refused, never repaired (REQ-WEB-023).

use neoteletext_core::consts::PACKET_BYTES;
use neoteletext_core::ecc::hamming84;
use neoteletext_core::types::{PageAddress, ScriptName, SoundName, SubCode};

use crate::bytes::{Overflow, Writer};
use crate::map::SUBPAGE_MARK;
use crate::subpages::{PartNumber, parse_subcode, write_subcode};
use crate::url::{FRAGMENT_MARK, QUERY_MARK, Scheme, Url, UrlError};

/// A channel's entry file: its settings, as JSON (REQ-WEB-024). The owner
/// expects this name to change (neoteletext-common's DEC-1726 item 5).
pub const SETTINGS_FILE: &str = "channel.ttx";
/// The channel's bundle of pages (REQ-WEB-019).
pub const BUNDLE_FILE: &str = "index.t42";
/// The channel's contents (REQ-WEB-025).
pub const CONTENTS_FILE: &str = "contents.txt";
/// The channel's live connection, always at this name in its folder
/// (neoteletext-common's REQ-1693 item 2).
pub const PUSH_NAME: &str = "push";
/// The extension of a page file in TTI (REQ-INP-013).
pub const TTI_EXTENSION: &str = ".tti";
/// The extension of a page file in T42 (REQ-INP-002).
pub const T42_EXTENSION: &str = ".t42";
/// The extension of a part of a page's list of sub-pages (REQ-1888).
pub const SUBPAGES_EXTENSION: &str = ".sub";
/// Between a page's folder and a file in it, the same mark that stands between
/// a page and a sub-page in an address, so that a file's path is its address
/// (DEC-2116).
const PAGE_FOLDER_MARK: u8 = SUBPAGE_MARK;
/// The longest of the fixed file names of a channel: `NNN/SSSS.t42` and
/// `contents.txt` are twelve characters.
const MAX_FIXED_FILE_NAME: usize = PAGE_DIGITS + 1 + crate::subpages::SUBCODE_DIGITS + T42_EXTENSION.len();
/// The longest file name of a channel: a script's or a sound file's, each
/// longer than every fixed name.
pub const MAX_FILE_NAME: usize =
    max_of(neoteletext_core::consts::MAX_SCRIPT_NAME, neoteletext_core::consts::MAX_SOUND_NAME);

/// The larger of two lengths, for a constant.
const fn max_of(first: usize, second: usize) -> usize {
    if first > second { first } else { second }
}
const _: () = assert!(MAX_FIXED_FILE_NAME <= MAX_FILE_NAME, "every file name of a channel fits the longest");
/// The most segments a folder path may have (REQ-WEB-023).
pub const MAX_SEGMENTS: usize = 8;
/// The longest segment of a folder path.
pub const MAX_SEGMENT: usize = 64;
/// The longest folder path, slashes included.
pub const MAX_FOLDER_PATH: usize = 256;
/// Digits of a page number in a file name.
pub(crate) const PAGE_DIGITS: usize = 3;
/// The command that starts a page in a TTI file (REQ-INP-013).
const TTI_PAGE_COMMAND: &[u8] = b"PN,";

/// Why an address is not a channel's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChannelError {
    /// The strict parser refused it.
    Address(UrlError),
    /// Only `http` and `https` lead to channels.
    Scheme,
    /// A channel's address has no query.
    Query,
    /// A segment holds a character outside the unreserved set of RFC 3986
    /// section 2.3, including `%`.
    Character,
    /// An empty segment: a doubled slash.
    EmptySegment,
    /// A segment that is only dots, such as `.` or `..`.
    DotSegment,
    /// A segment longer than [`MAX_SEGMENT`].
    LongSegment,
    /// More than [`MAX_SEGMENTS`] segments.
    TooDeep,
    /// A path longer than [`MAX_FOLDER_PATH`].
    TooLong,
    /// The last segment is not one of a channel's file names.
    NotChannelFile,
}

/// A file of a channel (REQ-WEB-019).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChannelFile {
    /// `NNN.tti` or `NNN.t42`.
    Page {
        /// The page.
        page: PageAddress,
        /// The file is T42; otherwise TTI.
        t42: bool,
    },
    /// `NNN/SSSS.t42` or `NNN/SSSS.tti`: one sub-page of a page whose
    /// sub-pages are files of their own in its folder (REQ-1887), so that the
    /// file's path is the sub-page's address (DEC-2116).
    SubPage {
        /// The page.
        page: PageAddress,
        /// The sub-page.
        subcode: SubCode,
        /// The file is T42; otherwise TTI.
        t42: bool,
    },
    /// `NNN/P.sub`: a part of a page's list of sub-pages (REQ-1888).
    SubPages {
        /// The page.
        page: PageAddress,
        /// The part.
        part: PartNumber,
    },
    /// `index.t42`.
    Bundle,
    /// [`SETTINGS_FILE`].
    Settings,
    /// `contents.txt`.
    Contents,
    /// `NAME.js`: a script, by its file name (neoteletext-common's
    /// DEC-7287 item 9). It is a file of the channel's own folder only:
    /// a page's folder holds none, a sub-page's script too being in the
    /// channel's folder, so that there is one place a script can be.
    Script(ScriptName),
    /// `NAME.ttau`: a sound file, by its file name (neoteletext-common's
    /// DEC-7649 item 1), which a script loads or streams. Like a script,
    /// it is a file of the channel's own folder only.
    Sound(SoundName),
}

impl ChannelFile {
    /// Reads a file name, relative to the channel's folder: a page file, one
    /// of the other fixed names, a script's name, or a file in a page's
    /// folder, a sub-page's or a part of its list, written with capital `A`
    /// to `F`. `None` for any other name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            SETTINGS_FILE => return Some(Self::Settings),
            BUNDLE_FILE => return Some(Self::Bundle),
            CONTENTS_FILE => return Some(Self::Contents),
            _ => {}
        }
        if let Some((folder, file)) = before(name.as_bytes(), PAGE_FOLDER_MARK) {
            return Self::in_page_folder(page_of(folder)?, file);
        }
        // No fixed name ends as a script's does, and a script's name holds
        // no folder mark, so the two cannot be confused.
        if let Some(script) = ScriptName::parse(name.as_bytes()) {
            return Some(Self::Script(script));
        }
        // Nor does one end as a sound file's, whose extension differs from
        // a script's and a page file's.
        if let Some(sound) = SoundName::parse(name.as_bytes()) {
            return Some(Self::Sound(sound));
        }
        let (digits, t42) = page_format(name.as_bytes())?;
        Some(Self::Page { page: page_of(digits)?, t42 })
    }

    /// Reads a name inside a page's folder (REQ-1885).
    fn in_page_folder(page: PageAddress, name: &[u8]) -> Option<Self> {
        if let Some(digits) = name.strip_suffix(SUBPAGES_EXTENSION.as_bytes()) {
            return Some(Self::SubPages { page, part: PartNumber::parse(digits)? });
        }
        let (digits, t42) = page_format(name)?;
        Some(Self::SubPage { page, subcode: parse_subcode(digits)?, t42 })
    }
}

/// A name without its page file's extension, and whether that says T42.
fn page_format(name: &[u8]) -> Option<(&[u8], bool)> {
    match name.strip_suffix(TTI_EXTENSION.as_bytes()) {
        Some(digits) => Some((digits, false)),
        None => Some((name.strip_suffix(T42_EXTENSION.as_bytes())?, true)),
    }
}

/// `text` split around the first `mark`, which is left out of both.
fn before(text: &[u8], mark: u8) -> Option<(&[u8], &[u8])> {
    let at = text.iter().position(|&byte| byte == mark)?;
    let (head, tail) = text.split_at_checked(at)?;
    Some((head, tail.get(1..)?))
}

/// True for the digits `0` to `9` and the capitals `A` to `F`, the only
/// hexadecimal digits a channel's file names use (REQ-WEB-019).
pub(crate) const fn is_capital_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || matches!(byte, b'A'..=b'F')
}

/// A page number in a file name: three capital hexadecimal digits, the
/// magazine 1 to 8 first.
pub(crate) fn page_of(digits: &[u8]) -> Option<PageAddress> {
    if digits.len() != PAGE_DIGITS || !digits.iter().all(|&byte| is_capital_hex(byte)) {
        return None;
    }
    PageAddress::from_mpp(crate::bytes::hex_number(digits)?)
}

/// The page a folder of a channel belongs to, by the folder's name: a page's
/// folder is named as a page's file is, in capitals (REQ-1885).
#[must_use]
pub fn page_folder(name: &str) -> Option<PageAddress> {
    page_of(name.as_bytes())
}

/// Writes a file's name (REQ-WEB-019).
///
/// # Errors
/// [`Overflow`] when the writer runs out of room; the part of the name
/// that fitted stays written. Every name fits in [`MAX_FILE_NAME`] bytes.
pub fn write_file_name(writer: &mut Writer<'_>, file: ChannelFile) -> Result<(), Overflow> {
    match file {
        ChannelFile::Page { page, t42 } => {
            writer.put(&page.ascii())?;
            writer.put(if t42 { T42_EXTENSION } else { TTI_EXTENSION }.as_bytes())
        }
        ChannelFile::SubPage { page, subcode, t42 } => {
            writer.put(&page.ascii())?;
            writer.byte(PAGE_FOLDER_MARK)?;
            write_subcode(writer, subcode)?;
            writer.put(if t42 { T42_EXTENSION } else { TTI_EXTENSION }.as_bytes())
        }
        ChannelFile::SubPages { page, part } => {
            writer.put(&page.ascii())?;
            writer.byte(PAGE_FOLDER_MARK)?;
            writer.decimal(u64::from(part.number()))?;
            writer.put(SUBPAGES_EXTENSION.as_bytes())
        }
        ChannelFile::Bundle => writer.put(BUNDLE_FILE.as_bytes()),
        ChannelFile::Settings => writer.put(SETTINGS_FILE.as_bytes()),
        ChannelFile::Contents => writer.put(CONTENTS_FILE.as_bytes()),
        ChannelFile::Script(name) => writer.put(name.as_bytes()),
        ChannelFile::Sound(name) => writer.put(name.as_bytes()),
    }
}

/// Checks one folder segment (REQ-WEB-023).
pub(crate) fn check_segment(segment: &[u8]) -> Result<(), ChannelError> {
    if segment.is_empty() {
        return Err(ChannelError::EmptySegment);
    }
    if segment.iter().all(|&byte| byte == b'.') {
        return Err(ChannelError::DotSegment);
    }
    if segment.len() > MAX_SEGMENT {
        return Err(ChannelError::LongSegment);
    }
    // RFC 3986 section 2.3: ALPHA / DIGIT / "-" / "." / "_" / "~".
    let unreserved = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
    if !segment.iter().all(unreserved) {
        return Err(ChannelError::Character);
    }
    Ok(())
}

/// Checks a folder path as written: `/`, or `/` followed by segments each
/// ending in `/` (REQ-WEB-023).
///
/// # Errors
/// - [`ChannelError::TooLong`] when the path is longer than
///   [`MAX_FOLDER_PATH`].
/// - [`ChannelError::EmptySegment`] when the path does not start with `/`,
///   does not end with `/`, or has a doubled slash.
/// - [`ChannelError::DotSegment`] for a segment that is only dots.
/// - [`ChannelError::LongSegment`] for a segment longer than
///   [`MAX_SEGMENT`].
/// - [`ChannelError::Character`] for a character outside the unreserved set
///   of RFC 3986 section 2.3.
/// - [`ChannelError::TooDeep`] when the path has more than
///   [`MAX_SEGMENTS`] segments.
pub fn check_folder_path(path: &str) -> Result<(), ChannelError> {
    if path.len() > MAX_FOLDER_PATH {
        return Err(ChannelError::TooLong);
    }
    let inner = path.strip_prefix('/').and_then(|rest| if rest.is_empty() { Some("") } else { rest.strip_suffix('/') });
    let Some(inner) = inner else { return Err(ChannelError::EmptySegment) };
    if inner.is_empty() {
        return Ok(());
    }
    let mut count = 0usize;
    for segment in inner.split('/') {
        check_segment(segment.as_bytes())?;
        count = count.saturating_add(1);
    }
    if count > MAX_SEGMENTS {
        return Err(ChannelError::TooDeep);
    }
    Ok(())
}

/// The path of an absolute address as written: from the first `/` after
/// the authority to the query, the fragment or the end. `None` when there
/// is no path. Scanned byte by byte, as the address parser does, so that
/// no search can reach a bound (REQ-GEN-019).
fn written_path(text: &[u8]) -> Option<&[u8]> {
    let scheme_end = text.windows(3).position(|window| window == b"://")?;
    let after_scheme = text.get(scheme_end.saturating_add(3)..)?;
    let start = after_scheme.iter().position(|&byte| byte == b'/')?;
    let path = after_scheme.get(start..)?;
    let end = path.iter().position(|&byte| byte == b'?' || byte == b'#').unwrap_or(path.len());
    path.get(..end)
}

/// A written path split into the channel's folder and the name of a file in
/// it, which is empty when the path is the folder. The name of a file in a
/// page's folder is two segments, so that `602/0101.t42` is a file of the
/// channel above `602/` (REQ-1885). A folder named as a place of the map
/// cannot be a channel: any other file in one is no file of any channel, and
/// `None` says so.
fn split_written(written: &[u8]) -> Option<(&[u8], &[u8])> {
    let Some(last) = written.iter().rposition(|&byte| byte == b'/') else { return Some((b"/", b"")) };
    let (folder, name) = (written.get(..=last)?, written.get(last.saturating_add(1)..)?);
    if name.is_empty() {
        return Some((folder, name));
    }
    let above = last.checked_sub(1).and_then(|end| written.get(..=end)?.iter().rposition(|&byte| byte == b'/'));
    let Some(above) = above else { return Some((folder, name)) };
    let named = written.get(above.saturating_add(1)..)?;
    if core::str::from_utf8(named).ok().and_then(ChannelFile::from_name).is_some() {
        return Some((written.get(..=above)?, named));
    }
    let segment = written.get(above.saturating_add(1)..last)?;
    let is_place = core::str::from_utf8(segment).ok().and_then(crate::map::Place::read).is_some();
    (!is_place).then_some((folder, name))
}

/// A channel's address and the file it names, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChannelAddress {
    /// The channel's folder: its address ends in `/`.
    pub folder: Url,
    /// The file named, when the address is not the folder itself.
    pub file: Option<ChannelFile>,
}

/// Reads an absolute address as a channel's folder or one of its files
/// (REQ-WEB-023). The rules are checked on the address as written; the
/// strict parser then checks the rest. An address without a path is the
/// root folder.
///
/// # Errors
/// - [`ChannelError::Address`] when the strict parser refuses the address,
///   carrying its [`UrlError`]; [`UrlError::Fragment`] when the address has
///   a fragment, since a channel's folder has none.
/// - [`ChannelError::Scheme`] for a scheme other than `http` or `https`.
/// - [`ChannelError::Query`] when the address has a query.
/// - [`ChannelError::NotChannelFile`] when the last segment names no file of
///   a channel, or names a file inside a folder that is a place of the map.
/// - Any error of [`check_folder_path`] for the channel's folder.
/// - [`ChannelError::DotSegment`] when the parser's normalised path differs
///   from the path checked, as dot segments make it.
pub fn parse_address(text: &str) -> Result<ChannelAddress, ChannelError> {
    let url = Url::parse(text).map_err(ChannelError::Address)?;
    if !matches!(url.scheme(), Scheme::Http | Scheme::Https) {
        return Err(ChannelError::Scheme);
    }
    if url.query().is_some() || text.bytes().any(|byte| byte == b'?') {
        return Err(ChannelError::Query);
    }
    // A page is chosen after the channel opens: its folder has no fragment.
    if url.fragment().is_some() {
        return Err(ChannelError::Address(UrlError::Fragment));
    }
    let written = written_path(text.as_bytes()).unwrap_or(b"/");
    let (folder_path, last) = split_written(written).ok_or(ChannelError::NotChannelFile)?;
    // The address parser accepted the whole address, so its path is ASCII.
    let folder_path = core::str::from_utf8(folder_path).map_err(|_| ChannelError::Character)?;
    let last = core::str::from_utf8(last).map_err(|_| ChannelError::Character)?;
    check_folder_path(folder_path)?;
    let file =
        if last.is_empty() { None } else { Some(ChannelFile::from_name(last).ok_or(ChannelError::NotChannelFile)?) };
    let folder = url.join(folder_path).map_err(ChannelError::Address)?;
    // The parser must not have changed what was checked.
    if folder.path() != folder_path {
        return Err(ChannelError::DotSegment);
    }
    Ok(ChannelAddress { folder, file })
}

/// Whether an address opens as a channel, by the URL map, rather than as a
/// service's descriptor (DEC-1710): the one reader of channels' addresses
/// says. Its query and fragment are left out, so that a fragment the map
/// refuses is refused by the reader that opens it and not sent to a service.
#[must_use]
pub fn is_channel_address(text: &str) -> bool {
    crate::map::MapAddress::read_opened(location(text)).is_ok()
}

/// The rule an address breaks when it is a channel's in form, a folder
/// ending in `/` or a channel's entry file, and yet not a channel's address
/// (REQ-WEB-023): it is refused with that rule, never fetched as a
/// descriptor. `None` for a channel's address, and for an address that is
/// not a channel's in form, such as a descriptor's, or that no parser reads.
#[must_use]
pub fn broken_channel_rule(text: &str) -> Option<ChannelError> {
    let location = location(text);
    let in_form = location.ends_with('/') || location.ends_with(SETTINGS_FILE);
    match crate::map::MapAddress::read_opened(location) {
        // An address no parser reads, or of a scheme that leads to no
        // channel, is refused as it always was, by whatever opens it.
        Err(crate::map::MapError::Channel(rule))
            if in_form && !matches!(rule, ChannelError::Address(_) | ChannelError::Scheme) =>
        {
            Some(rule)
        }
        _ => None,
    }
}

/// An address without its query and its fragment.
#[must_use]
pub fn location(text: &str) -> &str {
    let end = text.as_bytes().iter().position(|&byte| matches!(byte, QUERY_MARK | FRAGMENT_MARK));
    end.and_then(|end| text.get(..end)).unwrap_or(text)
}

/// The percent-encoded separators a server may decode into a path: `.`,
/// `/` and `\` (RFC 3986 section 2.1; hexadecimal digits in either case).
const ENCODED_SEPARATORS: [&[u8; PERCENT_ENCODED_LENGTH]; 3] = [b"%2E", b"%2F", b"%5C"];
/// A percent sign and two hexadecimal digits (RFC 3986 section 2.1).
const PERCENT_ENCODED_LENGTH: usize = 3;

/// True when `url` lies inside the channel whose folder is `folder`: the
/// same origin, and a path below the folder's (REQ-WEB-026).
#[must_use]
pub fn is_inside(folder: &Url, url: &Url) -> bool {
    folder.origin().same(&url.origin()) && below_folder(folder, url)
}

/// True when `url`'s path starts with the folder's and holds no encoded
/// separator after it, which a server that decodes them could follow out
/// of the folder (decision E.114 item 5, finding F-45).
fn below_folder(folder: &Url, url: &Url) -> bool {
    let Some(rest) = url.path().strip_prefix(folder.path()) else { return false };
    !rest
        .as_bytes()
        .windows(PERCENT_ENCODED_LENGTH)
        .any(|window| ENCODED_SEPARATORS.iter().any(|separator| window.eq_ignore_ascii_case(*separator)))
}

/// True when `url` is a redirect target that keeps the channel
/// (REQ-WEB-021): inside it, or the same host and folder over `https`
/// when `folder` is plain `http` and both ports are the schemes' defaults.
#[must_use]
pub fn redirect_keeps_channel(folder: &Url, url: &Url) -> bool {
    if is_inside(folder, url) {
        return true;
    }
    !folder.is_secure()
        && url.is_secure()
        && url.host_text() == folder.host_text()
        && folder.port() == Scheme::Http.default_port()
        && url.port() == Scheme::Https.default_port()
        && below_folder(folder, url)
}

/// The address of a file of the channel.
///
/// # Errors
/// [`UrlError::TooLong`] when the folder's address and the file's name
/// together are longer than [`crate::consts::MAX_URL_LENGTH`]. Every file's
/// name fits in [`MAX_FILE_NAME`] and is made of characters an address may
/// hold, so the other errors of [`Url::join`] do not arise.
pub fn file_url(folder: &Url, file: ChannelFile) -> Result<Url, UrlError> {
    let mut buffer = [0u8; MAX_FILE_NAME];
    let mut writer = Writer::new(&mut buffer);
    write_file_name(&mut writer, file).map_err(|_| UrlError::TooLong)?;
    let name = core::str::from_utf8(writer.written()).map_err(|_| UrlError::BadCharacter)?;
    folder.join(name)
}

/// The channel's live connection, from any address in its folder: `wss` or
/// `ws`, as the folder's own security says.
///
/// # Errors
/// [`UrlError::TooLong`] when the folder's address with [`PUSH_NAME`]
/// added is longer than [`crate::consts::MAX_URL_LENGTH`].
pub fn push_url(folder: &Url) -> Result<Url, UrlError> {
    let url = folder.join(PUSH_NAME)?;
    url.with_scheme(if url.is_secure() { Scheme::Wss } else { Scheme::Ws })
}

/// A TTI page file must have at least one `PN` line (REQ-WEB-027).
#[must_use]
pub fn is_tti(bytes: &[u8]) -> bool {
    bytes.split(|&byte| byte == b'\n').any(|line| line.starts_with(TTI_PAGE_COMMAND))
}

/// A T42 file must be a whole, non-zero number of 42-byte packets, each
/// with a valid Hamming 8/4 magazine and row address (EN 300 706 clause
/// 8.2, REQ-WEB-027).
#[must_use]
pub fn is_t42(bytes: &[u8]) -> bool {
    let (packets, rest) = bytes.as_chunks::<PACKET_BYTES>();
    !packets.is_empty()
        && rest.is_empty()
        && packets.iter().all(|packet| {
            packet.first().and_then(|&b| hamming84(b)).is_some() && packet.get(1).and_then(|&b| hamming84(b)).is_some()
        })
}

#[cfg(test)]
mod tests;
