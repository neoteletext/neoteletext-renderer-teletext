//! `neottx sound pack --events`' reader of a stored event sound's JSON
//! event list (DEC-7682 item 2; REQ-TST-040), from arbitrary bytes. Of
//! every run the target holds:
//!
//! - nothing panics;
//! - a list read gives 1 to `MOST_EVENT_SOUND_BLOCKS` blocks, each one the
//!   receiver's reader acts on whole (MIDI-21), and the blocks make a
//!   stored event sound the encoder accepts.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_audio::encode::Sound;
use neoteletext_audio::midi::block::check;
use neoteletext_audio::{Codec, MOST_EVENT_SOUND_BLOCKS};
use neoteletext_cli::sound_event_blocks;

fuzz_target!(|bytes: &[u8]| {
    let Ok(blocks) = sound_event_blocks(bytes) else { return };
    assert!(!blocks.is_empty() && blocks.len() <= usize::from(MOST_EVENT_SOUND_BLOCKS), "{} blocks", blocks.len());
    for (index, block) in blocks.iter().enumerate() {
        assert!(check(block).is_ok(), "block {index}: {:?}", check(block));
    }
    assert!(Sound::events(1, 1, Codec::synth7, &blocks).is_ok(), "the encoder refused the blocks");
});
