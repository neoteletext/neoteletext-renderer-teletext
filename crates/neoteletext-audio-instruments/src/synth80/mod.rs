//! synth80, codec 18 (`neoteletext-common/docs/audio/synth80.md`, cited as
//! "S80-n"): the devices' core's family
//! (`neoteletext_audio_devices::synth80`), re-exported whole, with the
//! server's restatement beside its interface ([`interface::Tracker`]).

pub use neoteletext_audio_devices::synth80::*;
pub mod interface;
