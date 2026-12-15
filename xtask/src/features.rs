//! The fixed list of feature builds the gate lints and tests (decision
//! E.61, rule 6): `cargo xtask features`.
//!
//! The workspace run with all features covers every crate's default build
//! but the core's, whose default is not every feature (decision E.105) and
//! is a build here. This list adds each crate with no optional area and
//! with each area alone, because a `cfg` mistake shows only in the builds that leave
//! something out. It is a fixed list rather than every combination: the
//! features are additive, so each area alone and none at all cover the
//! seams.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// One build: the package and its features ("" for none).
struct Build {
    package: &'static str,
    features: &'static str,
}

/// The builds, crate by crate, with no default features.
const BUILDS: &[Build] = &[
    Build { package: "neoteletext-core", features: "" },
    Build { package: "neoteletext-core", features: "level15" },
    Build { package: "neoteletext-core", features: "level25" },
    // Levels 2.5 and 3.5 with every capability compiled out, and the
    // modern-classic profile (decision E.71, REQ-GEN-020).
    Build { package: "neoteletext-core", features: "level15,level25" },
    Build { package: "neoteletext-core", features: "modern-classic" },
    // The default build, and the Colour Map of Level 2.5 without that of
    // Level 3.5 (decision E.105).
    Build { package: "neoteletext-core", features: "default" },
    Build { package: "neoteletext-core", features: "level15,level25,level25-32colors" },
    Build { package: "neoteletext-core", features: "classic" },
    Build { package: "neoteletext-core", features: "render" },
    // The glyph line cache of REQ-392 (TODO-2068), not default.
    Build { package: "neoteletext-core", features: "glyph-cache" },
    Build { package: "neoteletext-core", features: "extended-sets" },
    Build { package: "neoteletext-core", features: "viewer" },
    // Error and Display on the core's types, which needs core::fmt
    // (REQ-GEN-016 keeps it out of small builds).
    Build { package: "neoteletext-core", features: "error-trait" },
    Build { package: "neoteletext-formats", features: "" },
    Build { package: "neoteletext-formats", features: "transport" },
    Build { package: "neoteletext-formats", features: "sliced" },
    Build { package: "neoteletext-formats", features: "pages" },
    Build { package: "neoteletext-formats", features: "tti" },
    Build { package: "neoteletext-formats", features: "ep1,edittf,dump" },
    Build { package: "neoteletext-formats", features: "check" },
    Build { package: "neoteletext-formats", features: "bdf" },
    Build { package: "neoteletext-formats", features: "alloc" },
    Build { package: "neoteletext-formats", features: "std" },
    Build { package: "neoteletext-formats", features: "std,tti" },
    Build { package: "neoteletext-formats", features: "write-text" },
    Build { package: "neoteletext-formats", features: "write-text,std,tti" },
    // The picture text encoder (renderer parity PAR-3, REQ-6762), which
    // links the picture renderers.
    Build { package: "neoteletext-formats", features: "picture-text" },
    Build { package: "neoteletext-formats", features: "error-trait" },
    Build { package: "neoteletext-web", features: "" },
    Build { package: "neoteletext-web", features: "push" },
    Build { package: "neoteletext-web", features: "error-trait" },
    Build { package: "neoteletext-web", features: "alloc" },
    Build { package: "neoteletext-web", features: "std" },
    // The software data slicer and the image helpers, with no optional
    // area and each alone (TODO-1142).
    Build { package: "neoteletext-slicer", features: "" },
    Build { package: "neoteletext-slicer", features: "error-trait" },
    Build { package: "neoteletext-image", features: "" },
    Build { package: "neoteletext-image", features: "error-trait" },
    Build { package: "neoteletext-image", features: "alloc" },
    Build { package: "neoteletext-image", features: "std" },
    Build { package: "neoteletext-audio", features: "" },
    Build { package: "neoteletext-audio", features: "idl" },
    Build { package: "neoteletext-audio", features: "ima" },
    Build { package: "neoteletext-audio", features: "opus" },
    Build { package: "neoteletext-audio", features: "pcm16" },
    Build { package: "neoteletext-audio", features: "encode" },
    Build { package: "neoteletext-audio", features: "error-trait" },
    // The MIDI layer alone, and the server's build: the encoder with every
    // family's interface and no synthesis (SRV-87, SRV-88). Without either
    // the crate takes nothing of the instruments crate (DEC-2355).
    Build { package: "neoteletext-audio", features: "midi" },
    Build { package: "neoteletext-audio", features: "encode,neoteletext-audio-instruments/interface" },
    // The desktop build (Windows, macOS, Linux): PCM16 and IMA ADPCM
    // compiled out, Opus alone (decision E.131).
    Build { package: "neoteletext-audio", features: "idl,opus" },
    // The instruments, each alone and both with the desktop build
    // (REQ-6411, REQ-6412).
    Build { package: "neoteletext-audio", features: "synth6581" },
    Build { package: "neoteletext-audio", features: "synth7" },
    Build { package: "neoteletext-audio", features: "idl,opus,synth6581,synth7" },
    // The analogue synthesizers (DEC-6429 foundations item 4): what they
    // share with no synthesizer, each alone, and all with the desktop
    // build's instruments.
    Build { package: "neoteletext-audio", features: "analog" },
    Build { package: "neoteletext-audio", features: "synth106" },
    Build { package: "neoteletext-audio", features: "synthd" },
    Build { package: "neoteletext-audio", features: "synth53" },
    Build { package: "neoteletext-audio", features: "synth8" },
    Build { package: "neoteletext-audio", features: "synth80" },
    Build { package: "neoteletext-audio", features: "synth303" },
    Build { package: "neoteletext-audio", features: "synth808" },
    Build {
        package: "neoteletext-audio",
        features: "idl,opus,synth6581,synth7,synth106,synthd,synth53,synth8,synth80,synth303,synth808",
    },
    // The effects' codecs (DEC-7769), each alone and all four with the
    // desktop build's instruments.
    Build { package: "neoteletext-audio", features: "tapeecho" },
    Build { package: "neoteletext-audio", features: "hallreverb" },
    Build { package: "neoteletext-audio", features: "bandvocoder" },
    Build { package: "neoteletext-audio", features: "graphicequaliser" },
    Build {
        package: "neoteletext-audio",
        features: "idl,opus,synth6581,synth7,synth106,synthd,synth53,synth8,synth80,synth303,synth808,tapeecho,hallreverb,bandvocoder,graphicequaliser",
    },
    // What a page's rules read of a sound played from blocks (page-rules.md
    // RULE-30): alone it holds nothing, since no family is built; with one
    // family; with one effect, whose settings a rule reads (appendix A.11);
    // and the browser's build, every family and effect watched.
    Build { package: "neoteletext-audio", features: "watch" },
    Build { package: "neoteletext-audio", features: "synth7,watch" },
    Build { package: "neoteletext-audio", features: "tapeecho,watch" },
    Build {
        package: "neoteletext-audio",
        features: "idl,opus,synth6581,synth7,synth106,synthd,synth53,synth8,synth80,synth303,synth808,tapeecho,hallreverb,bandvocoder,graphicequaliser,watch",
    },
    Build { package: "neoteletext-audio-instruments", features: "" },
    Build { package: "neoteletext-audio-instruments", features: "synth6581" },
    Build { package: "neoteletext-audio-instruments", features: "synth7" },
    // The analogue building blocks (DEC-6429).
    Build { package: "neoteletext-audio-instruments", features: "analog" },
    // Every family's interface without its sound, for the server
    // (server.md, SRV-88).
    Build { package: "neoteletext-audio-instruments", features: "interface" },
    // synth106 and synth60 (TODO-6431).
    Build { package: "neoteletext-audio-instruments", features: "synth106" },
    // synthd (TODO-6432).
    Build { package: "neoteletext-audio-instruments", features: "synthd" },
    // synth53 (TODO-6433).
    Build { package: "neoteletext-audio-instruments", features: "synth53" },
    // synth8 (TODO-6435).
    Build { package: "neoteletext-audio-instruments", features: "synth8" },
    // synth80 (TODO-6434).
    Build { package: "neoteletext-audio-instruments", features: "synth80" },
    // synth303 (TODO-7019).
    Build { package: "neoteletext-audio-instruments", features: "synth303" },
    // The effect path (DEC-7769): the framework alone, and each effect's
    // feature, which names it.
    Build { package: "neoteletext-audio-instruments", features: "effects" },
    // The effects' readable settings with the framework, as the watched
    // state builds them beside the kernels (page-rules.md appendix A.11 to
    // A.14); the interface row above builds them without it.
    Build { package: "neoteletext-audio-instruments", features: "effects,interface" },
    Build { package: "neoteletext-audio-instruments", features: "tapeecho" },
    Build { package: "neoteletext-audio-instruments", features: "spring" },
    Build { package: "neoteletext-audio-instruments", features: "hallreverb" },
    Build { package: "neoteletext-audio-instruments", features: "bandvocoder" },
    Build { package: "neoteletext-audio-instruments", features: "graphicequaliser" },
    // synth808 (TODO-7019).
    Build { package: "neoteletext-audio-instruments", features: "synth808" },
    Build { package: "neoteletext-opus", features: "" },
    Build { package: "neoteletext-opus", features: "error-trait" },
    Build { package: "neoteletext-audio-mix", features: "" },
    Build { package: "neoteletext-input", features: "" },
    Build { package: "neoteletext-input", features: "error-trait" },
    // The page rule table (page-rules.md RULE-56).
    Build { package: "neoteletext-rules", features: "" },
    Build { package: "neoteletext-rules", features: "error-trait" },
    Build { package: "neoteletext-http3", features: "" },
    Build { package: "neoteletext-transport", features: "" },
    Build { package: "neoteletext-qrkeyboard", features: "" },
    // The picture converter and its program (DEC-2325): the converter with
    // no decoder, as the server links it (renderer parity PAR-11), with its
    // decoders, and with ReGIS and NAPLPS (PAR-9); each alone, so the core's
    // features they name are checked to be enough (REQ-1642 rule 5).
    Build { package: "neoteletext-picture", features: "" },
    Build { package: "neoteletext-picture", features: "decode" },
    Build { package: "neoteletext-picture", features: "picture-languages" },
    Build { package: "neoteletext-picture-cli", features: "" },
    Build { package: "neoteletext-app", features: "" },
    Build { package: "neoteletext-app", features: "live" },
    Build { package: "neoteletext-app", features: "slice" },
    Build { package: "neoteletext-app", features: "write-text" },
    Build { package: "neoteletext-cli", features: "" },
    Build { package: "neoteletext-cli", features: "view" },
    Build { package: "neoteletext-cli", features: "live" },
    Build { package: "neoteletext-cli", features: "slice" },
    Build { package: "neoteletext-cli", features: "sound" },
    Build { package: "neoteletext-cli", features: "keyboard" },
    Build { package: "neoteletext-cli", features: "write-text" },
    // The capabilities of Levels 2.5 and 3.5 that no build has by default
    // (decision E.105).
    Build { package: "neoteletext-cli", features: "objects" },
    Build { package: "neoteletext-cli", features: "additional-flash-functions" },
];

