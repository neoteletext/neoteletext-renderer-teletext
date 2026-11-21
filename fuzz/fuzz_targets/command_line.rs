//! neottx's command line, from arbitrary arguments (REQ-CLI-001,
//! REQ-TST-040; DEC-7168 item 3). The first byte chooses what the rest is:
//!
//! - any other value: the bytes are split into arguments at each zero byte,
//!   as a command line's arguments are separated, and read as neottx reads
//!   its own. No input may panic, and whatever is printed instead of
//!   running is whole lines: help ends with a line feed, and a usage error
//!   starts with `error: ` and ends with the pointer to `--help`;
//! - [`END_OF_OPTIONS`]: an option of `text` that needs a value, followed by
//!   `--` and then the arguments: refused for want of the value, never
//!   dropped (TODO-7184 finding F1);
//! - [`INLINE`]: the bytes as the value of `render`'s output given inline,
//!   `--output=` or `-o`: the command receives exactly those bytes, or,
//!   for none, refuses (TODO-7184 finding F2).
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_cli::{command_line_values, read_command_line};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;

/// The first byte that chooses an option followed by `--`.
const END_OF_OPTIONS: u8 = 0;
/// The first byte that chooses an inline value.
const INLINE: u8 = 1;

/// The options of `text` that need a value.
const VALUE_OPTIONS: [&str; 13] = [
    "--format",
    "--profile",
    "--pid",
    "--program",
    "--duration",
    "--pages",
    "--region",
    "--parity",
    "--level",
    "--variant",
    "--colours",
    "--allow-local",
    "--proxy",
];

fn arguments(bytes: &[u8]) -> impl Iterator<Item = OsString> {
    bytes.split(|&byte| byte == 0).map(|argument| OsString::from_vec(argument.to_vec()))
}

fn strings(strings: &[&str]) -> Vec<OsString> {
    strings.iter().map(OsString::from).collect()
}

fuzz_target!(|data: &[u8]| {
    let Some((&choice, rest)) = data.split_first() else { return };
    match choice {
        END_OF_OPTIONS => {
            let Some((&which, rest)) = rest.split_first() else { return };
            let option = VALUE_OPTIONS[usize::from(which) % VALUE_OPTIONS.len()];
            let mut line = strings(&["text", "page.tti", "100", option, "--"]);
            line.extend(arguments(rest));
            let Some((text, true)) = read_command_line(line) else { panic!("{option} -- is refused") };
            assert!(text.starts_with(&format!("error: a value is required for '{option} <")), "{option}: {text:?}");
        }
        INLINE => {
            for (prefix, form) in [(&b"--output="[..], "--output="), (b"-o", "-o")] {
                // `-o=value` is `-o` and `value`: the bytes are given after
                // an `=` of their own, so that one they start with is kept.
                let separator: &[u8] = if form == "-o" { b"=" } else { b"" };
                let mut line = strings(&["render", "page.tti", "100"]);
                line.push(OsString::from_vec([prefix, separator, rest].concat()));
                let values = command_line_values(line, "output");
                if rest.is_empty() {
                    assert_eq!(values, None, "{form}: an empty output is refused");
                } else {
                    assert_eq!(values, Some(vec![OsString::from_vec(rest.to_vec())]), "{form}: the bytes themselves");
                }
            }
        }
        _ => {
            if let Some((text, error)) = read_command_line(arguments(rest)) {
                assert!(text.ends_with('\n'), "{text:?}");
                if error && text.starts_with("error: ") {
                    assert!(text.ends_with("For more information, try '--help'.\n"), "{text:?}");
                }
            }
        }
    }
});
