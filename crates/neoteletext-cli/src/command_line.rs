//! The command line's parser (REQ-CLI-001, REQ-CLI-002, REQ-CLI-005;
//! DEC-7168 item 3): a command is described once, as data
//! ([`Command`] and [`Arg`]), and one parser reads every command from it,
//! writes its help and reports its usage errors.
//!
//! The conventions are the ones neottx's command line has always had, so
//! every existing invocation keeps working: options and positional
//! arguments in any order after the command; `--name value`,
//! `--name=value`, `-x value`, `-xvalue` and `-x=value`; short flags
//! together (`-vv`); `--` ending the options; `-` alone as a value; `-h`
//! and `--help` for a summary and the full help, `help COMMAND...` for the
//! full help of a command, and `-V` and `--version` at the top. A usage
//! error is written to standard error with exit status 2, help and the
//! version to standard output with status 0.
//!
//! The arguments are untrusted input: every value is checked as it is
//! read, and the parser keeps nothing beyond one entry for each argument
//! given, so what it holds is bounded by the command line the operating
//! system accepted (`ARG_MAX`).

mod help;
mod parse;
mod similar;

#[cfg(test)]
mod tests;

pub(crate) use parse::{Matches, Outcome, parse};
#[cfg(test)]
pub(crate) use similar::{LONGEST_NAME_COMPARED, NEVER_SIMILAR_RATIO};

/// One command: the program itself, or one of its commands.
#[derive(Debug)]
pub(crate) struct Command {
    /// Its name on the command line.
    pub name: &'static str,
    /// What it does, in one paragraph, shown in help.
    pub about: &'static str,
    /// Its arguments, in groups that several commands share, in order.
    pub args: &'static [&'static [Arg]],
    /// Its commands: for a command that is only a choice among them, or
    /// for one with arguments of its own as well, which a subcommand's name
    /// given first chooses instead ([`Command::with_subcommands`]).
    pub subcommands: &'static [Command],
    /// Left out of the list of commands, though it still runs.
    pub hidden: bool,
    /// The version `-V` prints, given only for the program itself.
    pub version: Option<&'static str>,
}

impl Command {
    /// A command with arguments.
    pub const fn new(name: &'static str, about: &'static str, args: &'static [&'static [Arg]]) -> Self {
        Self { name, about, args, subcommands: &[], hidden: false, version: None }
    }

    /// A command that only chooses among `subcommands`.
    pub const fn group(name: &'static str, about: &'static str, subcommands: &'static [Command]) -> Self {
        Self { name, about, args: &[], subcommands, hidden: false, version: None }
    }

    /// The same command, with `subcommands` beside its own arguments: a
    /// subcommand's name as the first argument runs that command, and
    /// anything else is read as this command's own, so that a command that
    /// gains subcommands keeps its usage.
    pub const fn with_subcommands(self, subcommands: &'static [Command]) -> Self {
        Self { subcommands, ..self }
    }

    /// Whether it is only a choice among its subcommands, with no arguments
    /// of its own.
    pub const fn is_group(&self) -> bool {
        !self.subcommands.is_empty() && self.args.is_empty()
    }

    /// The same command, left out of the list of commands.
    pub const fn hidden(self) -> Self {
        Self { hidden: true, ..self }
    }

    /// The same command, with the version `-V` prints.
    pub const fn version(self, version: &'static str) -> Self {
        Self { version: Some(version), ..self }
    }

    /// Its arguments in order.
    pub fn arguments(&self) -> impl Iterator<Item = &'static Arg> + Clone {
        self.args.iter().flat_map(|group| group.iter())
    }

    /// Its command named `name`.
    pub fn subcommand(&self, name: &str) -> Option<&'static Command>
    where
        Self: 'static,
    {
        self.subcommands.iter().find(|command| command.name == name)
    }
}

