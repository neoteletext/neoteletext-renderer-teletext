//! The time stretcher's crossfade table against its generator (REQ-8311, DEC-8301
//! item 1.5, REQ-GEN-016: the table is computed by a program, never by
//! hand).

#[path = "../examples/stretch_tables.rs"]
#[allow(dead_code, reason = "the generator's `main` prints what the test compares")]
mod generator;

#[test]
fn the_crossfade_table_is_what_its_generator_writes() {
    assert_eq!(generator::source(), include_str!("../src/stretch/tables.rs"));
}
