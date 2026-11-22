//! The member `scripts` of a channel's `channel.ttx` (neoteletext-common's
//! DEC-7254; DEC-7287 item 9): the channel's own script and the script of
//! each page or sub-page that has one.
//!
//! ```json
//! "scripts": {
//!   "channel": "channel.js",
//!   "pages": { "101": "101.js", "110": "boat.js", "1A0/0002": "tides-2.js" }
//! }
//! ```
//!
//! Both members are optional, and any other refuses the file, as
//! everywhere in it. A key of `pages` is a page, `NNN`, or a page and a
//! sub-page, `NNN/SSSS`, spelled as the channel's file names spell them
//! (REQ-508): hexadecimal digits with `A` to `F` in capitals. A value is a
//! script's file name ([`ScriptName`]). Keys and names are read exactly as
//! written: one written with a JSON escape is refused, since no character
//! of either needs one.
//!
//! Keys are exact and nothing is inherited (DEC-6599: a sub-page is
//! exactly a page). `"1A0"` names the script of page 1A0 shown with no
//! sub-code; `"1A0/0002"` that of the one sub-page and of no other.

use neoteletext_core::types::{PageAddress, ScriptName, SubCode};

use super::parse::expect_string;
use super::{DescriptorError, Member};
use crate::channel::page_of;
use crate::json::{JsonReader, JsonStr, Token};
use crate::map::SUBPAGE_MARK;
use crate::scripts::MAX_SCRIPT_PAGES;
use crate::subpages::parse_subcode;

/// What a `channel.ttx` says of its scripts, beside the table of its
/// pages' scripts, which [`page_scripts`] gives entry by entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ChannelScripts {
    /// `scripts.channel`: the channel's own script.
    pub channel: Option<ScriptName>,
    /// The entries of `scripts.pages`, at most [`MAX_SCRIPT_PAGES`].
    pub pages: usize,
}

impl ChannelScripts {
    /// A channel with no script at all.
    pub const NONE: Self = Self { channel: None, pages: 0 };

    /// Whether the file names any script.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.channel.is_none() && self.pages == 0
    }
}

/// One entry of `scripts.pages`, given to a reader's caller: the page, its
/// sub-code when the key names a sub-page, and the script's name.
pub type PageScript<'f> = dyn FnMut(PageAddress, Option<SubCode>, ScriptName) + 'f;

/// A script name member's value: plain text that is a script name.
fn script_name(token: Option<Token<'_>>, member: Member) -> Result<ScriptName, DescriptorError> {
    expect_string(token, member)?.plain().and_then(ScriptName::parse).ok_or(DescriptorError::Invalid(member))
}

/// A key of `scripts.pages`: `NNN` or `NNN/SSSS`.
fn page_key(key: JsonStr<'_>) -> Option<(PageAddress, Option<SubCode>)> {
    let text = key.plain()?;
    match text.iter().position(|&byte| byte == SUBPAGE_MARK) {
        None => Some((page_of(text)?, None)),
        Some(mark) => {
            let (page, rest) = text.split_at_checked(mark)?;
            Some((page_of(page)?, Some(parse_subcode(rest.get(1..)?)?)))
        }
    }
}

/// A key as one number, to tell a second entry for the same page: the page
/// above the sub-code, and a value no sub-code has for a page alone.
fn key_number(page: PageAddress, subcode: Option<SubCode>) -> u32 {
    (u32::from(page.mpp()) << u16::BITS) | u32::from(subcode.map_or(u16::MAX, SubCode::value))
}
const _: () = assert!(u16::MAX > neoteletext_core::limits::SUBCODE_MASK);

