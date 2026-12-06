//! synth7, codec 13 and its banks codec 19
//! (`neoteletext-common/docs/audio/synth7.md`, cited as "S7-n"): the devices'
//! core's family (`neoteletext_audio_devices::synth7`), re-exported whole,
//! with the server's restatement beside its interface
//! ([`interface::Tracker`]).

pub use neoteletext_audio_devices::synth7::*;
pub mod interface;
