//! The name and bounds of a sound file, which no teletext standard covers.
//!
//! A JavaScript page loads a sound file, or streams a long one, from its
//! channel's own folder by the file's name (neoteletext-common's DEC-7649
//! items 1 and 2): the same grammar as a script's name
//! ([`crate::consts::MAX_SCRIPT_STEM`]), with [`SOUND_EXTENSION`] in place
//! of `.js`. The file is the audio profile's `.ttau` carriage
//! (`neoteletext-audio`'s `ttau`, REQ-AUD-008). The constants live here
//! because the web agent that fetches a sound file by its name and the
//! audio crate that reads it are both built on this crate.

use super::script::{MAX_SCRIPT_STEM, MIN_SCRIPT_STEM};

/// What every sound file's name ends in: the audio profile's file carriage
/// (REQ-AUD-008).
pub const SOUND_EXTENSION: &str = ".ttau";
/// The most characters of a sound file's name before its extension: a
/// script's (DEC-7649 item 1: "named by script-api.md section 12.2's
/// grammar with `.ttau` in place of `.js`").
pub const MAX_SOUND_STEM: usize = MAX_SCRIPT_STEM;
/// The fewest: a name is never the extension alone.
pub const MIN_SOUND_STEM: usize = MIN_SCRIPT_STEM;
/// The shortest sound file name, extension included.
pub const MIN_SOUND_NAME: usize = MIN_SOUND_STEM + SOUND_EXTENSION.len();
/// The longest sound file name, extension included: 69 bytes, the bound
/// the design of DEC-7649 gives a name in the script host's messages.
pub const MAX_SOUND_NAME: usize = MAX_SOUND_STEM + SOUND_EXTENSION.len();
/// The most bytes of one sound file a receiver reads, wherever it comes
/// from (the design of DEC-7649, section 3.4, `MAX_SOUND_FILE_BYTES`, a
/// first value to be measured): 1 MiB holds about eight minutes of the
/// 16 kilobit-a-second constant-rate Opus a channel's build makes, far
/// more than the short sounds a sound file is for. A longer sound is a
/// stream file, which is read progressively and has no such bound.
pub const MAX_SOUND_FILE_BYTES: usize = 1024 * 1024;
/// The most sounds one sound file holds, banks and local sounds included
/// (the design of DEC-7649, section 3.4, `MAX_SOUNDS_PER_FILE`, a first
/// value to be measured): the handles a script's loads are given are few
/// (192 to 254), and one file should not take them all.
pub const MAX_SOUNDS_PER_FILE: usize = 32;
