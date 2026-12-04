//! A channel's scripts: which script goes with which page, where a script
//! may come from, and what a script's file must be (neoteletext-common's
//! DEC-7254, DEC-7255, DEC-7264 item 5 and DEC-7287 items 9 and 10).
//!
//! A script is named three ways, each by a script's file name
//! ([`ScriptName`]) and never by an address: by the member `scripts` of a
//! channel's `channel.ttx` ([`crate::descriptor`]), by a TTI page file's
//! `JS` line, and by a `SCRIPT_REF` record among a T42 file's packets
//! ([`crate::records::script_ref`]).
//!
//! **Each rule on scripts is decided in one function here**, so that a
//! ruling changes one place (the security proposal DEC-7282 is not yet
//! ruled on, and this is its safe form):
//!
//! | Rule | Function |
//! |---|---|
//! | A script comes only from its channel's own folder (DEC-7264 item 5, DEC-7282 item 2) | [`script_url`], [`may_load`] |
//! | A script's file has a JavaScript media type and its content is never sniffed (DEC-7287 item 9) | [`media_accepted`] |
//! | A live channel, whose pages come on a push connection, runs no script (DEC-7282 item 10) | [`channel_may_run_scripts`], [`page_bytes_may_name_a_script`] |
//! | When a page file and the channel file both name a page's script, the page file's is used (DEC-7287 item 10) | [`chosen`] |

use neoteletext_core::consts::MAX_SCRIPT_NAME;
pub use neoteletext_core::consts::{
    MAX_SCRIPT_BYTES, MAX_SCRIPT_STEM, MIN_SCRIPT_NAME, MIN_SCRIPT_STEM, SCRIPT_EXTENSION,
};
pub use neoteletext_core::types::ScriptName;
use neoteletext_core::types::{PageAddress, SubCode};

use crate::agent::Source;
use crate::bytes::Overflow;
use crate::channel::{self, ChannelFile};
use crate::http::MediaType;
use crate::url::{Scheme, Url, UrlError};

/// The most pages and sub-pages a channel's `channel.ttx` names a script
/// for (DEC-7287 item 9): the contents file's bound on pages.
pub const MAX_SCRIPT_PAGES: usize = crate::contents::MAX_PAGES;

/// Which of a channel's two levels of script one is (DEC-7254 item 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ScriptLevel {
    /// The channel's own script, which belongs to the channel as a whole.
    Channel,
    /// The script of one page or sub-page.
    Page,
}

/// The address of the script `name` of the channel at `folder`: the file
/// of that name directly in the folder, and nothing else. No other code
/// makes a script's address.
///
/// # Errors
/// [`UrlError`] when the folder's address with the name is longer than an
/// address may be.
pub fn script_url(folder: &Url, name: ScriptName) -> Result<Url, UrlError> {
    channel::file_url(folder, ChannelFile::Script(name))
}

/// Whether the script `name` of the channel at `folder` may be loaded from
/// `url` (DEC-7264 item 5; DEC-7282 item 2): only from the file of that
/// name directly in the channel's folder, over `http` or `https` and no
/// other scheme, by the engine's one rule for "inside a channel"
/// ([`channel::is_inside`], REQ-3518), with no query. A
/// folder inside a channel is another channel, so a script is never taken
/// from one. The one address that differs from [`script_url`]'s and still
/// passes is the same file after an upgrade from `http` to `https` on the
/// same host between the default ports, which keeps a channel
/// ([`channel::redirect_keeps_channel`], REQ-WEB-021).
///
/// The agent asks this of every address a script's request is redirected
/// to, whatever its configuration says of redirects.
#[must_use]
pub fn may_load(folder: &Url, name: ScriptName, url: &Url) -> bool {
    may_load_file(folder, ChannelFile::Script(name), url)
}

/// Whether the named file `file` of the channel at `folder`, a script or a
/// sound file, may be loaded from `url`: [`may_load`]'s rule, which
/// [`crate::sounds::may_load`] shares, so that the two kinds of named file
/// are held to one rule.
pub(crate) fn may_load_file(folder: &Url, file: ChannelFile, url: &Url) -> bool {
    let Ok(expected) = channel::file_url(folder, file) else { return false };
    // A script is a file fetched over HTTP: no other scheme names one. An
    // origin takes `ws` for `http` and `wss` for `https`, so the rule for
    // "inside a channel" alone would pass a WebSocket address of the same
    // file (TODO-7342); a caller that asks only this function must be told
    // no here.
    matches!(url.scheme(), Scheme::Http | Scheme::Https)
        && channel::redirect_keeps_channel(folder, url)
        && url.path() == expected.path()
        && url.query().is_none()
        && url.fragment().is_none()
}

