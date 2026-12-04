//! The `SCRIPT_REF` record, type 37 (neoteletext-common's DEC-7255;
//! DEC-7287 item 10): the file name of a sub-page's script, for a page
//! that travels as T42 packets, which have no line to name it on as a TTI
//! file's `JS` line does.
//!
//! ```text
//! bytes 0-1   page: 0x100 to 0x8FF
//! bytes 2-3   sub-code: 0x0000 to 0x3F7E
//! byte  4     reserved: 0
//! byte  5     name length: 4 to 67
//! bytes 6-    the script's file name, of exactly that length
//! ```
//!
//! Every integer is big-endian. The name is a script name by the one rule
//! ([`ScriptName::parse`]): a file in the folder the page file is in, never
//! an address. A record of any other length, with a reserved byte that is
//! not 0, or with a name that is not a script name is refused whole and
//! names no script.
//!
//! There is one script for each page and sub-page: a receiver that reads a
//! second record for the same page and sub-code takes the later one. A page
//! is its number and its sub-code together, so a record names the script
//! of that sub-page and of no other.
//!
//! A reader that does not know type 37 skips the record, as this one skips
//! every type it does not know. Type 36 is left unassigned: two unmerged
//! trial builds used it for a record that carried a script's bytes whole,
//! and a build of theirs must not misread a file written to this layout.
//!
//! The record never names a script on a channel's push connection: see
//! [`crate::scripts::page_bytes_may_name_a_script`].

use neoteletext_core::consts::{MAX_SCRIPT_NAME, MIN_SCRIPT_NAME};
use neoteletext_core::packet::Packet;
use neoteletext_core::types::{PageAddress, ScriptName, SubCode};

use super::{RecordFault, TYPE_SCRIPT_REF, take_place, write_packets};

/// The record's fixed fields: page, sub-code, reserved and name length.
pub const FIXED: usize = 2 + 2 + 1 + 1;
/// The shortest record body: the fixed fields and the shortest name.
pub const MIN_BYTES: usize = FIXED + MIN_SCRIPT_NAME;
/// The longest record body: the fixed fields and the longest name.
pub const MAX_BYTES: usize = FIXED + MAX_SCRIPT_NAME;
const _: () = assert!(MAX_BYTES <= super::MAX_FRAMED_BODY, "a SCRIPT_REF record fits the record frame");

/// One `SCRIPT_REF` record, checked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ScriptRefRecord {
    /// The page whose script it names.
    pub page: PageAddress,
    /// Its sub-code: a page is its number and its sub-code together.
    pub subcode: SubCode,
    /// The script's file name.
    pub name: ScriptName,
}

/// Reads a `SCRIPT_REF` record's body.
///
/// # Errors
/// A body shorter than its fixed fields or of any length but the one its
/// length byte states, a page or a sub-code outside its range, a reserved
/// byte that is not 0, a length byte outside [`MIN_SCRIPT_NAME`] to
/// [`MAX_SCRIPT_NAME`], or a name that is not a script name.
pub fn read(body: &[u8]) -> Result<ScriptRefRecord, RecordFault> {
    let (page, subcode, rest) = take_place(body)?;
    let (&[reserved, length], name) = rest.split_first_chunk::<2>().ok_or(RecordFault::Length)?;
    if reserved != 0 {
        return Err(RecordFault::BadValue("script reference reserved byte"));
    }
    if !(MIN_SCRIPT_NAME..=MAX_SCRIPT_NAME).contains(&usize::from(length)) {
        return Err(RecordFault::BadValue("script reference name length"));
    }
    if name.len() != usize::from(length) {
        return Err(RecordFault::Length);
    }
    let name = ScriptName::parse(name).ok_or(RecordFault::BadValue("script reference name"))?;
    Ok(ScriptRefRecord { page, subcode, name })
}

/// Writes a `SCRIPT_REF` record as packets 4/31 of audio service
/// `service`, record id `record_id`. Returns the packets written.
///
/// # Errors
/// What the reader would refuse: a sub-code outside `0x0000` to `0x3F7E`.
pub fn encode(
    record: ScriptRefRecord,
    service: u8,
    record_id: u8,
    out: &mut dyn FnMut(Packet),
) -> Result<usize, RecordFault> {
    let name = record.name.as_bytes();
    let length = u8::try_from(name.len()).map_err(|_| RecordFault::Length)?;
    let mut body = [0_u8; MAX_BYTES];
    let fields = record
        .page
        .mpp()
        .to_be_bytes()
        .into_iter()
        .chain(record.subcode.value().to_be_bytes())
        .chain([0, length])
        .chain(name.iter().copied());
    let mut written = 0_usize;
    for (byte, field) in body.iter_mut().zip(fields) {
        *byte = field;
        written = written.saturating_add(1);
    }
    let body = body.get(..written).ok_or(RecordFault::Length)?;
    // The writer checks with the reader, so the two cannot disagree.
    if read(body)? != record {
        return Err(RecordFault::BadValue("does not read back"));
    }
    write_packets(TYPE_SCRIPT_REF, body, service, record_id, out).ok_or(RecordFault::Length)
}

#[cfg(test)]
mod tests;
