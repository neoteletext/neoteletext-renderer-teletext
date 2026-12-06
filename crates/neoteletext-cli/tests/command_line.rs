//! The command line answers as it always has (REQ-CLI-001, REQ-CLI-002,
//! REQ-CLI-005; DEC-7168 item 3): the help of every command in summary and
//! in full, the version, and the usage errors, each with its exit status,
//! its standard output and its standard error, byte for byte.
//!
//! `command_line/expected.txt` was written by neottx at engine commit
//! 54d796b9, before its parser was replaced by the program's own, for the
//! same arguments. Each case is `=== ` and the arguments separated by tabs,
//! then `status N`, then `--- stdout` and `--- stderr`, each followed by
//! what was written. Since then `sound`'s help also lists its commands
//! `pack`, `stream` and `check` (neoteletext-common's DEC-7649), and the
//! program lists `regis-convert` and `naplps-convert` (DEC-7792 items 5
//! and 6, DEC-7716 item 15), whose own cases follow the others; and the
//! pictures' sizes in `rules-run` and `write-text` are 960 by 540
//! (DEC-7789, DEC-7716).

mod common;

use std::ffi::OsString;
use std::process::Command;

/// One case: the arguments, and what the program answered.
struct Case {
    arguments: Vec<String>,
    status: i32,
    stdout: String,
    stderr: String,
}

fn cases() -> Vec<Case> {
    let text = include_str!("command_line/expected.txt");
    let mut cases = Vec::new();
    for block in text.split("=== ").skip(1) {
        let (arguments, rest) = block.split_once('\n').expect("the arguments' line");
        let (status, rest) = rest.split_once('\n').expect("the status line");
        let rest = rest.strip_prefix("--- stdout\n").expect("standard output");
        let (stdout, stderr) = rest.split_once("--- stderr\n").expect("standard error");
        cases.push(Case {
            arguments: if arguments.is_empty() {
                Vec::new()
            } else {
                arguments.split('\t').map(str::to_owned).collect()
            },
            status: status.strip_prefix("status ").expect("a status").parse().expect("a number"),
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
        });
    }
    cases
}

/// Every case answers exactly as it did.
#[test]
fn every_command_line_answers_as_it_always_has() {
    let cases = cases();
    assert!(cases.len() > 150, "the cases were read: {}", cases.len());
    let mut wrong = Vec::new();
    for case in &cases {
        let output = Command::new(env!("CARGO_BIN_EXE_neottx"))
            .args(case.arguments.iter().map(OsString::from))
            .current_dir(common::folder("command-line"))
            .output()
            .expect("run neottx");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if output.status.code() != Some(case.status) || stdout != case.stdout || stderr != case.stderr {
            wrong.push(format!(
                "neottx {:?}: status {:?}, expected {}\n--- stdout\n{stdout}--- expected\n{}--- stderr\n{stderr}--- expected\n{}",
                case.arguments,
                output.status.code(),
                case.status,
                case.stdout,
                case.stderr
            ));
        }
    }
    assert!(wrong.is_empty(), "{} of {} cases differ:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// The forms every caller of neottx uses, read as before: options and
/// positional arguments in any order, `--name=value`, `-o` with its value
/// attached, `-vv`, `-` as standard input, `--` before a value that looks
/// like an option, and an option repeated where it may be.
#[test]
fn the_forms_callers_use_are_read() {
    let folder = common::folder("command-line-forms");
    let page = folder.join("page.tti");
    std::fs::write(&page, "PN,10000\r\nOL,1,Hello\r\n").expect("write a page");
    let page = page.to_str().expect("a UTF-8 path");
    for arguments in [
        vec!["text", page, "100"],
        vec!["text", "--level", "1", page, "100"],
        vec!["text", page, "--level=2.5", "100", "-vv"],
        vec!["text", "-v", "-v", page, "100", "--format", "tti"],
        vec!["text", "--format=tti", "--", page, "100"],
    ] {
        let output = common::neottx(&arguments);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stdout).contains("Hello"), "{arguments:?}");
    }
    let png = folder.join("out.png");
    let png = png.to_str().expect("a UTF-8 path");
    for output_option in
        [vec!["-o".to_owned(), png.to_owned()], vec![format!("-o{png}")], vec![format!("--output={png}")]]
    {
        let mut arguments: Vec<&str> = vec!["render", "--format", "tti", page, "100"];
        arguments.extend(output_option.iter().map(String::as_str));
        let output = common::neottx(&arguments);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
    }
}

/// An option that needs a value, followed by `--`, ends with status 2 and
/// clap's words, as it did before the parser was replaced, rather than
/// running without it: `--proxy --` connected directly (REQ-521; TODO-7184
/// finding F1).
#[test]
fn an_option_followed_by_the_end_of_options_is_refused() {
    let folder = common::folder("command-line-end-of-options");
    let page = folder.join("page.tti");
    std::fs::write(&page, "PN,10000\r\nOL,1,Hello\r\n").expect("write a page");
    let page = page.to_str().expect("a UTF-8 path");
    let png = folder.join("out.png");
    let png = png.to_str().expect("a UTF-8 path");
    for (arguments, option) in [
        (vec!["text", page, "100", "--proxy", "--"], "--proxy <URL>"),
        (vec!["render", "-o", png, "--font-sha256", "--", page, "100"], "--font-sha256 <HEX>"),
    ] {
        let output = common::neottx(&arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "error: a value is required for '{option}' but none was supplied\n\nFor more information, try '--help'.\n"
            ),
            "{arguments:?}"
        );
        assert!(output.stdout.is_empty(), "{arguments:?}");
    }
}

/// A value given inline keeps its bytes, as it did before the parser was
/// replaced: `--output=` names exactly the file given, and `--proxy=` text
/// that is not UTF-8 ends with status 2 rather than being changed
/// (TODO-7184 finding F2).
#[cfg(unix)]
#[test]
fn an_inline_value_keeps_its_bytes() {
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    let folder = common::folder("command-line-inline-bytes");
    let page = folder.join("page.tti");
    std::fs::write(&page, "PN,10000\r\nOL,1,Hello\r\n").expect("write a page");
    let folder_bytes = folder.as_os_str().as_bytes();
    let name = |last: u8| [folder_bytes, b"/a", &[last], b".png"].concat();
    for (prefix, last) in [(&b"--output="[..], 0xFF), (b"-o", 0xFE)] {
        let output = Command::new(env!("CARGO_BIN_EXE_neottx"))
            .args([OsString::from("render"), OsString::from_vec([prefix, &name(last)].concat())])
            .args([page.as_os_str(), "100".as_ref()])
            .output()
            .expect("run neottx");
        assert_eq!(output.status.code(), Some(0), "{prefix:?}: {}", String::from_utf8_lossy(&output.stderr));
        assert!(std::path::Path::new(std::ffi::OsStr::from_bytes(&name(last))).is_file(), "{prefix:?}");
    }
    let mut written: Vec<Vec<u8>> = std::fs::read_dir(&folder)
        .expect("read the folder")
        .map(|entry| entry.expect("an entry").file_name().into_vec())
        .collect();
    written.sort();
    assert_eq!(written, [b"a\xFE.png".to_vec(), b"a\xFF.png".to_vec(), b"page.tti".to_vec()]);
    let output = Command::new(env!("CARGO_BIN_EXE_neottx"))
        .args([OsString::from("text"), page.clone().into_os_string(), OsString::from("100")])
        .arg(OsString::from_vec(b"--proxy=\xFF".to_vec()))
        .output()
        .expect("run neottx");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("error: invalid UTF-8 was detected"));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
}
