#![allow(clippy::panic, reason = "a test reports a failure by panicking on outcomes it rules out")]

use super::*;
use std::ffi::OsString;

const TEST_ARGS: &[Arg] = &[
    Arg::positional("input", "INPUT", "The input").value(Value::Path),
    Arg::positionals("rest", "REST", "The rest"),
    Arg::option("output", "output", "OUTPUT", "The output").short('o').value(Value::Path),
    Arg::flag("verbose", "verbose", "Say more").counted().short('v'),
    Arg::flag("quiet", "quiet", "Say less").short('q'),
    Arg::option("byte", "byte", "N", "A byte").value(Value::U8),
    Arg::option("many", "many", "M", "Any number of times").many(),
    Arg::option("name", "name", "NAME", "A name"),
];

static PROGRAM: Command = Command::group("test", "A test program", &[Command::new("run", "Run", &[TEST_ARGS])]);

fn run(arguments: &[&str]) -> Matches {
    let arguments = ["run"].iter().chain(arguments).map(OsString::from);
    match parse(&PROGRAM, arguments) {
        Outcome::Run(matches) => matches,
        Outcome::Print { text, .. } => panic!("not run:\n{text}"),
    }
}

fn refused(arguments: &[&str]) -> String {
    let arguments = ["run"].iter().chain(arguments).map(OsString::from);
    match parse(&PROGRAM, arguments) {
        Outcome::Print { text, error: true } => text,
        other => panic!("not refused: {other:?}"),
    }
}

/// An option's value attached or separate, short options together and
/// counted, and `--` before values that look like options.
#[test]
fn values_flags_and_the_end_of_options_are_read() {
    for form in [&["-o", "out"][..], &["-oout"], &["-o=out"], &["--output", "out"], &["--output=out"]] {
        let matches = run(&[&["in"], form].concat());
        assert_eq!(matches.path("output"), Some("out".into()), "{form:?}");
    }
    let matches = run(&["-vqv", "in", "--verbose", "-vo", "out"]);
    assert_eq!((matches.count("verbose"), matches.flag("quiet")), (4, true));
    assert_eq!(matches.path("output"), Some("out".into()));
    let matches = run(&["in", "--", "-v", "--name", "-"]);
    assert_eq!(matches.texts("rest"), ["-v", "--name", "-"]);
    assert_eq!(matches.count("verbose"), 0);
    let matches = run(&["-", "--many", "a", "--many=b", "--name", "-"]);
    assert_eq!(matches.path("input"), Some("-".into()));
    assert_eq!(
        (matches.texts("many"), matches.text("name")),
        (vec!["a".to_owned(), "b".to_owned()], Some("-".to_owned()))
    );
    assert_eq!(matches.unknown(), Vec::<String>::new());
    let _ = matches.text("no such argument");
    assert_eq!(matches.unknown(), ["no such argument"], "a wrong name asked for is noted");
}

/// An option that needs a value, followed by `--`, is refused for want of
/// one rather than dropped (TODO-7184 finding F1).
#[test]
fn an_option_followed_by_the_end_of_options_has_no_value() {
    for arguments in [&["in", "--name", "--"][..], &["in", "-o", "--", "x"], &["--byte", "--", "in"]] {
        let text = refused(arguments);
        assert!(text.starts_with("error: a value is required for '--"), "{arguments:?}: {text}");
    }
    assert_eq!(run(&["in", "--name=--"]).text("name"), Some("--".to_owned()), "given inline, `--` is a value");
}

/// A count stops at 255 rather than wrapping.
#[test]
fn a_count_saturates() {
    let many = format!("-{}", "v".repeat(300));
    assert_eq!(run(&["in", &many]).count("verbose"), u8::MAX);
}

/// The errors a mistyped command line meets.
#[test]
fn mistakes_are_refused_with_status_2() {
    assert!(
        refused(&["in", "--byte", "256"])
            .starts_with("error: invalid value '256' for '--byte <N>': 256 is not in 0..=255\n")
    );
    assert!(
        refused(&["in", "--byte"]).starts_with("error: a value is required for '--byte <N>' but none was supplied\n")
    );
    assert!(refused(&["in", "--byte", "--quiet"]).starts_with("error: a value is required for '--byte <N>'"));
    assert!(
        refused(&["in", "--quiet", "--quiet"])
            .starts_with("error: the argument '--quiet' cannot be used multiple times\n")
    );
    assert!(refused(&["in", "--quiet=yes"]).starts_with("error: unexpected value 'yes' for '--quiet' found"));
    assert!(refused(&["in", "-o", ""]).starts_with("error: a value is required for '--output <OUTPUT>'"));
    assert!(refused(&[]).starts_with("error: the following required arguments were not provided:\n  <INPUT>\n"));
    let text = refused(&["in", "--verbos"]);
    assert!(text.contains("tip: a similar argument exists: '--verbose'"), "{text}");
    assert!(text.ends_with("\nFor more information, try '--help'.\n"), "{text}");
}

