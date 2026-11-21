//! neottx's command line, from arbitrary arguments (REQ-CLI-001,
//! REQ-TST-040; DEC-7168 item 3): the bytes are split into arguments at
//! each zero byte, as a command line's arguments are separated, and read
//! as neottx reads its own. No input may panic, and whatever is printed
//! instead of running is whole lines: help ends with a line feed, and a
//! usage error starts with `error: ` and ends with the pointer to `--help`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;

fuzz_target!(|data: &[u8]| {
    let arguments = data.split(|&byte| byte == 0).map(|argument| OsString::from_vec(argument.to_vec()));
    if let Some((text, error)) = neoteletext_cli::read_command_line(arguments) {
        assert!(text.ends_with('\n'), "{text:?}");
        if error && text.starts_with("error: ") {
            assert!(text.ends_with("For more information, try '--help'.\n"), "{text:?}");
        }
    }
});