/// What an argument is given as, and what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// An option without a value, given at most once.
    Flag,
    /// An option without a value, counted each time it is given (`-vv`).
    Count,
    /// An option with one value, given at most once.
    Set,
    /// An option with one value, given any number of times.
    Append,
    /// A positional argument, one value.
    Positional,
    /// A positional argument taking every remaining value, perhaps none.
    Positionals,
}

/// What a value must be, checked as it is read.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Value {
    /// Any text in UTF-8, empty included.
    Text,
    /// A file or folder: any string the operating system gives, except an
    /// empty one.
    Path,
    /// A whole number read as a signed 64-bit one, then held to a range,
    /// shown as `MIN..MAX` when `MAX` is excluded and `MIN..=MAX` when it
    /// is included.
    Integer { min: i64, max: i64, max_included: bool },
    /// A whole number of 64 bits without a sign.
    Natural,
    /// A whole number as large as a memory size.
    Size,
    /// One character.
    Char,
    /// Items of the local access list (REQ-7487): `all`, `localhost`,
    /// addresses and ranges, comma-separated, each refused as the list's
    /// reader refuses it.
    LocalAccess,
    /// One of these names.
    Choices(&'static [Choice]),
    /// Text this function accepts; its message says why not.
    Check(fn(&str) -> Result<(), String>),
}

#[allow(clippy::cast_lossless, reason = "`i64::from` is not yet callable in a constant; each cast widens")]
impl Value {
    /// The largest `u32`, as the integer values are held.
    pub const U32_MAX: i64 = u32::MAX as i64;
    /// A whole number that fits a byte, `0..=255`.
    pub const U8: Self = Self::Integer { min: 0, max: u8::MAX as i64, max_included: true };
    /// A whole number of 16 bits, `0..=65535`.
    pub const U16: Self = Self::Integer { min: 0, max: u16::MAX as i64, max_included: true };
    /// A whole number of 32 bits.
    pub const U32: Self = Self::Integer { min: 0, max: Self::U32_MAX, max_included: true };
}

/// The value of a string of decimal digits, for checking at compile time
/// that a default written as text is the constant the program uses; 0 for
/// anything else, so that a mistake fails the check.
#[allow(clippy::cast_lossless, reason = "`u64::from` is not yet callable in a constant; the cast widens")]
pub(crate) const fn decimal(text: &str) -> u64 {
    /// The base of decimal digits.
    const BASE: u64 = 10;
    let mut rest = text.as_bytes();
    let mut value: u64 = 0;
    while let [byte, tail @ ..] = rest {
        if !byte.is_ascii_digit() {
            return 0;
        }
        let Some(shifted) = value.checked_mul(BASE) else { return 0 };
        let Some(next) = shifted.checked_add(byte.wrapping_sub(b'0') as u64) else { return 0 };
        value = next;
        rest = tail;
    }
    value
}

/// One name a [`Value::Choices`] value may take, with what it means.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Choice {
    /// The name on the command line.
    pub name: &'static str,
    /// What it means, shown in the full help.
    pub help: &'static str,
}

impl Choice {
    /// A name and what it means.
    pub const fn new(name: &'static str, help: &'static str) -> Self {
        Self { name, help }
    }

    /// A name whose meaning help does not show.
    pub const fn plain(name: &'static str) -> Self {
        Self { name, help: "" }
    }
}

/// One argument of a command.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Arg {
    /// The name the other arguments and the reader use for it.
    pub id: &'static str,
    /// Its long option name, without `--`; none for a positional argument.
    pub long: Option<&'static str>,
    /// Its short option letter, without `-`.
    pub short: Option<char>,
    /// The name of its value in help and messages, or of the argument
    /// itself for a positional one.
    pub value_name: &'static str,
    /// What it does, in one paragraph.
    pub help: &'static str,
    /// What it is given as.
    pub action: Action,
    /// What its value must be.
    pub value: Value,
    /// Whether it must be given.
    pub required: bool,
    /// The value it has when it is not given.
    pub default: Option<&'static str>,
    /// Arguments that must be given with it.
    pub requires: &'static [&'static str],
    /// Arguments that may not be given with it; the relation holds both
    /// ways.
    pub conflicts: &'static [&'static str],
    /// It must be given unless one of these is.
    pub required_unless: &'static [&'static str],
}

