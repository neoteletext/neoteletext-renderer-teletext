//! The audio profile's layer over its instruments (area AUD, DEC-6410):
//! what NeoTeletext adds to the devices that synth6581, synth7, the
//! analogue synthesizers, the drum machine and the effects are.
//!
//! The devices themselves (each family's synthesis, its patches and banks,
//! its settings, its MIDI layer and its effects) are the devices' core,
//! the workspace's crate `neoteletext_audio_devices`, which this crate
//! re-exports under the same paths: `midi`, each family's
//! module and `effects` hold the core's items and, beside them, this
//! crate's own. What is NeoTeletext's alone is here:
//!
//! - the audio profile's codec codes and a block's event list
//!   ([`midi::family`], [`midi::block`], [`midi::play_block`]);
//! - each family's restatement for the server ([`midi::restate`], each
//!   family's `interface::Tracker`);
//! - what a page's rules read and play ([`midi::state`], `watch`);
//! - local sounds, a script's instruments and effects (`local`), with the
//!   patches it sends inline (`inline`);
//! - a family's patch packed from its settings and read back to them
//!   (`packing`);
//! - messages placed at their sample inside a rendered pull, by their
//!   time `at` ([`placed`]).
//!
//! Everything here is `no_std`, integer-only and allocation-free; every
//! buffer has a size fixed by its type. No input makes a block cost more
//! than the bound of its instrument (REQ-6412 item 7).
//!
//! The features name the core's own: `analog`, each family's (`synth106`,
//! `synthd`, `synth53`, `synth8`, `synth80`, `synth303`, `synth808`), the
//! effect path (`effects`, with `tapeecho`, `spring`, `hallreverb`,
//! `bandvocoder` and `graphicequaliser`), and `interface`, which is what the server needs of every
//! family without its synthesis (`server.md`, SRV-87, SRV-88).
//!
//! # Whose code this is
//!
//! This crate is the project's own, MIT. Where the devices' core's code
//! comes from, and the Apache-2.0 files of synth7's parameter layer it
//! keeps with their notices, is said in `neoteletext-audio-devices`
//! (`LICENSING.md`, section 5).
//!
//! # Threads and shared state
//!
//! The crate holds no global or static mutable state, and no type in it
//! uses interior mutability, so each of its types is `Send` and `Sync`
//! whenever what it borrows from the caller is (REQ-DOC-001). Every
//! function that changes state takes `&mut self` or a `&mut` argument, so
//! a value shared between threads needs the caller's own lock; a value used
//! by one thread at a time needs nothing. The crate starts no thread.
//!
//! # Memory, ranges and errors
//!
//! Who owns memory is in each signature, and the documentation says only
//! what a signature cannot (REQ-DOC-001): a function borrows what it takes
//! by reference for the call alone and keeps nothing of it afterwards; the
//! crate allocates nothing. The range an argument may take is held by its
//! type where a type can hold it, and otherwise stated in its documentation
//! with the constant that bounds it; a value outside its range is refused
//! with an error, or clamped or ignored as its documentation says, and
//! never panics (REQ-GEN-006). A function that can fail returns `Result`,
//! and each error type is an enumeration whose variants say what each means
//! (REQ-GEN-011).

#![no_std]
// REQ-SEC-015: only the C interface crate may contain unsafe code.
#![forbid(unsafe_code)]
// REQ-SEC-003: everything here reads untrusted input.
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
// REQ-GEN-016: nothing that ships computes in floating point, so that the
// crate runs the same on a processor with no floating-point unit. The
// tests inside the crate compare against f64 and are left out.
#![cfg_attr(not(test), deny(clippy::float_arithmetic, clippy::float_cmp))]

#[cfg(test)]
extern crate std;

#[cfg(feature = "analog")]
pub use neoteletext_audio_devices::analog;
#[cfg(feature = "interface")]
pub use neoteletext_audio_devices::arpeggio;
pub use neoteletext_audio_devices::{BLOCK_SAMPLES, REFERENCE_LEVEL_TENTHS, SAMPLE_RATE, output};

#[cfg(any(feature = "effects", feature = "interface"))]
pub mod effects;
#[cfg(feature = "interface")]
pub mod inline;
#[cfg(any(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808",
    feature = "effects"
))]
pub mod local;
pub mod midi;
#[cfg(feature = "interface")]
pub mod packing;
pub mod placed;
#[cfg(feature = "interface")]
pub mod synth106;
#[cfg(any(feature = "synth303", feature = "interface"))]
pub mod synth303;
#[cfg(any(feature = "synth53", feature = "interface"))]
pub mod synth53;
#[cfg(any(feature = "synth6581", feature = "interface"))]
pub mod synth6581;
#[cfg(any(feature = "synth7", feature = "interface"))]
pub mod synth7;
#[cfg(any(feature = "synth8", feature = "interface"))]
pub mod synth8;
#[cfg(any(feature = "synth80", feature = "interface"))]
pub mod synth80;
#[cfg(any(feature = "synth808", feature = "interface"))]
pub mod synth808;
#[cfg(feature = "interface")]
pub mod synthd;
#[cfg(feature = "interface")]
pub mod watch;
