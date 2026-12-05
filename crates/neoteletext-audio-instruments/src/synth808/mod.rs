//! synth808: the eleven voice circuits of a drum machine, struck from MIDI
//! notes and rendered to 16-bit mono samples at 48,000 Hz.
//!
//! Which instrument it models is said in
//! `neoteletext-common/docs/audio/synthesizers.md`. It is codec 21 of the
//! audio profile, the next code free after synth303's 20 (DEC-7774 item 6;
//! the effects' proposal DEC-7769 takes 22 to 24). The audio crate's codec
//! entry, the page rules' family code, the server's calls and the kits are
//! the integration step's (TODO-7019 step 8) and are not yet made.

pub mod interface;
pub mod patch;

pub use patch::{PATCH_BYTES, Patch, PatchFault};
