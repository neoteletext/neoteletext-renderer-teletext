//! `neottx`, the neoteletext command-line program (area CLI).
//!
//! Exit status (REQ-CLI-005): 0 success, 1 page not found, 2 invalid usage,
//! 3 input unreadable or unrecognised, 4 page checker errors.
//!
//! The program is this library, so that it can be tested; the binary
//! calls [`run`] and nothing else.

// REQ-SEC-003: this crate reads input from outside its process.
#![deny(
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

mod ansi;
mod args;
#[cfg(any(feature = "view", feature = "keyboard"))]
mod clock;
mod command_line;
mod commands;
mod frame;
mod image;
#[cfg(any(feature = "view", feature = "keyboard"))]
mod nfc;
mod operations;
mod options;
#[cfg(any(feature = "view", feature = "keyboard"))]
mod page_rules;
mod picture;
mod records;
mod rules_json;
mod run;
mod script;
mod terminal;
#[cfg(feature = "view")]
mod view;

pub use run::run;

/// The blocks of a stored event sound from `neottx sound pack --events`'
/// JSON event list (DEC-7682 item 2), or why it is refused. For the fuzz
/// target of the reader (REQ-TST-040), which reads the file as untrusted
/// input.
///
/// # Errors
/// What is wrong with the file, in words.
#[cfg(feature = "sound")]
#[doc(hidden)]
pub fn sound_event_blocks(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    commands::sound_event_blocks(bytes)
}

/// Reads `arguments` as neottx's command line, without running anything:
/// the text to print instead of running, if any, and whether it is a
/// usage error. For the fuzz target of the parser (REQ-TST-040), which
/// reads the command line as untrusted input.
#[doc(hidden)]
#[must_use]
pub fn read_command_line(arguments: impl IntoIterator<Item = std::ffi::OsString>) -> Option<(String, bool)> {
    match command_line::parse(&args::NEOTTX, arguments) {
        command_line::Outcome::Run(_) => None,
        command_line::Outcome::Print { text, error } => Some((text, error)),
    }
}

/// Reads `arguments` as neottx's command line, without running anything:
/// the values given for the argument `id` when the line would run, as the
/// parser holds them. For the fuzz target of the parser (REQ-TST-040),
/// which checks that a value reaches the command byte for byte.
#[doc(hidden)]
#[must_use]
pub fn command_line_values(
    arguments: impl IntoIterator<Item = std::ffi::OsString>,
    id: &str,
) -> Option<Vec<std::ffi::OsString>> {
    match command_line::parse(&args::NEOTTX, arguments) {
        command_line::Outcome::Run(matches) => {
            Some(matches.paths(id).into_iter().map(std::path::PathBuf::into_os_string).collect())
        }
        command_line::Outcome::Print { .. } => None,
    }
}

use neoteletext_input::MAX_MESSAGE;

// The engine's three names for the input system's largest message agree.
const _: () = assert!(
    neoteletext_web::consts::INPUT_MESSAGE_MAX == MAX_MESSAGE
        && neoteletext_app::pipe::MAX_INPUT_MESSAGE == MAX_MESSAGE
);
// The push connection holds a move for every contact, and the longest
// move fits its slot (REQ-RCH-035, REQ-RCH-045).
const _: () = assert!(
    neoteletext_web::consts::PUSH_MOVE_SLOTS == neoteletext_input::MAX_CONTACTS
        && neoteletext_web::consts::PUSH_MOVE_MAX >= neoteletext_input::event::MAX_MOVE_BYTES
);
