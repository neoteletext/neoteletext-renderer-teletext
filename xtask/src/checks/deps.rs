//! REQ-GEN-017: the permitted dependencies of each library crate, and the
//! workspace crates each application crate may use.

use super::{APPLICATION_CRATES, WORKSPACE_PREFIX, report};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// The permitted dependencies of each library crate (REQ-GEN-017,
/// decision E.38). `std`-only crates are not listed.
const PERMITTED: &[(&str, &[&str])] = &[
    ("neoteletext-core", &[]),
    // The page writer's right-to-left reordering (UAX #9), behind
    // `write-text`: decision E.82 (rdm DEC-606) approved it for the writer,
    // which moved here so the server can encode text (REQ-2214, DEC-2199).
    // And the project's own picture renderers, behind `picture-text`
    // (renderer parity PAR-3 to PAR-6, DEC-6760 item 17, under the owner's
    // DEC-6579), for the picture text encoder: no microcontroller build
    // turns that feature on (the target table builds the crate without it).
    ("neoteletext-formats", &["neoteletext-core", "unicode-bidi", "regis", "naplps"]),
    ("neoteletext-slicer", &["neoteletext-core"]),
    // The channel's records share the audio profile's frame, and a LOG
    // record the TTI reader's rules for an `LG` line (DOC-1956). Viewer
    // state's records and proofs take their input extensions and challenge
    // length from the input protocol, so both sides agree by construction
    // (DEC-6471).
    (
        "neoteletext-web",
        &[
            "neoteletext-core",
            "embedded-io",
            "neoteletext-audio",
            "neoteletext-formats",
            "neoteletext-input",
            // The RULES and ANIMATE records are read with the rule table's
            // own decoder (page-rules.md RULE-41, animation.md ANIM-6).
            "neoteletext-rules",
            // The one local access rule (REQ-7487).
            "neoteletext-local-access",
        ],
    ),
    ("neoteletext-image", &["neoteletext-core"]),
    // Decision E.124 item 5: the Opus decoder, behind the `opus` feature.
    // And the instruments, behind the `synth6581` and `synth7` features (REQ-6411)
    // and those of the analogue synthesizers (DEC-6429), with the devices'
    // core they are built on.
    (
        "neoteletext-audio",
        &["neoteletext-core", "neoteletext-opus", "neoteletext-audio-instruments", "neoteletext-audio-devices"],
    ),
    // REQ-6412 item 1: the instruments depend on nothing but the devices'
    // core, which depends on nothing.
    ("neoteletext-audio-instruments", &["neoteletext-audio-devices"]),
    ("neoteletext-audio-devices", &[]),
    ("neoteletext-audio-mix", &[]),
    // Decision E.123: an integer Opus decoder written here, with no dependency.
    ("neoteletext-opus", &[]),
    // A rule's reports name the rule table's own targets and values
    // (page-rules.md RULE-46 to RULE-48).
    ("neoteletext-input", &["neoteletext-core", "neoteletext-audio", "neoteletext-rules"]),
    // page-rules.md RULE-56: no dependency of any kind, not even another
    // engine crate.
    ("neoteletext-rules", &[]),
    // REQ-6986: no dependency of any kind, so the server links the same
    // readers as every client.
    ("neoteletext-http3", &[]),
    // REQ-7487: no dependency of any kind, so the engine and the browser
    // decide local access by the same code.
    ("neoteletext-local-access", &[]),
];

/// `cargo tree`'s output for `krate`: its resolved normal dependencies with
/// every feature on, so that one behind a feature is seen.
fn resolved_tree(root: &Path, krate: &str) -> Result<String, String> {
    let output = Command::new("cargo")
        .current_dir(root)
        .args(["tree", "-p", krate, "-e", "normal", "--prefix", "none", "--all-features"])
        .output()
        .map_err(|e| format!("cargo tree: {e}"))?;
    if !output.status.success() {
        return Err(format!("cargo tree -p {krate} failed: {}", String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Each difference between a crate's resolved dependencies, as `tree` lists
/// them, and its permitted list (REQ-GEN-017: "shall fail on any difference").
fn differences(krate: &str, tree: &str, permitted: &[&str]) -> Vec<String> {
    let names: BTreeSet<&str> =
        tree.lines().filter_map(|line| line.split_whitespace().next()).filter(|name| *name != krate).collect();
    let mut found = Vec::new();
    for name in &names {
        if !permitted.contains(name) {
            found.push(format!("{krate} depends on `{name}`, which is not permitted"));
        }
    }
    for name in permitted {
        if !names.contains(name) {
            found.push(format!("{krate} is permitted `{name}`, on which it no longer depends"));
        }
    }
    found
}

/// REQ-GEN-017: compares each microcontroller crate's resolved normal
/// dependencies, with every feature on, against its permitted list.
pub fn dependencies(root: &Path) -> Result<(), String> {
    let mut violations = Vec::new();
    for (krate, permitted) in PERMITTED {
        violations.extend(differences(krate, &resolved_tree(root, krate)?, permitted));
    }
    for (krate, permitted) in APPLICATION_CRATES {
        let output = Command::new("cargo")
            .current_dir(root)
            .args(["tree", "-p", krate, "-e", "normal", "--prefix", "none", "--depth", "1", "--all-features"])
            .output()
            .map_err(|e| format!("cargo tree: {e}"))?;
        if !output.status.success() {
            return Err(format!("cargo tree -p {krate} failed: {}", String::from_utf8_lossy(&output.stderr)));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let workspace_crates: BTreeSet<&str> = text
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .filter(|name| name.starts_with(WORKSPACE_PREFIX) && name != krate)
            .collect();
        for name in workspace_crates {
            if !permitted.contains(&name) {
                violations.push(format!("{krate} depends on `{name}`, which is not below it"));
            }
        }
    }
    report(&violations)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TREE: &str = "neoteletext-audio v0.1.0 (/x)\nneoteletext-core v0.1.0 (/y)\nneoteletext-opus v0.1.0 (/z)\n";

    #[test]
    fn a_dependency_not_on_the_list_is_a_difference() {
        assert_eq!(
            differences("neoteletext-audio", TREE, &["neoteletext-core"]),
            ["neoteletext-audio depends on `neoteletext-opus`, which is not permitted"]
        );
    }

    #[test]
    fn a_listed_crate_no_longer_depended_on_is_a_difference() {
        assert_eq!(
            differences("neoteletext-audio", TREE, &["neoteletext-core", "neoteletext-opus", "embedded-io"]),
            ["neoteletext-audio is permitted `embedded-io`, on which it no longer depends"]
        );
    }

    #[test]
    fn a_tree_that_matches_its_list_has_no_difference() {
        assert_eq!(differences("neoteletext-audio", TREE, &["neoteletext-core", "neoteletext-opus"]), [""; 0]);
    }

    /// TODO-2101: `neoteletext-opus` is behind `neoteletext-audio`'s `opus`
    /// feature, and read with no default features the check never saw it.
    #[test]
    fn a_dependency_behind_a_feature_is_read() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert!(resolved_tree(root, "neoteletext-audio").unwrap().contains("neoteletext-opus"));
    }
}
