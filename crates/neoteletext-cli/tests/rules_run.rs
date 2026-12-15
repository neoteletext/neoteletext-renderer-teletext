//! `neottx rules-run` (animation.md ANIM-18, REQ-6529): a page rule table
//! evaluated against timed inputs, the animation operations its groups'
//! commands make written as the script of an image sequence, and its
//! reports and its other commands as comment lines.
#![allow(
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good"
)]

mod common;

use std::fmt::Write as _;

use common::{folder, neottx};
use neoteletext_rules::animate::{self, Operation, OperationKind};
use neoteletext_rules::command::{self, Command, Operand, TYPE_ANIMATE, VariableOperation};
use neoteletext_rules::table::{Framed, Key, KeyKind, KeyMatch, Node, Rule, Table, Target, Trigger, TriggerTarget};
use neoteletext_web::records::body_check;

/// The page the tables are for: 150, sub-code 0002.
const PAGE: u16 = 0x150;
const SUB: u16 = 0x0002;
/// How `rules-run` is told that page.
const PAGE_ARGUMENT: [&str; 2] = ["--page", "150/0002"];

/// One command of a group: its record type and its body.
type Built = (u8, Vec<u8>);

fn animated(target: Target, kind: OperationKind) -> Built {
    let mut body = [0_u8; animate::MAX_RECORD_BYTES];
    let length = animate::write_record(PAGE, SUB, &[Operation { target, kind }], &mut body).unwrap();
    (TYPE_ANIMATE, body.get(..length).unwrap().to_vec())
}

fn commanded(command: Command) -> Built {
    let mut body = [0_u8; command::MAX_BODY_BYTES];
    let length = command::encode(&command, PAGE, SUB, &mut body).unwrap();
    (command.kind(), body.get(..length).unwrap().to_vec())
}

fn group(table: &mut Table, commands: &[Built]) -> u8 {
    let framed: Vec<Framed<'_>> =
        commands.iter().map(|(kind, body)| Framed { kind: *kind, body, bindings: &[] }).collect();
    table.push_group(&framed).unwrap()
}

fn image(table: &Table) -> Vec<u8> {
    let mut out = vec![0u8; neoteletext_rules::limits::MAX_TABLE_BYTES];
    let used = neoteletext_rules::encode(table, body_check, &mut out).unwrap();
    out.truncate(used);
    out
}

fn on_key_a() -> Trigger {
    Trigger::Key { keys: KeyMatch::of(&[Key::of(KeyKind::Character, u32::from('a'))]), repeat: false }
}

/// A table of four rules, each with its group: at opening, object 10
/// cycles its frames and control 1 is pressed; the key `a` moves object 10
/// one unit right, counts it and reports it; a press on object 20 shows
/// its frame 2; and when object 10 comes to overlap object 20, object 20
/// is hidden and a note sounds.
fn table() -> Vec<u8> {
    let object = Target::object;
    let mut table = Box::new(Table::new(PAGE, SUB));
    let cycle = OperationKind::Cycle { first: 0, last: 3, period: 6, once: false };
    let opening =
        group(&mut table, &[animated(object(10), cycle), animated(Target::control(1), OperationKind::Look(2))]);
    table.rules.push(Rule::new(Trigger::Open, opening)).unwrap();

    let count = Command::Variable { operation: VariableOperation::Inc, variable: 0, operand: Operand::None };
    let moving = group(
        &mut table,
        &[
            animated(object(10), OperationKind::Move { relative: true, x: 1, y: 0 }),
            commanded(count),
            commanded(Command::Report { value: None }),
        ],
    );
    table.rules.push(Rule::new(on_key_a(), moving)).unwrap();

    let framing = group(&mut table, &[animated(object(20), OperationKind::Frame(2))]);
    let press = Trigger::Press { target: TriggerTarget::of(object(20)), button: 0 };
    table.rules.push(Rule::new(press, framing)).unwrap();

    let note = Command::LocalMidi { channel: 0, status: 0x90, data1: 60, data2: 100 };
    let colliding = group(&mut table, &[animated(object(20), OperationKind::Hide), commanded(note)]);
    let mut collide = Rule::new(Trigger::Becomes, colliding);
    collide.condition.push(Node::Overlaps(object(10), object(20))).unwrap();
    table.rules.push(collide).unwrap();
    image(&table)
}

/// Objects 10 and 20 are one teletext cell each, a cell apart; the pointer
/// presses object 20; then `a` is pressed twice, which brings object 10
/// onto object 20.
const INPUTS: &str = "\
# two objects of one cell, with a cell between them
0 rectangle 10 0 0 12 20
0 rectangle 20 24 0 12 20
0 level 0 200
2 pointer 30 5 1
3 pointer 30 5 0
4 key down char a
5 key up char a
6 key down physical a
7 key up name Enter
";

fn run(name: &str, table_file: &[u8], inputs: &str, more: &[&str]) -> std::process::Output {
    let dir = folder(name);
    let (table_path, inputs_path) = (dir.join("table.bin"), dir.join("inputs.txt"));
    std::fs::write(&table_path, table_file).unwrap();
    std::fs::write(&inputs_path, inputs).unwrap();
    let mut arguments = vec!["rules-run", table_path.to_str().unwrap(), inputs_path.to_str().unwrap()];
    arguments.extend(PAGE_ARGUMENT);
    arguments.extend(more);
    neottx(&arguments)
}

