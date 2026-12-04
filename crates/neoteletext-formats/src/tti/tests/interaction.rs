//! The interaction and author lines: `TF` and `IM` (withdrawn),
//! `CU` (REQ-INT-006) and `LG` (REQ-INP-026).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good and indexing into data it built to a known size"
)]

use super::*;

const FONT_SHA: &str = "5ee6246b7f9bd197f47ce0741ea799a55ac08af775869a08c085803e02a3f14d";

/// Decision E.111: a page no longer names its font. A `TF` line, well
/// formed or not, is reported as a withdrawn command and nothing of it is
/// kept; the page is read as if it were absent.
#[test]
fn a_font_line_is_a_withdrawn_command() {
    for line in [std::format!("TF,fonts/teletext.bdf,{FONT_SHA}"), "TF,a.bdf,123".into(), "TF".into()] {
        let text = std::format!("PN,10000\n{line}\nOL,1,STILL SHOWN\n");
        let (pages, diagnostics) = read(text.as_bytes());
        assert!(pages[0].issues.as_slice().iter().any(|issue| issue.kind == IssueKind::WithdrawnCommand), "{line}");
        assert_eq!(diagnostics.len(), 1, "{line}: {diagnostics:?}");
        let (without, _) = read(b"PN,10000\nOL,1,STILL SHOWN\n");
        assert_eq!(pages[0].rows, without[0].rows, "{line}");
    }
}

/// Decision E.125: the input modes are withdrawn; an `IM` line is reported
/// as a withdrawn command and changes nothing of the page.
#[test]
fn a_modes_line_is_withdrawn() {
    for line in ["IM,72", "IM,x", "IM"] {
        let text = std::format!("PN,30000\n{line}\nOL,1,STILL SHOWN\n");
        let (pages, _) = read(text.as_bytes());
        assert!(pages[0].has_issue(IssueKind::WithdrawnCommand), "{line}");
        let (without, _) = read(b"PN,30000\nOL,1,STILL SHOWN\n");
        assert_eq!(pages[0].rows, without[0].rows, "{line}");
    }
}

/// REQ-INT-006: `CU,row,column,width,flags[,acked]` is the page's cursor
/// record; the last line is kept, the writer writes it back, and a line
/// that cannot be read is reported and dropped.
#[test]
fn a_cursor_line_is_read_kept_and_written_back() {
    let (pages, _) = read(b"PN,10000\nOL,5,Name: \nCU,1,0,0,0\nCU,5,6,20,1,42\nPN,10100\nCU,255,0,0,0\n");
    let cursor = pages[0].cursor.unwrap();
    assert_eq!((cursor.row, cursor.column, cursor.flags, cursor.acked), (5, 6, 1, 42));
    assert_eq!(pages[1].cursor.map(|cursor| (cursor.row, cursor.acked)), Some((255, 0)), "acked defaults to 0");
    #[cfg(feature = "std")]
    {
        let mut written = Vec::new();
        crate::write::write_tti(&[&pages[0]], &mut written).unwrap();
        let (again, _) = read(&written);
        assert_eq!(
            again[0].cursor.map(|cursor| (cursor.row, cursor.column, cursor.flags, cursor.acked)),
            Some((5, 6, 1, 42))
        );
        assert!(
            std::string::String::from_utf8_lossy(&written).contains("CU,5,6,0,1,42"),
            "the width written 0 (decision E.134)"
        );
    }
    for line in [b"CU,5,6\n".as_slice(), b"CU,256,0,0,0\n", b"CU,5,6,20,1,70000\n", b"CU,a,0,0,0\n"] {
        let text = [b"PN,10000\n".as_slice(), line].concat();
        let (pages, _) = read(&text);
        assert!(pages[0].cursor.is_none() && pages[0].has_issue(IssueKind::BadCursorLine), "{line:?}");
    }
}

/// The log lines a TTI file gives, in order: level, text, page, line.
fn log_lines(text: &[u8]) -> Vec<(crate::log::LogLevel, std::string::String, Option<u16>, u32)> {
    // REQ-INP-001: the same in any pieces.
    let _ = same_in_any_chunks(TtiReader::new, text);
    let mut lines = Vec::new();
    let mut reader = TtiReader::new();
    let mut take = |item: Item<'_>| {
        if let Item::Log { line, page, line_number } = item {
            lines.push((line.level, line.text.into(), page.map(PageAddress::mpp), line_number));
        }
    };
    reader.feed(text, &mut take);
    reader.finish(&mut take);
    lines
}

