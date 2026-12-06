//! The `neottx-audio` command as a person runs it: what `describe` says of
//! every setting, and a refused setting named.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "a test fails by panicking")]

use std::process::{Command, Output};

use neoteletext_audio_cli::devices::{self, Choice};

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_neottx-audio")).args(arguments).output().unwrap()
}

#[test]
fn describe_json_gives_every_setting_a_panel_section_a_unit_and_a_default() {
    for entry in devices::DEVICES {
        let output = run(&["describe", entry.name, "--json"]);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8(output.stdout).unwrap();
        let count = devices::parameters(entry.device).len();
        // Each setting is one object of the array, with its members in
        // order: one `"group"`, one `"unit"` and one `"default"` each.
        for member in ["\"group\": \"", "\"unit\": \"", "\"default\": "] {
            assert_eq!(text.matches(member).count(), count, "{}: {member}", entry.name);
        }
        assert!(!text.contains("\"group\": \"\""), "{} has a setting with no panel section", entry.name);
        assert!(!text.contains("\"default\": null"), "{} has a setting with no default", entry.name);
    }
}

#[test]
fn describe_shows_the_panel_sections_and_units() {
    let output = run(&["describe", "synth808"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let field = &devices::parameters(devices::find("synth808").unwrap().device)[0];
    assert!(text.contains(&format!("\n  {}\n", field.group)), "{text}");
    assert!(text.contains(&format!("0 to 127 ({})", field.unit.name())), "{text}");
}

#[test]
fn a_setting_the_patch_has_no_place_for_is_refused_by_its_name() {
    let device = devices::find("synth6581").unwrap().device;
    let settings = devices::resolve(device, &[("voice1_control_second".to_owned(), "65".to_owned())]).unwrap();
    let error = devices::prepare(device, &Choice { settings, ..Choice::default() }).err().unwrap().to_string();
    assert!(error.starts_with("voice1_control_second: "), "{error}");
}
