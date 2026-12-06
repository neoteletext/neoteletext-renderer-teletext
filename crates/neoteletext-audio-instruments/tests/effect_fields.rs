//! An effect set by its field's name (`neoteletext-common/docs/script-api.md`
//! section 3.5.6, `Effect.set`; DEC-7830 gap N4, TODO-7831): each effect's
//! public table from field to controller, the control changes that set a
//! field in its own scale, and the messages an effect takes.

// The tables need only the interface; the tracker reads them.
#![cfg(feature = "interface")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::effects::interface::{
    ECHO_TAPE_LENGTH, ECHO_TIME_COARSE, ECHO_TIME_FINE, MOST_SET_MESSAGES, Source, accepts, parameters, set_messages,
    setting, settings,
};
use neoteletext_audio_instruments::midi::{Banks, Message, class, family, status};
use neoteletext_audio_instruments::watch::Watched;

/// The effects' codes.
const EFFECTS: [u8; 3] = [family::TAPEECHO, family::HALLREVERB, family::BANDVOCODER];

// Verifies DEC-7830 gap N4 (script-api.md section 3.5.6, `Effect.set`;
// effects.md EFX-13): each effect's table from field to controller is
// public, one setting a field; and the control changes `set_messages` gives
// for any value in a field's range, given to the effect's tracker after its
// start, read back as that value, for every field of every effect but the
// tape length, which only the setup sets. A value outside the range, and a
// field past the table, give none.
#[test]
fn every_effect_field_is_set_by_its_controller_and_read_back() {
    let banks = Banks::none();
    for code in EFFECTS {
        let fields = parameters(code).unwrap();
        assert_eq!(settings(code).len(), fields.len(), "{code}: a setting for every field");
        for (number, field) in (0_u16..).zip(fields) {
            let (found, setting) = setting(code, field.name).unwrap();
            assert_eq!((found, setting), (number, settings(code)[usize::from(number)]));
            for value in [field.least, i32::midpoint(field.least, field.greatest), field.greatest] {
                let mut watched = Watched::new(code, 0, &banks).unwrap();
                watched.take_block(&[], &banks);
                let (messages, count) = set_messages(code, number, value).unwrap();
                assert!((1..=MOST_SET_MESSAGES).contains(&count));
                for message in &messages[..count] {
                    assert_eq!(message.kind(), status::CONTROL_CHANGE);
                    assert!(accepts(code, &Message::Channel(*message)), "{code} {}", field.name);
                    watched.channel_message(message.status, message.data1, message.data2, &banks);
                }
                let read = watched.read(class::FIELD, 0, number, &banks);
                if setting.settable_after_start() {
                    assert_eq!(read, value, "{code} {} at {value}", field.name);
                } else {
                    assert_eq!(setting.source, Source::Tape);
                    assert_eq!(messages[0].data1, ECHO_TAPE_LENGTH);
                }
            }
            assert!(set_messages(code, number, field.greatest + 1).is_none());
            assert!(set_messages(code, number, field.least - 1).is_none());
        }
        assert!(set_messages(code, u16::try_from(fields.len()).unwrap(), 0).is_none());
        assert!(setting(code, "no such field").is_none());
    }
    // The tape echo's time, 375 ms, is the coarse controller with 375 ÷ 128
    // and then the fine one with the remainder (TE-3).
    let (time, _) = setting(family::TAPEECHO, "time").unwrap();
    let (messages, count) = set_messages(family::TAPEECHO, time, 375).unwrap();
    assert_eq!(count, 2);
    assert_eq!(
        [(messages[0].data1, messages[0].data2), (messages[1].data1, messages[1].data2)],
        [(ECHO_TIME_COARSE, 2), (ECHO_TIME_FINE, 119)]
    );
    assert!(parameters(family::SYNTH7).is_none() && settings(family::SYNTH7).is_empty());
}
