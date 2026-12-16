//! `wire-vectors`: the rows of neoteletext-common's `wire-vectors.tsv` that
//! the page rule table and animation added, at push protocol 10
//! (page-rules.md RULE-85, animation.md ANIM-23), and those renderer parity
//! added (renderer-parity.md PAR-44), and those of tab thumbnails'
//! snapshot request (tab-thumbnails.md section 3), and painting's PAINT
//! record at push protocol 11 (DEC-7031), written from the engine's own
//! encoders so that their bytes are never typed by hand. The rows are
//! printed in the table's form, and a test holds that the copy of the table
//! the engine keeps has exactly these rows of these kinds, and of the kinds
//! `input` and `record` these rows where it names them.

use std::fmt::Write as _;

use neoteletext_audio::Codec;
use neoteletext_audio::encode::Sound;
use neoteletext_core::packet::Packet;
use neoteletext_core::types::{PageAddress, SubCode};
use neoteletext_input::MAX_MESSAGE;
use neoteletext_input::event::{Action, Event, Item, Key, KeyCode, Stamp, write};
use neoteletext_input::rules::{FaultCode, PageStateEvent, RuleBody, RuleEvent, RulesFault};
use neoteletext_rules::animate::{Operation, OperationKind};
use neoteletext_rules::command::{Command, MAX_BODY_BYTES, Operand, StartMode, VariableOperation};
use neoteletext_rules::limits::{MAX_STATE_BYTES, MAX_TABLE_BYTES, NO_RULE};
use neoteletext_rules::state::{PageState, SequenceState, TableState, TimerState};
use neoteletext_rules::table::{SOUND_LEVEL, Table, Target, Value, default_send_all};
use neoteletext_web::records::{animate, body_check, commands, frame, naplps_objects, paint, rules, sheet, sprites};

mod magazine;
mod parity;
mod snapshot;

/// The kinds of row this command writes every row of, in the order the
/// table has them.
#[cfg(test)]
const KINDS: [&str; 8] =
    ["rules", "command", "rule_event", "page_state", "rules_fault", "records", "object", "picture_text"];
/// The kinds of row this command writes some rows of: renderer parity's
/// HELLO and WELCOME (PAR-44) and the snapshot's (REQ-6879) among rows written before the engine wrote
/// any, which its wire-vector test holds to the engine's reader and writer.
#[cfg(test)]
const SOME_OF_KINDS: [&str; 2] = ["input", "record"];

/// The page every vector is for, an example value: 101.
const PAGE: u16 = 0x101;
/// Its sub-code, an example value.
const SUB: u16 = 1;
/// The audio and input service the records use (DOC-1951).
const SERVICE: u8 = 0;
/// The record id of each record's packets, an example value.
const RECORD_ID: u8 = 0;
/// The page tick the `RULE_EVENT` vectors fired at, an example value.
const FIRED_AT: u32 = 412;
/// The page tick of the `PAGE_STATE` vector's snapshot, an example value.
const STATE_AT: u32 = 9_120;
/// The object the animation vectors move and place, an example value.
const OBJECT: u16 = 10;
/// The line speed of the PAINT vector, an example value: the 1,200 bits
/// a second NAPLPS pictures arrived at (DEC-7023).
const PAINT_LINE_SPEED: u32 = 1_200;
/// The default paint rate of the PAINT vector, an example value.
const PAINT_DEFAULT_RATE: u16 = 20;
/// The NAPLPS object of its vector, an example value.
const NAPLPS_OBJECT: u16 = 301;
/// The label of the NAPLPS object of its vectors, an example value.
const NAPLPS_LABEL: &str = "Play";
/// The title of the NAPLPS picture of its vector, an example value.
const NAPLPS_TITLE: &str = "Jukebox";
/// The identifier of the atomic frame's vectors, an example value.
const FRAME: u16 = 7;
/// The identifier of the state query's vector, as RULE-38's example has.
const QUERY: u32 = 42;
/// The bank a local sound's vector names, as RULE-61's example does.
const BANK: u8 = 2;
/// The setup of RULE-61's example: at tick 0, a program change to program
/// 0 on MIDI channel 1.
const SETUP: [u8; 3] = [0x00, 0xC0, 0x00];
/// The handles of synth303's sound vectors (DEC-7154, TODO-7155), example
/// values: a stored, a live and a local sound of codec 20, each naming the
/// bank [`BANK`] of family 20.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth303_STORED: u8 = 3;
/// See [`synth303_STORED`].
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth303_LIVE: u8 = 4;
/// See [`synth303_STORED`].
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth303_LOCAL: u8 = 5;
/// synth303's bass key of its stored vector, an example value: C2.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth303_KEY: u8 = 36;
/// The key it slides to, an octave up.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth303_SLID_KEY: u8 = 48;
/// The tick of the slid note's start and of the first note's end, an
/// example value: halfway through the block.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth303_SLIDE_TICK: u64 = 100;
/// The tick of the slid note's end, an example value: within the one
/// block of 200 ticks (MIDI-17).
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth303_END_TICK: u64 = 190;
/// The velocity of a plain note, an example value below the accent's.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth303_PLAIN_VELOCITY: u8 = 64;
/// The handles of synth808's sound vectors (TODO-7785), example values as
/// synth303's are: a stored, a live and a local sound of codec 21, each
/// naming the bank [`BANK`] of family 21.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth808_STORED: u8 = 3;
/// See [`synth808_STORED`].
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth808_LIVE: u8 = 4;
/// See [`synth808_STORED`].
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth808_LOCAL: u8 = 5;
/// The bass drum's key of synth808's stored vector, on the General MIDI
/// percussion map (DEC-7774 item 6).
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth808_BASS_DRUM_KEY: u8 = 36;
/// The closed hi-hat's key, on the same map.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth808_CLOSED_HAT_KEY: u8 = 42;
/// The tick the closed hi-hat is struck at, an example value: halfway
/// through the block.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth808_HAT_TICK: u64 = 100;
/// The velocity of a plain hit, an example value below the accent's.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const synth808_PLAIN_VELOCITY: u8 = 64;

