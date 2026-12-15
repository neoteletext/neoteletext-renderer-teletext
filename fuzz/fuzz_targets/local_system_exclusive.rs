//! What a page's script gives a local sound beyond a rule's channel message
//! (`neoteletext-common/docs/script-api.md` section 3.5; DEC-7830 gaps N1,
//! N2 and N4): the first three bytes choose a synthesizer family, the
//! synth6581 family among them, its variant and its option, and the rest is
//! read as steps, each a length byte, that many bytes given as one system
//! exclusive message (the bytes after its `0xF0`) to the local sound and to
//! its tracker, after the family's interface is asked whether it takes
//! them, and a count of samples to render. A step whose length byte is
//! `0xFF` instead sets an effect's field from two bytes, through
//! `set_messages`, and feeds the control changes it gives to that effect's
//! tracker. Whatever the bytes hold, nothing panics, every render gives its
//! samples, a message the reader passes over changes no field, and every
//! field reads within the range its table states.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_audio_instruments::effects::interface::{
    MOST_SET_MESSAGES, parameters_of_code as parameters, set_messages_of_code as set_messages,
};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::block::whole_system_exclusive;
use neoteletext_audio_instruments::midi::{Banks, Instrument, Message, Outcome, StageCode, class, family};
use neoteletext_audio_instruments::watch::{Watched, accepts};

/// The synthesizer families, each of which has a local sound (RULE-60 as
/// DEC-7830 gap N1 revises it).
const FAMILIES: [u8; 9] = [
    family::synth6581,
    family::synth7,
    family::synth106,
    family::synthd,
    family::synth53,
    family::synth8,
    family::synth80,
    family::synth303,
    family::synth808,
];
/// The effects, whose fields a step may set.
const EFFECTS: [u8; 4] = [family::tapeecho, family::hallreverb, family::bandvocoder, family::graphicequaliser];
/// The variants and options tried: one more than any family has.
const CHOICES: u8 = 4;
/// The length byte of a step that sets an effect's field.
const SET_STEP: u8 = 0xFF;
/// The parts a script can name: MIDI channels 1 to 16.
const PARTS: u8 = 16;

/// Checks every field of `watched` reads within its range on every part.
fn read_fields(watched: &Watched, banks: &Banks<'_>) {
    for part in 0..PARTS {
        for (number, field) in (0_u16..).zip(watched.fields()) {
            if let Some(value) = watched.field(part, number, banks) {
                assert!((field.least..=field.greatest).contains(&value), "{} reads {value}", field.name);
            }
        }
    }
}

/// Every field's value of `watched` on part 0.
fn fields_of(watched: &Watched, banks: &Banks<'_>) -> Vec<i32> {
    (0_u16..).zip(watched.fields()).map(|(number, _)| watched.read(class::FIELD, 0, number, banks)).collect()
}

fuzz_target!(|data: &[u8]| {
    let [chosen, variant, option, rest @ ..] = data else { return };
    let mut rest: &[u8] = rest;
    let code = FAMILIES[usize::from(*chosen) % FAMILIES.len()];
    let (variant, option) = (variant % CHOICES, option % CHOICES);
    let banks = Banks::none();
    let (Some(mut local), Some(mut watched)) =
        (Local::new(code, variant, option, option), Watched::new(code, variant, &banks))
    else {
        return;
    };
    local.start_with(&banks, &[]);
    let effect = EFFECTS[usize::from(*chosen) % EFFECTS.len()];
    let mut effect_watched = Watched::new(effect, 0, &banks).expect("every effect has fields");
    effect_watched.take_block(&[], &banks);
    let mut pcm = [0_i16; u8::MAX as usize];
    while let [length, after @ ..] = rest {
        let length = *length;
        if length == SET_STEP {
            let [number, value, after @ ..] = after else { return };
            let (number, value) = (*number, *value);
            rest = after;
            let fields = parameters(effect).expect("an effect");
            let set = set_messages(effect, u16::from(number), i32::from(value) * 2 - 64);
            if let Some((messages, count)) = set {
                assert!(usize::from(number) < fields.len() && (1..=MOST_SET_MESSAGES).contains(&count));
                for message in messages.iter().take(count) {
                    effect_watched.channel_message(message.status, message.data1, message.data2, &banks);
                }
            }
            read_fields(&effect_watched, &banks);
            continue;
        }
        let (message, after) = after.split_at(usize::from(length).min(after.len()));
        let Some((&samples, after)) = after.split_first() else { return };
        rest = after;
        let whole = whole_system_exclusive(message);
        // A family takes no message that is not whole.
        if !whole {
            assert!(!accepts(code, variant, &Message::SystemExclusive(message)));
        }
        let before = fields_of(&watched, &banks);
        let outcome = local.system_exclusive(message, &banks);
        watched.system_exclusive(message, &banks);
        if !whole {
            assert_eq!(outcome, Outcome::PassedOver);
            assert_eq!(fields_of(&watched, &banks), before, "a message passed over changes no field");
        }
        local.render(&mut pcm[..usize::from(samples)]);
        read_fields(&watched, &banks);
    }
    local.release_all();
    local.render(&mut pcm);
    let meter = local.meter(0);
    assert!(meter.stage.code() <= 4);
});
