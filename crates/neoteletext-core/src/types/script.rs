//! A script's file name, checked (neoteletext-common's DEC-7287 item 9).

use crate::consts::{MAX_SCRIPT_NAME, MAX_SCRIPT_STEM, MIN_SCRIPT_STEM, SCRIPT_EXTENSION};

/// The name of a script's file: [`MIN_SCRIPT_STEM`] to [`MAX_SCRIPT_STEM`]
/// characters of `A` to `Z`, `a` to `z`, `0` to `9`, `-` and `_`, then
/// [`SCRIPT_EXTENSION`] in lower case.
///
/// It is a file name and never an address. The grammar has no `/`, `\`,
/// `.` before the extension, `%`, `?`, `#`, `;` or `:`, so a name joined to
/// a channel's folder can only name a file directly in that folder
/// (DEC-7264 item 5): no folder below it, none above it and no other host.
/// [`ScriptName::parse`] is the only way to make one, so every reader of a
/// script's name (a channel's `channel.ttx`, a TTI file's `JS` line, a
/// `SCRIPT_REF` record, a request by name) holds to the one rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct ScriptName {
    bytes: [u8; MAX_SCRIPT_NAME],
    length: u8,
}

// The length is kept in a byte.
const _: () = assert!(MAX_SCRIPT_NAME <= u8::MAX as usize);

impl ScriptName {
    /// Reads a script's file name, exactly as written: no space is trimmed
    /// and no letter's case is changed. `None` for anything the grammar
    /// does not allow.
    #[must_use]
    pub fn parse(text: &[u8]) -> Option<Self> {
        let stem = text.strip_suffix(SCRIPT_EXTENSION.as_bytes())?;
        if !stem_allowed(stem, MIN_SCRIPT_STEM, MAX_SCRIPT_STEM) {
            return None;
        }
        let mut bytes = [0_u8; MAX_SCRIPT_NAME];
        // Byte by byte: `copy_from_slice` keeps a panic path for lengths
        // that differ, which a microcontroller image must not hold
        // (REQ-GEN-016; `cargo xtask size` found it).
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

/// Whether `stem`, a file's name before its extension, is `least` to `most`
/// characters of `A` to `Z`, `a` to `z`, `0` to `9`, `-` and `_`: the one
/// grammar of a channel's named files, a script's ([`ScriptName`]) and a
/// sound file's ([`super::SoundName`]), so that neither can name anything
/// outside the channel's folder.
pub(super) fn stem_allowed(stem: &[u8], least: usize, most: usize) -> bool {
    (least..=most).contains(&stem.len())
        && stem.iter().all(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
