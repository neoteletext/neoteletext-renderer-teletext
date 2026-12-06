//! synth106 and synth60, codec 14
//! (`neoteletext-common/docs/audio/synth106-synth60.md`, cited as "S106-n"):
//! the devices' core's family (`neoteletext_audio_devices::synth106`),
//! re-exported whole, with the server's restatement beside its interface
//! ([`interface::Tracker`]).

pub use neoteletext_audio_devices::synth106::*;
pub mod interface;
