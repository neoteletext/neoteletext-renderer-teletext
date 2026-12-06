//! The Standard MIDI File reader, and the clock over what it read.
#![no_main]

use libfuzzer_sys::fuzz_target;
use ttxaudio::smf::{self, Clock, Kind};

fuzz_target!(|data: &[u8]| {
    if let Ok(song) = smf::read(data) {
        let mut clock = Clock::new(song.division, ttxaudio::SAMPLE_RATE);
        for event in &song.events {
            let _ = clock.sample(event.tick);
            if let Kind::Tempo(tempo) = event.kind {
                clock.set_tempo(event.tick, tempo);
            }
        }
        let _ = clock.sample(song.end);
    }
});
