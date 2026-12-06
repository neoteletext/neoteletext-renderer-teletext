//! synth808, codec 21 (`neoteletext-common/docs/audio/synth808.md`): the
//! devices' core's family (`neoteletext_audio_devices::synth808`), re-exported
//! whole, with the server's restatement beside its interface
//! ([`interface::Tracker`]).

pub use neoteletext_audio_devices::synth808::*;
pub mod interface;