/// REQ-INP-026: `LG` lines reach the port as they are read, before any
/// page or within one, and are no part of the page.
#[test]
fn log_lines_are_passed_on_for_the_author() {
    use crate::log::LogLevel::{Error, Information, Warning};
    let file =
        "LG,I,the file starts\r\nPN,10000\r\nOL,1,TEXT\r\nLG,W,feed late: 3 s\r\nPN,20000\r\nLG,E,no data — météo\r\n";
    assert_eq!(
        log_lines(file.as_bytes()),
        [
            (Information, "the file starts".into(), None, 1),
            (Warning, "feed late: 3 s".into(), Some(0x100), 4),
            (Error, "no data — météo".into(), Some(0x200), 6),
        ]
    );
    let (pages, diagnostics) = read(file.as_bytes());
    assert_eq!(pages.len(), 2);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(pages[0].row(1).map(|row| row[..4].to_vec()), Some(b"TEXT".to_vec()), "the page is unchanged");
}

/// REQ-INP-026: a refused line gives no log line and a diagnostic; at most
/// `MAX_LOG_LINES_PER_PAGE` from each `PN`.
#[test]
fn refused_and_surplus_log_lines_are_diagnosed() {
    use crate::log::{LogRefused, MAX_LOG_LINES_PER_PAGE};
    let (_, diagnostics) = read(b"PN,10000\r\nLG,X,level\r\nLG,W,bell\x07\r\nLG,W,\r\n");
    let kinds: Vec<_> = diagnostics.iter().map(|diagnostic| diagnostic.kind).collect();
    assert_eq!(
        kinds,
        [
            DiagnosticKind::Page(IssueKind::BadLogLine(LogRefused::Level)),
            DiagnosticKind::Page(IssueKind::BadLogLine(LogRefused::Character)),
            DiagnosticKind::Page(IssueKind::BadLogLine(LogRefused::Empty)),
        ]
    );
    let mut file = b"PN,10000\r\n".to_vec();
    for _ in 0..=MAX_LOG_LINES_PER_PAGE {
        file.extend_from_slice(b"LG,I,again\r\n");
    }
    file.extend_from_slice(b"PN,20000\r\nLG,I,next page\r\n");
    let lines = log_lines(&file);
    assert_eq!(lines.len(), MAX_LOG_LINES_PER_PAGE + 1, "the surplus line is dropped, the next page's kept");
    assert_eq!(lines.last().map(|line| line.1.as_str()), Some("next page"));
    let (_, diagnostics) = read(&file);
    assert_eq!(
        diagnostics.iter().map(|diagnostic| diagnostic.kind).collect::<Vec<_>>(),
        [DiagnosticKind::Page(IssueKind::TooManyLogLines)]
    );
}

/// REQ-INP-026: the writer writes what the reader takes, and refuses what
/// it would refuse.
// The writer is in `write`, which needs the standard library.
#[cfg(feature = "std")]
#[test]
fn the_writer_writes_log_lines_the_reader_takes() {
    use crate::log::LogLevel;
    let mut out = Vec::new();
    crate::write::write_log_line(LogLevel::Warning, "page 200: no feed", &mut out).unwrap();
    assert_eq!(out, b"LG,W,page 200: no feed\n");
    assert_eq!(log_lines(&out), [(LogLevel::Warning, "page 200: no feed".into(), None, 1)]);
    assert!(crate::write::write_log_line(LogLevel::Error, "two\nlines", &mut out).is_err());
}

fn script_of(page: &PageFile) -> Option<&str> {
    page.script.as_ref().map(neoteletext_core::types::ScriptName::as_str)
}

/// DEC-7255, DEC-7287 item 10: a `JS` line between a `PN` line and the next
/// names the script of that sub-page, and of no other.
#[test]
fn a_script_line_names_its_sub_pages_script() {
    let (pages, diagnostics) =
        read(b"PN,10001\nJS,boat.js\nOL,1,ONE\nPN,10002\nOL,1,TWO\nPN,10003\nSC,0003\nJS,tides-2.js\nOL,1,THREE\n");
    assert_eq!(diagnostics, []);
    assert_eq!(pages.iter().map(script_of).collect::<Vec<_>>(), [Some("boat.js"), None, Some("tides-2.js")]);
    // A page of a script alone, with no row, is still a page.
    let (pages, diagnostics) = read(b"PN,20000\nJS,game.js\n");
    assert_eq!(diagnostics, []);
    assert_eq!(pages.iter().map(script_of).collect::<Vec<_>>(), [Some("game.js")]);
    // A carriage return before the line feed is line ending, as on every line.
    let (pages, diagnostics) = read(b"PN,20000\r\nJS,game.js\r\nOL,1,X\r\n");
    assert_eq!(diagnostics, []);
    assert_eq!(script_of(&pages[0]), Some("game.js"));
}

