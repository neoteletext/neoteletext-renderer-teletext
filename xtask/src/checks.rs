//! Source checks that enforce the architecture and the project rules.

mod constants;
mod deps;
mod io;
mod layers;
mod paths;

use std::fs;
use std::path::{Path, PathBuf};

pub use constants::constants;
pub use deps::dependencies;
pub use io::io;
pub use layers::layers;

/// Every file under `dir` whose extension is one of `extensions`, in the
/// order the directories list them; the source checks share it.
pub(crate) fn source_files(dir: &Path, extensions: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            source_files(&path, extensions, out);
        } else if path.extension().is_some_and(|ext| extensions.iter().any(|wanted| ext == *wanted)) {
            out.push(path);
        }
    }
}

/// The prefix of every crate of the workspace.
const WORKSPACE_PREFIX: &str = "neoteletext-";

/// The application crates of layer L9: `std`, free to use outside crates,
/// and with `neoteletext-ffi` the only crates that may touch the operating
/// system (REQ-SEC-016). Each may use only the workspace crates listed for
/// it, which keeps the shared application layer below the programs.
const APPLICATION_CRATES: &[(&str, &[&str])] = &[
    // The clients' sockets, threads and TLS, which neoteletext-web as a
    // library may not hold (DEC-1905).
    ("neoteletext-transport", &["neoteletext-web", "neoteletext-http3", "neoteletext-local-access"]),
    // A phone as a keyboard through qrkeyboard's relay (decision E.93):
    // sockets, TLS and cryptography, for desktop programs only.
    ("neoteletext-qrkeyboard", &["neoteletext-web", "neoteletext-transport"]),
    // The program `neottx-picture` (DEC-2325 item 2): the converter alone.
    ("neoteletext-picture-cli", &["neoteletext-picture"]),
    // The program `neottx-audio`: the audio devices on the command line.
    ("neoteletext-audio-cli", &["neoteletext-audio-devices"]),
    (
        "neoteletext-app",
        &[
            "neoteletext-core",
            "neoteletext-formats",
            "neoteletext-slicer",
            "neoteletext-web",
            "neoteletext-image",
            "neoteletext-transport",
            // DEC-2445: a one-shot command selects its page on a live
            // channel.
            "neoteletext-input",
            // The --allow-local list (REQ-7487).
            "neoteletext-local-access",
        ],
    ),
    (
        "neoteletext-cli",
        &[
            "neoteletext-app",
            "neoteletext-audio",
            "neoteletext-input",
            "neoteletext-qrkeyboard",
            // The connector `neottx keyboard` connects through (REQ-7488).
            "neoteletext-transport",
            "neoteletext-core",
            "neoteletext-formats",
            "neoteletext-slicer",
            "neoteletext-web",
            "neoteletext-image",
            // `neottx rules-run` evaluates a page rule table, and an
            // ANIMATE record's operations are read by the rules crate
            // (animation.md ANIM-6, ANIM-18).
            "neoteletext-rules",
            // The JSON `rules` message names a synthesizer's field by the
            // family's PARAMETERS table (page-rules.md RULE-29, RULE-35).
            "neoteletext-audio-instruments",
            // The --allow-local list read from the command line (REQ-7487).
            "neoteletext-local-access",
        ],
    ),
];

/// Library crates that must not touch the operating system (REQ-SEC-016).
const LIBRARY_CRATES: &[&str] = &[
    "neoteletext-core",
    "neoteletext-formats",
    "neoteletext-slicer",
    "neoteletext-web",
    "neoteletext-image",
    "neoteletext-audio",
    "neoteletext-audio-mix",
    // The audio devices and the profile's instruments over them (REQ-6412).
    "neoteletext-audio-devices",
    "neoteletext-audio-instruments",
    "neoteletext-opus",
    "neoteletext-input",
    // The page rule table (page-rules.md RULE-56).
    "neoteletext-rules",
    // The picture converter (DEC-2325 item 1, REQ-2327).
    "neoteletext-picture",
    // HTTP/3 without input or output (REQ-6986).
    "neoteletext-http3",
    // The one local access rule (REQ-7487).
    "neoteletext-local-access",
];

fn report(violations: &[String]) -> Result<(), String> {
    if violations.is_empty() {
        println!("ok");
        Ok(())
    } else {
        for violation in violations {
            eprintln!("{violation}");
        }
        Err(format!("{} violation(s)", violations.len()))
    }
}