/// A path need not be UTF-8, but text must be.
#[cfg(unix)]
#[test]
fn a_path_may_be_any_bytes_and_text_must_be_utf8() {
    use std::os::unix::ffi::OsStringExt as _;
    let bytes = || OsString::from_vec(vec![b'f', 0xFF]);
    let arguments = [OsString::from("run"), bytes()];
    let Outcome::Run(matches) = parse(&PROGRAM, arguments) else { panic!("a path of any bytes is read") };
    assert_eq!(matches.path("input"), Some(bytes().into()));
    let arguments = [OsString::from("run"), OsString::from("in"), OsString::from("--name"), bytes()];
    let Outcome::Print { text, error: true } = parse(&PROGRAM, arguments) else { panic!("text must be UTF-8") };
    assert!(text.starts_with("error: invalid UTF-8 was detected\n"), "{text}");
}

/// A value given inline keeps its bytes: a path names the file given, and
/// text that is not UTF-8 is refused, not changed (TODO-7184 finding F2).
#[cfg(unix)]
#[test]
fn an_inline_value_keeps_its_bytes() {
    use std::os::unix::ffi::OsStringExt as _;
    let bytes = |prefix: &[u8], last: u8| OsString::from_vec([prefix, b"a", &[last], b".png"].concat());
    for (token, last) in [(&b"--output="[..], 0xFF), (b"-o", 0xFE), (b"-o=", 0xFD)] {
        let arguments = [OsString::from("run"), OsString::from("in"), bytes(token, last)];
        let Outcome::Run(matches) = parse(&PROGRAM, arguments) else { panic!("an inline path of any bytes is read") };
        assert_eq!(matches.path("output"), Some(bytes(b"", last).into()), "{token:?}");
    }
    let arguments = [OsString::from("run"), OsString::from("in"), OsString::from_vec(b"--name=\xFF".to_vec())];
    let Outcome::Print { text, error: true } = parse(&PROGRAM, arguments) else { panic!("inline text must be UTF-8") };
    assert!(text.starts_with("error: invalid UTF-8 was detected\n"), "{text}");
}

/// The constant check of defaults written as text.
#[test]
fn decimal_reads_digits_only() {
    assert_eq!(decimal("4096"), 4096);
    assert_eq!(decimal("0"), 0);
    assert_eq!(decimal("12a"), 0);
}

static MIXED: Command = Command::group(
    "test",
    "A test program",
    &[Command::new("sound", "Its own", &[TEST_ARGS]).with_subcommands(&[Command::new("pack", "Pack", &[TEST_ARGS])])],
);

/// A command with arguments of its own and subcommands (DEC-7649's
/// `neottx sound pack`): a subcommand's name first chooses it, and
/// anything else, the same name later included, is the command's own.
#[test]
fn a_command_with_arguments_and_subcommands_reads_both() {
    let parsed = |arguments: &[&str]| match parse(&MIXED, arguments.iter().map(OsString::from)) {
        Outcome::Run(matches) => matches,
        Outcome::Print { text, .. } => panic!("not run:\n{text}"),
    };
    let pack = parsed(&["sound", "pack", "in"]);
    assert_eq!((pack.path.as_slice(), pack.path("input")), (&["sound", "pack"][..], Some("in".into())));
    let own = parsed(&["sound", "in", "pack"]);
    assert_eq!(own.path, ["sound"]);
    assert_eq!((own.path("input"), own.texts("rest")), (Some("in".into()), vec!["pack".to_owned()]));
    let own = parsed(&["sound", "-v", "pack"]);
    assert_eq!((own.path.as_slice(), own.path("input")), (&["sound"][..], Some("pack".into())));
    let Outcome::Print { text, error: false } = parse(&MIXED, ["sound", "-h"].map(OsString::from)) else {
        panic!("help")
    };
    assert!(text.contains("Commands:\n  pack  Pack\n\n"), "{text}");
    assert!(text.contains("Usage: test sound [OPTIONS] <INPUT>"), "{text}");
}