/// Whether a response of this media type may be a script (DEC-7287
/// item 9): a JavaScript media type and no other. The content is never
/// examined to decide it.
#[must_use]
pub const fn media_accepted(media: MediaType) -> bool {
    matches!(media, MediaType::JavaScript)
}

/// Whether a channel runs scripts (DEC-7282 item 10): a live channel, whose
/// `channel.ttx` has the member `push`, runs none, so that the push
/// connection's rule tables and reports never meet page code. Its `scripts`
/// member is ignored.
#[must_use]
pub const fn channel_may_run_scripts(live: bool) -> bool {
    !live
}

/// Whether page bytes from `source` may name a script by a `JS` line or a
/// `SCRIPT_REF` record (DEC-7282 item 10): never those of a push
/// connection. A decoder asks this before it acts on either.
#[must_use]
pub const fn page_bytes_may_name_a_script(source: Source) -> bool {
    !matches!(source, Source::Push)
}

/// The script of a page that its page file names as `in_page_file` and its
/// channel's `channel.ttx` as `in_channel_file` (DEC-7287 item 10): the
/// page file's own, which is the more specific and travels with the page.
/// Only one page-level script ever runs for a page.
#[must_use]
pub const fn chosen(in_page_file: Option<ScriptName>, in_channel_file: Option<ScriptName>) -> Option<ScriptName> {
    match in_page_file {
        Some(name) => Some(name),
        None => in_channel_file,
    }
}

/// The place of a sub-code in a table's entry when the entry is for a page
/// with no sub-code: a value no sub-code has.
const NO_SUBCODE: u16 = u16::MAX;
const _: () = assert!(NO_SUBCODE > neoteletext_core::limits::SUBCODE_MASK);
/// An entry's fixed fields: page, sub-code and the name's length.
const ENTRY_FIXED: usize = 2 + 2 + 1;
/// The most bytes of one entry of a table.
pub const MAX_TABLE_ENTRY: usize = ENTRY_FIXED + MAX_SCRIPT_NAME;
/// The bytes that hold every table a `channel.ttx` may give: the room an
/// agent's script buffer needs ([`crate::agent::Buffers::scripts`]).
pub const MAX_TABLE_BYTES: usize = MAX_SCRIPT_PAGES * MAX_TABLE_ENTRY;

/// Adds the script of a page (`subcode` `None`) or of a sub-page to the
/// table in `table`, of which `used` bytes are written, and returns the
/// bytes then written. The table is the agent's own, written only from a
/// `channel.ttx` its strict reader accepted.
///
/// # Errors
/// [`Overflow`] when the entry does not fit; the table is unchanged.
pub fn table_add(
    table: &mut [u8],
    used: usize,
    page: PageAddress,
    subcode: Option<SubCode>,
    name: ScriptName,
) -> Result<usize, Overflow> {
    let text = name.as_bytes();
    let length = u8::try_from(text.len()).map_err(|_| Overflow)?;
    let end = used.checked_add(ENTRY_FIXED).and_then(|end| end.checked_add(text.len())).ok_or(Overflow)?;
    let entry = table.get_mut(used..end).ok_or(Overflow)?;
    let fields = page
        .mpp()
        .to_be_bytes()
        .into_iter()
        .chain(subcode.map_or(NO_SUBCODE, SubCode::value).to_be_bytes())
        .chain([length])
        .chain(text.iter().copied());
    for (byte, field) in entry.iter_mut().zip(fields) {
        *byte = field;
    }
    Ok(end)
}

/// The script the table `table` names for exactly this page and sub-code
/// (DEC-7287 item 9): keys are exact, and nothing is inherited. A page
/// asked for with no sub-code matches only the entry written with none; a
/// sub-page only its own entry, whatever its page has.
#[must_use]
pub fn table_find(table: &[u8], page: PageAddress, subcode: Option<SubCode>) -> Option<ScriptName> {
    let wanted = (page.mpp(), subcode.map_or(NO_SUBCODE, SubCode::value));
    let mut rest = table;
    while let Some((&[page_high, page_low, sub_high, sub_low, length], after)) = rest.split_first_chunk::<ENTRY_FIXED>()
    {
        let (name, after) = after.split_at_checked(usize::from(length))?;
        let key = (u16::from_be_bytes([page_high, page_low]), u16::from_be_bytes([sub_high, sub_low]));
        if key == wanted {
            return ScriptName::parse(name);
        }
        rest = after;
    }
    None
}

#[cfg(test)]
mod tests;
