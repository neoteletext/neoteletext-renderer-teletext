//! synthD, codec 15 (`neoteletext-common/docs/audio/synthd.md`, cited as
//! "SD-n"): the devices' core's family (`neoteletext_audio_devices::synthd`),
//! re-exported whole, with the server's restatement beside its interface
//! ([`interface::Tracker`]).

pub use neoteletext_audio_devices::synthd::*;
pub mod interface;
