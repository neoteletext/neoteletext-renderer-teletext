//! `neottx sound pack --events` (DEC-7682 item 2): a stored synthesizer
//! event sound from a JSON event list in the server protocol's own forms
//! (`neoteletext-common/docs/audio/server.md`, cited as "SRV-n"): the
//! sound's `length` (SRV-9) and its `music` as `{"form": "events", ...}`
//! (SRV-14), whose events are the note-playing families' typed channel
//! events (SRV-10), each at its `time_us` (SRV-8). The events are written
//! into blocks by the engine's one writer, as the server writes them
//! (SRV-64).
//!
//! The file is outside input: every member is checked against its bound,
//! every unknown member is refused, and nothing is allocated past the
//! bounds below.

use neoteletext_audio::MOST_EVENT_SOUND_BLOCKS;
use neoteletext_audio::encode::{BlocksError, TimedEvent, event_blocks};
use neoteletext_audio::midi::{
    CHANNELS, ChannelMessage, DATA_MAX, MICROSECONDS_PER_TICK, MOST_BLOCK_BYTES, MOST_EVENTS, Message, PITCH_BEND_MAX,
    TICKS_PER_BLOCK, controller, status, tick_of_microseconds,
};
use serde_json::{Map, Value as Json};

/// The most events a stored sound's list holds (SRV-14:
/// `MOST_STORED_EVENTS`, 100,000).
const MOST_STORED_EVENTS: usize = 100_000;
/// Microseconds in a block: 200 ticks of 100 microseconds (MIDI-17, MIDI-25).
const BLOCK_MICROSECONDS: u64 = TICKS_PER_BLOCK as u64 * MICROSECONDS_PER_TICK;
/// The longest stored sound, in microseconds: its most blocks of 20 ms,
/// every block the OBJECT's field holds, 1,310,700,000 (about 21 minutes).
/// SRV-8 and SRV-9 set two minutes (`MOST_STORED_TIME_US`, 120,000,000),
/// the cap DEC-7904 item 14 drops (gap M8); the receiver's store bounds
/// what a sound takes.
const MOST_STORED_TIME_US: u64 = MOST_EVENT_SOUND_BLOCKS as u64 * BLOCK_MICROSECONDS;
const _: () = assert!(MOST_STORED_TIME_US == 1_310_700_000, "every block of the OBJECT's field");
/// The largest 14-bit value: a pitch bend's, a parameter number's and a
/// parameter's value (SRV-10; MIDI 1.0 4.2, Table `IIIa`).
const FOURTEEN_BIT_MAX: u16 = PITCH_BEND_MAX;
/// The bits of a 14-bit value's low data byte.
const LOW_BITS: u32 = 7;
/// The first MIDI channel as a JSON event names it (SRV-7: 1 to 16).
const FIRST_CHANNEL: u64 = 1;

/// One event's messages, as SRV-10's table writes them at one tick.
type Messages = Vec<ChannelMessage>;