/// Reads the value of the member `scripts`, giving each entry of its
/// `pages` to `out` as it is read. An error may come after entries were
/// given: the caller then discards them, as it discards the whole file.
pub(super) fn read_scripts(
    reader: &mut JsonReader<'_>,
    out: &mut PageScript<'_>,
) -> Result<ChannelScripts, DescriptorError> {
    if reader.next_token()? != Some(Token::BeginObject) {
        return Err(DescriptorError::Invalid(Member::Scripts));
    }
    let mut scripts = ChannelScripts::NONE;
    let mut seen_pages = false;
    while let Some(token) = reader.next_token()? {
        let key = match token {
            Token::Key(key) => key,
            Token::EndObject => break,
            _ => return Err(DescriptorError::Invalid(Member::Scripts)),
        };
        if key.equals(b"channel") {
            if scripts.channel.is_some() {
                return Err(DescriptorError::Duplicate(Member::ScriptsChannel));
            }
            scripts.channel = Some(script_name(reader.next_token()?, Member::ScriptsChannel)?);
        } else if key.equals(b"pages") {
            if core::mem::replace(&mut seen_pages, true) {
                return Err(DescriptorError::Duplicate(Member::ScriptsPages));
            }
            scripts.pages = read_pages(reader, out)?;
        } else {
            return Err(DescriptorError::Unknown);
        }
    }
    Ok(scripts)
}

/// Reads the object `scripts.pages` and returns its number of entries.
fn read_pages(reader: &mut JsonReader<'_>, out: &mut PageScript<'_>) -> Result<usize, DescriptorError> {
    if reader.next_token()? != Some(Token::BeginObject) {
        return Err(DescriptorError::Invalid(Member::ScriptsPages));
    }
    // The keys read so far, so that a page named twice refuses the file as
    // every member named twice does. Four bytes an entry, for this call
    // only: nothing of the table is kept by this reader.
    let mut keys = [0_u32; MAX_SCRIPT_PAGES];
    let mut count = 0_usize;
    while let Some(token) = reader.next_token()? {
        let key = match token {
            Token::Key(key) => key,
            Token::EndObject => break,
            _ => return Err(DescriptorError::Invalid(Member::ScriptsPages)),
        };
        let (page, subcode) = page_key(key).ok_or(DescriptorError::Invalid(Member::ScriptsPage))?;
        let name = script_name(reader.next_token()?, Member::ScriptsPage)?;
        let number = key_number(page, subcode);
        let read = keys.get(..count).unwrap_or(&[]);
        if read.contains(&number) {
            return Err(DescriptorError::Duplicate(Member::ScriptsPage));
        }
        *keys.get_mut(count).ok_or(DescriptorError::TooMany(Member::ScriptsPages))? = number;
        count = count.saturating_add(1);
        out(page, subcode, name);
    }
    Ok(count)
}

/// Gives each entry of the `scripts.pages` of a channel's `channel.ttx` to
/// `out`, in the file's order, and returns what the file says of its
/// scripts. The entries are not kept by [`Descriptor`](super::Descriptor),
/// which would hold room for [`MAX_SCRIPT_PAGES`] of them in every
/// program; a program that wants them reads them from the file's bytes
/// with this, into a table of its own ([`crate::scripts::table_add`]).
///
/// It reads the member by the rules [`Descriptor::parse_channel`](super::Descriptor::parse_channel)
/// refuses a file by, and reads past every other member: call it only for
/// bytes that parser accepted.
///
/// # Errors
/// What `parse_channel` gives for a `scripts` member that breaks its
/// form, or for text that is not JSON. Entries may have been given before
/// the error: discard them.
pub fn page_scripts(json: &[u8], out: &mut PageScript<'_>) -> Result<ChannelScripts, DescriptorError> {
    let mut reader = JsonReader::new(json)?;
    if reader.next_token()? != Some(Token::BeginObject) {
        return Err(DescriptorError::Invalid(Member::Document));
    }
    let mut scripts = None;
    while let Some(token) = reader.next_token()? {
        let key = match token {
            Token::Key(key) => key,
            Token::EndObject => break,
            _ => return Err(DescriptorError::Invalid(Member::Document)),
        };
        if key.equals(b"scripts") {
            if scripts.is_some() {
                return Err(DescriptorError::Duplicate(Member::Scripts));
            }
            scripts = Some(read_scripts(&mut reader, out)?);
        } else {
            let first = reader.next_token()?.ok_or(DescriptorError::Invalid(Member::Document))?;
            reader.skip(first)?;
        }
    }
    Ok(scripts.unwrap_or(ChannelScripts::NONE))
}