/// How many builds run at once, each with its own target directory: one.
/// Run one after another on 20 processors, the 76 builds of 16 November
/// 2026 took 9m09s and kept the machine 18% busy, so four ran at once;
/// but each directory grew past ten gigabytes once the builds reached 111,
/// and on 13 December 2026 the four reached 46 GB and filled the
/// development machine's disk beside the browser's build, failing both.
/// The step runs while the Linux host's steps run alongside, which take
/// far longer, so one directory costs the full gate no time.
const PARALLEL_BUILDS: usize = 1;

/// `cargo xtask features`: lints and tests each build of [`BUILDS`],
/// [`PARALLEL_BUILDS`] at a time. Each build's output is printed whole when
/// it ends, so builds running together do not interleave.
pub fn run(root: &Path) -> Result<(), String> {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let print = Mutex::new(());
    thread::scope(|scope| {
        for worker in 0..PARALLEL_BUILDS {
            let (next, failures, print) = (&next, &failures, &print);
            scope.spawn(move || {
                let target_dir = root.join("target").join("features").join(worker.to_string());
                while let Some(build) = BUILDS.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let label = format!("{} [{}]", build.package, build.features);
                    let base = ["--quiet", "-p", build.package, "--no-default-features", "--features", build.features];
                    let mut output = Vec::new();
                    let lint = cargo(
                        root,
                        &target_dir,
                        &[&["clippy", "--all-targets"][..], &base, &["--", "-D", "warnings"]].concat(),
                        &mut output,
                    );
                    let test = lint && cargo(root, &target_dir, &[&["test"][..], &base].concat(), &mut output);
                    let _printing = print.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    if !test {
                        print!("{}", String::from_utf8_lossy(&output));
                        failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(label.clone());
                    }
                    println!("{label:<40} {}", if test { "ok" } else { "FAILED" });
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    // In the list's order, whichever worker found them.
    failures.sort_by_key(|label| {
        BUILDS.iter().position(|build| format!("{} [{}]", build.package, build.features) == *label)
    });
    if failures.is_empty() { Ok(()) } else { Err(format!("failed: {}", failures.join(", "))) }
}

/// Runs cargo with `args` in `target_dir`, adding its output to `output`;
/// true on success.
fn cargo(root: &Path, target_dir: &Path, args: &[&str], output: &mut Vec<u8>) -> bool {
    match Command::new("cargo").current_dir(root).env("CARGO_TARGET_DIR", target_dir).args(args).output() {
        Ok(result) => {
            output.extend_from_slice(&result.stdout);
            output.extend_from_slice(&result.stderr);
            result.status.success()
        }
        Err(error) => {
            output.extend_from_slice(format!("cargo did not start: {error}\n").as_bytes());
            false
        }
    }
}