/// ANIM-18 (REQ-6529): the operations each tick's commands make are
/// written in the script's form at their tick, and the reports and MIDI
/// messages as comment lines; the same on every run; and the output is a
/// script `neottx render --frames` reads.
#[test]
fn a_table_is_run_into_a_script() {
    let output = run("rules_run", &table(), INPUTS, &[]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8(output.stdout).unwrap();
    let expected = "\
# page 150/0002, 4 rules, 4 groups, 0 sequences
0 cycle 10 0 3 6
0 look control:1 2
2 frame 20 2
4 move 10 1 0 relative
# 4 report rule 1 row none tick 4 target page 0 input 4
6 move 10 1 0 relative
# 6 report rule 1 row none tick 6 target page 0 input 6
7 hide 20
# 7 midi 0 0x90 60 100
# 9 ticks, 5 rules fired, 5 groups run, 11 commands applied, 0 skipped, 0 events dropped
";
    assert_eq!(text, expected);

    // The table as hexadecimal text, and a second run, give the same.
    let hexadecimal: String = table().iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join("\n");
    let again = run("rules_run_again", hexadecimal.as_bytes(), INPUTS, &[]);
    assert_eq!(String::from_utf8(again.stdout).unwrap(), text);

    // On a ReGIS picture a unit is a pixel, so two moves of one pixel do
    // not bring object 10 onto object 20, and nothing is hidden.
    let regis = run("rules_run_regis", &table(), INPUTS, &["--picture", "regis", "--frames", "12"]);
    let regis = String::from_utf8(regis.stdout).unwrap();
    assert!(regis.contains("6 move 10 1 0 relative") && !regis.contains("hide 20"), "{regis}");
    assert!(regis.contains("# 12 ticks, "), "{regis}");

    // The output is the script of an image sequence.
    let dir = folder("rules_run_script");
    let page = dir.join("page.tti");
    std::fs::write(&page, "PN,10000\nOL,1,HELLO\n").unwrap();
    let script = dir.join("script.txt");
    std::fs::write(&script, &text).unwrap();
    let image = dir.join("seq.png");
    let played = neottx(&[
        "render",
        page.to_str().unwrap(),
        "100",
        "--scale",
        "1",
        "--frames",
        "9",
        "--frame-step",
        "8",
        "--script",
        script.to_str().unwrap(),
        "-o",
        image.to_str().unwrap(),
    ]);
    assert!(played.status.success(), "{}", String::from_utf8_lossy(&played.stderr));
    assert!(dir.join("seq-00008.png").exists());
}

/// DEC-6635 item 1 (REQ-6526): a key's group acts at once, every
/// command in its written order, before the tick the key belongs to.
#[test]
fn a_key_rules_commands_are_written_in_their_order() {
    let mut table = Box::new(Table::new(PAGE, SUB));
    let moved = OperationKind::Move { relative: true, x: 1, y: 0 };
    let note = Command::LocalMidi { channel: 0, status: 0x90, data1: 60, data2: 100 };
    let all = group(
        &mut table,
        &[commanded(Command::Report { value: None }), animated(Target::object(10), moved), commanded(note)],
    );
    table.rules.push(Rule::new(on_key_a(), all)).unwrap();
    let body = image(&table);
    let inputs = "0 rectangle 10 0 0 12 20\n1 key down char a\n";
    let output = run("rules_run_key_order", &body, inputs, &[]);
    let head = "# page 150/0002, 1 rules, 1 groups, 0 sequences\n";
    let report = "# 1 report rule 0 row none tick 1 target page 0 input 1\n";
    let (moved, midi) = ("1 move 10 1 0 relative\n", "# 1 midi 0 0x90 60 100\n");
    let counts = "# 3 ticks, 1 rules fired, 1 groups run, 3 commands applied, 0 skipped, 0 events dropped\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), [head, report, moved, midi, counts].concat());
}

/// RULE-109, RULE-114 (REQ-6613, REQ-6612, DEC-6635 item 1): a `cue`
/// line fires the table's `cue` rule at once, and a `command` line is a
/// record the server sends directly, applied at once: each an event of
/// its tick, in the order of the lines.
#[test]
fn a_cue_and_a_servers_command_are_inputs() {
    let mut table = Box::new(Table::new(PAGE, SUB));
    let reported = group(&mut table, &[commanded(Command::Report { value: None })]);
    table.rules.push(Rule::new(Trigger::Cue { channel: 1, number: 255 }, reported)).unwrap();
    let set =
        commanded(Command::Variable { operation: VariableOperation::Set, variable: 2, operand: Operand::Constant(7) });
    let read = commanded(Command::Report { value: Some(neoteletext_rules::table::Value::variable(2)) });
    let hexadecimal = |body: &[u8]| {
        body.iter().fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
    };
    let inputs = format!(
        "2 cue 1 9\n2 cue 0 9\n2 command {} {}\n2 command {} {}\n",
        set.0,
        hexadecimal(&set.1),
        read.0,
        hexadecimal(&read.1)
    );
    let output = run("rules_run_cue", &image(&table), &inputs, &[]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let expected = "\
# page 150/0002, 1 rules, 1 groups, 0 sequences
# 2 report rule 0 row none tick 2 target page 0 fired
# 2 report rule none row none tick 2 target page 0 value 7
# 4 ticks, 1 rules fired, 1 groups run, 3 commands applied, 0 skipped, 0 events dropped
";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

/// ANIM-18: a table its decoder refuses, and a line of the inputs that is
/// not understood, are refused with what is wrong.
#[test]
fn a_refused_table_and_refused_inputs_say_why() {
    let mut cut = table();
    cut.pop();
    let output = run("rules_run_cut", &cut, INPUTS, &[]);
    assert_eq!(output.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&output.stderr).contains("the table is refused: Short"));
    for (inputs, part) in [
        ("0 key down char ab", "line 1: a char key is one character"),
        ("0 key sideways char a", "a key is down or up"),
        ("0 key down name NoSuchKey", "names no key"),
        ("0 pointer 1 2", "the buttons is missing"),
        ("0 level 4 10", "an audio channel is 0 to 3"),
        ("0 level 0 256", "the level is not a number in its range"),
        ("0 rectangle 0 1 2 3 4", "an object's number is 1 to 65,535"),
        ("0 rectangle 1 1 2 3 4 5", "follows the input's last word"),
        ("0 wheel 1", "is not an input"),
        ("0 cue 4 1", "a cue is an audio channel below 4"),
        ("0 cue 0 128", "a cue is an audio channel below 4"),
        ("0 command 29 0g", "a command's body is hexadecimal digits"),
        ("0 command 29", "the command's body is missing"),
        ("5 key down char a\n4 key up char a", "line 2: tick 4 comes after tick 5"),
    ] {
        let output = run("rules_run_inputs", &table(), inputs, &[]);
        assert_eq!(output.status.code(), Some(3), "{inputs:?}");
        let message = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(message.contains(part), "{inputs:?}: {message}");
    }
}

/// RULE-93's table, RULE-35's example, the worked examples of page-rules.md section 7.5,
/// and the default table of RULE-53 as a `rules` message, one a line.
const EXAMPLES: [&str; 11] = [
    r#"{"type":"rules","connections":[7],"page":"101","sub":"0001","table":{"rows":{"keys":[60,61,62,63,64,65,66,67,68,69,70,71,72],"sounds":[0,1,2,3],"meter":[4,8,16,32,64,96,128,192]},"groups":[{"name":"start","commands":[{"type":"sound","kind":"play","channel":0,"handle":1,"generation":1,"gain":100,"fade_ms":5,"duck":0,"loop":false,"after":false}]},{"name":"note_on","commands":[{"type":"variable","op":"set","variable":"v2","value":{"plus":0,"fired":"p"}},{"type":"variable","op":"add","variable":"v2","value":{"plus":0,"variable":"v0"}},{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":{"plus":0,"variable":"v2"},"velocity":100}},{"type":"animate","ops":[{"action":"look","target":{"object":{"plus":41,"row":"p"}},"look":"pressed"}]}]},{"name":"note_off","commands":[{"type":"variable","op":"set","variable":"v2","value":{"plus":0,"fired":"p"}},{"type":"variable","op":"add","variable":"v2","value":{"plus":0,"variable":"v0"}},{"type":"local_midi","channel":0,"message":{"event":"note_off","channel":1,"key":{"plus":0,"variable":"v2"},"velocity":64}},{"type":"animate","ops":[{"action":"look","target":{"object":{"plus":41,"row":"p"}},"look":"normal"}]}]},{"name":"silence","commands":[{"type":"local_midi","channel":0,"message":{"event":"control_change","channel":1,"controller":123,"value":0}}]},{"name":"arp_start","commands":[{"type":"animate","ops":[{"action":"look","target":{"object":{"plus":41,"row":"p"}},"look":"pressed"}]},{"type":"sequence","op":"start","sequence":"arpeggio","at":null}]},{"name":"arp_stop","commands":[{"type":"sequence","op":"stop","sequence":"arpeggio"},{"type":"run","group":"silence"},{"type":"animate","ops":[{"action":"look","target":{"object":{"plus":41,"row":"p"}},"look":"normal"}]}]},{"name":"arp_note","commands":[{"type":"run","group":"silence"},{"type":"variable","op":"set","variable":"v2","value":{"plus":0,"fired":"p"}},{"type":"variable","op":"add","variable":"v2","value":{"plus":0,"variable":"v0"}}]},{"name":"arp_0","commands":[{"type":"run","group":"arp_note"},{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":{"plus":0,"variable":"v2"},"velocity":100}}]},{"name":"arp_1","commands":[{"type":"run","group":"arp_note"},{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":{"plus":4,"variable":"v2"},"velocity":90}}]},{"name":"arp_2","commands":[{"type":"run","group":"arp_note"},{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":{"plus":7,"variable":"v2"},"velocity":90}}]},{"name":"arp_3","commands":[{"type":"run","group":"arp_note"},{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":{"plus":12,"variable":"v2"},"velocity":90}}]},{"name":"arp_toggle","commands":[{"type":"sequence","op":"stop","sequence":"arpeggio"},{"type":"run","group":"silence"},{"type":"variable","op":"toggle","variable":"v1"},{"type":"animate","ops":[{"action":"look","target":{"object":101},"look":"normal"},{"action":"look","target":{"object":102},"look":"normal"},{"action":"look","target":{"object":103},"look":"normal"},{"action":"look","target":{"object":104},"look":"normal"},{"action":"look","target":{"object":105},"look":"normal"},{"action":"look","target":{"object":106},"look":"normal"},{"action":"look","target":{"object":107},"look":"normal"},{"action":"look","target":{"object":108},"look":"normal"},{"action":"look","target":{"object":109},"look":"normal"},{"action":"look","target":{"object":110},"look":"normal"},{"action":"look","target":{"object":111},"look":"normal"},{"action":"look","target":{"object":112},"look":"normal"},{"action":"look","target":{"object":113},"look":"normal"}]}]},{"name":"arp_shown","commands":[{"type":"animate","ops":[{"action":"show","target":{"object":405}}]}]},{"name":"arp_hidden","commands":[{"type":"animate","ops":[{"action":"hide","target":{"object":405}}]}]},{"name":"sound_pick","commands":[{"type":"local_midi","channel":0,"message":{"event":"program_change","channel":1,"program":{"plus":0,"row":"p"}}},{"type":"animate","ops":[{"action":"hide","target":{"object":401}},{"action":"hide","target":{"object":402}},{"action":"hide","target":{"object":403}},{"action":"hide","target":{"object":404}},{"action":"show","target":{"object":{"plus":401,"row":"p"}}}]}]},{"name":"meter_show","commands":[{"type":"animate","ops":[{"action":"show","target":{"object":{"plus":301,"fired":"row"}}}]}]},{"name":"meter_hide","commands":[{"type":"animate","ops":[{"action":"hide","target":{"object":{"plus":301,"fired":"row"}}}]}]},{"name":"octave_up","commands":[{"type":"run","group":"silence"},{"type":"variable","op":"add","variable":"v0","value":12},{"type":"variable","op":"min","variable":"v0","value":24}]},{"name":"octave_down","commands":[{"type":"run","group":"silence"},{"type":"variable","op":"sub","variable":"v0","value":12},{"type":"variable","op":"max","variable":"v0","value":-24}]},{"name":"panic_arm","commands":[{"type":"variable","op":"set","variable":"v3","value":1},{"type":"timer","op":"start","timer":"t0"}]},{"name":"panic_fire","commands":[{"type":"variable","op":"set","variable":"v3","value":0},{"type":"timer","op":"stop","timer":"t0"},{"type":"run","group":"silence"}]},{"name":"panic_reset","commands":[{"type":"variable","op":"set","variable":"v3","value":0}]}],"sequences":[{"name":"arpeggio","length":32,"repeat":0,"steps":[{"tick":0,"run":"arp_0"},{"tick":8,"run":"arp_1"},{"tick":16,"run":"arp_2"},{"tick":24,"run":"arp_3"}]}],"rules":[{"name":"start","on":{"event":"open"},"run":"start"},{"name":"down","rows":"keys","when":{"read":{"of":"variable","variable":"v1"},"op":"==","value":0},"run":"note_on","on":[{"event":"key","by_row":true,"keys":[{"physical":"a"},{"physical":"w"},{"physical":"s"},{"physical":"e"},{"physical":"d"},{"physical":"f"},{"physical":"t"},{"physical":"g"},{"physical":"y"},{"physical":"h"},{"physical":"u"},{"physical":"j"},{"physical":"k"}]},{"event":"press","target":{"object":{"plus":41,"row":"p"}},"button":0}]},{"name":"up","rows":"keys","when":{"read":{"of":"variable","variable":"v1"},"op":"==","value":0},"run":"note_off","on":[{"event":"key_up","by_row":true,"keys":[{"physical":"a"},{"physical":"w"},{"physical":"s"},{"physical":"e"},{"physical":"d"},{"physical":"f"},{"physical":"t"},{"physical":"g"},{"physical":"y"},{"physical":"h"},{"physical":"u"},{"physical":"j"},{"physical":"k"}]},{"event":"release","target":{"object":{"plus":41,"row":"p"}},"button":0}]},{"name":"arp_down","rows":"keys","when":{"read":{"of":"variable","variable":"v1"},"op":"==","value":1},"run":"arp_start","on":[{"event":"key","by_row":true,"keys":[{"physical":"a"},{"physical":"w"},{"physical":"s"},{"physical":"e"},{"physical":"d"},{"physical":"f"},{"physical":"t"},{"physical":"g"},{"physical":"y"},{"physical":"h"},{"physical":"u"},{"physical":"j"},{"physical":"k"}]},{"event":"press","target":{"object":{"plus":41,"row":"p"}},"button":0}]},{"name":"arp_up","rows":"keys","when":{"read":{"of":"variable","variable":"v1"},"op":"==","value":1},"run":"arp_stop","on":[{"event":"key_up","by_row":true,"keys":[{"physical":"a"},{"physical":"w"},{"physical":"s"},{"physical":"e"},{"physical":"d"},{"physical":"f"},{"physical":"t"},{"physical":"g"},{"physical":"y"},{"physical":"h"},{"physical":"u"},{"physical":"j"},{"physical":"k"}]},{"event":"release","target":{"object":{"plus":41,"row":"p"}},"button":0}]},{"name":"arp_key","on":{"event":"key","keys":[{"physical":"z"}]},"run":"arp_toggle"},{"name":"arp_on","on":{"event":"becomes"},"when":{"read":{"of":"variable","variable":"v1"},"op":"==","value":1},"run":"arp_shown"},{"name":"arp_off","on":{"event":"becomes"},"when":{"read":{"of":"variable","variable":"v1"},"op":"==","value":0},"run":"arp_hidden"},{"name":"sound","rows":"sounds","on":{"event":"key","by_row":true,"keys":[{"char":"1"},{"char":"2"},{"char":"3"},{"char":"4"}]},"run":"sound_pick"},{"name":"meter_on","rows":"meter","on":{"event":"becomes"},"when":{"read":{"of":"sound","channel":0,"property":"level"},"op":">=","value":{"plus":0,"row":"p"}},"run":"meter_show"},{"name":"meter_off","rows":"meter","on":{"event":"becomes"},"when":{"read":{"of":"sound","channel":0,"property":"level"},"op":"<","value":{"plus":0,"row":"p"}},"run":"meter_hide"},{"name":"octave_up","on":{"event":"key","keys":[{"name":"ArrowUp"}]},"run":"octave_up"},{"name":"octave_down","on":{"event":"key","keys":[{"name":"ArrowDown"}]},"run":"octave_down"},{"name":"panic_first","on":{"event":"key","keys":[{"char":" "}]},"when":{"read":{"of":"variable","variable":"v3"},"op":"==","value":0},"run":"panic_arm"},{"name":"panic","on":{"event":"key","keys":[{"char":" "}]},"when":{"read":{"of":"variable","variable":"v3"},"op":"==","value":1},"run":"panic_fire"},{"name":"panic_expire","on":{"event":"after","ticks":20,"timer":"t0"},"run":"panic_reset"}]}}"#,
    r#"{"type":"rules","connections":[7],"page":"101","sub":"0001","table":{"rects":[{"name":"pad","x":40,"y":300,"width":200,"height":100}],"rows":{"keys":[60,62]},"groups":[{"name":"note_on","commands":[{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":{"plus":0,"row":"p"},"velocity":100}},{"type":"animate","ops":[{"action":"look","target":{"object":{"plus":41,"row":"p"}},"look":"pressed"}]}]},{"name":"note_off","commands":[{"type":"local_midi","channel":0,"message":{"event":"note_off","channel":1,"key":{"plus":0,"row":"p"},"velocity":64}},{"type":"animate","ops":[{"action":"look","target":{"object":{"plus":41,"row":"p"}},"look":"normal"}]}]}],"sequences":[{"name":"pulse","length":30,"repeat":0,"steps":[{"tick":0,"run":"note_on"},{"tick":15,"run":"note_off"}]}],"rules":[{"name":"down","on":[{"event":"key","keys":[{"physical":"a"},{"physical":"s"}],"by_row":true},{"event":"press","target":{"object":{"plus":41,"row":"p"}},"button":0}],"when":null,"rows":"keys","run":"note_on"},{"name":"up","on":[{"event":"key_up","keys":[{"physical":"a"},{"physical":"s"}],"by_row":true},{"event":"release","target":{"object":{"plus":41,"row":"p"}},"button":0}],"rows":"keys","run":"note_off"},{"name":"typed","on":{"event":"key","keys":"any","repeat":true},"do":[{"type":"report"}]}]}}"#,
    r#"{"type":"rules","connections":"all","page":"120","sub":"0000","table":{"rules":[{"name":"typed","on":[{"event":"key","keys":"any","repeat":true},{"event":"text"}],"do":[{"type":"report"}]}]}}"#,
    r#"{"type":"rules","connections":"all","page":"130","sub":"0000","table":{"rules":[{"name":"vote_down","on":{"event":"press","target":{"control":3},"button":0},"do":[{"type":"animate","ops":[{"action":"look","target":{"control":3},"look":"pressed"}]}]},{"name":"vote","on":{"event":"release","target":{"control":3},"button":0},"echo":true,"do":[{"type":"animate","ops":[{"action":"look","target":{"control":3},"look":"normal"}]}]}]}}"#,
    r#"{"type":"rules","connections":"all","page":"140","sub":"0000","table":{"groups":[{"name":"up","commands":[{"type":"variable","op":"inc","variable":"v0"},{"type":"variable","op":"min","variable":"v0","value":10},{"type":"report","value":{"of":"variable","variable":"v0"}}]},{"name":"down","commands":[{"type":"variable","op":"dec","variable":"v0"},{"type":"variable","op":"max","variable":"v0","value":0},{"type":"report","value":{"of":"variable","variable":"v0"}}]}],"rules":[{"name":"start","on":{"event":"open"},"do":[{"type":"variable","op":"set","variable":"v0","value":5}]},{"name":"up","on":{"event":"key","keys":[{"name":"ArrowUp"}],"repeat":true},"run":"up"},{"name":"down","on":{"event":"key","keys":[{"name":"ArrowDown"}],"repeat":true},"run":"down"}]}}"#,
    r#"{"type":"rules","connections":"all","page":"150","sub":"0000","table":{"rules":[{"name":"left","on":{"event":"key","keys":[{"name":"ArrowLeft"}],"repeat":true},"do":[{"type":"animate","ops":[{"action":"move","target":{"object":10},"x":-8,"y":0,"relative":true}]}]},{"name":"right","on":{"event":"key","keys":[{"name":"ArrowRight"}],"repeat":true},"do":[{"type":"animate","ops":[{"action":"move","target":{"object":10},"x":8,"y":0,"relative":true}]}]},{"name":"hit","on":{"event":"becomes"},"when":{"overlaps":[{"object":10},{"object":20}]},"echo":true,"do":[{"type":"sound","kind":"play","channel":1,"handle":5,"generation":1,"gain":100,"fade_ms":5,"duck":0,"loop":false,"after":false},{"type":"animate","ops":[{"action":"hide","target":{"object":20}}]}]}]}}"#,
    r#"{"type":"rules","connections":"all","page":"160","sub":"0000","table":{"rules":[{"name":"start","on":{"event":"open"},"do":[{"type":"animate","ops":[{"action":"cycle","target":{"object":7},"first":0,"last":1,"period":30,"once":false}]},{"type":"timer","op":"start","timer":"t0"}]},{"name":"awake","on":{"event":"key","keys":"any"},"do":[{"type":"timer","op":"start","timer":"t0"}]},{"name":"asleep","on":{"event":"after","ticks":600,"timer":"t0"},"do":[{"type":"report"}]}]}}"#,
    r#"{"type":"rules","connections":"all","page":"170","sub":"0000","table":{"rules":[{"name":"gate_on","on":{"event":"becomes"},"when":{"and":[{"read":{"of":"variable","variable":"v0"},"op":"==","value":0},{"read":{"of":"synth","channel":0,"family":"synth106","part":1,"property":"notes"},"op":">","value":0}]},"do":[{"type":"animate","ops":[{"action":"show","target":{"object":50}}]}]},{"name":"gate_off","on":{"event":"becomes"},"when":{"or":[{"read":{"of":"variable","variable":"v0"},"op":"!=","value":0},{"read":{"of":"synth","channel":0,"family":"synth106","part":1,"property":"notes"},"op":"==","value":0}]},"do":[{"type":"animate","ops":[{"action":"hide","target":{"object":50}}]}]},{"name":"help","on":{"event":"key","keys":[{"char":"h"}]},"do":[{"type":"variable","op":"set","variable":"v0","value":1}]},{"name":"back","on":{"event":"key","keys":[{"name":"Escape"}]},"do":[{"type":"variable","op":"set","variable":"v0","value":0}]},{"name":"open_filter","on":{"event":"wheel","target":{"object":51}},"do":[{"type":"report"}]}]}}"#,
    r#"{"type":"rules","connections":"all","page":"180","sub":"0000","table":{"groups":[{"name":"n1","commands":[{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":60,"velocity":100}}]},{"name":"n2","commands":[{"type":"local_midi","channel":0,"message":{"event":"note_off","channel":1,"key":60,"velocity":64}},{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":64,"velocity":100}}]},{"name":"n3","commands":[{"type":"local_midi","channel":0,"message":{"event":"note_off","channel":1,"key":64,"velocity":64}},{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":1,"key":67,"velocity":100}}]},{"name":"n4","commands":[{"type":"local_midi","channel":0,"message":{"event":"note_off","channel":1,"key":67,"velocity":64}}]},{"name":"lit","commands":[{"type":"animate","ops":[{"action":"show","target":{"object":9}}]}]},{"name":"unlit","commands":[{"type":"animate","ops":[{"action":"hide","target":{"object":9}}]}]}],"sequences":[{"name":"fanfare","length":32,"repeat":2,"steps":[{"tick":0,"run":"n1"},{"tick":8,"run":"n2"},{"tick":16,"run":"n3"},{"tick":24,"run":"n4"}]},{"name":"flash","length":6,"repeat":1,"steps":[{"tick":0,"run":"lit"},{"tick":5,"run":"unlit"}]}],"rules":[{"name":"start","on":{"event":"open"},"do":[{"type":"timer","op":"start","timer":"t0"}]},{"name":"space","on":{"event":"key","keys":[{"char":" "}]},"do":[{"type":"sequence","op":"start","sequence":"fanfare","at":{"beat":{"timer":"t0","ticks":30}}}]},{"name":"on_beat","on":{"event":"key","keys":[{"char":"b"}]},"when":{"read":{"of":"timer","timer":"t0","property":"phase","period":30},"in_range":[0,3]},"echo":true,"do":[{"type":"local_midi","channel":0,"message":{"event":"note_on","channel":10,"key":37,"velocity":110}}]},{"name":"bar","on":{"event":"cue","channel":1,"number":1},"do":[{"type":"sequence","op":"start","sequence":"flash"}]}]}}"#,
    r#"{"type":"rules","connections":"all","page":"190","sub":"0000","table":{"rules":[{"name":"hold_start","on":{"event":"key","keys":[{"name":"Enter"}]},"do":[{"type":"timer","op":"start","timer":"t1"}]},{"name":"hold_end","on":{"event":"key_up","keys":[{"name":"Enter"}]},"do":[{"type":"timer","op":"stop","timer":"t1"}]},{"name":"long_press","on":{"event":"after","ticks":30,"timer":"t1"},"do":[{"type":"report"}]},{"name":"first","on":{"event":"key","keys":[{"char":" "}]},"when":{"read":{"of":"variable","variable":"v0"},"op":"==","value":0},"do":[{"type":"variable","op":"set","variable":"v0","value":1},{"type":"timer","op":"start","timer":"t2"}]},{"name":"second","on":{"event":"key","keys":[{"char":" "}]},"when":{"read":{"of":"variable","variable":"v0"},"op":"==","value":1},"do":[{"type":"variable","op":"set","variable":"v0","value":0},{"type":"timer","op":"stop","timer":"t2"},{"type":"report"}]},{"name":"expire","on":{"event":"after","ticks":20,"timer":"t2"},"do":[{"type":"variable","op":"set","variable":"v0","value":0}]}]}}"#,
    r#"{"type":"rules","connections":"all","page":"100","sub":"0000","table":{"groups":[{"name":"send","commands":[{"type":"report"}]}],"rules":[{"name":"keys","on":{"event":"key","keys":"any","repeat":true},"run":"send"},{"name":"keys_up","on":{"event":"key_up","keys":"any"},"run":"send"},{"name":"text","on":{"event":"text"},"run":"send"},{"name":"press","on":{"event":"press","target":"page","button":"any"},"run":"send"},{"name":"release","on":{"event":"release","target":"page","button":"any"},"run":"send"},{"name":"move","on":{"event":"move","target":"page","held":false},"run":"send"},{"name":"hover_in","on":{"event":"enter","target":{"control":"any"}},"run":"send"},{"name":"hover_out","on":{"event":"leave","target":{"control":"any"}},"run":"send"},{"name":"drawing_in","on":{"event":"enter","target":{"object":"any"}},"run":"send"},{"name":"drawing_out","on":{"event":"leave","target":{"object":"any"}},"run":"send"},{"name":"focus","on":{"event":"focus"},"run":"send"},{"name":"blur","on":{"event":"blur"},"run":"send"},{"name":"wheel","on":{"event":"wheel","target":"page"},"run":"send"}]}}"#,
];

fn run_json(name: &str, message: &str, inputs: &str) -> std::process::Output {
    let dir = folder(name);
    let (table_path, inputs_path) = (dir.join("table.json"), dir.join("inputs.txt"));
    std::fs::write(&table_path, message).unwrap();
    std::fs::write(&inputs_path, inputs).unwrap();
    neottx(&["rules-run", table_path.to_str().unwrap(), inputs_path.to_str().unwrap()])
}

/// RULE-35, RULE-39 (REQ-6612, REQ-6613): each of the document's own
/// `rules` messages is read, made into a table that a receiver's decoder
/// accepts, and evaluated; the page is the message's own.
#[test]
fn the_documents_rules_messages_are_read() {
    for (index, message) in EXAMPLES.iter().enumerate() {
        let output = run_json(&format!("rules_run_json_{index}"), message, "");
        assert!(output.status.success(), "example {index}: {}", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8(output.stdout).unwrap();
        let first = text.lines().next().unwrap();
        let page: serde_json::Value = serde_json::from_str(message).unwrap();
        let named = format!("# page {}/{},", page["page"].as_str().unwrap(), page["sub"].as_str().unwrap());
        assert!(first.starts_with(&named), "example {index}: {first}");
    }
}

/// RULE-35 example 3 (RULE-7, RULE-22, RULE-99): the arrow keys change v0
/// between 0 and 10 from 5, and the same group reports the new value.
#[test]
fn a_counter_written_as_json_reports_its_new_values() {
    let output = run_json(
        "rules_run_json_counter",
        EXAMPLES[4],
        "1 key down name ArrowUp\n2 key down name ArrowUp\n3 key down name ArrowDown\n",
    );
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8(output.stdout).unwrap();
    let values: Vec<&str> =
        text.lines().filter(|line| line.contains(" report ")).filter_map(|line| line.rsplit(' ').next()).collect();
    assert_eq!(values, ["6", "7", "6"], "{text}");
}

/// RULE-35 and RULE-39: a rule with both `run` and `do` is refused, and so
/// is a `do` holding a record a group may not hold.
#[test]
fn a_faulty_rules_message_is_refused() {
    let both = r#"{"type":"rules","connections":"all","page":"120","sub":"0000","table":{
        "groups":[{"name":"g","commands":[{"type":"report"}]}],
        "rules":[{"name":"r","on":{"event":"open"},"run":"g","do":[{"type":"report"}]}]}}"#;
    let forbidden = r#"{"type":"rules","connections":"all","page":"120","sub":"0000","table":{
        "rules":[{"name":"r","on":{"event":"open"},"do":[{"type":"redirect"}]}]}}"#;
    for (name, message, why) in [("both", both, "invalid_rules"), ("forbidden", forbidden, "invalid_group")] {
        let output = run_json(&format!("rules_run_json_{name}"), message, "");
        assert!(!output.status.success(), "{name}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(why), "{name}: {stderr}");
    }
}

