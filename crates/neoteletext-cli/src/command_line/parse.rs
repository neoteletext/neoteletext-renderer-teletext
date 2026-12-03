//! Reading a command line against its [`Command`], and the usage errors.

use super::help::{help, smart_usage, usage};
use super::similar::most_similar;
use super::{Action, Arg, Command, Value};
use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::str::FromStr;

/// The name of the command that prints another's help.
pub(crate) const HELP_COMMAND: &str = "help";

/// What a command line asks for.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// To run a command, with what was given for it.
    Run(Matches),
    /// To print this and end: help or the version on standard output with
    /// status 0, or a usage error on standard error with status 2.
    Print {
        /// What to print, ending in a line feed.
        text: String,
        /// Whether it goes to standard error.
        error: bool,
    },
}

impl Outcome {
    fn print(text: String) -> Self {
        Self::Print { text, error: false }
    }

    fn error(text: String) -> Self {
        Self::Print { text, error: true }
    }
}

/// What was given for one argument.
#[derive(Clone, Debug, Default)]
struct Given {
    values: Vec<OsString>,
    /// How many times it was given, at most 255.
    times: u8,
}

/// The arguments given to the command chosen.
#[derive(Debug)]
pub(crate) struct Matches {
    /// The names of the commands chosen, after the program's: `["font",
    /// "sets"]`.
    pub path: Vec<&'static str>,
    command: &'static Command,
    given: Vec<Given>,
    /// The names asked for that the command does not have: none, unless a
    /// reader asks for an argument by a wrong name (checked by the tests).
    unknown: RefCell<Vec<String>>,
}

impl Matches {
    fn given(&self, id: &str) -> Option<(&'static Arg, &Given)> {
        let found = self.command.arguments().zip(&self.given).find(|(arg, _)| arg.id == id);
        if found.is_none() {
            self.unknown.borrow_mut().push(id.to_owned());
        }
        found
    }

    /// The names asked for that the command does not have.
    #[cfg(test)]
    pub fn unknown(&self) -> Vec<String> {
        self.unknown.borrow().clone()
    }

    /// Whether the flag `id` was given.
    pub fn flag(&self, id: &str) -> bool {
        self.given(id).is_some_and(|(_, given)| given.times > 0)
    }

    /// How many times the flag `id` was given.
    pub fn count(&self, id: &str) -> u8 {
        self.given(id).map_or(0, |(_, given)| given.times)
    }

    /// The values of `id`, or its default.
    fn raw(&self, id: &str) -> Vec<OsString> {
        match self.given(id) {
            Some((_, given)) if !given.values.is_empty() => given.values.clone(),
            Some((arg, _)) => arg.default.map(OsString::from).into_iter().collect(),
            None => Vec::new(),
        }
    }

    /// The text of `id`, or its default. Its value was checked as UTF-8
    /// as it was read.
    pub fn text(&self, id: &str) -> Option<String> {
        self.texts(id).into_iter().next()
    }

    /// Every text given for `id`.
    pub fn texts(&self, id: &str) -> Vec<String> {
        self.raw(id).into_iter().filter_map(|value| value.into_string().ok()).collect()
    }

    /// The path given for `id`.
    pub fn path(&self, id: &str) -> Option<PathBuf> {
        self.raw(id).into_iter().next().map(PathBuf::from)
    }

    /// Every path given for `id`.
    pub fn paths(&self, id: &str) -> Vec<PathBuf> {
        self.raw(id).into_iter().map(PathBuf::from).collect()
    }

    /// The value of `id` read as `T`, or its default. Its text was checked
    /// as `T` as it was read, so it reads.
    pub fn get<T: FromStr>(&self, id: &str) -> Option<T> {
        self.text(id).and_then(|text| text.parse().ok())
    }

    /// Every use of `id` read as one local access list (REQ-7487), none
    /// when it was not given. Each item was checked as it was read; more
    /// items than the list holds, which no one use shows, leave none, so
    /// that nothing local is reached rather than part of what was asked.
    pub fn local_access(&self, id: &str) -> Option<neoteletext_local_access::AllowList> {
        let texts = self.texts(id);
        if texts.is_empty() {
            return None;
        }
        neoteletext_local_access::AllowList::parse(texts.iter().map(String::as_str)).ok()
    }