/// A file with no `JS` line reads exactly as it did before the line existed.
#[test]
fn a_page_without_a_script_line_has_no_script() {
    let (pages, diagnostics) = read(b"PN,10000\nOL,1,PLAIN\n");
    assert_eq!(diagnostics, []);
    assert_eq!(pages[0].script, None);
    assert_eq!(pages[0].issues.as_slice(), []);
}

/// DEC-7287 item 10: a name that is not a script name is reported and the
/// line ignored; the page is read as if the line were absent.
#[test]
fn a_script_line_with_a_bad_name_is_reported_and_ignored() {
    let long = std::format!("JS,{}.js", "a".repeat(neoteletext_core::consts::MAX_SCRIPT_STEM + 1));
    for line in [
        "JS",
        "JS,",
        "JS,.js",
        "JS,boat",
        "JS,boat.JS",
        "JS, boat.js",
        "JS,boat.js ",
        "JS,../boat.js",
        "JS,sub/boat.js",
        "JS,/boat.js",
        "JS,https://example.org/boat.js",
        "JS,boat.js?v=2",
        "JS,boat.js#x",
        "JS,boat%2Fx.js",
        "JS,a;b.js",
        "JS,a.js,b.js",
        long.as_str(),
    ] {
        let text = std::format!("PN,10000\n{line}\nOL,1,STILL SHOWN\n");
        let (pages, diagnostics) = read(text.as_bytes());
        assert_eq!(pages[0].script, None, "{line}");
        assert_eq!(
            diagnostics.iter().map(|d| d.kind).collect::<Vec<_>>(),
            [DiagnosticKind::Page(IssueKind::BadScriptName)],
            "{line}"
        );
        assert_eq!(diagnostics[0].line, Some(2), "{line}");
        assert!(pages[0].has_issue(IssueKind::BadScriptName), "{line}");
        let (without, _) = read(b"PN,10000\nOL,1,STILL SHOWN\n");
        assert_eq!(pages[0].rows, without[0].rows, "{line}");
    }
}

/// DEC-7287 item 10: at most one `JS` line for each `PN`. Only the first
/// counts, whether or not its name was good; a later one is reported and
/// ignored. The next `PN` starts the count again.
#[test]
fn a_second_script_line_is_reported_and_ignored() {
    let (pages, diagnostics) = read(b"PN,10001\nJS,first.js\nJS,second.js\nOL,1,X\nPN,10002\nJS,third.js\n");
    assert_eq!(pages.iter().map(script_of).collect::<Vec<_>>(), [Some("first.js"), Some("third.js")]);
    assert_eq!(
        diagnostics.iter().map(|d| (d.line, d.kind)).collect::<Vec<_>>(),
        [(Some(3), DiagnosticKind::Page(IssueKind::SecondScriptLine))]
    );
    assert!(pages[0].has_issue(IssueKind::SecondScriptLine));
    assert!(!pages[1].has_issue(IssueKind::SecondScriptLine));
    // A bad first line is not mended by a good second one.
    let (pages, diagnostics) = read(b"PN,10001\nJS,../x.js\nJS,good.js\n");
    assert_eq!(pages[0].script, None);
    assert_eq!(
        diagnostics.iter().map(|d| d.kind).collect::<Vec<_>>(),
        [DiagnosticKind::Page(IssueKind::BadScriptName), DiagnosticKind::Page(IssueKind::SecondScriptLine)]
    );
}

/// A reader that is used again for another file starts its count again.
#[test]
fn a_reader_used_again_forgets_the_last_files_script_line() {
    let mut reader = TtiReader::new();
    let mut scripts = Vec::new();
    for _ in 0..2 {
        let mut out = |item: Item<'_>| {
            if let Item::Page(page) = item {
                scripts.push(page.script.map(|name| std::string::String::from(name.as_str())));
            }
        };
        // No `PN`: the script line belongs to the page at the default address.
        reader.feed(b"JS,a.js\nOL,1,X\n", &mut out);
        reader.finish(&mut out);
    }
    assert_eq!(scripts, [Some("a.js".into()), Some("a.js".into())]);
}

