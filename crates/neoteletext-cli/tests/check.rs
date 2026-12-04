//! `neottx check` (REQ-CLI-006), run as a user runs it.
#![cfg(feature = "live")]

mod common;

use common::neottx;
use neoteletext_app::exit::CHECK_ERRORS;
use neoteletext_core::consts::COLUMNS;
use std::fs;
use std::path::Path;
use std::process::Output;

/// A page that links to the service `weather`, whose number and name it shows.
const PAGE: &str = "PN,10000\nOL,1,weather 400\nLN,R,weather:400,Weather\n";

/// A folder of this test's own, which holds `files`.
fn folder_of(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let folder = common::folder(name);
    for (file, text) in files {
        fs::write(folder.join(file), text).expect("write a test file");
    }
    folder
}

fn check(file: &Path) -> Output {
    neottx(&["check", file.to_str().unwrap()])
}

fn check_with(folder: &Path, descriptor: &str, page: &str) -> Output {
    let (descriptor, page) = (folder.join(descriptor), folder.join(page));
    neottx(&["check", "--descriptor", descriptor.to_str().unwrap(), page.to_str().unwrap()])
}

/// A channel's own file is read as one: every member is optional, and the
/// services it lists are the ones a link may name.
#[test]
fn a_channels_own_file_is_a_descriptor() {
    const LISTED: &str =
        r#"{"services":[{"name":"weather","display_name":"Weather","channel":"https://w.example/ttx/"}]}"#;
    let folder = folder_of("check-channel", &[("channel.ttx", LISTED), ("page.tti", PAGE)]);
    let listed = check_with(&folder, "channel.ttx", "page.tti");
    assert!(listed.status.success(), "{listed:?}");

    fs::write(folder.join("channel.ttx"), "{}").expect("write a test file");
    let unlisted = check_with(&folder, "channel.ttx", "page.tti");
    assert_eq!(unlisted.status.code(), Some(i32::from(CHECK_ERRORS)), "{unlisted:?}");
    assert!(String::from_utf8_lossy(&unlisted.stdout).contains("UnknownService"), "{unlisted:?}");
}

/// A descriptor of any other name is a service's, whose members are required.
#[test]
fn any_other_file_is_a_services_descriptor() {
    const SERVICE: &str = r#"{"name":"S","initial_page":"100","page_template":"/{mpp}"}"#;
    let files = [("service.json", SERVICE), ("short.json", "{}"), ("page.tti", "PN,10000\n")];
    let folder = folder_of("check-service", &files);
    assert!(check_with(&folder, "service.json", "page.tti").status.success());
    assert!(!check_with(&folder, "short.json", "page.tti").status.success());
}

/// A row longer than the page is cut by a reader, so its author is told, on
/// the line it is on; a row that fills the page is no fault.
#[test]
fn a_row_over_the_page_width_is_an_error() {
    let text = |columns: usize| format!("PN,10000\nOL,1,{}\n", "x".repeat(columns));
    let folder = folder_of("check-rows", &[("full.tti", &text(COLUMNS)), ("over.tti", &text(COLUMNS + 1))]);
    assert!(check(&folder.join("full.tti")).status.success());
    let over = check(&folder.join("over.tti"));
    assert_eq!(over.status.code(), Some(i32::from(CHECK_ERRORS)), "{over:?}");
    assert!(
        String::from_utf8_lossy(&over.stdout).contains("over.tti:2: page 100 sub-page 0: error: RowTooLong"),
        "{over:?}"
    );
}

/// REQ-152: the descriptor is refused by its length, before it is read.
#[test]
fn a_descriptor_over_its_limit_is_refused_before_it_is_read() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("check-descriptor-limit");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let limit = neoteletext_web::consts::DEFAULT_DESCRIPTOR_LIMIT;
    let descriptor = folder.join("service.json");
    fs::File::create(&descriptor).unwrap().set_len(limit as u64 + 1).unwrap();
    let page = folder.join("100.tti");
    fs::write(&page, "PN,10000\nOL,1,HELLO\n").unwrap();
    let output = neottx(&["check", "--descriptor", descriptor.to_str().unwrap(), page.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(3));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains(&format!("larger than {limit} bytes")), "{message}");
}

/// REQ-190: a log line refused before the file's first `PN` line is reported
/// as an error on its line, as it is within a page, and fails the check.
#[test]
fn a_refused_log_line_before_the_first_page_is_an_error() {
    let folder = folder_of("check-log-before", &[("page.tti", "LG,X,text\nPN,10000\nOL,1,hello\n")]);
    let refused = check(&folder.join("page.tti"));
    assert_eq!(refused.status.code(), Some(i32::from(CHECK_ERRORS)), "{refused:?}");
    let stdout = String::from_utf8_lossy(&refused.stdout);
    assert!(stdout.contains("page.tti:1: before the first page: error: BadLogLine("), "{refused:?}");
}

