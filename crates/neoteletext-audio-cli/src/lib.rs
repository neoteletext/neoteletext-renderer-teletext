//! The `neottx-audio` command's readers and writers of files, and its
//! devices: everything the command does that is not reading its own
//! arguments.
//!
//! Every reader here takes untrusted bytes: a Standard MIDI File
//! ([`smf`]), a file of system exclusive messages ([`syx`]) or a WAV file
//! ([`wav`]). Each bounds every length by the bytes actually present and
//! every allocation by a named constant or by those bytes, and refuses
//! what breaks its format with an error that says where; none panics. Each
//! has a fuzz target in `fuzz/`.
#![forbid(unsafe_code)]
// Every reader here takes outside input: no input may make it panic.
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

pub mod devices;
pub mod json;
pub mod render;
pub mod smf;
pub mod syx;
pub mod wav;

/// The rate every device renders at, in samples a second.
pub const SAMPLE_RATE: u32 = neoteletext_audio_devices::SAMPLE_RATE;