/// Independent review of work package C1 (TODO-7290): a page of many `JS`
/// lines keeps the first and records the rest within the page's bound on
/// issues; nothing panics and the page is still read.
#[test]
fn many_script_lines_keep_the_first_and_stay_bounded() {
    let mut text = std::string::String::from("PN,10000\nJS,first.js\n");
    for index in 0..2000_u32 {
        text.push_str("JS,n");
        text.push_str(&std::string::ToString::to_string(&index));
        text.push_str(".js\n");
    }
    text.push_str("OL,1,STILL SHOWN\n");
    let (pages, diagnostics) = read(text.as_bytes());
    assert_eq!(pages.len(), 1);
    assert_eq!(script_of(&pages[0]), Some("first.js"));
    assert!(pages[0].issues.len() <= crate::page::PAGE_ISSUES);
    assert!(pages[0].issues.as_slice().iter().all(|issue| issue.kind == IssueKind::SecondScriptLine));
    let second = diagnostics.iter().filter(|d| d.kind == DiagnosticKind::Page(IssueKind::SecondScriptLine)).count();
    assert_eq!(second, 2000, "every later line is reported");
    let (without, _) = read(b"PN,10000\nOL,1,STILL SHOWN\n");
    assert_eq!(pages[0].rows, without[0].rows);
}

/// A `JS` line is a page line: one before the first `PN` belongs to the
/// page at the default address, and is not carried to the page the `PN`
/// line begins. Its code is read in either case, as every TTI code is
/// (`OL` and `ol` alike); its name is not: the name keeps its case.
#[test]
fn a_script_line_belongs_to_its_own_page_only() {
    let (pages, _) = read(b"JS,early.js\nOL,1,DEFAULT\nPN,20000\nOL,1,LATER\n");
    assert_eq!(pages.iter().map(script_of).collect::<Vec<_>>(), [Some("early.js"), None]);
    let (pages, _) = read(b"JS,early.js\nPN,20000\nOL,1,LATER\n");
    assert_eq!(
        pages.iter().map(|page| (page.address.mpp(), script_of(page))).collect::<Vec<_>>()[1..],
        [(0x200, None)]
    );
    assert_eq!(script_of(&pages[0]), Some("early.js"), "a page of the script line alone, at the default address");
    for (line, script) in [("js,boat.js", "boat.js"), ("Js,Boat.js", "Boat.js"), ("jS,BOAT.js", "BOAT.js")] {
        let text = std::format!("PN,10000\n{line}\nOL,1,X\n");
        let (pages, diagnostics) = read(text.as_bytes());
        assert_eq!(script_of(&pages[0]), Some(script), "{line}");
        assert_eq!(diagnostics, [], "{line}");
    }
}

/// TODO-7436, DEC-7287 item 10: a script is named for a sub-page, and a
/// `SCRIPT_REF` record names one by a sub-code of 0000 to 3F7E. Sub-code
/// 3F7F names no particular sub-page, so a `JS` line on a page with that
/// sub-code names no script, wherever the `SC` line stands: it is reported
/// on the `JS` line and the page is read as if the line were absent.
#[test]
fn a_script_line_on_sub_code_3f7f_is_reported_and_ignored() {
    for (text, line) in [
        ("PN,10000\nSC,3F7F\nJS,any.js\nOL,1,ANY\n", 3),
        ("PN,10000\nJS,any.js\nSC,3F7F\nOL,1,ANY\n", 2),
        ("PN,10000\nJS,any.js\nOL,1,ANY\nSC,3F7F\nPN,10001\nOL,1,NEXT\n", 2),
    ] {
        let (pages, diagnostics) = read(text.as_bytes());
        assert_eq!(pages[0].script, None, "{text}");
        assert_eq!(pages[0].subcode.value(), 0x3F7F, "{text}");
        assert!(pages[0].has_issue(IssueKind::ScriptWithoutSubPage), "{text}");
        assert_eq!(
            pages[0].issues.as_slice().iter().map(|issue| (issue.kind, issue.line)).collect::<Vec<_>>(),
            [(IssueKind::ScriptWithoutSubPage, line)],
            "{text}"
        );
        assert_eq!(
            diagnostics.iter().map(|d| d.kind).collect::<Vec<_>>(),
            [DiagnosticKind::Page(IssueKind::ScriptWithoutSubPage)],
            "{text}"
        );
        let (without, _) = read(b"PN,10000\nSC,3F7F\nOL,1,ANY\n");
        assert_eq!(pages[0].rows, without[0].rows, "{text}");
    }
    // The last sub-code that names a sub-page keeps its script.
    let (pages, diagnostics) = read(b"PN,10000\nSC,3F7E\nJS,last.js\nOL,1,LAST\n");
    assert_eq!(diagnostics, []);
    assert_eq!(script_of(&pages[0]), Some("last.js"));
}
