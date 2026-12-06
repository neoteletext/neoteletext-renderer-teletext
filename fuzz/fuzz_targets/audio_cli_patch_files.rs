//! Every instrument's reading of a patch or bank file given with `--patch`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_audio_cli::devices::{self, Choice, Device};

fuzz_target!(|data: &[u8]| {
    for entry in devices::DEVICES {
        if matches!(entry.device, Device::Effect(_)) {
            continue;
        }
        let choice = Choice { patch: Some(data), ..Choice::default() };
        let _ = devices::patch_file(entry.device, &choice);
    }
});
