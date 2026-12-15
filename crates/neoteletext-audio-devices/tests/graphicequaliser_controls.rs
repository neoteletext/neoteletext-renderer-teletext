//! The graphic equaliser's messages, controllers, bounds and silence
//! (`neoteletext-common/docs/audio/graphicequaliser.md` GEQ-2, GEQ-3 and
//! GEQ-6 to GEQ-9; DEC-8301 item 2), on its kernel and on the effect path.

// Without the feature there is no equaliser to test.
#![cfg(feature = "graphicequaliser")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test"
)]

mod graphicequaliser_support;

use graphicequaliser_support::{Equaliser, FULL, Noise, controller, equaliser, render, render_with, value};
use neoteletext_audio_devices::analog::LIMIT;
use neoteletext_audio_devices::effects::graphicequaliser::{BANDS, MOST_DECIBELS, SECTION_LIMIT};
use neoteletext_audio_devices::effects::interface::{self, Kind};
use neoteletext_audio_devices::effects::{
    AnyEffect, CHANNELS, FULL_SCALE, Family, Kernel, PULLED_BLOCK_SAMPLES, Storage,
};
use neoteletext_audio_devices::midi::{ChannelMessage, DATA_MAX, Message, Outcome, status};

/// The equaliser on the effect path, hearing channel 0 at full level and
/// wet only, with `bands` set in its setup.
fn on_the_path(bands: &[(usize, i32)]) -> AnyEffect<Vec<i16>, Vec<i32>> {
    let family = Family::from_name("graphicequaliser").expect("the build has the equaliser");
    assert_eq!(family.storage(&[]), Storage::NONE);
    let mut effect = AnyEffect::new(family, &[], Vec::new(), Vec::new()).expect("no storage is taken");
    let mut setup = vec![(20, DATA_MAX)];
    setup.extend(bands.iter().map(|&(band, decibels)| (controller(band), value(decibels))));
    for (controller, value) in setup {
        let message = ChannelMessage::new(status::CONTROL_CHANGE, 0, controller, value);
        assert_eq!(effect.midi(&Message::Channel(message)), Outcome::Applied);
    }
    effect
}

/// Renders `tap` through `effect` in pulled blocks.
fn render_path(effect: &mut AnyEffect<Vec<i16>, Vec<i32>>, tap: &[i16]) -> Vec<i16> {
    let mut out = Vec::with_capacity(tap.len());
    for block in tap.chunks(PULLED_BLOCK_SAMPLES) {
        let mut samples = vec![0_i16; block.len()];
        let taps: [&[i16]; CHANNELS] = [block, &[], &[], &[]];
        effect.render(&taps, &mut samples);
        out.extend_from_slice(&samples);
    }
    out
}

/// Noise of 16-bit samples within ±`amplitude`.
fn noise_samples(seed: u32, length: usize, amplitude: i32) -> Vec<i16> {
    let mut noise = Noise(seed);
    (0..length).map(|_| noise.next(amplitude) as i16).collect()
}

// Verifies GEQ-2: notes, pitch bend, program change, every controller that
// is not the path's or a band's, and values above 127 are passed over and
// change no sample.
#[test]
fn notes_and_unknown_controllers_are_passed_over_and_change_nothing() {
    let bands = [(0, 6), (5, -6), (9, 12)];
    let tap = noise_samples(0x1234_5678, 4 * PULLED_BLOCK_SAMPLES, i32::from(i16::MAX));
    let mut plain = on_the_path(&bands);
    let mut given = on_the_path(&bands);
    let mut passed_over = vec![
        ChannelMessage::new(status::NOTE_ON, 0, 60, 100),
        ChannelMessage::new(status::NOTE_OFF, 3, 60, 0),
        ChannelMessage::new(status::PITCH_BEND, 0, 0, 127),
        ChannelMessage::new(status::PROGRAM_CHANGE, 0, 5, 0),
        // A band's controller with a value above 127.
        ChannelMessage::new(status::CONTROL_CHANGE, 0, controller(0), 128),
    ];
    for unknown in (0..=DATA_MAX).filter(|&number| !matches!(number, 7 | 20..=25 | 102..=111 | 120..)) {
        passed_over.push(ChannelMessage::new(status::CONTROL_CHANGE, 15, unknown, 0));
    }
    let first = render_path(&mut plain, &tap);
    assert_eq!(render_path(&mut given, &tap), first);
    for message in passed_over {
        assert_eq!(given.midi(&Message::Channel(message)), Outcome::PassedOver, "{message:?}");
        assert!(!interface::accepts(Kind::graphicequaliser, &Message::Channel(message)), "{message:?}");
    }
    assert_eq!(render_path(&mut given, &tap), render_path(&mut plain, &tap));
}