/// The blocks of the stored sound `bytes` describes, each an event list the
/// receiver's reader acts on whole.
///
/// # Errors
/// What is wrong with the file, naming the member at fault.
pub fn blocks_of(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let json: Json = serde_json::from_slice(bytes).map_err(|error| format!("not a JSON event list: {error}"))?;
    let top = object(&json, "the file", &["length", "music"])?;
    let music = required(top, "music", "the file")?;
    let form = music.as_object().ok_or("music: give an object")?;
    // The form first, so that a file of another form is named as such.
    match required(form, "form", "music")?.as_str() {
        Some("events") => {}
        Some("midi_file") => {
            return Err("music: a Standard MIDI File is not read by neottx; give the events (DEC-7682 item 2)".into());
        }
        _ => return Err("music.form: give \"events\"".into()),
    }
    let music = object(music, "music", &["form", "events"])?;
    let given = required(music, "events", "music")?.as_array().ok_or("music.events: give an array")?;
    if given.len() > MOST_STORED_EVENTS {
        return Err(format!("music.events: more than {MOST_STORED_EVENTS} events (SRV-14)"));
    }
    // Each message, the tick it is at and the event it came from.
    let mut timed: Vec<(u64, ChannelMessage, usize)> = Vec::new();
    let mut last_time = 0;
    for (index, event) in given.iter().enumerate() {
        let path = format!("music.events[{index}]");
        let (time_us, messages) = event_of(event, &path)?;
        if time_us < last_time {
            return Err(format!("{path}: earlier than the event before it (SRV-14)"));
        }
        last_time = time_us;
        let tick = tick_of_microseconds(time_us);
        timed.extend(messages.into_iter().map(|message| (tick, message, index)));
    }
    let blocks = blocks_for(required(top, "length", "the file")?, timed.last().map(|&(tick, ..)| tick))?;
    let events: Vec<TimedEvent<'_>> =
        timed.iter().map(|&(tick, message, _)| TimedEvent { tick, message: Message::Channel(message) }).collect();
    let event = |at: usize| timed.get(at).map_or(0, |&(.., index)| index);
    event_blocks(&events, blocks).map_err(|error| match error {
        BlocksError::Order(at) => format!("music.events[{}]: earlier than the event before it", event(at)),
        BlocksError::PastEnd(at) => format!("music.events[{}]: past the sound's length (SRV-14)", event(at)),
        BlocksError::Message(at) => {
            format!("music.events[{}]: a message a block does not carry (MIDI-7, MIDI-8)", event(at))
        }
        BlocksError::Full(block) => format!("block {block}: more than {MOST_BLOCK_BYTES} bytes of events (MIDI-30)"),
        BlocksError::TooManyEvents(block) => format!("block {block}: more than {MOST_EVENTS} events (MIDI-31)"),
        BlocksError::CueOrder(_)
        | BlocksError::CuePastEnd(_)
        | BlocksError::CueNumber(_)
        | BlocksError::TooManyCues(_) => "a cue, which the file cannot give".into(),
    })
}

/// The sound's blocks from its `length` (SRV-9): `{"length_us": n}`, its
/// length, or `{"tail_us": n}`, how long it rings after its last event,
/// whose tick is `last`.
fn blocks_for(length: &Json, last: Option<u64>) -> Result<u16, String> {
    let given = length
        .as_object()
        .filter(|members| members.len() == 1)
        .ok_or("length: give exactly one of {\"length_us\": n} and {\"tail_us\": n} (SRV-9)")?;
    let blocks = if let Some(value) = given.get("length_us") {
        let length = bounded(value, "length.length_us", 1, MOST_STORED_TIME_US)?;
        length.div_ceil(BLOCK_MICROSECONDS)
    } else if let Some(value) = given.get("tail_us") {
        let tail = bounded(value, "length.tail_us", 0, MOST_STORED_TIME_US)?;
        match last {
            // The last event's own block is always part of the sound.
            Some(tick) => {
                let rung = tick.saturating_mul(MICROSECONDS_PER_TICK).saturating_add(tail);
                let own = tick.checked_div(u64::from(TICKS_PER_BLOCK)).unwrap_or(0).saturating_add(1);
                rung.div_ceil(BLOCK_MICROSECONDS).max(own)
            }
            None => tail.div_ceil(BLOCK_MICROSECONDS),
        }
        .max(1)
    } else {
        return Err("length: give {\"length_us\": n} or {\"tail_us\": n} (SRV-9)".into());
    };
    u16::try_from(blocks)
        .ok()
        .ok_or_else(|| format!("length: {blocks} blocks, more than a stored sound's {MOST_EVENT_SOUND_BLOCKS} (SRV-9)"))
}