impl Arg {
    const fn base(id: &'static str, value_name: &'static str, help: &'static str, action: Action) -> Self {
        Self {
            id,
            long: None,
            short: None,
            value_name,
            help,
            action,
            value: Value::Text,
            required: false,
            default: None,
            requires: &[],
            conflicts: &[],
            required_unless: &[],
        }
    }

    /// A required positional argument of text.
    pub const fn positional(id: &'static str, value_name: &'static str, help: &'static str) -> Self {
        Self { required: true, ..Self::base(id, value_name, help, Action::Positional) }
    }

    /// A positional argument taking the remaining values, perhaps none.
    pub const fn positionals(id: &'static str, value_name: &'static str, help: &'static str) -> Self {
        Self::base(id, value_name, help, Action::Positionals)
    }

    /// An option with one value of text, `--long <VALUE_NAME>`.
    pub const fn option(id: &'static str, long: &'static str, value_name: &'static str, help: &'static str) -> Self {
        Self { long: Some(long), ..Self::base(id, value_name, help, Action::Set) }
    }

    /// An option without a value, `--long`.
    pub const fn flag(id: &'static str, long: &'static str, help: &'static str) -> Self {
        Self { long: Some(long), ..Self::base(id, "", help, Action::Flag) }
    }

    /// The same option, given any number of times.
    pub const fn many(self) -> Self {
        Self { action: Action::Append, ..self }
    }

    /// The same flag, counted each time it is given.
    pub const fn counted(self) -> Self {
        Self { action: Action::Count, ..self }
    }

    /// The same option, also given as `-short`.
    pub const fn short(self, short: char) -> Self {
        Self { short: Some(short), ..self }
    }

    /// The same argument, with its value checked as `value`.
    pub const fn value(self, value: Value) -> Self {
        Self { value, ..self }
    }

    /// The same argument, required.
    pub const fn required(self) -> Self {
        Self { required: true, ..self }
    }

    /// The same argument, with a value when it is not given.
    pub const fn default(self, default: &'static str) -> Self {
        Self { default: Some(default), ..self }
    }

    /// The same argument, given only with each of `ids`.
    pub const fn requires(self, ids: &'static [&'static str]) -> Self {
        Self { requires: ids, ..self }
    }

    /// The same argument, never given with any of `ids`.
    pub const fn conflicts(self, ids: &'static [&'static str]) -> Self {
        Self { conflicts: ids, ..self }
    }

    /// The same argument, required unless one of `ids` is given.
    pub const fn required_unless(self, ids: &'static [&'static str]) -> Self {
        Self { required_unless: ids, ..self }
    }

    /// Whether it is positional rather than an option.
    pub const fn is_positional(&self) -> bool {
        matches!(self.action, Action::Positional | Action::Positionals)
    }

    /// Whether it is an option that takes a value.
    pub const fn takes_value(&self) -> bool {
        matches!(self.action, Action::Set | Action::Append)
    }

    /// How messages name it: `--output <OUTPUT>`, `--walk`,
    /// `--verbose...`, `<INPUT>` or `[FILES]...`.
    pub fn display(&self) -> String {
        match (self.action, self.long) {
            (Action::Positional, _) => format!("<{}>", self.value_name),
            (Action::Positionals, _) => format!("[{}]...", self.value_name),
            (Action::Count, Some(long)) => format!("--{long}..."),
            (Action::Flag, Some(long)) => format!("--{long}"),
            (_, Some(long)) => format!("--{long} <{}>", self.value_name),
            (_, None) => format!("-{} <{}>", self.short.unwrap_or('?'), self.value_name),
        }
    }
}