// Verifies GEQ-3: each band is its own controller, 102 to 111, on every
// MIDI channel, at 64 plus its decibels: `set_messages` sends that, the
// kernel takes it, and the settings' table reads it back.
#[test]
fn each_band_is_its_controller_at_64_plus_its_decibels() {
    let most = i32::from(MOST_DECIBELS);
    let names = interface::EQUALISER_BANDS;
    assert_eq!(
        names,
        [
            "band_31_5",
            "band_63",
            "band_125",
            "band_250",
            "band_500",
            "band_1000",
            "band_2000",
            "band_4000",
            "band_8000",
            "band_16000"
        ]
    );
    for (band, name) in names.into_iter().enumerate() {
        let (number, setting) = interface::setting(Kind::graphicequaliser, name).expect("a band's setting");
        assert_eq!(usize::from(number), 7 + band, "{name}");
        assert_eq!(setting.source, interface::Source::Centred(102 + band as u8));
        assert_eq!(interface::default_value(Kind::graphicequaliser, number), Some(0), "{name} starts at 0 dB");
        let field = &interface::parameters(Kind::graphicequaliser)[usize::from(number)];
        assert_eq!((field.least, field.greatest), (-most, most), "{name}");
        let rule = &interface::rule_fields(Kind::graphicequaliser)[usize::from(number)];
        assert_eq!((rule.name, rule.least, rule.greatest), (name, 52, 76), "{name}");
        for decibels in -most..=most {
            let (messages, count) =
                interface::set_messages(Kind::graphicequaliser, number, decibels).expect("within the range");
            assert_eq!(count, 1);
            assert_eq!(
                (messages[0].kind(), messages[0].data1, i32::from(messages[0].data2)),
                (status::CONTROL_CHANGE, 102 + band as u8, 64 + decibels)
            );
            for channel in [0, 9, 15] {
                let mut kernel = equaliser(&[]);
                let message =
                    ChannelMessage::new(status::CONTROL_CHANGE, channel, messages[0].data1, messages[0].data2);
                assert!(interface::accepts(Kind::graphicequaliser, &Message::Channel(message)));
                assert_eq!(kernel.control(message.data1, message.data2), Outcome::Applied);
                let mut expected = [0_i8; BANDS];
                expected[band] = decibels as i8;
                assert_eq!(kernel.decibels(), expected, "{name} at {decibels} dB");
            }
        }
        for outside in [-most - 1, most + 1] {
            assert!(interface::set_messages(Kind::graphicequaliser, number, outside).is_none(), "{name} {outside}");
        }
    }
    assert_eq!(equaliser(&[]).decibels(), [0; BANDS], "every band starts at 0 dB");
}

// Verifies GEQ-3: a value below 52 reads as −12 dB and above 76 as +12 dB.
#[test]
fn values_beyond_the_range_are_held_at_twelve_decibels() {
    let most = MOST_DECIBELS as i8;
    for raw in 0..=DATA_MAX {
        let mut kernel = equaliser(&[]);
        assert_eq!(kernel.control(controller(4), raw), Outcome::Applied);
        let expected = (i32::from(raw) - 64).clamp(-i32::from(most), i32::from(most)) as i8;
        assert_eq!(kernel.decibels()[4], expected, "value {raw}");
    }
}

