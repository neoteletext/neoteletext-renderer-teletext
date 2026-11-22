//! The name of a script's file, which no teletext standard covers.
//!
//! A channel's `channel.ttx`, a TTI file's `JS` line and a `SCRIPT_REF`
//! record each name a script by this one form (neoteletext-common's
//! DEC-7254 and DEC-7255; DEC-7287 items 9 and 10). The constants live here
//! because every reader of the three is built on this crate.

/// What every script's file name ends in.
pub const SCRIPT_EXTENSION: &str = ".js";
/// The most characters of a script's file name before its extension
/// (DEC-7287 item 9).
pub const MAX_SCRIPT_STEM: usize = 64;
/// The fewest: a name is never the extension alone.
pub const MIN_SCRIPT_STEM: usize = 1;
/// The shortest script file name, extension included: what a `SCRIPT_REF`
/// record's length byte is at least (DEC-7287 item 10).
pub const MIN_SCRIPT_NAME: usize = MIN_SCRIPT_STEM + SCRIPT_EXTENSION.len();
/// The longest script file name, extension included: what a `SCRIPT_REF`
/// record's length byte is at most.
pub const MAX_SCRIPT_NAME: usize = MAX_SCRIPT_STEM + SCRIPT_EXTENSION.len();
/// The most bytes of one script file (TODO-7290 step 5): a receiver reads
/// no more of one, wherever it comes from.
pub const MAX_SCRIPT_BYTES: usize = 1024 * 1024;