    /// The choice given for `id`, or its default: the item of `values` at
    /// the place of its name among the argument's choices.
    pub fn choice<T: Copy>(&self, id: &str, values: &[T]) -> Option<T> {
        let text = self.text(id)?;
        let (arg, _) = self.given(id)?;
        let Value::Choices(choices) = arg.value else { return None };
        let place = choices.iter().position(|choice| choice.name == text)?;
        values.get(place).copied()
    }

    /// The value of `id` read by `read`, which accepted it as it was read.
    pub fn read<T>(&self, id: &str, read: fn(&str) -> Result<T, String>) -> Option<T> {
        self.text(id).and_then(|text| read(&text).ok())
    }
}

/// A usage error: its message, the lines under it, its tips and the usage
/// shown with it.
struct UsageError {
    message: String,
    lines: Vec<String>,
    tips: Vec<String>,
    usage: Option<String>,
}

impl UsageError {
    fn new(message: String) -> Self {
        Self { message, lines: Vec::new(), tips: Vec::new(), usage: None }
    }

    fn line(mut self, line: String) -> Self {
        self.lines.push(line);
        self
    }

    fn tip(mut self, tip: Option<String>) -> Self {
        self.tips.extend(tip);
        self
    }

    fn usage(mut self, usage: String) -> Self {
        self.usage = Some(usage);
        self
    }

    fn render(self) -> String {
        let mut text = format!("error: {}\n", self.message);
        for line in self.lines {
            let _ = writeln!(text, "  {line}");
        }
        for tip in self.tips {
            let _ = write!(text, "\n  tip: {tip}\n");
        }
        if let Some(usage) = self.usage {
            let _ = write!(text, "\nUsage: {usage}\n");
        }
        text.push_str("\nFor more information, try '--help'.\n");
        text
    }
}

/// The command `help`, which prints the full help of the commands it
/// names.
pub(crate) const HELP: Command = Command::new(
    HELP_COMMAND,
    "Print this message or the help of the given subcommand(s)",
    &[&[Arg::positionals("command", "COMMAND", "Print help for the subcommand(s)")]],
);

/// Whether a value looks like an option rather than a value: it starts
/// with `-` and is not `-` alone.
fn looks_like_option(value: &OsStr) -> bool {
    let bytes = value.as_encoded_bytes();
    bytes.len() > 1 && bytes.first() == Some(&b'-')
}

/// Reads `arguments`, the command line after the program's name, against
/// `program`.
pub(crate) fn parse(program: &'static Command, arguments: impl IntoIterator<Item = OsString>) -> Outcome {
    let mut tokens = arguments.into_iter().peekable();
    let mut path: Vec<&'static Command> = vec![program];
    let mut current = program;
    while !current.subcommands.is_empty() {
        if !current.is_group() {
            // A command with arguments of its own: a subcommand's name
            // chooses that command, and anything else is the command's own.
            let Some(next) = tokens.peek().and_then(|token| current.subcommand(&token.to_string_lossy())) else {
                break;
            };
            tokens.next();
            path.push(next);
            current = next;
            continue;
        }
        let Some(token) = tokens.next() else {
            return Outcome::error(help(&path, false));
        };
        let name = token.to_string_lossy();
        match name.as_ref() {
            "-h" => return Outcome::print(help(&path, false)),
            "--help" => return Outcome::print(help(&path, true)),
            "-V" | "--version" if current.version.is_some() => {
                return Outcome::print(format!("{} {}\n", current.name, current.version.unwrap_or_default()));
            }
            HELP_COMMAND => return help_of(path, tokens),
            _ if looks_like_option(&token) => {
                return Outcome::error(
                    UsageError::new(format!("unexpected argument '{name}' found")).usage(usage(&path)).render(),
                );
            }
            _ => {}
        }
        let Some(next) = current.subcommand(&name) else {
            return Outcome::error(unrecognized(&path, &name));
        };
        path.push(next);
        current = next;
    }
    match Leaf::new(&path).read(tokens) {
        Ok(given) => Outcome::Run(Matches {
            path: path.iter().skip(1).map(|command| command.name).collect(),
            command: current,
            given,
            unknown: RefCell::new(Vec::new()),
        }),
        Err(outcome) => outcome,
    }
}