// Verifies GEQ-3: a gain given in the setup stands at once; given once the
// equaliser sounds, each band moves toward it one decibel at the start of
// every pulled block of samples, and the output is the same sample for
// sample whatever the blocks a render is cut into.
#[test]
fn a_change_moves_one_decibel_a_block() {
    let most = i32::from(MOST_DECIBELS);
    assert_eq!(equaliser(&[(3, most)]).decibels()[3], MOST_DECIBELS as i8, "the setup's gain stands at once");
    let length = 30 * PULLED_BLOCK_SAMPLES;
    let mut noise = Noise(7);
    let input: Vec<i32> = (0..length).map(|_| noise.next(1 << 20)).collect();
    let mut outputs = Vec::new();
    for cut in [PULLED_BLOCK_SAMPLES, 50, 1] {
        let mut kernel = equaliser(&[(7, -most)]);
        let _ = render(&mut kernel, PULLED_BLOCK_SAMPLES, |n| input[n]);
        assert_eq!(kernel.control(controller(2), value(most)), Outcome::Applied);
        assert_eq!(kernel.control(controller(7), value(most)), Outcome::Applied);
        assert_eq!((kernel.decibels()[2], kernel.decibels()[7]), (0, -(MOST_DECIBELS as i8)), "not yet moved");
        let mut seen = Vec::new();
        let mut expected = Vec::new();
        outputs.push(render_with(
            &mut kernel,
            length,
            cut,
            |channel, n| if channel == 0 { input[n] } else { 0 },
            |kernel: &Equaliser, done| {
                seen.push((kernel.decibels()[2], kernel.decibels()[7]));
                // A block's step comes before its first sample: band 2
                // rises from 0 dB and band 7 from −12 dB, a decibel a block.
                let steps = done.div_ceil(PULLED_BLOCK_SAMPLES) as i8;
                expected.push((steps.min(MOST_DECIBELS as i8), (steps - MOST_DECIBELS as i8).min(MOST_DECIBELS as i8)));
            },
        ));
        assert_eq!(seen, expected, "cut into blocks of {cut}");
        assert_eq!(*seen.last().unwrap(), (MOST_DECIBELS as i8, MOST_DECIBELS as i8));
    }
    assert!(outputs.iter().all(|output| *output == outputs[0]), "the same output however it is cut");
}

// Verifies GEQ-6: full-scale noise on all four channels at once, every band
// at +12 dB (and at −12 dB, and alternating), keeps every section's state
// below `analog::LIMIT` with room to spare and every output within the
// sections' bound.
#[test]
fn full_scale_noise_with_every_band_raised_stays_within_the_limit() {
    let most = i32::from(MOST_DECIBELS);
    for pattern in
        [[most; BANDS], [-most; BANDS], core::array::from_fn(|band| if band % 2 == 0 { most } else { -most })]
    {
        let bands: Vec<(usize, i32)> = pattern.iter().copied().enumerate().collect();
        let mut kernel = equaliser(&bands);
        let mut noise = Noise(0x9E37_79B9);
        let mut largest = 0;
        let out = render_with(
            &mut kernel,
            96_000,
            PULLED_BLOCK_SAMPLES,
            |_, _| if noise.next(1) >= 0 { FULL_SCALE } else { -FULL_SCALE },
            |kernel: &Equaliser, _| largest = largest.max(kernel.largest_state()),
        );
        println!(
            "{pattern:?}: the largest state {largest} ({:.1} % of the limit)",
            f64::from(largest) / f64::from(LIMIT) * 100.0
        );
        assert!(largest < LIMIT, "{pattern:?}: {largest}");
        assert!(out.iter().all(|sample| sample.abs() <= SECTION_LIMIT), "{pattern:?}");
    }
}

