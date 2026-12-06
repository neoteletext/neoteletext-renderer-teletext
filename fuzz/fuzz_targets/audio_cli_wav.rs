//! The WAV reader, read to its end.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_audio_cli::wav::WavReader;

/// Samples read at once: an effect's block.
const BLOCK_SAMPLES: usize = 128;

fuzz_target!(|data: &[u8]| {
    if let Ok(mut reader) = WavReader::new(data) {
        let mut block = [0_i16; BLOCK_SAMPLES];
        while let Ok(count) = reader.read_mono(&mut block) {
            if count == 0 {
                break;
            }
        }
    }
});