/// One event of SRV-10's table: its time and the messages it writes.
fn event_of(event: &Json, path: &str) -> Result<(u64, Messages), String> {
    let given = event.as_object().ok_or_else(|| format!("{path}: give an object"))?;
    let kind = required(given, "event", path)?.as_str().ok_or_else(|| format!("{path}.event: give a name"))?;
    let fields: &[&str] = match kind {
        "note_off" | "note_on" => &["velocity", "key"],
        "key_pressure" => &["pressure", "key"],
        "control_change" => &["controller", "value"],
        "program_change" => &["program", "bank_msb", "bank_lsb"],
        "channel_pressure" => &["pressure"],
        "pitch_bend" | "rpn" | "nrpn" => &["value", "parameter"],
        "rpn_step" | "nrpn_step" => &["parameter", "direction"],
        "system_exclusive" | "raw" | "patch" | "parameter" | "register_update" | "asid" => {
            return Err(format!("{path}: a {kind} event is not read by neottx (DEC-7682 item 2)"));
        }
        _ => return Err(format!("{path}.event: {kind:?} is no event of SRV-10")),
    };
    let mut known = vec!["event", "time_us", "channel"];
    known.extend_from_slice(fields);
    // `pitch_bend` has no parameter, and `rpn` and `nrpn` take both.
    if kind == "pitch_bend" {
        known.retain(|&field| field != "parameter");
    }
    object(event, path, &known)?;
    let time_us = bounded(required(given, "time_us", path)?, &format!("{path}.time_us"), 0, MOST_STORED_TIME_US - 1)?;
    let channel =
        bounded(required(given, "channel", path)?, &format!("{path}.channel"), FIRST_CHANNEL, CHANNELS as u64)?;
    let channel = u8::try_from(channel.saturating_sub(FIRST_CHANNEL)).unwrap_or(0);
    let data = |name: &str| -> Result<u8, String> {
        let value = bounded(required(given, name, path)?, &format!("{path}.{name}"), 0, u64::from(DATA_MAX))?;
        Ok(u8::try_from(value).unwrap_or(DATA_MAX))
    };
    let wide = |name: &str| -> Result<u16, String> {
        let value = bounded(required(given, name, path)?, &format!("{path}.{name}"), 0, u64::from(FOURTEEN_BIT_MAX))?;
        Ok(u16::try_from(value).unwrap_or(FOURTEEN_BIT_MAX))
    };
    let message = |kind: u8, first: u8, second: u8| ChannelMessage::new(kind, channel, first, second);
    let change = |number: u8, value: u8| message(status::CONTROL_CHANGE, number, value);
    let messages = match kind {
        "note_off" => vec![message(status::NOTE_OFF, data("key")?, data("velocity")?)],
        "note_on" => vec![message(status::NOTE_ON, data("key")?, data("velocity")?)],
        "key_pressure" => vec![message(status::KEY_PRESSURE, data("key")?, data("pressure")?)],
        "control_change" => vec![change(data("controller")?, data("value")?)],
        "program_change" => {
            // Bank select with its program change, at one tick (MIDI-37 (a)).
            let mut messages = Vec::new();
            if given.contains_key("bank_msb") {
                messages.push(change(controller::BANK_SELECT, data("bank_msb")?));
            }
            if given.contains_key("bank_lsb") {
                messages.push(change(controller::BANK_SELECT_FINE, data("bank_lsb")?));
            }
            messages.push(message(status::PROGRAM_CHANGE, data("program")?, 0));
            messages
        }
        "channel_pressure" => vec![message(status::CHANNEL_PRESSURE, data("pressure")?, 0)],
        "pitch_bend" => {
            let (high, low) = split(wide("value")?);
            vec![message(status::PITCH_BEND, low, high)]
        }
        "rpn" | "nrpn" => {
            let numbers = parameter_numbers(kind == "rpn");
            let (number_high, number_low) = split(wide("parameter")?);
            let (value_high, value_low) = split(wide("value")?);
            vec![
                change(numbers.0, number_high),
                change(numbers.1, number_low),
                change(controller::DATA_ENTRY, value_high),
                change(controller::DATA_ENTRY_FINE, value_low),
            ]
        }
        _ => {
            // `rpn_step` and `nrpn_step`: the value byte is 0 (SRV-11).
            let numbers = parameter_numbers(kind == "rpn_step");
            let (number_high, number_low) = split(wide("parameter")?);
            let step = match required(given, "direction", path)?.as_str() {
                Some("increment") => controller::DATA_INCREMENT,
                Some("decrement") => controller::DATA_DECREMENT,
                _ => return Err(format!("{path}.direction: give \"increment\" or \"decrement\"")),
            };
            vec![change(numbers.0, number_high), change(numbers.1, number_low), change(step, 0)]
        }
    };
    Ok((time_us, messages))
}

