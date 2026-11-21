#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good, `panic!` on outcomes it rules out, and indexes the Colour Map entries it checks"
)]
use super::*;
use neoteletext_app::exit;
use std::ffi::OsString;

fn parse(arguments: &[&str]) -> Result<Cli, (String, bool)> {
    Cli::parse(arguments.iter().map(OsString::from))
}

fn level(arguments: &[&str]) -> Option<LevelChoice> {
    match parse(arguments).map(|cli| cli.command) {
        Ok(Command::List { common }) => common.level,
        other => panic!("not a list command: {other:?}"),
    }
}

/// REQ-CLI-007: each level is accepted, any other value is invalid
/// usage, and the former `--level1-only` option is gone.
#[test]
fn level_option_takes_the_four_levels() {
    assert_eq!(level(&["list", "in.t42"]), None);
    for (text, expected) in [
        ("1", LevelChoice::Level1),
        ("1.5", LevelChoice::Level15),
        ("2.5", LevelChoice::Level25),
        ("3.5", LevelChoice::Level35),
    ] {
        assert_eq!(level(&["list", "in.t42", "--level", text]), Some(expected), "{text}");
    }
    for invalid in ["2", "1.0", "4", "level1"] {
        let (_, is_error) = parse(&["list", "in.t42", "--level", invalid]).unwrap_err();
        assert!(is_error, "{invalid} is invalid usage (exit status {})", exit::USAGE);
    }
    assert!(parse(&["list", "in.t42", "--level1-only"]).is_err());
}