/// `unrecognized subcommand`, with a similar command's name if there is
/// one.
fn unrecognized(path: &[&'static Command], name: &str) -> String {
    let names = path.last().map(|command| command.subcommands).unwrap_or_default();
    let visible = names.iter().filter(|command| !command.hidden).map(|command| command.name);
    let similar = most_similar(name, visible.chain([HELP_COMMAND]));
    UsageError::new(format!("unrecognized subcommand '{name}'"))
        .tip(similar.map(|similar| format!("a similar subcommand exists: '{similar}'")))
        .usage(usage(path))
        .render()
}

/// `help COMMAND...`: the full help of the command named, or of the
/// commands' group itself.
fn help_of(mut path: Vec<&'static Command>, names: impl Iterator<Item = OsString>) -> Outcome {
    for name in names {
        let name = name.to_string_lossy().into_owned();
        let current = path.last().copied();
        if path.len() == 1 && name == HELP_COMMAND {
            path.push(&HELP);
            continue;
        }
        match current.and_then(|command| command.subcommand(&name)) {
            Some(next) => path.push(next),
            None => return Outcome::error(unrecognized(&path, &name)),
        }
    }
    Outcome::print(help(&path, true))
}

/// The reader of one command's arguments.
struct Leaf<'path> {
    path: &'path [&'static Command],
    args: Vec<&'static Arg>,
    given: Vec<Given>,
    /// Each argument given, by its place in `args`, in the order given.
    order: Vec<usize>,
}

