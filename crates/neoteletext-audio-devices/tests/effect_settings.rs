//! An effect set by its setting's name (DEC-7830 gap N4, TODO-7831): each
//! effect's public table from setting to controller, the control changes
//! that set a setting in its own scale, and the messages an effect takes.

// The tables are the interface's.
#![cfg(feature = "interface")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_devices::effects::interface::{
    ECHO_TAPE_LENGTH, ECHO_TIME_COARSE, ECHO_TIME_FINE, KINDS, Kind, MOST_SET_MESSAGES, Source, accepts, parameters,
    set_messages, setting, settings,
};
use neoteletext_audio_devices::midi::{Message, status};

// Verifies DEC-7830 gap N4 (effects.md EFX-13): each effect's table from
// setting to controller is public, one entry a setting; and `set_messages`
// gives, for any value in a setting's range, control changes the effect
// takes, the tape length's the tape's own controller. A value outside the
// range, and a number past the table, give none.
#[test]
fn every_effect_setting_is_set_by_its_controller() {
    for kind in KINDS {
        let fields = parameters(kind);
        assert_eq!(settings(kind).len(), fields.len(), "{kind:?}: a setting for every entry");
        for (number, field) in (0_u16..).zip(fields) {
            let (found, setting) = setting(kind, field.name).unwrap();
            assert_eq!((found, setting), (number, settings(kind)[usize::from(number)]));
            for value in [field.least, i32::midpoint(field.least, field.greatest), field.greatest] {
                let (messages, count) = set_messages(kind, number, value).unwrap();
                assert!((1..=MOST_SET_MESSAGES).contains(&count));
                for message in &messages[..count] {
                    assert_eq!(message.kind(), status::CONTROL_CHANGE);
                    assert!(accepts(kind, &Message::Channel(*message)), "{kind:?} {}", field.name);
                }
                if !setting.settable_after_start() {
                    assert_eq!(setting.source, Source::Tape);
                    assert_eq!(messages[0].data1, ECHO_TAPE_LENGTH);
                }
            }
            assert!(set_messages(kind, number, field.greatest + 1).is_none());
            assert!(set_messages(kind, number, field.least - 1).is_none());
        }
        assert!(set_messages(kind, u16::try_from(fields.len()).unwrap(), 0).is_none());
        assert!(setting(kind, "no such setting").is_none());
    }
    // The tape echo's time, 375 ms, is the coarse controller with 375 ÷ 128
    // and then the fine one with the remainder (TE-3).
    let (time, _) = setting(Kind::TapeEcho, "time").unwrap();
    let (messages, count) = set_messages(Kind::TapeEcho, time, 375).unwrap();
    assert_eq!(count, 2);
    assert_eq!(
        [(messages[0].data1, messages[0].data2), (messages[1].data1, messages[1].data2)],
        [(ECHO_TIME_COARSE, 2), (ECHO_TIME_FINE, 119)]
    );
}