/// The controllers of a parameter number, most significant first: the
/// registered ones (101, 100) or the non-registered (99, 98) (SRV-10).
const fn parameter_numbers(registered: bool) -> (u8, u8) {
    if registered {
        (controller::RPN_COARSE, controller::RPN_FINE)
    } else {
        (controller::NRPN_COARSE, controller::NRPN_FINE)
    }
}

/// A 14-bit value's two data bytes, most significant first.
fn split(value: u16) -> (u8, u8) {
    let high = value.checked_shr(LOW_BITS).unwrap_or(0);
    let low = value & u16::from(DATA_MAX);
    (u8::try_from(high).unwrap_or(DATA_MAX), u8::try_from(low).unwrap_or(DATA_MAX))
}

/// `value` as an object with no member outside `known`.
fn object<'a>(value: &'a Json, path: &str, known: &[&str]) -> Result<&'a Map<String, Json>, String> {
    let members = value.as_object().ok_or_else(|| format!("{path}: give an object"))?;
    match members.keys().find(|name| !known.contains(&name.as_str())) {
        Some(unknown) => Err(format!("{path}: no member {unknown:?} is read here")),
        None => Ok(members),
    }
}

/// The member `name` of `members`, which must be given.
fn required<'a>(members: &'a Map<String, Json>, name: &str, path: &str) -> Result<&'a Json, String> {
    members.get(name).ok_or_else(|| format!("{path}: give {name:?}"))
}

/// `value` as a whole number from `least` to `most`.
fn bounded(value: &Json, path: &str, least: u64, most: u64) -> Result<u64, String> {
    value
        .as_u64()
        .filter(|number| (least..=most).contains(number))
        .ok_or_else(|| format!("{path}: give a whole number from {least} to {most}"))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]
mod tests {
    use super::*;
    use neoteletext_audio::midi::block::{Events, Read};

    /// The messages of a block, as its reader gives them: time and bytes.
    fn read(block: &[u8]) -> Vec<(u8, [u8; 3])> {
        Events::new(block)
            .filter_map(|read| match read {
                Read::Event(event) => match event.message {
                    Message::Channel(message) => Some((event.time, [message.status, message.data1, message.data2])),
                    Message::SystemExclusive(_) | Message::RealTime(_) => None,
                },
                _ => None,
            })
            .collect()
    }