/// A table of one rule with rows `keys` (60 and 62) on the keys `a` and
/// `s` by row, whose group sets v0 to `value` and reports it.
fn row_valued(value: &str) -> String {
    format!(
        r#"{{"type":"rules","connections":"all","page":"121","sub":"0001","table":{{"rows":{{"keys":[60,62]}},"groups":[{{"name":"g","commands":[{{"type":"variable","op":"set","variable":"v0","value":{value}}},{{"type":"report","value":{{"of":"variable","variable":"v0"}}}}]}}],"rules":[{{"name":"down","rows":"keys","on":{{"event":"key","by_row":true,"keys":[{{"char":"a"}},{{"char":"s"}}]}},"run":"g"}}]}}}}"#
    )
}

/// RULE-116, RULE-99 (TODO-6692, the server's DEC-6654 item 4): a
/// variable command's value `{"plus":k,"row":"p"}` is the row's
/// parameter, the same value as `{"plus":k,"fired":"p"}`, as the server
/// reads it: the key of the second row sets v0 to 62 plus 1 either way,
/// and the two tables run alike.
#[test]
fn a_variable_set_to_the_rows_parameter_is_the_firings_p() {
    let inputs = "1 key down char s\n";
    let mut reports = Vec::new();
    for (name, value) in [("row", r#"{"plus":1,"row":"p"}"#), ("fired", r#"{"plus":1,"fired":"p"}"#)] {
        let output = run_json(&format!("rules_run_json_value_{name}"), &row_valued(value), inputs);
        assert!(output.status.success(), "{name}: {}", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8(output.stdout).unwrap();
        let values: Vec<String> = text
            .lines()
            .filter(|line| line.contains(" report "))
            .filter_map(|line| line.rsplit(' ').next())
            .map(str::to_owned)
            .collect();
        assert_eq!(values, ["63"], "{name}: {text}");
        reports.push(text.lines().skip(1).map(str::to_owned).collect::<Vec<_>>());
    }
    assert_eq!(reports[0], reports[1], "the same run");
    let not_p = row_valued(r#"{"plus":1,"row":"q"}"#);
    let output = run_json("rules_run_json_value_row_q", &not_p, "");
    assert!(!output.status.success(), "a row has one parameter, p");
}

/// RULE-10 (TODO-6692): a `by_row` key set names one key a row, so
/// `"any"` is refused there with `invalid_rules`, as the server refuses
/// it; `"any"` without `by_row` is taken.
#[test]
fn a_by_row_key_set_of_any_is_refused() {
    let table = |by_row: bool| {
        format!(
            r#"{{"type":"rules","connections":"all","page":"122","sub":"0001","table":{{"rows":{{"keys":[60,62]}},"groups":[{{"name":"g","commands":[{{"type":"report"}}]}}],"rules":[{{"name":"down","rows":"keys","on":{{"event":"key","by_row":{by_row},"keys":"any"}},"run":"g"}}]}}}}"#
        )
    };
    let output = run_json("rules_run_json_by_row_any", &table(true), "");
    assert!(!output.status.success(), "by_row with any");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invalid_rules") && stderr.contains("by_row"), "{stderr}");
    let output = run_json("rules_run_json_any", &table(false), "");
    assert!(output.status.success(), "any alone: {}", String::from_utf8_lossy(&output.stderr));
}

/// A table of three rules, each reporting its firing: on the painting of
/// the whole picture, of drawing 7, and of the drawing each row of
/// `drawings` (20 and 22) gives.
const PAINTED: &str = r#"{"type":"rules","connections":"all","page":"123","sub":"0001","table":{"rows":{"drawings":[20,22]},"groups":[{"name":"g","commands":[{"type":"report"}]}],"rules":[{"name":"picture","on":{"event":"painted","target":"page"},"run":"g"},{"name":"seven","on":{"event":"painted","target":{"object":7}},"run":"g"},{"name":"row","rows":"drawings","on":{"event":"painted","target":{"object":{"plus":0,"row":"p"}}},"run":"g"}]}}"#;

/// DEC-7031 items 4 and 6 (REQ-7026): the `painted` trigger's three JSON
/// forms, the page, a drawing and a drawing by the row's `p`, are read,
/// and the `painted` input lines fire each at its tick, reported as
/// firings with no target.
#[test]
fn the_painted_triggers_json_forms_and_input_lines_are_read() {
    let inputs = "1 painted page\n2 painted object 7\n3 painted object 22\n3 painted object 21\n";
    let output = run_json("rules_run_json_painted", PAINTED, inputs);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let expected = "\
# page 123/0001, 3 rules, 1 groups, 0 sequences
# 1 report rule 0 row none tick 1 target page 0 fired
# 2 report rule 1 row none tick 2 target page 0 fired
# 3 report rule 2 row 1 tick 3 target page 0 fired
# 5 ticks, 3 rules fired, 3 groups run, 3 commands applied, 0 skipped, 0 events dropped
";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

/// DEC-7031 items 4 and 6: a `painted` trigger naming "any" drawing, a
/// control, a rectangle, no target, or the row's `p` in a rule without
/// rows is refused, as is a `painted` input line that names drawing 0,
/// neither the page nor an object, or no number, or says more.
#[test]
fn a_faulty_painted_trigger_or_input_line_is_refused() {
    let with_target = |target: &str, rows: &str| {
        format!(
            r#"{{"type":"rules","connections":"all","page":"123","sub":"0001","table":{{"rects":[{{"name":"pad","x":0,"y":0,"width":10,"height":10}}],"rows":{{"drawings":[20]}},"groups":[{{"name":"g","commands":[{{"type":"report"}}]}}],"rules":[{{"name":"r",{rows}"on":{{"event":"painted"{target}}},"run":"g"}}]}}}}"#
        )
    };
    for (name, target, rows, why) in [
        ("any", r#","target":{"object":"any"}"#, "", r#""any" where one target is named"#),
        ("control", r#","target":{"control":1}"#, "", "painted names the page or an object (invalid_rules)"),
        ("rectangle", r#","target":{"rect":"pad"}"#, "", "painted names the page or an object (invalid_rules)"),
        ("none", "", "", "names a target"),
        ("no_rows", r#","target":{"object":{"plus":0,"row":"p"}}"#, "", "a row parameter in a rule without rows"),
        ("zero", r#","target":{"object":0}"#, "", "target is 1 to 65535"),
    ] {
        let output = run_json(&format!("rules_run_json_painted_{name}"), &with_target(target, rows), "");
        assert!(!output.status.success(), "{name}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(why), "{name}: {stderr}");
    }
    let output = run_json(
        "rules_run_json_painted_rows",
        &with_target(r#","target":{"object":{"plus":1,"row":"p"}}"#, r#""rows":"drawings","#),
        "",
    );
    assert!(output.status.success(), "the row form in a rule with rows: {}", String::from_utf8_lossy(&output.stderr));
    for (inputs, part) in [
        ("0 painted object 0", "line 1: an object's number is 1 to 65,535"),
        ("0 painted object 65536", "the object is not a number in its range"),
        ("0 painted object", "the object is missing"),
        ("0 painted", "what is painted is the page or an object"),
        ("0 painted drawing 3", "what is painted is the page or an object"),
        ("0 painted page 3", "follows the input's last word"),
        ("0 painted object 3 4", "follows the input's last word"),
    ] {
        let output = run_json("rules_run_json_painted_inputs", PAINTED, inputs);
        assert_eq!(output.status.code(), Some(3), "{inputs:?}");
        let message = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(message.contains(part), "{inputs:?}: {message}");
    }
}

/// A `rules` message of one rule that reads synth303's `field` on part 1
/// of channel 0 (RULE-28, RULE-35).
fn synth303_reading(field: &str) -> String {
    format!(
        r#"{{"type":"rules","connections":"all","page":"122","sub":"0000","table":{{"rules":[{{"name":"r","on":{{"event":"becomes"}},"when":{{"read":{{"of":"synth","channel":0,"family":"synth303","part":1,"property":"field","field":"{field}"}},"op":">","value":0}},"do":[{{"type":"report"}}]}}]}}}}"#
    )
}

/// RULE-28 and S303-24 (DEC-7154 items 2 and 6): the family `synth303`
/// and each of its eight field names resolve, into a table the receiver's
/// decoder takes; a name synth303 lacks is refused.
#[test]
fn synth303_and_its_field_names_resolve() {
    for field in ["tuning", "cutoff", "resonance", "env_mod", "decay", "accent_level", "waveform", "volume"] {
        let output = run_json(&format!("rules_run_json_synth303_{field}"), &synth303_reading(field), "");
        assert!(output.status.success(), "{field}: {}", String::from_utf8_lossy(&output.stderr));
    }
    let output = run_json("rules_run_json_synth303_brilliance", &synth303_reading("brilliance"), "");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("synth303 has no field `brilliance`"), "{stderr}");
}

/// A `rules` message of one rule that reads synth808's `field` on part 1
/// of channel 0 (RULE-28, RULE-35).
fn synth808_reading(field: &str) -> String {
    format!(
        r#"{{"type":"rules","connections":"all","page":"122","sub":"0000","table":{{"rules":[{{"name":"r","on":{{"event":"becomes"}},"when":{{"read":{{"of":"synth","channel":0,"family":"synth808","part":1,"property":"field","field":"{field}"}},"op":">","value":0}},"do":[{{"type":"report"}}]}}]}}}}"#
    )
}

/// RULE-28 and RULE-29 (TODO-7785): the family `synth808` and each of its
/// 22 field names resolve, into a table the receiver's decoder takes; a
/// name synth808 lacks is refused.
// synth808.md S808-21.
#[test]
fn synth808_and_its_field_names_resolve() {
    let fields = [
        "bd_level",
        "bd_tone",
        "bd_decay",
        "sd_level",
        "sd_tone",
        "sd_snappy",
        "lt_level",
        "lt_tuning",
        "mt_level",
        "mt_tuning",
        "ht_level",
        "ht_tuning",
        "rs_level",
        "cp_level",
        "cb_level",
        "cy_level",
        "cy_tone",
        "cy_decay",
        "oh_level",
        "oh_decay",
        "ch_level",
        "accent_level",
    ];
    for field in fields {
        let output = run_json(&format!("rules_run_json_synth808_{field}"), &synth808_reading(field), "");
        assert!(output.status.success(), "{field}: {}", String::from_utf8_lossy(&output.stderr));
    }
    let output = run_json("rules_run_json_synth808_cutoff", &synth808_reading("cutoff"), "");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("synth808 has no field `cutoff`"), "{stderr}");
}

/// A `rules` message of one rule that reads `family`'s `field` on part 1
/// of channel 3 (RULE-28, RULE-35).
fn effect_reading(family: &str, field: &str) -> String {
    format!(
        r#"{{"type":"rules","connections":"all","page":"122","sub":"0000","table":{{"rules":[{{"name":"r","on":{{"event":"becomes"}},"when":{{"read":{{"of":"synth","channel":3,"family":"{family}","part":1,"property":"field","field":"{field}"}},"op":">","value":0}},"do":[{{"type":"report"}}]}}]}}}}"#
    )
}

/// RULE-28 and RULE-29 (DEC-7769 item 4, TODO-7019 step 8; DEC-8301 item
/// 2): the effect families `tapeecho`, `hallreverb`, `bandvocoder` and
/// `graphicequaliser` and each of their settings' field names resolve
/// (page-rules.md appendix A.11 to A.14),
/// into a table the receiver's decoder takes; a name a family lacks is
/// refused.
#[test]
fn the_effects_and_their_field_names_resolve() {
    const COMMON: [&str; 7] = ["return", "input_0", "input_1", "input_2", "input_3", "take", "mix"];
    let families: [(&str, &[&str]); 4] = [
        (
            "tapeecho",
            &[
                "time",
                "feedback",
                "head_1",
                "head_2",
                "head_3",
                "head_4",
                "wow_depth",
                "wow_rate",
                "flutter_depth",
                "flutter_rate",
                "tone",
                "low_cut",
                "drive",
                "hiss",
                "inertia",
                "spring_level",
                "spring_decay",
                "spring_length",
                "tape_length",
            ],
        ),
        (
            "hallreverb",
            &["decay", "pre_delay", "size", "damping", "bass", "depth", "early_level", "high_cut", "low_cut"],
        ),
        (
            "bandvocoder",
            &[
                "modulator",
                "carrier",
                "bands",
                "release",
                "attack",
                "formant_shift",
                "sensitivity",
                "sibilance",
                "air",
                "gate",
                "waveform",
                "detune",
                "carrier_noise",
            ],
        ),
        (
            "graphicequaliser",
            &[
                "band_31_5",
                "band_63",
                "band_125",
                "band_250",
                "band_500",
                "band_1000",
                "band_2000",
                "band_4000",
                "band_8000",
                "band_16000",
            ],
        ),
    ];
    for (family, own) in families {
        for field in COMMON.iter().chain(own) {
            let output = run_json(&format!("rules_run_json_{family}_{field}"), &effect_reading(family, field), "");
            assert!(output.status.success(), "{family} {field}: {}", String::from_utf8_lossy(&output.stderr));
        }
        let output = run_json(&format!("rules_run_json_{family}_cutoff"), &effect_reading(family, "cutoff"), "");
        assert!(!output.status.success(), "{family}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(&format!("{family} has no field `cutoff`")), "{stderr}");
    }
}