/// TODO-1878: the help of `write-text` names every set the writer takes. The
/// list stays in the doc comment, because help is the same in every build
/// and a build without `write-text` has no table to generate it from.
#[cfg(feature = "write-text")]
#[test]
fn write_text_help_names_every_set() {
    let (help, is_error) = parse(&["write-text", "--help"]).unwrap_err();
    assert!(!is_error);
    let words: Vec<&str> = help
        .split(|character: char| !(character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'))
        .collect();
    for (set, ..) in neoteletext_app::write_text::SETS {
        assert!(words.contains(&set), "{set} is not in:\n{help}");
    }
}

/// REQ-377 (REQ-RND-005), DEC-2482: `--colours` replaces the Colour Map
/// from entry 0 with the colours given, keeps entry 8 transparent, and
/// refuses a colour that is not three hexadecimal digits or a list longer
/// than the map.
#[test]
fn the_colours_option_replaces_table_30_from_entry_0() {
    let colours = |arguments: &[&str]| match parse(arguments).map(|cli| cli.command) {
        Ok(Command::List { common }) => common.colours,
        other => panic!("not a list command: {other:?}"),
    };
    assert_eq!(colours(&["list", "in.t42"]), None);
    let map = colours(&["list", "in.t42", "--colours", "111,f80, 0F0"]).unwrap();
    assert_eq!(map[0], Rgb12::new(1, 1, 1));
    assert_eq!(map[1], Rgb12::new(15, 8, 0));
    assert_eq!(map[2], Rgb12::new(0, 15, 0));
    assert_eq!(map[3..], ColourMap::DEFAULT.entries[3..], "the rest stay Table 30's");
    let nine = "000,111,222,333,444,555,666,777,888";
    let map = colours(&["list", "in.t42", "--colours", nine]).unwrap();
    assert_eq!(map[usize::from(COLOUR_TRANSPARENT)], ColourMap::DEFAULT.entry(COLOUR_TRANSPARENT));
    for refused in ["12", "1234", "GGG", &["000"; 33].join(",")] {
        assert!(parse(&["list", "in.t42", "--colours", refused]).is_err(), "{refused}");
    }
}

/// DEC-7168 item 3: every command's arguments are read by the names the
/// specification gives them, so none is silently missed. Each command is
/// given what it requires, and its reader asks for nothing else.
#[test]
fn every_command_reads_only_arguments_it_has() {
    use crate::command_line::{self, Action, Command as Spec, Outcome, Value};
    fn leaves(spec: &'static Spec, path: &[&'static str], out: &mut Vec<(Vec<&'static str>, &'static Spec)>) {
        if spec.subcommands.is_empty() {
            out.push((path.to_vec(), spec));
        }
        for sub in spec.subcommands {
            let mut deeper = path.to_vec();
            deeper.push(sub.name);
            leaves(sub, &deeper, out);
        }
    }
    let mut commands = Vec::new();
    leaves(&NEOTTX, &[], &mut commands);
    assert!(commands.len() > 20, "{} commands", commands.len());
    for (path, spec) in commands {
        let mut arguments: Vec<String> = path.iter().map(|name| (*name).to_owned()).collect();
        for arg in spec.arguments() {
            let value = match arg.value {
                Value::Choices(choices) => choices.first().map_or("x", |choice| choice.name).to_owned(),
                _ => "1".to_owned(),
            };
            match arg.action {
                Action::Positional => arguments.push(value),
                Action::Set if arg.required => {
                    arguments.push(format!("--{}", arg.long.unwrap()));
                    arguments.push(value);
                }
                _ => {}
            }
        }
        // `write-text` needs a set or a language.
        if path == ["write-text"] {
            arguments.extend(["--set".to_owned(), "english".to_owned()]);
        }
        let outcome = command_line::parse(&NEOTTX, arguments.iter().map(OsString::from));
        let Outcome::Run(matches) = outcome else { panic!("{arguments:?} is refused: {outcome:?}") };
        let _ = Command::read(&matches);
        assert!(matches.unknown().is_empty(), "{path:?} reads {:?}, which it does not have", matches.unknown());
    }
}

/// Every name a tip may suggest, the commands', the options' and the
/// choices', is short enough that a name longer than the similarity's
/// limit could never be like it, so the limit loses no tip (TODO-7184
/// finding I1).
#[test]
fn every_name_is_short_enough_for_the_similarity_limit() {
    fn names(spec: &'static Spec, out: &mut Vec<&'static str>) {
        out.push(spec.name);
        for arg in spec.arguments() {
            out.extend(arg.long);
            if let Value::Choices(choices) = arg.value {
                out.extend(choices.iter().map(|choice| choice.name));
            }
        }
        for sub in spec.subcommands {
            names(sub, out);
        }
    }
    let mut all = Vec::new();
    names(&NEOTTX, &mut all);
    assert!(all.len() > 100, "{} names", all.len());
    let longest = all.iter().copied().max_by_key(|name| name.chars().count()).unwrap();
    assert!(
        longest.chars().count() * command_line::NEVER_SIMILAR_RATIO <= command_line::LONGEST_NAME_COMPARED,
        "'{longest}' is too long for the limit"
    );
}

/// Each choice's name is read as the value written beside it, so that the
/// two arrays of each kind of choice, `CHOICES` and `ALL`, tied only by
/// their order, agree (TODO-7184 finding I2). The pairs are written out
/// here a second time; a reordering of either array fails.
#[test]
fn every_choice_name_reads_as_its_value() {
    fn pairs<T: std::fmt::Debug>(choices: &[Choice], all: &[T]) -> Vec<String> {
        assert_eq!(choices.len(), all.len());
        choices.iter().zip(all).map(|(choice, value)| format!("{} {value:?}", choice.name)).collect()
    }
    assert_eq!(
        pairs(&FormatChoice::CHOICES, &FormatChoice::ALL),
        [
            "t42 T42",
            "t42-reversed T42Reversed",
            "t42-framed T42Framed",
            "t42-run-in T42RunIn",
            "ts Ts",
            "m2ts M2ts",
            "ts204 Ts204",
            "pes Pes",
            "sliced Sliced",
            "sliced-be SlicedBe",
            "tti Tti",
            "ep1 Ep1",
            "edittf Edittf",
            "dump Dump",
        ]
    );
    assert_eq!(
        pairs(&ParityChoice::CHOICES, &ParityChoice::ALL),
        ["keep-good KeepGood", "space Space", "marker Marker"]
    );
    assert_eq!(
        pairs(&LevelChoice::CHOICES, &LevelChoice::ALL),
        ["1 Level1", "1.5 Level15", "2.5 Level25", "3.5 Level35"]
    );
    assert_eq!(
        pairs(&GraphicsChoice::CHOICES, &GraphicsChoice::ALL),
        ["auto Auto", "kitty Kitty", "sixel Sixel", "iterm2 Iterm2", "text Text"]
    );
    assert_eq!(pairs(&PictureChoice::CHOICES, &PictureChoice::ALL), ["regis Regis", "naplps Naplps"]);
    assert_eq!(pairs(&ImageFormat::CHOICES, &ImageFormat::ALL), ["png Png", "ppm Ppm"]);
    assert_eq!(
        pairs(&ConvertTarget::CHOICES, &ConvertTarget::ALL),
        ["t42 T42", "tti Tti", "edittf Edittf", "channel Channel"]
    );
    assert_eq!(pairs(&Picture::CHOICES, &Picture::ALL), ["teletext Teletext", "regis Regis", "naplps Naplps"]);
}
