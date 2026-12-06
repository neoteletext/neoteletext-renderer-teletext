//! synth6581 and synth8580, codec 12
//! (`neoteletext-common/docs/audio/synth6581-synth8580.md`, cited as
//! "S6581-n"): the devices' core's family
//! (`neoteletext_audio_devices::synth6581`), re-exported whole, with a block's
//! budget and the server's restatement beside its interface
//! ([`interface::BlockBudget`], [`interface::Tracker`]), and the instrument
//! the receiver plays, which holds each block to that budget ([`midi::Midi`]).

// Under `interface` alone the core's module holds only its `interface`,
// which this crate's own shadows.
#[cfg(feature = "synth6581")]
pub use neoteletext_audio_devices::synth6581::*;
pub mod interface;
#[cfg(feature = "synth6581")]
pub mod midi;