    // SRV-10, SRV-8, SRV-9: each event becomes the messages SRV-10's table
    // gives, at its tick, in blocks of 200 ticks, and a tail adds to the
    // last event's time.
    #[test]
    fn events_become_the_messages_of_srv_10_at_their_ticks() {
        let file = br#"{"length": {"tail_us": 100000}, "music": {"form": "events", "events": [
            {"event": "program_change", "time_us": 0, "channel": 1, "program": 5, "bank_msb": 2, "bank_lsb": 3},
            {"event": "note_on", "time_us": 49, "channel": 16, "key": 60, "velocity": 100},
            {"event": "rpn", "time_us": 19900, "channel": 2, "parameter": 0, "value": 300},
            {"event": "pitch_bend", "time_us": 20000, "channel": 1, "value": 8192},
            {"event": "nrpn_step", "time_us": 20000, "channel": 1, "parameter": 129, "direction": "decrement"},
            {"event": "note_off", "time_us": 500000, "channel": 16, "key": 60, "velocity": 0}
        ]}}"#;
        let blocks = blocks_of(file).unwrap();
        // The last event at tick 5,000 rings 100 ms more: 600 ms, 30 blocks.
        assert_eq!(blocks.len(), 30);
        assert_eq!(
            read(&blocks[0]),
            [
                (0, [0xB0, 0, 2]),
                (0, [0xB0, 32, 3]),
                (0, [0xC0, 5, 0]),
                (0, [0x9F, 60, 100]),
                (199, [0xB1, 101, 0]),
                (199, [0xB1, 100, 0]),
                (199, [0xB1, 6, 2]),
                (199, [0xB1, 38, 44]),
            ]
        );
        assert_eq!(read(&blocks[1]), [(0, [0xE0, 0, 64]), (0, [0xB0, 99, 1]), (0, [0xB0, 98, 1]), (0, [0xB0, 97, 0])]);
        assert_eq!(read(&blocks[25]), [(0, [0x8F, 60, 0])]);
        assert!(blocks[2..25].iter().chain(&blocks[26..]).all(|block| read(block).is_empty()));
    }

    // SRV-9: a length in microseconds gives its blocks, and a sound longer
    // than a stored sound may be is refused: since DEC-7904 item 14 (gap
    // M8), every block the OBJECT's field holds, 65,535 blocks of 20 ms,
    // and no longer SRV-8's two minutes.
    #[test]
    fn a_length_gives_its_blocks_within_the_bound() {
        let empty = |length: &str| format!(r#"{{"length": {length}, "music": {{"form": "events", "events": []}}}}"#);
        assert_eq!(blocks_of(empty(r#"{"length_us": 20001}"#).as_bytes()).unwrap().len(), 2);
        assert_eq!(blocks_of(empty(r#"{"tail_us": 0}"#).as_bytes()).unwrap().len(), 1);
        assert_eq!(blocks_of(empty(r#"{"length_us": 120000001}"#).as_bytes()).unwrap().len(), 6_001);
        assert_eq!(blocks_of(empty(r#"{"length_us": 1310700000}"#).as_bytes()).unwrap().len(), 65_535);
        assert!(blocks_of(empty(r#"{"length_us": 1310700001}"#).as_bytes()).is_err());
        assert!(blocks_of(empty(r#"{"length_us": 0}"#).as_bytes()).is_err());
    }

    // DEC-7682 item 2: what neottx does not read is refused, naming it, as
    // are an unknown member, an event out of order and one past the length.
    #[test]
    fn what_is_not_read_is_refused_by_name() {
        let with = |event: &str| {
            format!(r#"{{"length": {{"length_us": 40000}}, "music": {{"form": "events", "events": [{event}]}}}}"#)
        };
        let refusal = |event: &str| blocks_of(with(event).as_bytes()).unwrap_err();
        assert!(
            refusal(r#"{"event": "system_exclusive", "time_us": 0, "bytes": "8H8="}"#).contains("system_exclusive")
        );
        assert!(
            refusal(r#"{"event": "note_on", "time_us": 0, "channel": 1, "key": 1, "velocity": 1, "x": 1}"#)
                .contains("\"x\"")
        );
        assert!(
            refusal(r#"{"event": "note_on", "time_us": 0, "channel": 0, "key": 1, "velocity": 1}"#).contains("channel")
        );
        assert!(
            refusal(r#"{"event": "note_on", "time_us": 40000, "channel": 1, "key": 1, "velocity": 1}"#)
                .contains("past the sound's length")
        );
        let backwards = r#"{"event": "note_on", "time_us": 10, "channel": 1, "key": 1, "velocity": 1},
            {"event": "note_off", "time_us": 9, "channel": 1, "key": 1, "velocity": 1}"#;
        assert!(refusal(backwards).contains("music.events[1]: earlier"));
        let file = br#"{"length": {"length_us": 1}, "music": {"form": "midi_file", "bytes": ""}}"#;
        assert!(blocks_of(file).unwrap_err().contains("Standard MIDI File"));
    }
}
