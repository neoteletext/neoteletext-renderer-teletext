//! synth8, codec 17 (`neoteletext-common/docs/audio/synth8.md`, cited as
//! "S8-n"): the devices' core's family (`neoteletext_audio_devices::synth8`),
//! re-exported whole, with the server's restatement beside its interface
//! ([`interface::Tracker`]).

pub use neoteletext_audio_devices::synth8::*;
pub mod interface;
