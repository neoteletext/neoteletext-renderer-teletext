//! synth53, synth52 and synth51, codec 16
//! (`neoteletext-common/docs/audio/synth53-synth52-synth51.md`, cited as
//! "S53-n"): the devices' core's family
//! (`neoteletext_audio_devices::synth53`), re-exported whole, with the
//! server's restatement beside its interface ([`interface::Tracker`]).

// Under `interface` alone the core's module holds only its `interface`,
// which this crate's own shadows.
#[cfg(feature = "synth53")]
pub use neoteletext_audio_devices::synth53::*;
pub mod interface;
