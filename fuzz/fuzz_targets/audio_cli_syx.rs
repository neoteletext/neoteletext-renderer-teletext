//! The `.syx` reader.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = neoteletext_audio_cli::syx::read(data);
});
