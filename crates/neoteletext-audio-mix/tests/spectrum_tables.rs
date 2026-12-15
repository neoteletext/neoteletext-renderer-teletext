//! The octave band meter's filter tables against their generator
//! (REQ-8320, DEC-8301 item 3.2, REQ-GEN-016: the coefficients are computed
//! by a program, never by hand).

#[path = "../examples/spectrum_tables.rs"]
#[allow(dead_code, reason = "the generator's `main` prints what the test compares")]
mod generator;

#[test]
fn the_band_tables_are_what_their_generator_writes() {
    assert_eq!(generator::source(), include_str!("../src/mixer/spectrum/tables.rs"));
}
