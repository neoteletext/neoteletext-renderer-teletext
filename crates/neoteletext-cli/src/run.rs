//! Running one command: the arguments parsed, the command's function
//! called, and its failure turned into the exit status (REQ-CLI-005).

use crate::args::{Cli, Command, FontCommand, SoundFileCommand};
use crate::commands;
use neoteletext_app::{exit, sandbox};
use std::io::Write as _;
use std::process::ExitCode;

/// Runs `neottx` with the process's arguments, returning its exit status.
///
/// Kept whole, past the source conventions' 80 lines a function: it is the
/// table of commands, one arm for each, each arm only passing a command's
/// arguments on, and split it would be a table in pieces.
#[must_use]
pub fn run() -> ExitCode {
    let cli = match Cli::parse(std::env::args_os().skip(1)) {
        Ok(cli) => cli,
        // Written whole, and a closed pipe ignored, as `neottx --help |
        // head` must not fail.
        Err((text, true)) => {
            let _ = std::io::stderr().write_all(text.as_bytes());
            return ExitCode::from(exit::USAGE);
        }
        Err((text, false)) => {
            let _ = std::io::stdout().write_all(text.as_bytes());
            return ExitCode::SUCCESS;
        }
    };
    let result = match cli.command {
        Command::List { common } => commands::list(&common.options()),
        Command::Show { common, page, raster, graphics, legacy_mosaics, colours8 } => {
            commands::show(&common.options(), &page, &raster, graphics, legacy_mosaics, colours8)
        }
        Command::View { common, raster, graphics, legacy_mosaics, colours8, back_key, forward_key } => {
            commands::view(&common.options(), &raster, graphics, (legacy_mosaics, colours8), (back_key, forward_key))
        }
        Command::Probe { common, selections } => commands::probe(&common.options(), &selections),
        Command::Render { common, page, output, raster, image, sequence } => {
            commands::render(&common.options(), &page, &output, &raster, image, &sequence)
        }
        Command::RulesRun { table, inputs, page, frames, picture, no_sandbox } => {
            commands::rules_run(&table, &inputs, &page, frames, picture, no_sandbox)
        }
        Command::Text { common, page, reveal, legacy_mosaics } => {
            commands::text(&common.options(), &page, reveal, legacy_mosaics)
        }
        Command::Convert { common, output, to, page, picture } => {
            commands::convert(&common.options(), &output, to, page.as_deref(), &picture)
        }
        Command::Slice { common, output, preset, geometry } => {
            commands::slice(&common.options(), &output, &preset, &geometry)
        }
        Command::Services { common } => commands::services(&common.options()),
        Command::ServiceInfo { common } => commands::service_info(&common.options()),
        Command::Check { files, descriptor, no_sandbox } => commands::check(&files, descriptor.as_deref(), no_sandbox),
        Command::Font { action: FontCommand::Convert { input, output, map, no_sandbox } } => {
            commands::convert_font(&input, &output, map.as_deref(), no_sandbox)
        }
        Command::Font { action: FontCommand::Sets { font, library_line, no_sandbox } } => {
            commands::font_sets(&font, library_line.as_deref(), no_sandbox)
        }
        Command::Font { action: FontCommand::Library { library, no_sandbox } } => {
            commands::font_library(&library, no_sandbox)
        }
        Command::Contents { common } => commands::contents(&common.options()),
        Command::Html { common, address, public } => commands::html(&common.options(), &address, &public),
        command @ (Command::RegisConvert { .. } | Command::NaplpsConvert { .. }) => picture_convert(command),
        Command::WriteText { picture: Some(picture), language, page, input, output, no_sandbox, to, .. } => {
            let channel = to.is_some().then_some(page.as_str());
            commands::write_picture(picture, language.as_deref(), channel, &input, &output, no_sandbox)
        }
        Command::WriteText { set, language, level, page, input, output, no_sandbox, picture: None, .. } => {
            let choice =
                commands::TextChoice { set: set.as_deref(), language: language.as_deref(), standard: level == "3.5" };
            commands::write_text(choice, &page, &input, &output, no_sandbox)
        }
        Command::Sound {
            page,
            channel,
            gain,
            codec,
            handle,
            looped,
            repeat,
            live,
            pace,
            input,
            output,
            no_sandbox,
        } => {
            let options = commands::SoundOptions { page, channel, gain, codec, handle, looped, repeat, live, pace };
            commands::sound(&options, &input, &output, no_sandbox)
        }
        Command::SoundFile { action } => sound_file(action),
        #[cfg(feature = "keyboard")]
        Command::Qr { text, page, row, column, output } => commands::qr(&text, &page, row, column, &output),
        #[cfg(feature = "keyboard")]
        Command::Keyboard { channel, relay, pin, name, qr_page, qr_output, proxy } => {
            let qr_page = qr_page.zip(qr_output);
            commands::keyboard(&commands::KeyboardOptions { channel, relay, pin, name, qr_page, proxy })
        }
        #[cfg(not(feature = "keyboard"))]
        Command::Qr { .. } | Command::Keyboard { .. } => {
            Err(neoteletext_app::not_in_build("qr and keyboard", "keyboard"))
        }
        Command::SandboxTest => sandbox::self_test(),
        Command::Fetch { address, no_sandbox, allow_local, proxy, walk, font } => {
            commands::fetch(&address, no_sandbox, allow_local.as_ref(), proxy.as_deref(), walk, font)
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            eprintln!("neottx: {message}");
            ExitCode::from(code)
        }
    }
}

/// `neottx sound pack`, `stream` and `check` (neoteletext-common's
/// DEC-7649).
fn sound_file(action: SoundFileCommand) -> Result<(), neoteletext_app::Failure> {
    match action {
        SoundFileCommand::Pack { output, opus, bank, local, events, no_sandbox } => {
            commands::sound_pack(&commands::PackOptions { opus, bank, local, events }, &output, no_sandbox)
        }
        SoundFileCommand::Stream { output, label, input, no_sandbox } => {
            commands::sound_stream(&label, &input, &output, no_sandbox)
        }
        SoundFileCommand::Check { file, no_sandbox } => commands::sound_check(&file, no_sandbox),
    }
}

/// `neottx regis-convert` and `naplps-convert` (DEC-7792 items 5 and 6,
/// DEC-7716 item 15).
fn picture_convert(command: Command) -> Result<(), neoteletext_app::Failure> {
    match command {
        Command::RegisConvert { input, output, max_bytes, report, no_sandbox } => {
            commands::regis_convert(&input, &output, max_bytes, report.as_deref(), no_sandbox)
        }
        Command::NaplpsConvert { input, output, crop, crop_entry, report, no_sandbox } => {
            let crop = match (crop, crop_entry) {
                (_, Some(entry)) => commands::Crop::Entry(entry),
                (true, None) => commands::Crop::Background,
                (false, None) => commands::Crop::None,
            };
            commands::naplps_convert(&input, &output, crop, report.as_deref(), no_sandbox)
        }
        _ => Err((exit::USAGE, "not a picture conversion".to_owned())),
    }
}