// Verifies GEQ-7: after its input stops, the output is exact zero within the
// tail the kernel states, on the path too, and the kernel is then idle.
#[test]
fn a_tail_reaches_exact_zero_within_its_stated_bound_then_idles() {
    let most = i32::from(MOST_DECIBELS);
    // Every band at +12 dB rings longest; at −12 dB the least.
    for setting in [most, -most, 5] {
        let bands: Vec<(usize, i32)> = (0..BANDS).map(|band| (band, setting)).collect();
        let mut kernel = equaliser(&bands);
        let mut noise = Noise(0xDEAD_BEEF);
        let _ = render(&mut kernel, 48_000, |_| noise.next(FULL as i32));
        assert!(!kernel.is_idle());
        let tail = usize::try_from(kernel.tail().expect("the equaliser always states a tail")).unwrap();
        let ring = render(&mut kernel, tail, |_| 0);
        assert!(ring.iter().any(|&sample| sample != 0), "{setting} dB: it rings");
        assert!(kernel.is_idle(), "{setting} dB: idle after its tail of {tail}");
        let after = render(&mut kernel, 4 * PULLED_BLOCK_SAMPLES, |_| 0);
        assert!(after.iter().all(|&sample| sample == 0), "{setting} dB");

        let mut effect = on_the_path(&bands);
        let _ = render_path(&mut effect, &noise_samples(3, 48_000, i32::from(i16::MAX)));
        let tail = usize::try_from(effect.tail().unwrap()).unwrap();
        let _ = render_path(&mut effect, &vec![0; tail]);
        assert!(render_path(&mut effect, &[0; PULLED_BLOCK_SAMPLES]).iter().all(|&sample| sample == 0));
        assert!(effect.is_idle());
    }
}

// Verifies GEQ-8: the equaliser's storage is none, and it refuses any.
#[test]
fn the_storage_is_none() {
    let family = Family::from_name("graphicequaliser").expect("the build has the equaliser");
    let setups = [
        vec![],
        (0..=DATA_MAX).map(|value| ChannelMessage::new(status::CONTROL_CHANGE, 0, 102, value)).collect::<Vec<_>>(),
    ];
    for setup in setups {
        assert_eq!(family.storage(&setup), Storage::NONE);
        assert!(AnyEffect::new(family, &setup, vec![0_i16; 1], Vec::new()).is_none());
        assert!(AnyEffect::new(family, &setup, Vec::new(), vec![0_i32; 1]).is_none());
        assert!(AnyEffect::new(family, &setup, Vec::<i16>::new(), Vec::<i32>::new()).is_some());
    }
}

// Verifies GEQ-9: all sound off empties every section behind the path's
// fade, and the equaliser then answers as a new one with its settings.
#[test]
fn a_clear_empties_every_section_and_the_equaliser_answers_as_new() {
    let bands: Vec<(usize, i32)> = (0..BANDS).map(|band| (band, 12 - 2 * band as i32)).collect();
    let mut used = on_the_path(&bands);
    let _ = render_path(&mut used, &noise_samples(11, 24_000, i32::from(i16::MAX)));
    let all_sound_off = ChannelMessage::new(status::CONTROL_CHANGE, 0, 120, 0);
    assert_eq!(used.midi(&Message::Channel(all_sound_off)), Outcome::Applied);
    // The fade out, then its foot's block, then the fade back in, heard over
    // silence: the memory is emptied at the foot.
    let _ = render_path(&mut used, &[0; 8 * PULLED_BLOCK_SAMPLES]);
    assert!(used.is_idle(), "emptied and settled");
    let mut fresh = on_the_path(&bands);
    let _ = render_path(&mut fresh, &[0; 8 * PULLED_BLOCK_SAMPLES]);
    let tap = noise_samples(12, 8 * PULLED_BLOCK_SAMPLES, i32::from(i16::MAX));
    assert_eq!(render_path(&mut used, &tap), render_path(&mut fresh, &tap));
}