impl<'path> Leaf<'path> {
    fn new(path: &'path [&'static Command]) -> Self {
        let command = path.last().copied().unwrap_or(&HELP);
        let args: Vec<&'static Arg> = command.arguments().collect();
        let given = vec![Given::default(); args.len()];
        Self { path, args, given, order: Vec::new() }
    }

    /// Reads every token; `Err` holds what to print instead of running.
    fn read(mut self, tokens: impl Iterator<Item = OsString>) -> Result<Vec<Given>, Outcome> {
        let mut tokens = tokens.peekable();
        let mut options_ended = false;
        let mut next_positional = 0_usize;
        while let Some(token) = tokens.next() {
            if !options_ended && token == "--" {
                options_ended = true;
            } else if !options_ended && token.as_encoded_bytes().starts_with(b"--") {
                self.long(&token, &mut tokens)?;
            } else if !options_ended && looks_like_option(&token) {
                self.short(&token, &mut tokens)?;
            } else {
                next_positional = self.positional(token, next_positional)?;
            }
        }
        self.check_conflicts()?;
        self.check_required()?;
        Ok(self.given)
    }

    fn place(&self, find: impl Fn(&Arg) -> bool) -> Option<usize> {
        self.args.iter().position(|arg| find(arg))
    }

    fn error(error: UsageError) -> Outcome {
        Outcome::error(error.render())
    }

    /// `--name`, `--name value` or `--name=value`.
    fn long(
        &mut self,
        token: &OsStr,
        tokens: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
    ) -> Result<(), Outcome> {
        // The name and the value are split on the token's own bytes, so
        // that the value keeps them: a lossy conversion would turn a byte
        // that is not UTF-8 into U+FFFD, naming another file (TODO-7184
        // finding F2).
        let bytes = token.as_encoded_bytes();
        let body = bytes.strip_prefix(b"--").unwrap_or(bytes);
        let (name, inline) = match body.iter().position(|&byte| byte == b'=') {
            Some(at) => (body.get(..at).unwrap_or_default(), body.get(at.saturating_add(1)..)),
            None => (body, None),
        };
        let name = String::from_utf8_lossy(name);
        let name = name.as_ref();
        if name == "help" {
            return Err(Outcome::print(help(self.path, true)));
        }
        let Some(place) = self.place(|arg| arg.long == Some(name)) else {
            let longs = self.args.iter().filter_map(|arg| arg.long);
            let similar = most_similar(name, longs.chain(["help"]));
            let extra: Vec<usize> =
                similar.and_then(|similar| self.place(|arg| arg.long == Some(similar))).into_iter().collect();
            let tip = match similar {
                Some(similar) => format!("a similar argument exists: '--{similar}'"),
                None => format!("to pass '--{name}' as a value, use '-- --{name}'"),
            };
            return Err(Self::error(
                UsageError::new(format!("unexpected argument '--{name}' found")).tip(Some(tip)).usage(smart_usage(
                    self.path,
                    &self.args,
                    &[],
                    &extra,
                )),
            ));
        };
        let inline = inline.map(inline_value).transpose().map_err(Self::error)?;
        self.option(place, inline, tokens)
    }

    /// `-x`, `-x value`, `-xvalue`, `-x=value`, or flags together.
    fn short(
        &mut self,
        token: &OsStr,
        tokens: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
    ) -> Result<(), Outcome> {
        // Read on the token's own bytes, so that a value attached keeps
        // them (TODO-7184 finding F2).
        let bytes = token.as_encoded_bytes();
        let mut letters = bytes.strip_prefix(b"-").unwrap_or(bytes);
        while !letters.is_empty() {
            // A byte that is not UTF-8 is a letter no option has.
            let letter = letters
                .utf8_chunks()
                .next()
                .and_then(|chunk| chunk.valid().chars().next())
                .unwrap_or(char::REPLACEMENT_CHARACTER);
            if letter == 'h' {
                return Err(Outcome::print(help(self.path, false)));
            }
            let Some(place) = self.place(|arg| arg.short == Some(letter)) else {
                return Err(Self::unknown_short(self.path, letter));
            };
            letters = letters.get(letter.len_utf8()..).unwrap_or_default();
            if self.args.get(place).is_some_and(|arg| arg.takes_value()) {
                let rest = letters.strip_prefix(b"=").unwrap_or(letters);
                let inline = (!rest.is_empty()).then(|| inline_value(rest)).transpose().map_err(Self::error)?;
                return self.option(place, inline, tokens);
            }
            self.option(place, None, tokens)?;
        }
        Ok(())
    }

    fn unknown_short(path: &[&'static Command], letter: char) -> Outcome {
        Self::error(
            UsageError::new(format!("unexpected argument '-{letter}' found"))
                .tip(Some(format!("to pass '-{letter}' as a value, use '-- -{letter}'")))
                .usage(usage(path)),
        )
    }

    /// Whether `token` names an option of this command.
    fn is_known_option(&self, token: &OsStr) -> bool {
        let text = token.to_string_lossy();
        if let Some(body) = text.strip_prefix("--") {
            let name = body.split_once('=').map_or(body, |(name, _)| name);
            return name == "help" || self.args.iter().any(|arg| arg.long == Some(name));
        }
        text.chars().nth(1).is_some_and(|letter| letter == 'h' || self.args.iter().any(|arg| arg.short == Some(letter)))
    }

    /// The option at `place`, with its value inline or the next token.
    fn option(
        &mut self,
        place: usize,
        inline: Option<OsString>,
        tokens: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
    ) -> Result<(), Outcome> {
        let Some(&arg) = self.args.get(place) else { return Ok(()) };
        let times = self.given.get(place).map_or(0, |given| given.times);
        match arg.action {
            Action::Flag | Action::Count => {
                if let Some(value) = inline {
                    return Err(Self::error(
                        UsageError::new(format!(
                            "unexpected value '{}' for '{}' found; no more were expected",
                            value.to_string_lossy(),
                            arg.display()
                        ))
                        .usage(smart_usage(self.path, &self.args, &[], &[place])),
                    ));
                }
                if arg.action == Action::Flag && times > 0 {
                    return Err(self.repeated(arg));
                }
            }
            Action::Set | Action::Append => {
                if arg.action == Action::Set && times > 0 {
                    return Err(self.repeated(arg));
                }
                let value = match inline {
                    Some(value) => value,
                    None => match tokens.peek() {
                        Some(next) if looks_like_option(next) => {
                            // `--` is no value either: taken as the end of
                            // options, it would drop this option without a
                            // word, so that `--proxy --` connected directly
                            // (REQ-521). clap refused it, as this does.
                            if next == "--" || self.is_known_option(next) {
                                return Err(Self::error(value_required(arg)));
                            }
                            // The next token is read as an option, and is
                            // refused as one.
                            return Ok(());
                        }
                        Some(_) => tokens.next().unwrap_or_default(),
                        None => return Err(Self::error(value_required(arg))),
                    },
                };
                check(arg, &value).map_err(Self::error)?;
                if let Some(given) = self.given.get_mut(place) {
                    given.values.push(value);
                }
            }
            Action::Positional | Action::Positionals => {}
        }
        self.record(place);
        Ok(())
    }

    fn record(&mut self, place: usize) {
        if let Some(given) = self.given.get_mut(place) {
            if given.times == 0 {
                self.order.push(place);
            }
            given.times = given.times.saturating_add(1);
        }
    }

    fn repeated(&self, arg: &Arg) -> Outcome {
        Self::error(
            UsageError::new(format!("the argument '{}' cannot be used multiple times", arg.display()))
                .usage(usage(self.path)),
        )
    }

    /// A positional value, for the positional argument after the last one
    /// filled; returns the next one to fill.
    fn positional(&mut self, value: OsString, next: usize) -> Result<usize, Outcome> {
        let positionals: Vec<usize> =
            self.args.iter().enumerate().filter(|(_, arg)| arg.is_positional()).map(|(place, _)| place).collect();
        let Some(&place) = positionals.get(next) else {
            return Err(Self::error(
                UsageError::new(format!("unexpected argument '{}' found", value.to_string_lossy()))
                    .usage(usage(self.path)),
            ));
        };
        let Some(&arg) = self.args.get(place) else { return Ok(next) };
        check(arg, &value).map_err(Self::error)?;
        if let Some(given) = self.given.get_mut(place) {
            given.values.push(value);
        }
        self.record(place);
        Ok(if arg.action == Action::Positionals { next } else { next.saturating_add(1) })
    }

    fn is_given(&self, id: &str) -> bool {
        self.args.iter().zip(&self.given).any(|(arg, given)| arg.id == id && given.times > 0)
    }

    /// Two arguments that may not be given together: the first given that
    /// conflicts with another given is reported.
    fn check_conflicts(&self) -> Result<(), Outcome> {
        for &place in &self.order {
            let Some(&arg) = self.args.get(place) else { continue };
            let other = self.args.iter().find(|other| {
                self.is_given(other.id) && (arg.conflicts.contains(&other.id) || other.conflicts.contains(&arg.id))
            });
            if let Some(other) = other {
                return Err(Self::error(
                    UsageError::new(format!(
                        "the argument '{}' cannot be used with '{}'",
                        arg.display(),
                        other.display()
                    ))
                    .usage(smart_usage(self.path, &self.args, &[], &[place])),
                ));
            }
        }
        Ok(())
    }

    /// Every argument required and not given, reported together: the
    /// options always required, then those required by what was given or
    /// for want of another, then the positional arguments.
    fn check_required(&self) -> Result<(), Outcome> {
        let absent = |arg: &Arg| !self.is_given(arg.id);
        let mut missing: Vec<usize> = Vec::new();
        let mut conditional: Vec<usize> = Vec::new();
        for (place, arg) in self.args.iter().enumerate() {
            if !arg.is_positional() && arg.required && absent(arg) {
                missing.push(place);
            }
        }
        for (place, arg) in self.args.iter().enumerate() {
            let unless = !arg.required_unless.is_empty()
                && absent(arg)
                && arg.required_unless.iter().all(|other| !self.is_given(other));
            let required_by: Vec<usize> = self
                .args
                .iter()
                .enumerate()
                .filter(|(_, other)| self.is_given(other.id) && other.requires.contains(&arg.id))
                .map(|(other, _)| other)
                .collect();
            if absent(arg) && (unless || !required_by.is_empty()) {
                conditional.push(place);
            }
        }
        let positionals = self.args.iter().enumerate().filter(|(_, arg)| arg.is_positional() && arg.required);
        let missing_positionals: Vec<usize> =
            positionals.filter(|(_, arg)| absent(arg)).map(|(place, _)| place).collect();
        if missing.is_empty() && conditional.is_empty() && missing_positionals.is_empty() {
            return Ok(());
        }
        let mut error = UsageError::new("the following required arguments were not provided:".to_owned());
        for place in missing.iter().chain(&conditional).chain(&missing_positionals) {
            if let Some(arg) = self.args.get(*place) {
                error = error.line(arg.display());
            }
        }
        let mut shown = self.order.clone();
        shown.extend(missing.iter().chain(&conditional).chain(&missing_positionals));
        Err(Self::error(error.usage(smart_usage(self.path, &self.args, &self.order, &shown))))
    }
}

