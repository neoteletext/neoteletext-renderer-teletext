//! Help and usage lines, written from a command's description.
//!
//! The layout is the one neottx's help has always had: the command's
//! purpose, its usage line, then its commands, its positional arguments
//! and its options, each a column of names and a column of help. `-h`
//! gives that summary; `--help` gives, for a command with choices that
//! carry their own help, each argument on its own line with its help
//! indented beneath and each choice explained.

use super::parse::{HELP_COMMAND, possible_values};
use super::{Action, Arg, Command, Value};
use std::fmt::Write as _;

/// The indentation of an argument's help under its name in the full help.
const INDENT: &str = "          ";
/// The indentation of a name in a column.
const MARGIN: &str = "  ";
/// The spaces between a column of names and their help.
const GUTTER: usize = 2;
/// The space a short option takes before its long name: `-v, `.
const SHORT_WIDTH: usize = 4;

/// The usage line of the command at the end of `path`.
pub(crate) fn usage(path: &[&'static Command]) -> String {
    let mut line = program_path(path);
    let Some(command) = path.last() else { return line };
    if command.is_group() {
        line.push_str(" <COMMAND>");
        return line;
    }
    let options: Vec<&Arg> = command.arguments().filter(|arg| !arg.is_positional()).collect();
    if options.iter().any(|arg| !arg.required) {
        line.push_str(" [OPTIONS]");
    }
    for arg in options.iter().filter(|arg| arg.required) {
        line.push(' ');
        line.push_str(&arg.display());
    }
    for arg in command.arguments().filter(|arg| arg.is_positional()) {
        let _ = match (arg.action, arg.required) {
            (Action::Positional, false) => write!(line, " [{}]", arg.value_name),
            _ => write!(line, " {}", arg.display()),
        };
    }
    line
}

/// The usage line shown with an error: the arguments required, then
/// `shown` (places in `args`, in the order given) that the error
/// concerns. With `given` (the arguments given, in order), what they
/// require counts as required too, as it does for a missing argument.
pub(crate) fn smart_usage(
    path: &[&'static Command],
    args: &[&'static Arg],
    given: &[usize],
    shown: &[usize],
) -> String {
    let required_by = |place: usize| -> Vec<usize> { requirements(args, place) };
    let mut required: Vec<usize> =
        (0..args.len()).filter(|&place| args.get(place).is_some_and(|arg| arg.required)).collect();
    for &place in given {
        for needed in required_by(place) {
            if !required.contains(&needed) {
                required.push(needed);
            }
        }
    }
    // Each required argument after what it requires in turn.
    let mut sequence: Vec<usize> = Vec::new();
    for &place in &required {
        sequence.extend(required_by(place));
        sequence.push(place);
    }
    sequence.extend_from_slice(shown);
    let mut line = program_path(path);
    let mut written: Vec<usize> = Vec::new();
    for &place in &sequence {
        let Some(arg) = args.get(place) else { continue };
        if !arg.is_positional() && !written.contains(&place) {
            written.push(place);
            line.push(' ');
            line.push_str(&arg.display());
        }
    }
    for (place, arg) in args.iter().enumerate() {
        if arg.is_positional() && sequence.contains(&place) {
            line.push(' ');
            line.push_str(&arg.display());
        }
    }
    line
}

/// What the argument at `place` requires, and what that requires in
/// turn, each once, by place; itself only if the requirements lead back
/// to it.
fn requirements(args: &[&'static Arg], place: usize) -> Vec<usize> {
    let find = |id: &str| args.iter().position(|arg| arg.id == id);
    let mut done: Vec<usize> = Vec::new();
    let mut pending = vec![place];
    let mut found: Vec<usize> = Vec::new();
    while let Some(current) = pending.pop() {
        if done.contains(&current) {
            continue;
        }
        done.push(current);
        let Some(arg) = args.get(current) else { continue };
        for needed in arg.requires.iter().filter_map(|id| find(id)) {
            if args.get(needed).is_some_and(|other| !other.requires.is_empty()) {
                pending.push(needed);
            }
            found.push(needed);
        }
    }
    found
}

fn program_path(path: &[&'static Command]) -> String {
    path.iter().map(|command| command.name).collect::<Vec<_>>().join(" ")
}

/// Whether the choices of `arg` carry their own help, which only the full
/// help shows.
fn explained(arg: &Arg) -> bool {
    matches!(arg.value, Value::Choices(choices) if choices.iter().any(|choice| !choice.help.is_empty()))
}

/// The help of the command at the end of `path`: the summary, or with
/// `full` the full help.
pub(crate) fn help(path: &[&'static Command], full: bool) -> String {
    let Some(&command) = path.last() else { return String::new() };
    let has_full = command.arguments().any(explained);
    let full = full && has_full;
    let mut text = format!("{}\n\nUsage: {}\n", command.about, usage(path));
    if !command.subcommands.is_empty() {
        let mut rows: Vec<(String, String)> = command
            .subcommands
            .iter()
            .filter(|sub| !sub.hidden)
            .map(|sub| (sub.name.to_owned(), sub.about.to_owned()))
            .collect();
        // A command with arguments of its own reads `help` as one of them.
        if command.is_group() {
            rows.push((HELP_COMMAND.to_owned(), super::parse::HELP.about.to_owned()));
        }
        section(&mut text, "Commands", &rows, false);
    }
    let positionals: Vec<(String, String)> =
        command.arguments().filter(|arg| arg.is_positional()).map(|arg| row(arg, full)).collect();
    section(&mut text, "Arguments", &positionals, full);
    let mut options: Vec<(String, String)> =
        command.arguments().filter(|arg| !arg.is_positional()).map(|arg| row(arg, full)).collect();
    if command.name != HELP_COMMAND || path.len() != 2 {
        let help = match (full, has_full) {
            (true, _) => "Print help (see a summary with '-h')",
            (false, true) => "Print help (see more with '--help')",
            (false, false) => "Print help",
        };
        options.push((format!("{}--help", short_part(Some('h'))), help.to_owned()));
    }
    if command.version.is_some() {
        options.push((format!("{}--version", short_part(Some('V'))), "Print version".to_owned()));
    }
    section(&mut text, "Options", &options, full);
    text
}

fn short_part(short: Option<char>) -> String {
    short.map_or_else(|| " ".repeat(SHORT_WIDTH), |letter| format!("-{letter}, "))
}

/// One argument's name and help, its default and its choices.
fn row(arg: &Arg, full: bool) -> (String, String) {
    let name = if arg.is_positional() {
        arg.display()
    } else {
        let mut name = format!("{}--{}", short_part(arg.short), arg.long.unwrap_or_default());
        if arg.takes_value() {
            let _ = write!(name, " <{}>", arg.value_name);
        }
        if arg.action == Action::Count {
            name.push_str("...");
        }
        name
    };
    let mut values: Vec<String> = arg.default.map(|default| format!("[default: {default}]")).into_iter().collect();
    let mut help = arg.help.to_owned();
    if let Value::Choices(choices) = arg.value {
        if full && explained(arg) {
            let width = choices.iter().map(|choice| choice.name.len()).max().unwrap_or_default();
            help.push_str("\n\nPossible values:");
            for choice in choices {
                let label = format!("{}:", choice.name);
                let _ = write!(help, "\n- {label:<0$} {1}", width.saturating_add(1), choice.help);
            }
        } else {
            values.push(possible_values(choices));
        }
    }
    if values.is_empty() {
        return (name, help);
    }
    if full {
        // The full help puts the default and the choices under the help,
        // after an indented empty line.
        let _ = write!(help, "\n{INDENT}\n{}", values.join("\n"));
    } else {
        help.push(' ');
        help.push_str(&values.join(" "));
    }
    (name, help)
}

/// A section of rows: a column of names and one of help, or with `full`
/// each name on its own line and its help indented beneath.
fn section(text: &mut String, heading: &str, rows: &[(String, String)], full: bool) {
    if rows.is_empty() {
        return;
    }
    let _ = write!(text, "\n{heading}:\n");
    if full {
        let blocks: Vec<String> = rows
            .iter()
            .map(|(name, help)| {
                let lines: Vec<String> =
                    help.split('\n')
                        .map(|line| {
                            if line.is_empty() || line == INDENT { line.to_owned() } else { format!("{INDENT}{line}") }
                        })
                        .collect();
                format!("{MARGIN}{name}\n{}\n", lines.join("\n"))
            })
            .collect();
        text.push_str(&blocks.join("\n"));
        return;
    }
    let width = rows.iter().map(|(name, _)| name.chars().count()).max().unwrap_or_default().saturating_add(GUTTER);
    for (name, help) in rows {
        let _ = writeln!(text, "{MARGIN}{name:<width$}{help}");
    }
}