/// One row of the table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// The kind: `rules`, `rule_event`, `page_state`, `rules_fault`,
    /// `records` or `object`.
    pub kind: &'static str,
    /// The name.
    pub name: &'static str,
    /// The bytes, in hexadecimal; the packets of a `records` row are
    /// separated by spaces.
    pub value: String,
    /// What the bytes say.
    pub meaning: &'static str,
}

fn hexadecimal(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        // Writing to a `String` cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The bytes the input protocol's encoder writes for `item`.
fn message(item: &Item<'_>) -> Result<String, String> {
    let mut out = [0_u8; MAX_MESSAGE];
    let length = write(item, &mut out).map_err(|error| format!("it does not encode: {error:?}"))?;
    Ok(hexadecimal(out.get(..length).ok_or("the encoder overran its buffer")?))
}

/// The packets a record's encoder writes, separated by spaces.
fn packets<E: core::fmt::Debug>(
    encode: impl FnOnce(&mut dyn FnMut(Packet)) -> Result<usize, E>,
) -> Result<String, String> {
    let mut all = Vec::new();
    encode(&mut |packet: Packet| all.push(hexadecimal(&packet.bytes)))
        .map_err(|error| format!("a record does not encode: {error:?}"))?;
    Ok(all.join(" "))
}

/// The page and the sub-code of the vectors.
fn place() -> Result<(PageAddress, SubCode), String> {
    Ok((PageAddress::from_mpp(PAGE).ok_or("the page is out of range")?, SubCode::new(SUB)))
}

/// The image of the default table (RULE-53), with or without its wheel
/// rule.
fn default_image(wheel: bool) -> Result<Vec<u8>, String> {
    let mut out = vec![0_u8; MAX_TABLE_BYTES];
    let mut table = Box::new(Table::new(PAGE, SUB));
    default_send_all(wheel, PAGE, SUB, &mut table);
    let length = neoteletext_rules::encode(&table, body_check, &mut out)
        .map_err(|fault| format!("a table does not encode: {fault:?}"))?;
    out.truncate(length);
    Ok(out)
}

/// The table images (RULE-41, RULE-53).
fn images(rows: &mut Vec<Row>) -> Result<(), String> {
    for (wheel, name, meaning) in [
        (false, "default_send_all", "the image of the default table of RULE-53 for page 101/0001"),
        (
            true,
            "default_send_all_wheel",
            "the image of the default table of RULE-53 for page 101/0001, with the wheel rule",
        ),
    ] {
        rows.push(Row { kind: "rules", name, value: hexadecimal(&default_image(wheel)?), meaning });
    }
    Ok(())
}

/// A `VARIABLE` command of `operation` on `v0` with `operand`.
const fn variable(operation: VariableOperation, operand: Operand) -> Command {
    Command::Variable { operation, variable: 0, operand }
}

/// The body of each `VARIABLE` operation with each operand kind
/// (RULE-99), and of one of each other command.
fn command_bodies(rows: &mut Vec<Row>) -> Result<(), String> {
    use VariableOperation::{Add, Clear, Dec, Inc, Max, Min, Set, Sub, Toggle, Wrap};
    let constant = Operand::Constant(4);
    let plus_variable = Operand::Variable { constant: 1, variable: 1 };
    let plus_fired = Operand::Fired { constant: 0, property: 0 };
    let all: [(&'static str, Command, &'static str); 30] = [
        ("variable_set_constant", variable(Set, constant), "set v0 to 4"),
        ("variable_set_variable", variable(Set, plus_variable), "set v0 to 1 plus v1"),
        ("variable_set_fired", variable(Set, plus_fired), "set v0 to 0 plus the firing's key"),
        (
            "variable_set_value",
            variable(Set, Operand::Value(Value::sound(0, SOUND_LEVEL))),
            "set v0 to the level of audio channel 0",
        ),
        ("variable_inc", variable(Inc, Operand::None), "inc v0"),
        ("variable_dec", variable(Dec, Operand::None), "dec v0"),
        ("variable_add_constant", variable(Add, constant), "add 4 to v0"),
        ("variable_add_variable", variable(Add, plus_variable), "add 1 plus v1 to v0"),
        ("variable_add_fired", variable(Add, plus_fired), "add 0 plus the firing's key to v0"),
        ("variable_sub_constant", variable(Sub, constant), "sub 4 from v0"),
        ("variable_sub_variable", variable(Sub, plus_variable), "sub 1 plus v1 from v0"),
        ("variable_sub_fired", variable(Sub, plus_fired), "sub 0 plus the firing's key from v0"),
        ("variable_toggle", variable(Toggle, Operand::None), "toggle v0"),
        ("variable_min_constant", variable(Min, constant), "hold v0 to at most 4"),
        ("variable_min_variable", variable(Min, plus_variable), "hold v0 to at most 1 plus v1"),
        ("variable_min_fired", variable(Min, plus_fired), "hold v0 to at most 0 plus the firing's key"),
        ("variable_max_constant", variable(Max, constant), "hold v0 to at least 4"),
        ("variable_max_variable", variable(Max, plus_variable), "hold v0 to at least 1 plus v1"),
        ("variable_max_fired", variable(Max, plus_fired), "hold v0 to at least 0 plus the firing's key"),
        ("variable_wrap", variable(Wrap, Operand::Range { low: 0, high: 3 }), "wrap v0 within 0 to 3"),
        ("variable_clear", variable(Clear, Operand::None), "clear v0"),
        (
            "variable_clear_all",
            Command::Variable { operation: Clear, variable: 255, operand: Operand::None },
            "clear all sixteen variables",
        ),
        ("report_firing", Command::Report { value: None }, "report the firing"),
        ("run", Command::Run { group: 1 }, "run group 1 now, in place"),
        (
            "sequence_start_next",
            Command::Sequence { start: true, sequence: 0, mode: StartMode::Next },
            "start sequence 0 at the next tick step",
        ),
        (
            "sequence_start_at",
            Command::Sequence { start: true, sequence: 0, mode: StartMode::At(5400) },
            "start sequence 0 at page tick 5400",
        ),
        (
            "sequence_start_beat",
            Command::Sequence { start: true, sequence: 0, mode: StartMode::Beat { timer: 0, ticks: 30 } },
            "start sequence 0 at the next expiry of 30 ticks of t0",
        ),
        (
            "sequence_start_beat_page",
            Command::Sequence { start: true, sequence: 1, mode: StartMode::Beat { timer: 255, ticks: 8 } },
            "start sequence 1 at the next expiry of 8 ticks of the page timer",
        ),
        ("sequence_stop", Command::Sequence { start: false, sequence: 0, mode: StartMode::Next }, "stop sequence 0"),
        (
            "sequence_stop_all",
            Command::Sequence { start: false, sequence: 255, mode: StartMode::Next },
            "stop every sequence",
        ),
    ];
    for (name, command, meaning) in all {
        let mut out = [0_u8; MAX_BODY_BYTES];
        let length = neoteletext_rules::command::encode(&command, PAGE, SUB, &mut out)
            .map_err(|fault| format!("{name} does not encode: {fault:?}"))?;
        let value = hexadecimal(out.get(..length).ok_or("the encoder overran its buffer")?);
        rows.push(Row { kind: "command", name, value, meaning });
    }
    Ok(())
}

/// The receiver's three messages (RULE-46 to RULE-48).
fn messages(rows: &mut Vec<Row>) -> Result<(), String> {
    let on = Stamp::new(PAGE, SUB).ok_or("the stamp is out of range")?;
    let press = Key {
        on,
        action: Action::Press,
        key: KeyCode::Character('a'),
        mods: 0,
        text: Some("a"),
        base: None,
        lost: false,
    };
    let mut key = [0_u8; MAX_MESSAGE];
    let length = write(&Item::Event(Event::Key(press)), &mut key).map_err(|error| format!("{error:?}"))?;
    let key = key.get(..length).ok_or("the encoder overran its buffer")?;
    let rule_event = |rule, row, body| {
        message(&Item::Event(Event::RuleEvent(RuleEvent {
            on,
            generation: 1,
            rule,
            row,
            tick: FIRED_AT,
            target: Target::NONE,
            body,
        })))
    };
    rows.push(Row {
        kind: "rule_event",
        name: "fired",
        value: rule_event(0, NO_RULE, RuleBody::Fired)?,
        meaning: "rule 0, no row, fired at tick 412 on=101/0001 generation=1",
    });
    rows.push(Row {
        kind: "rule_event",
        name: "fired_row",
        value: rule_event(2, 5, RuleBody::Fired)?,
        meaning: "rule 2, row 5, fired at tick 412 on=101/0001 generation=1",
    });
    rows.push(Row {
        kind: "rule_event",
        name: "fired_no_rule",
        value: rule_event(NO_RULE, NO_RULE, RuleBody::Fired)?,
        meaning: "a run no rule made fired at tick 412 on=101/0001 generation=1",
    });
    rows.push(Row {
        kind: "rule_event",
        name: "input_key",
        value: rule_event(0, NO_RULE, RuleBody::Input(key))?,
        meaning: "rule 0, no row, at tick 412 carries: key press a text=a on=101/0001",
    });
    rows.push(Row {
        kind: "rule_event",
        name: "value",
        value: rule_event(0, NO_RULE, RuleBody::Value { value: Value::variable(0), reading: 5 })?,
        meaning: "rule 0, no row, at tick 412: variable v0 reads 5",
    });

    let full = "the state's lists are full";
    let mut table = TableState::new(1, STATE_AT);
    table.variables[0] = 5;
    table.timers[0] = TimerState { running: true, elapsed: 18 };
    table.sequences.push(SequenceState { running: true, passes: 3, position: 12, waiting: false }).map_err(|_| full)?;
    table.sequences.push(SequenceState { waiting: true, ..SequenceState::default() }).map_err(|_| full)?;
    table.values.push((Value::sound(0, SOUND_LEVEL), 41)).map_err(|_| full)?;
    let mut body = [0_u8; MAX_STATE_BYTES];
    let length = neoteletext_rules::state::encode(&PageState { identifier: QUERY, table: Some(table) }, &mut body)
        .map_err(|fault| format!("the state does not encode: {fault:?}"))?;
    let body = body.get(..length).ok_or("the encoder overran its buffer")?;
    rows.push(Row {
        kind: "page_state",
        name: "answer",
        value: message(&Item::Event(Event::PageState(PageStateEvent { on, body })))?,
        meaning: "identifier=42 generation=1 tick=9120 v0=5 t0=running 18 sequences=[running passes 3 position 12, waiting] targets=[] values=[sound 0 level = 41] on=101/0001",
    });
    let fault = RulesFault { on, generation: 3, fault: FaultCode::EvaluationLate, count: 12 };
    rows.push(Row {
        kind: "rules_fault",
        name: "evaluation_late",
        value: message(&Item::Event(Event::RulesFault(fault)))?,
        meaning: "generation=3 fault=evaluation_late count=12 on=101/0001",
    });
    Ok(())
}

/// The RULES and `RULES_QUERY` records and one record of each of the
/// types 28 to 33 (RULE-41, RULE-47, RULE-85), as packets.
fn rule_records(rows: &mut Vec<Row>) -> Result<(), String> {
    let (page, sub) = place()?;
    let image = default_image(false)?;
    rows.push(Row {
        kind: "records",
        name: "rules_default_send_all",
        value: packets(|out| rules::encode_image(page, sub, 1, &image, SERVICE, &mut |_| RECORD_ID, out))?,
        meaning: "page 101 sub 0001 generation 1: the whole image of the rules row default_send_all, in one record",
    });
    let none = rules::RulesRecord { page, subcode: sub, generation: 2, fragment: None };
    rows.push(Row {
        kind: "records",
        name: "rules_no_table",
        value: packets(|out| rules::encode(&none, SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001 generation 2: no table",
    });
    let query = rules::RulesQueryRecord { page, subcode: sub, identifier: QUERY };
    rows.push(Row {
        kind: "records",
        name: "rules_query",
        value: packets(|out| rules::encode_query(query, SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001 identifier 42",
    });
    let each: [(&'static str, Command, &'static str); 6] = [
        (
            "local_midi",
            Command::LocalMidi { channel: 0, status: 0x90, data1: 60, data2: 100 },
            "page 101 sub 0001: audio channel 0, note on, MIDI channel 1, key 60, velocity 100",
        ),
        ("variable", variable(VariableOperation::Set, Operand::Constant(4)), "page 101 sub 0001: set v0 to 4"),
        ("timer", Command::Timer { start: true, timer: 0 }, "page 101 sub 0001: start t0"),
        ("report", Command::Report { value: Some(Value::variable(0)) }, "page 101 sub 0001: report variable v0"),
        ("run", Command::Run { group: 1 }, "page 101 sub 0001: run group 1"),
        (
            "sequence",
            Command::Sequence { start: true, sequence: 0, mode: StartMode::At(5400) },
            "page 101 sub 0001: start sequence 0 at page tick 5400",
        ),
    ];
    for (name, command, meaning) in each {
        let value = packets(|out| commands::encode(&command, page, sub, SERVICE, RECORD_ID, out))?;
        rows.push(Row { kind: "records", name, value, meaning });
    }
    Ok(())
}

/// One record of each of animation's five types (ANIM-23), as packets.
fn records(rows: &mut Vec<Row>) -> Result<(), String> {
    let (page, sub) = place()?;
    let operations = [
        Operation { target: Target::object(OBJECT), kind: OperationKind::Move { relative: true, x: -8, y: 0 } },
        Operation { target: Target::control(3), kind: OperationKind::Look(2) },
    ];
    rows.push(Row {
        kind: "records",
        name: "animate",
        value: packets(|out| animate::encode(page, sub, &operations, SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001: move object 10 by (-8,0); look control 3 pressed",
    });
    // One frame: the local active object 5, as a triplet's reference
    // names it (EN 300 706 clause 12.3.3).
    let frames = [0x0A, 0x05];
    let sprite = sprites::Sprite::new(OBJECT, true, true, 2, 0, (5, 6), (3, 2), &frames);
    rows.push(Row {
        kind: "records",
        name: "sprites",
        value: packets(|out| sprites::encode(page, sub, &[sprite], SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001: sprite 10 shown detectable layer 2 at column 5 row 6, 3 by 2, one frame: local active object 5",
    });
    let object = naplps_objects::NaplpsObject {
        number: NAPLPS_OBJECT,
        kind: naplps_objects::ObjectKind::Macro,
        shown: true,
        detectable: true,
        layer: 2,
        order: 0,
        x: 100,
        y: 50,
        width: 64,
        height: 32,
        origin: (0, 0),
        cover: 0,
        looks: [0, 0x21, 0],
        frames: &[0x20],
    };
    rows.push(Row {
        kind: "records",
        name: "naplps_objects",
        value: packets(|out| naplps_objects::encode((page, sub, 1), &[object], SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001 generation 1: macro object 301 at raster dot (100,50), 64 by 32 dots, frame macro 2/0, pressed look 2/1",
    });
    // TODO-6657 (DEC-6638 items 3 and 6): the same object with a label,
    // and the picture's title; then the object redefined alone.
    let labelled = [naplps_objects::LabelledObject { object, label: NAPLPS_LABEL }];
    let whole = naplps_objects::Contents::Whole { objects: &labelled, title: Some(NAPLPS_TITLE) };
    rows.push(Row {
        kind: "records",
        name: "naplps_objects_labelled",
        value: packets(|out| naplps_objects::encode_contents((page, sub, 1), &whole, SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001 generation 1: macro object 301 as naplps_objects, labelled Play, the picture titled Jukebox",
    });
    let moved = naplps_objects::NaplpsObject { x: 200, ..object };
    let merged = [naplps_objects::LabelledObject { object: moved, label: NAPLPS_LABEL }];
    let one = naplps_objects::Contents::Merge(&merged);
    rows.push(Row {
        kind: "records",
        name: "naplps_objects_merge",
        value: packets(|out| naplps_objects::encode_contents((page, sub, 1), &one, SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001 generation 1: object 301 merged, redefined at raster dot (200,50), labelled Play; the other objects and the title kept",
    });
    let bytes = sheet::SheetRecord {
        page,
        subcode: sub,
        kind: sheet::SheetKind::Regis,
        generation: 1,
        offset: 0,
        data: b"P[0,0]",
    };
    rows.push(Row {
        kind: "records",
        name: "sheet",
        value: packets(|out| sheet::encode(bytes, SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001 ReGIS sheet generation 1 offset 0: P[0,0]",
    });
    for (mark, name, meaning) in [
        (frame::FrameMark::Begin, "frame_begin", "page 101 sub 0001 begin identifier 7"),
        (frame::FrameMark::End, "frame_end", "page 101 sub 0001 end identifier 7"),
    ] {
        let record = frame::FrameRecord { page, subcode: sub, mark, identifier: FRAME };
        rows.push(Row {
            kind: "records",
            name,
            value: packets(|out| frame::encode(record, SERVICE, RECORD_ID, out))?,
            meaning,
        });
    }
    // DEC-7031 item 1: the page's ReGIS stream of generation 1 fed as a
    // line of 1,200 bits a second would deliver it, its numbered drawings
    // with no rate of their own painted at rate 20.
    let painting = paint::PaintRecord {
        page,
        subcode: sub,
        language: sheet::SheetKind::Regis,
        generation: 1,
        line_speed: Some(PAINT_LINE_SPEED),
        default_rate: Some(PAINT_DEFAULT_RATE),
    };
    rows.push(Row {
        kind: "records",
        name: "paint",
        value: packets(|out| paint::encode(painting, SERVICE, RECORD_ID, out))?,
        meaning: "page 101 sub 0001 ReGIS generation 1: line speed 1200 bits a second, default paint rate 20",
    });
    Ok(())
}

/// The OBJECT of the local sound RULE-61's example announces (RULE-60).
fn object(rows: &mut Vec<Row>) -> Result<(), String> {
    let refused = |error| format!("the local sound does not encode: {error:?}");
    let mut sound = Sound::local(1, 1, Codec::synth106, &SETUP).map_err(refused)?;
    sound.banks = vec![BANK];
    rows.push(Row {
        kind: "object",
        name: "local_sound",
        value: hexadecimal(&sound.object_record().map_err(refused)?),
        meaning: "the OBJECT of RULE-61's example: synth106_local handle=1 generation=1 banks=[2], a setup block of 3 bytes",
    });
    // The server names the variant of every sound of a family that has
    // more than one (MIDI-48), so its OBJECT of the same sound has that tag.
    sound.variant = Some(0);
    rows.push(Row {
        kind: "object",
        name: "local_sound_as_the_server_writes_it",
        value: hexadecimal(&sound.object_record().map_err(refused)?),
        meaning: "the OBJECT of RULE-61's example as the server writes it: synth106_local handle=1 generation=1 variant=0 banks=[2], a setup block of 3 bytes",
    });
    synth303(rows)?;
    synth808(rows)?;
    effects(rows)
}

/// The handle of each effect's local sound vector, as the other families'
/// local sounds have (each row stands alone).
const EFFECT_LOCAL: u8 = 5;

/// The OBJECTs of the four effects, codecs 22 to 25 (effects.md section
/// 4, DEC-7769 item 4; graphicequaliser.md GEQ-1, DEC-8301 item 2): each a
/// local sound with no bank, its setup a few
/// of its settings as control changes at tick 0 on MIDI channel 1.
fn effects(rows: &mut Vec<Row>) -> Result<(), String> {
    /// A control change on MIDI channel 1, at tick 0 (MIDI-23).
    fn setup(controls: &[(u8, u8)]) -> Vec<u8> {
        const CONTROL_CHANGE: u8 = 0xB0;
        controls.iter().flat_map(|&(controller, value)| [0, CONTROL_CHANGE, controller, value]).collect()
    }
    let effects = [
        (
            "tapeecho_local",
            Codec::tapeecho,
            setup(&[(20, 127), (27, 2), (59, 119), (102, 50)]),
            "a local sound of tapeecho, codec 22: handle=5 generation=1, no banks; its setup hears channel 0 at full level (controller 20), a time of 375 ms (27 and 59: 2 and 119) and feedback 50 % (102)",
        ),
        (
            "hallreverb_local",
            Codec::hallreverb,
            setup(&[(20, 127), (21, 127), (102, 80)]),
            "a local sound of hallreverb, codec 23: handle=5 generation=1, no banks; its setup hears channels 0 and 1 at full level (20 and 21) and sets the decay to 80 (102)",
        ),
        (
            "bandvocoder_local",
            Codec::bandvocoder,
            setup(&[(20, 127), (24, 1), (102, 0), (104, 127)]),
            "a local sound of bandvocoder, codec 24: handle=5 generation=1, no banks; its setup hears channel 0 at full level (20), takes its direct sound (24: mask 1), names it the modulator (102: 0) and asks 32 bands (104: 127)",
        ),
        (
            "graphicequaliser_local",
            Codec::graphicequaliser,
            setup(&[(20, 127), (24, 1), (102, 70), (111, 58)]),
            "a local sound of graphicequaliser, codec 25: handle=5 generation=1, no banks; its setup hears channel 0 at full level (20), takes its direct sound (24: mask 1), raises the 31.5 Hz band 6 dB (102: 70) and cuts the 16 kHz band 6 dB (111: 58)",
        ),
    ];
    for (name, codec, bytes, meaning) in effects {
        let refused = |error| format!("{name} does not encode: {error:?}");
        let sound = Sound::local(EFFECT_LOCAL, 1, codec, &bytes).map_err(refused)?;
        rows.push(Row { kind: "object", name, value: hexadecimal(&sound.object_record().map_err(refused)?), meaning });
    }
    Ok(())
}

/// The OBJECTs of synth303, codec 20 (DEC-7154 item 1): its bank, a stored
/// sound of one block that plays an accented note and slides to a plain
/// one (synth303.md: accent by velocity, slide by legato), a live sound and
/// a local sound, each of the last three naming the bank.
fn synth303(rows: &mut Vec<Row>) -> Result<(), String> {
    use neoteletext_audio::encode::{TimedEvent, event_blocks};
    use neoteletext_audio_instruments::midi::{ChannelMessage, Message, status};
    use neoteletext_audio_instruments::synth303::Patch;
    use neoteletext_audio_instruments::synth303::interface::{MOST_BANK_IMAGE_BYTES, build_bank};
    use neoteletext_audio_instruments::synth303::law::ACCENT_VELOCITY;

    let refused = |error| format!("a synth303 vector does not encode: {error:?}");
    let mut image = [0_u8; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(&[Patch::DEFAULT], &mut image).map_err(|error| format!("{error:?}"))?;
    let bank = Sound::bank(BANK, 1, Codec::synth303, image.get(..length).ok_or("the bank overran its image")?)
        .map_err(refused)?;
    rows.push(Row {
        kind: "object",
        name: "synth303_bank",
        value: hexadecimal(&bank.object_record().map_err(refused)?),
        meaning: "a bank for synth303, family code 20: handle=2 generation=1, one patch of 8 bytes, the default panel",
    });
    let note = |kind, key, velocity| Message::Channel(ChannelMessage::new(kind, 0, key, velocity));
    let events = [
        TimedEvent { tick: 0, message: note(status::NOTE_ON, synth303_KEY, ACCENT_VELOCITY) },
        TimedEvent {
            tick: synth303_SLIDE_TICK,
            message: note(status::NOTE_ON, synth303_SLID_KEY, synth303_PLAIN_VELOCITY),
        },
        TimedEvent { tick: synth303_SLIDE_TICK, message: note(status::NOTE_OFF, synth303_KEY, 0) },
        TimedEvent { tick: synth303_END_TICK, message: note(status::NOTE_OFF, synth303_SLID_KEY, 0) },
    ];
    let blocks = event_blocks(&events, 1).map_err(|error| format!("{error:?}"))?;
    let mut stored = Sound::events(synth303_STORED, 1, Codec::synth303, &blocks).map_err(refused)?;
    stored.banks = vec![BANK];
    rows.push(Row {
        kind: "object",
        name: "synth303_stored",
        value: hexadecimal(&stored.object_record().map_err(refused)?),
        meaning: "a stored sound of synth303, codec 20: handle=3 generation=1 banks=[2], one block: key 36 accented, sliding to key 48",
    });
    let mut live = Sound::live_events(synth303_LIVE, 1, Codec::synth303).map_err(refused)?;
    live.banks = vec![BANK];
    rows.push(Row {
        kind: "object",
        name: "synth303_live",
        value: hexadecimal(&live.object_record().map_err(refused)?),
        meaning: "a live sound of synth303, codec 20: handle=4 generation=1 banks=[2]",
    });
    let mut local = Sound::local(synth303_LOCAL, 1, Codec::synth303, &SETUP).map_err(refused)?;
    local.banks = vec![BANK];
    rows.push(Row {
        kind: "object",
        name: "synth303_local",
        value: hexadecimal(&local.object_record().map_err(refused)?),
        meaning: "a local sound of synth303, codec 20: handle=5 generation=1 banks=[2], the setup of RULE-61's example",
    });
    Ok(())
}

/// The OBJECTs of synth808, codec 21 (TODO-7785): its bank, a stored sound
/// of one block that strikes an accented bass drum and a plain closed
/// hi-hat (synth808.md: the drum map and accent by velocity), a live sound
/// and a local sound, each of the last three naming the bank.
fn synth808(rows: &mut Vec<Row>) -> Result<(), String> {
    use neoteletext_audio::encode::{TimedEvent, event_blocks};
    use neoteletext_audio_instruments::midi::{ChannelMessage, Message, status};
    use neoteletext_audio_instruments::synth808::Patch;
    use neoteletext_audio_instruments::synth808::interface::{MOST_BANK_IMAGE_BYTES, build_bank};
    use neoteletext_audio_instruments::synth808::patch::ACCENT_VELOCITY;

    let refused = |error| format!("a synth808 vector does not encode: {error:?}");
    let mut image = [0_u8; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(&[Patch::DEFAULT], &mut image).map_err(|error| format!("{error:?}"))?;
    let bank = Sound::bank(BANK, 1, Codec::synth808, image.get(..length).ok_or("the bank overran its image")?)
        .map_err(refused)?;
    rows.push(Row {
        kind: "object",
        name: "synth808_bank",
        value: hexadecimal(&bank.object_record().map_err(refused)?),
        meaning: "a bank for synth808, family code 21: handle=2 generation=1, one patch of 22 bytes, the default panel",
    });
    let note = |key, velocity| Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, key, velocity));
    let events = [
        TimedEvent { tick: 0, message: note(synth808_BASS_DRUM_KEY, ACCENT_VELOCITY) },
        TimedEvent { tick: synth808_HAT_TICK, message: note(synth808_CLOSED_HAT_KEY, synth808_PLAIN_VELOCITY) },
    ];
    let blocks = event_blocks(&events, 1).map_err(|error| format!("{error:?}"))?;
    let mut stored = Sound::events(synth808_STORED, 1, Codec::synth808, &blocks).map_err(refused)?;
    stored.banks = vec![BANK];
    rows.push(Row {
        kind: "object",
        name: "synth808_stored",
        value: hexadecimal(&stored.object_record().map_err(refused)?),
        meaning: "a stored sound of synth808, codec 21: handle=3 generation=1 banks=[2], one block: the bass drum (key 36) accented, then the closed hi-hat (key 42) plain",
    });
    let mut live = Sound::live_events(synth808_LIVE, 1, Codec::synth808).map_err(refused)?;
    live.banks = vec![BANK];
    rows.push(Row {
        kind: "object",
        name: "synth808_live",
        value: hexadecimal(&live.object_record().map_err(refused)?),
        meaning: "a live sound of synth808, codec 21: handle=4 generation=1 banks=[2]",
    });
    let mut local = Sound::local(synth808_LOCAL, 1, Codec::synth808, &SETUP).map_err(refused)?;
    local.banks = vec![BANK];
    rows.push(Row {
        kind: "object",
        name: "synth808_local",
        value: hexadecimal(&local.object_record().map_err(refused)?),
        meaning: "a local sound of synth808, codec 21: handle=5 generation=1 banks=[2], the setup of RULE-61's example",
    });
    Ok(())
}

/// Every row this command writes, in the table's order.
///
/// # Errors
/// A vector the engine's own encoder refuses.
pub fn rows() -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    parity::hello(&mut rows)?;
    snapshot::hello(&mut rows)?;
    magazine::hello(&mut rows)?;
    parity::welcome(&mut rows)?;
    snapshot::welcome(&mut rows)?;
    magazine::welcome(&mut rows)?;
    images(&mut rows)?;
    parity::group_table(&mut rows)?;
    command_bodies(&mut rows)?;
    parity::commands(&mut rows)?;
    messages(&mut rows)?;
    rule_records(&mut rows)?;
    records(&mut rows)?;
    parity::records(&mut rows)?;
    object(&mut rows)?;
    parity::text_parts(&mut rows)?;
    Ok(rows)
}

/// `cargo xtask wire-vectors`: prints the rows, a tab between columns.
///
/// # Errors
/// As [`rows`].
pub fn print() -> Result<(), String> {
    for row in rows()? {
        println!("{}\t{}\t{}\t{}", row.kind, row.name, row.value, row.meaning);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use neoteletext_web::wire_vectors::vectors;

    use super::*;

    /// The `rules` rows the server writes (RULE-85): the images of
    /// RULE-35's example, the worked examples of page-rules.md section 7.5
    /// and the music player's table, whose names the server turns into
    /// numbers. The engine's libraries have no encoder of a table by names,
    /// so it cannot write them itself; each also has a `records` row,
    /// `rules_` and its name, the RULES record it travels in.
    const SERVER_WRITTEN_RULES: [&str; 10] = [
        "rule_35",
        "example_1",
        "example_2",
        "example_3",
        "example_4",
        "example_5",
        "example_6",
        "example_7",
        "example_8",
        "music_player",
    ];

    /// The prefix of a `records` row's name that carries a `rules` row's
    /// image.
    const RULES_RECORD: &str = "rules_";

    /// Whether `value`, the packets of a `records` row, are exactly what
    /// the engine writes for the image `image` (hexadecimal) at generation
    /// 1, as for the vectors' every RULES record.
    fn is_the_engines_record_of(value: &str, image: &str) -> bool {
        let Some((bytes, length)) = neoteletext_web::wire_vectors::bytes_of(image) else { return false };
        let Some(image) = bytes.get(..length) else { return false };
        let (Some(page), sub) = (PageAddress::from_mpp(PAGE), SubCode::new(SUB)) else { return false };
        packets(|out| rules::encode_image(page, sub, 1, image, SERVICE, &mut |_| RECORD_ID, out))
            .is_ok_and(|written| written == value)
    }

    /// Whether `value`, a table's image in hexadecimal, passes the check,
    /// decodes to a table for the vectors' page and encodes back to the
    /// same bytes.
    fn decodes_and_encodes_back(value: &str) -> bool {
        let Some((bytes, length)) = neoteletext_web::wire_vectors::bytes_of(value) else { return false };
        let Some(image) = bytes.get(..length) else { return false };
        let mut table = Box::new(Table::new(PAGE, SUB));
        if neoteletext_rules::decode(image, PAGE, SUB, body_check, &mut table).is_err() {
            return false;
        }
        let mut out = vec![0_u8; MAX_TABLE_BYTES];
        let encoded = neoteletext_rules::encode(&table, body_check, &mut out);
        neoteletext_rules::check(image, PAGE, SUB, body_check).is_ok()
            && encoded.is_ok_and(|length| out.get(..length) == Some(image))
    }

    /// RULE-85, ANIM-23 (REQ-6528, REQ-6529): the table's rows of these
    /// kinds are exactly what the engine's encoders write, in order, so a
    /// change to an encoder or to the table that parts them fails here. A
    /// row the server writes is held to decode and encode back instead.
    #[test]
    fn the_tables_rows_of_these_kinds_are_what_the_engine_writes() {
        let written = rows().expect("they encode");
        let held: Vec<Row> = vectors()
            .filter_map(|vector| {
                let some = SOME_OF_KINDS.into_iter().find(|kind| {
                    *kind == vector.kind && written.iter().any(|row| row.kind == *kind && row.name == vector.name)
                });
                let kind = KINDS.into_iter().find(|kind| *kind == vector.kind).or(some)?;
                if kind == "rules" && SERVER_WRITTEN_RULES.contains(&vector.name) {
                    assert!(decodes_and_encodes_back(vector.value), "{}", vector.name);
                    return None;
                }
                if let Some(name) = vector.name.strip_prefix(RULES_RECORD)
                    && kind == "records"
                    && SERVER_WRITTEN_RULES.contains(&name)
                {
                    let image = vectors().find(|image| image.kind == "rules" && image.name == name);
                    assert!(
                        image.is_some_and(|image| is_the_engines_record_of(vector.value, image.value)),
                        "{}",
                        vector.name
                    );
                    return None;
                }
                let row = written.iter().find(|row| row.kind == kind && row.name == vector.name);
                Some(Row {
                    kind,
                    name: row.map_or("a row the engine does not write", |row| row.name),
                    value: vector.value.to_owned(),
                    meaning: row
                        .filter(|row| row.meaning == vector.meaning)
                        .map_or("another meaning", |row| row.meaning),
                })
            })
            .collect();
        assert_eq!(held, written);
    }
}