/// A value given in the same token as its option, from the token's bytes
/// after the option's name: the bytes themselves where the platform can
/// make an `OsString` of them safely (Unix), and otherwise only when they
/// are UTF-8, refused as clap refused them rather than changed.
#[cfg_attr(unix, expect(clippy::unnecessary_wraps, reason = "only the other platforms refuse a value"))]
fn inline_value(bytes: &[u8]) -> Result<OsString, UsageError> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        Ok(OsStr::from_bytes(bytes).to_os_string())
    }
    #[cfg(not(unix))]
    {
        std::str::from_utf8(bytes).map(OsString::from).map_err(|_| invalid_utf8())
    }
}

/// The refusal of text that is not UTF-8.
fn invalid_utf8() -> UsageError {
    UsageError::new("invalid UTF-8 was detected".to_owned())
}

/// `a value is required`, with the choices when there are some.
fn value_required(arg: &Arg) -> UsageError {
    let error = UsageError::new(format!("a value is required for '{}' but none was supplied", arg.display()));
    match arg.value {
        Value::Choices(choices) => error.line(possible_values(choices)),
        _ => error,
    }
}

/// `[possible values: a, b]`.
pub(crate) fn possible_values(choices: &[super::Choice]) -> String {
    let names: Vec<&str> = choices.iter().map(|choice| choice.name).collect();
    format!("[possible values: {}]", names.join(", "))
}

