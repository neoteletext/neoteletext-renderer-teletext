//! synth303, codec 20 (`neoteletext-common/docs/audio/synth303.md`, cited as
//! "S303-n"): the devices' core's family
//! (`neoteletext_audio_devices::synth303`), re-exported whole, with the
//! server's restatement beside its interface ([`interface::Tracker`]).

pub use neoteletext_audio_devices::synth303::*;
pub mod interface;
