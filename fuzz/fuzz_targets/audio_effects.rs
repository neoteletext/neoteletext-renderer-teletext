//! The effect path (`neoteletext-common/docs/audio/effects.md`, DEC-7769)
//! from arbitrary setups, control changes, notes and taps, for every effect
//! family this build has: the pass-through, the tape echo with its spring,
//! the hall reverb, the channel vocoder and the graphic equaliser. The first byte chooses the family and the next two the length
//! of the setup block taken from the input, whose control changes size the
//! effect's memory. The rest is read as steps of four bytes: a status and
//! two data bytes given as a `LOCAL_MIDI` command's message, and a count of
//! samples rendered after it from taps the step's bytes seed, of a length
//! that is sometimes the render's, sometimes shorter and sometimes longer.
//!
//! Whatever the setup, the messages and the taps hold, nothing panics; the
//! storage the family asks for is refused at any other size and taken at
//! its own; the memory is within `MOST_EFFECT_BYTES`; the masks name only
//! the view's channels; and once the inputs fall silent for the family's
//! stated tail from its settings, every sample is exactly zero.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_audio_instruments::effects::family::FAMILIES;
use neoteletext_audio_instruments::effects::{
    AnyEffect, CHANNEL_MASK, CHANNELS, MOST_EFFECT_BYTES, PULLED_BLOCK_SAMPLES, SetupMessages,
};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::{Banks, MOST_BLOCK_BYTES, MOST_EVENTS};

/// The bytes of a step: a status, two data bytes and a count of samples.
const STEP_BYTES: usize = 4;
/// The most samples a step renders: a count byte's largest.
const MOST_STEP_SAMPLES: usize = u8::MAX as usize;
/// The most samples of silence the target renders to reach a tail: two
/// seconds, past which an input's tail is not followed (a fuzz input whose
/// settings ring longer is checked up to the effect's own idle test).
const MOST_TAIL_SAMPLES: u32 = 96_000;

/// A small generator of tap samples from a step's bytes (Marsaglia,
/// "Xorshift RNGs", 2003, the 32-bit shifts 13, 17 and 5).
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> i16 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 16) as i16
    }
}

/// Renders `samples` samples of `effect` from silent taps.
fn render_silence(effect: &mut Local<Vec<i16>, Vec<i32>>, samples: u32) {
    let mut out = [0_i16; PULLED_BLOCK_SAMPLES];
    let mut left = usize::try_from(samples).expect("a tail counts in a usize");
    while left > 0 {
        let length = PULLED_BLOCK_SAMPLES.min(left);
        effect.render_effect(&[&[]; CHANNELS], &mut out[..length]);
        left -= length;
    }
}

fuzz_target!(|data: &[u8]| {
    let [chosen, setup_high, setup_low, rest @ ..] = data else { return };
    let family = FAMILIES[usize::from(*chosen) % FAMILIES.len()];
    let setup_length = usize::from(u16::from_be_bytes([*setup_high, *setup_low])).min(MOST_BLOCK_BYTES);
    let (setup, steps) = rest.split_at(setup_length.min(rest.len()));

    // The memory is what the family asks of its setup, and nothing else.
    let messages = SetupMessages::read(setup);
    let storage = family.storage(messages.as_slice());
    let bytes = storage.bytes().expect("a family's storage is counted in a usize");
    assert!(bytes <= MOST_EFFECT_BYTES, "{} asks {bytes} bytes", family.name());
    let wrong_cells =
        AnyEffect::new(family, messages.as_slice(), vec![0_i16; storage.cells + 1], vec![0_i32; storage.words]);
    let wrong_words =
        AnyEffect::new(family, messages.as_slice(), vec![0_i16; storage.cells], vec![0_i32; storage.words + 1]);
    assert!(wrong_cells.is_none() && wrong_words.is_none(), "storage of the wrong size is refused");
    let mut effect = Local::effect(family, setup, vec![0_i16; storage.cells], vec![0_i32; storage.words])
        .expect("the storage the family asked for is taken");
    let played = effect.start_with(&Banks::none(), setup);
    assert!(played.events as usize <= MOST_EVENTS);

    let mut taps = [[0_i16; 2 * MOST_STEP_SAMPLES]; CHANNELS];
    let mut out = [0_i16; MOST_STEP_SAMPLES];
    for &[status, data1, data2, count] in steps.as_chunks::<STEP_BYTES>().0 {
        let _ = effect.channel_message(status, data1, data2, &Banks::none());
        let mut noise = Noise(u32::from_be_bytes([status, data1, data2, count]) | 1);
        for sample in taps.iter_mut().flatten() {
            *sample = noise.next();
        }
        // A tap as long as the render, shorter, or longer, by the step.
        let samples = usize::from(count);
        let tap_length = match data2 % 3 {
            0 => samples,
            1 => samples / 2,
            _ => samples * 2,
        };
        let given: [&[i16]; CHANNELS] = core::array::from_fn(|channel| &taps[channel][..tap_length]);
        effect.render_effect(&given, &mut out[..samples]);
        assert_eq!(effect.reads() & !CHANNEL_MASK, 0, "reads names a channel the view has not");
        assert_eq!(effect.take() & !CHANNEL_MASK, 0, "take names a channel the view has not");
    }

    // Silence in: after the family's tail from its settings, silence out,
    // exactly (effects.md section 8 item 2).
    let tail = effect.as_effect().and_then(AnyEffect::tail);
    if let Some(tail) = tail.filter(|&tail| tail <= MOST_TAIL_SAMPLES) {
        render_silence(&mut effect, tail);
        let mut after = [0_i16; PULLED_BLOCK_SAMPLES];
        effect.render_effect(&[&[]; CHANNELS], &mut after);
        assert!(after.iter().all(|&sample| sample == 0), "{} sounds after its tail of {tail}", family.name());
    }
});