/// REQ-190: a seventeenth log line before the first `PN` line is surplus,
/// and an accepted one is silent.
#[test]
fn a_surplus_log_line_before_the_first_page_is_an_error_and_an_accepted_one_is_silent() {
    let lines = "LG,I,fine\n".repeat(neoteletext_formats::log::MAX_LOG_LINES_PER_PAGE + 1);
    let accepted = "LG,I,fine\nPN,10000\nOL,1,hello\n";
    let folder =
        folder_of("check-log-surplus", &[("surplus.tti", &format!("{lines}PN,10000\n")), ("fine.tti", accepted)]);
    let surplus = check(&folder.join("surplus.tti"));
    assert_eq!(surplus.status.code(), Some(i32::from(CHECK_ERRORS)), "{surplus:?}");
    let line = neoteletext_formats::log::MAX_LOG_LINES_PER_PAGE + 1;
    let expected = format!("surplus.tti:{line}: before the first page: error: TooManyLogLines");
    assert!(String::from_utf8_lossy(&surplus.stdout).contains(&expected), "{surplus:?}");
    let fine = check(&folder.join("fine.tti"));
    assert!(fine.status.success(), "{fine:?}");
    assert!(fine.stdout.is_empty(), "{fine:?}");
}

/// REQ-91: every row too long is reported, though a page records at most
/// `PAGE_ISSUES` of its issues.
#[test]
fn every_row_too_long_is_reported_past_the_pages_issue_capacity() {
    use neoteletext_formats::page::PAGE_ISSUES;
    let rows = PAGE_ISSUES + 7;
    let long_row = "x".repeat(COLUMNS + 1);
    let long_rows = (1..=rows).map(|row| format!("OL,{row},{long_row}")).collect::<Vec<_>>().join("\n");
    let text = format!("PN,10000\n{long_rows}\n");
    let folder = folder_of("check-many-rows", &[("rows.tti", &text)]);
    let output = check(&folder.join("rows.tti"));
    assert_eq!(output.status.code(), Some(i32::from(CHECK_ERRORS)), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let reported: Vec<usize> = (1..=rows)
        .filter(|row| stdout.contains(&format!("rows.tti:{}: page 100 sub-page 0: error: RowTooLong", row + 1)))
        .collect();
    assert_eq!(reported, (1..=rows).collect::<Vec<_>>(), "{stdout}");
}

/// neoteletext-common's DEC-7287 item 10: a `JS` line whose name is not a
/// script name, and a second `JS` line of a page, are each reported as an
/// error on its line and fail the check; a page with one good line passes.
#[test]
fn a_bad_script_line_is_an_error() {
    let folder = folder_of(
        "check-script-line",
        &[
            ("good.tti", "PN,10000\nJS,boat.js\nOL,1,hello\n"),
            ("outside.tti", "PN,10000\nJS,../boat.js\nOL,1,hello\n"),
            ("twice.tti", "PN,10000\nJS,boat.js\nJS,other.js\nOL,1,hello\n"),
        ],
    );
    let good = check(&folder.join("good.tti"));
    assert_eq!(good.status.code(), Some(0), "{good:?}");
    let outside = check(&folder.join("outside.tti"));
    assert_eq!(outside.status.code(), Some(i32::from(CHECK_ERRORS)), "{outside:?}");
    assert!(
        String::from_utf8_lossy(&outside.stdout).contains("outside.tti:2: page 100 sub-page 0: error: BadScriptName"),
        "{outside:?}"
    );
    let twice = check(&folder.join("twice.tti"));
    assert_eq!(twice.status.code(), Some(i32::from(CHECK_ERRORS)), "{twice:?}");
    assert!(
        String::from_utf8_lossy(&twice.stdout).contains("twice.tti:3: page 100 sub-page 0: error: SecondScriptLine"),
        "{twice:?}"
    );
}

/// TODO-7436: a `JS` line on a sub-page with sub-code 3F7F, which names no
/// particular sub-page and which a `SCRIPT_REF` record cannot name, is an
/// error on its line.
#[test]
fn a_script_line_on_sub_code_3f7f_is_an_error() {
    let folder = folder_of("check-script-any", &[("any.tti", "PN,10000\nSC,3F7F\nJS,any.js\nOL,1,ANY\n")]);
    let any = check(&folder.join("any.tti"));
    assert_eq!(any.status.code(), Some(i32::from(CHECK_ERRORS)), "{any:?}");
    assert!(
        String::from_utf8_lossy(&any.stdout).contains("any.tti:3: page 100 sub-page 0: error: ScriptWithoutSubPage"),
        "{any:?}"
    );
}