/// Checks one value of `arg` as it is read.
fn check(arg: &Arg, value: &OsStr) -> Result<(), UsageError> {
    if matches!(arg.value, Value::Path) {
        return if value.is_empty() { Err(value_required(arg)) } else { Ok(()) };
    }
    let Some(text) = value.to_str() else {
        return Err(invalid_utf8());
    };
    let invalid = |reason: String| UsageError::new(format!("invalid value '{text}' for '{}': {reason}", arg.display()));
    match arg.value {
        Value::Text | Value::Path => Ok(()),
        Value::Integer { min, max, max_included } => {
            let number: i64 = text.parse().map_err(|error: std::num::ParseIntError| invalid(error.to_string()))?;
            let within = number >= min && (number < max || (max_included && number == max));
            if within {
                Ok(())
            } else {
                let range = if max_included { format!("{min}..={max}") } else { format!("{min}..{max}") };
                Err(invalid(format!("{number} is not in {range}")))
            }
        }
        Value::Natural => text.parse::<u64>().map(|_| ()).map_err(|error| invalid(error.to_string())),
        Value::Size => text.parse::<usize>().map(|_| ()).map_err(|error| invalid(error.to_string())),
        Value::Char => text.parse::<char>().map(|_| ()).map_err(|error| invalid(error.to_string())),
        Value::LocalAccess => neoteletext_local_access::AllowList::parse([text])
            .map(|_| ())
            .map_err(|error| invalid(error.why().to_string())),
        Value::Choices(choices) => {
            if text.is_empty() {
                return Err(value_required(arg));
            }
            if choices.iter().any(|choice| choice.name == text) {
                return Ok(());
            }
            let similar = most_similar(text, choices.iter().map(|choice| choice.name));
            Err(UsageError::new(format!("invalid value '{text}' for '{}'", arg.display()))
                .line(possible_values(choices))
                .tip(similar.map(|similar| format!("a similar value exists: '{similar}'"))))
        }
        Value::Check(accept) => accept(text).map_err(invalid),
    }
}
