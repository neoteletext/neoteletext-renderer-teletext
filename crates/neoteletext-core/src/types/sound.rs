//! A sound file's name, checked (neoteletext-common's DEC-7649 item 1).

use super::script::stem_allowed;
use crate::consts::{MAX_SOUND_NAME, MAX_SOUND_STEM, MIN_SOUND_STEM, SOUND_EXTENSION};

/// The name of a sound file: [`MIN_SOUND_STEM`] to [`MAX_SOUND_STEM`]
/// characters of `A` to `Z`, `a` to `z`, `0` to `9`, `-` and `_`, then
/// [`SOUND_EXTENSION`] in lower case: a script name's grammar with `.ttau`
/// in place of `.js` (DEC-7649 item 1).
///
/// It is a file name and never an address. As with a script's name
/// ([`super::ScriptName`]), the grammar has no `/`, `\`, `.` before the
/// extension, `%`, `?`, `#`, `;` or `:`, so a name joined to a channel's
/// folder can only name a file directly in that folder. [`SoundName::parse`]
/// is the only way to make one, so every reader of a sound file's name (a
/// script's request, a manifest) holds to the one rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct SoundName {
    bytes: [u8; MAX_SOUND_NAME],
    length: u8,
}

// The length is kept in a byte.
const _: () = assert!(MAX_SOUND_NAME <= u8::MAX as usize);

impl SoundName {
    /// Reads a sound file's name, exactly as written: no space is trimmed
    /// and no letter's case is changed. `None` for anything the grammar
    /// does not allow.
    #[must_use]
    pub fn parse(text: &[u8]) -> Option<Self> {
        let stem = text.strip_suffix(SOUND_EXTENSION.as_bytes())?;
        if !stem_allowed(stem, MIN_SOUND_STEM, MAX_SOUND_STEM) {
            return None;
        }
        let mut bytes = [0_u8; MAX_SOUND_NAME];
        // Byte by byte, as `ScriptName::parse` does: `copy_from_slice`
        // keeps a panic path a microcontroller image must not hold
        // (REQ-GEN-016).
        for (kept, &byte) in bytes.iter_mut().zip(text) {
            *kept = byte;
        }
        Some(Self { bytes, length: u8::try_from(text.len()).ok()? })
    }

    /// The name's bytes, extension included.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.get(..usize::from(self.length)).unwrap_or(&[])
    }

    /// The name as text, extension included.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // The grammar is ASCII, so this never fails.
        core::str::from_utf8(self.as_bytes()).unwrap_or("")
    }
}
