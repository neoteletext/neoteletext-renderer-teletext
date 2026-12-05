//! synth808: the eleven voice circuits of a drum machine, struck from MIDI
//! notes and rendered to 16-bit mono samples at 48,000 Hz.
//!
//! Which instrument it models is said in
//! `neoteletext-common/docs/audio/synthesizers.md`. It is codec 21 of the
//! audio profile, the next code free after synth303's 20 (DEC-7774 item 6;
//! the effects' proposal DEC-7769 takes 22 to 24), and family code 21 of a
//! page's rules, which read its 22 knobs (`interface::PARAMETERS`); a page
//! plays it as a local sound (`crate::local`), and its interface, drum map
//! and messages are `neoteletext-common/docs/audio/synth808.md` (TODO-7785).
//!
//! # The instrument
//!
//! Eleven circuits, each of which sounds one note at a time and all of
//! which sound at once; a new hit strikes its circuit again without
//! emptying what the circuit does not empty, so that a bass drum struck
//! while it rings rings on with the new stroke added (there is no
//! "machine gun"). Five have a switch, which the note sets for its hit.
//!
//! - **Bass drum** (`bass`): a bridged-T resonator, its equations those of
//!   its parts (`resonator`), at 130 Hz for the 5 ms the pitch
//!   transistor shorts part of it and then at 49.4 Hz, sighing from about
//!   60 Hz over the first tenth of a second; BD DECAY sets the feedback
//!   that holds it ringing, BD TONE a low-pass.
//! - **Snare**: two resonators at 250 and 499 Hz, mixed by SD TONE, and
//!   white noise through an amplifier the snappy envelope opens and a
//!   high-pass at 2.75 kHz.
//! - **Toms and congas**: a bridged-T each whose decay depends on one
//!   capacitor (211, 133 and 102 ms to a tenth), tuned by TUNING; two
//!   germanium diodes sweep the pitch down while the swing is large, by
//!   2 % on a plain note and 20 % on an accented one; the toms add a burst
//!   of the "pink" noise.
//! - **Rim shot and claves**: resonators at 450 Hz and 1.77 kHz through a
//!   swing-type amplifier that switches hard; the claves' resonator at
//!   2.5 kHz held just below oscillation and ended by the output's mute
//!   33 ms after the trigger.
//! - **Hand clap and maracas**: band-passed noise through a
//!   transconductance amplifier whose control current is a sawtooth of
//!   three teeth 12.9 ms apart within a 30.7 ms window and a last charge
//!   at its end; an accented clap lasts longer and opens a reverb
//!   amplifier. The maracas: high-passed noise, 25 to 35 ms long.
//! - **The metal source** (`metal`): six square-wave oscillators that run
//!   all the time (205, 369, 304, 521, 800 and 540 Hz), split by two
//!   band-passes at 3.4 and 6.9 kHz. The **cowbell** gates the 800 and
//!   540 Hz oscillators with its envelope through a band-pass at 861 Hz;
//!   the **cymbal** puts the bands through three swing-type amplifiers
//!   with envelopes of their own, three high-passes and CY TONE; the
//!   **hi-hats** take the upper band through a swing-type amplifier and a
//!   high-pass each, and a closed hat cuts an open one as a fade with a
//!   time constant of 47 ms.
//!
//! The circuits are modelled from their schematics' parts where the
//! derivation reproduces the circuit simulation, and fitted to the
//! simulation where it does not (each constant says which): the envelope
//! networks and the swing-type amplifiers are taken as their simulated
//! behaviour, not solved as transistors. The output is the eleven
//! circuits' sum, each at its own simulated output level, through the
//! common layer's volume (`OUTPUT_GAIN` says the scale).
//!
//! Every voice runs at four times the output rate ((`law::OVERSAMPLING`))
//! and the sum is decimated once. What aliasing leaves was measured
//! against the same hits rendered at eight times the rate (an accented
//! hit with the knobs at 12 o'clock, 0.68 s, the spectra below 20 kHz):
//! the difference, which bounds the aliasing and holds the other effects
//! of the rate besides, is 33 dB below the voice's power for the closed
//! hat and the rim shot, 36 dB for the claves, 44 dB for the cymbal and
//! the open hat, 47 dB for the high conga, 51 dB for the cowbell and the
//! bass drum (whose own aliasing is nothing: 51 dB is the measure's
//! floor). At twice the output rate the same differences were 20 dB for
//! the closed hat and 23 dB for the rim shot and claves, which is why the
//! rate is four times.
//!
//! # How it is played
//!
//! The instrument has no MIDI and no memory for sounds; its own sequencer
//! is not part of this. It is played here on the common layer of every
//! synthesizer (`midi-architecture.md`, MIDI-84 to MIDI-92), every channel
//! being the one instrument, with these choices of the synth808 writer's
//! brief (DEC-7774 item 6):
//!
//! - **The drum map**: the General MIDI percussion keys of
//!   [`patch::drum_of_key`]; a note of another key is passed over and
//!   counted. A note off, and a note on of velocity 0, changes nothing:
//!   the voices are one-shot.
//! - **Accent** is a note on of velocity [`patch::ACCENT_VELOCITY`] or
//!   more, each note carrying its own (the machine has one accent for
//!   every voice of a step). The trigger the circuits are struck with is
//!   then the bus's level at ACCENT LEVEL, 4.2 to 13.7 V, and 4.28 V
//!   unaccented (`law::trigger_millivolts`); the cowbell, cymbal and
//!   hats take the mapping of `IC2a` of it, 6.8 to 14.07 V
//!   (`law::voicing_millivolts`). Velocity gives nothing finer: the
//!   instrument has two levels.
//! - **The panel** is 22 controllers ([`patch::CONTROLLERS`]), and a patch
//!   their 22 bytes ([`Patch`]); a program change takes patch `program` of
//!   the sound's one bank. Controller 7 is MASTER VOLUME, at the common
//!   layer's law.
//! - **Pitch bend, the sustain pedal, all notes off and reset all
//!   controllers** are taken, as the common layer requires, and change
//!   nothing the voices have; all sound off fades every voice out over
//!   5.3 ms and empties it.
//!
//! `midi::Midi` is the instrument the receiver plays; [`interface`] is
//! what the server needs, with no synthesis.
//!
//! # Whose work this is
//!
//! It is written under the clean-room procedure of DEC-6428 and DEC-7017,
//! from the specification filed with the instrument's documents (Roland's
//! service notes of 1981 and their schematics, the parts' data sheets,
//! Werner, Abel and Smith's papers on the bass drum and the cymbal) and
//! the ngspice simulations of the schematics filed beside it, with no code
//! and no table from any emulator or plug-in. Each constant names its
//! source where it is defined.
//!
//! # What is not here, or is weaker than the instrument
//!
//! - **The swing-type amplifiers** are a straight-line switch between the
//!   envelope and nothing (`law::swing`), and their levels in the cymbal
//!   are trimmed to the simulation's bands; the transistors themselves
//!   are not solved.
//! - **The envelopes of the cymbal, cowbell and hats** are their RC
//!   networks with loads fitted to the simulation; the cowbell's gates
//!   and the hats' timer transistors are fitted lines.
//! - **The bass drum's sigh and the toms' diode sweep** are fitted curves,
//!   not the transistor's leakage and the diodes' law (which no document
//!   gives: specification open question 4).
//! - **The maracas** are set to the service notes' table: no simulation of
//!   them is filed. The mid and high toms and congas were not simulated;
//!   their parts give the service notes' tuning.
//! - **The mixer's resistors** are not legible (open question 11): each
//!   circuit is summed at its own simulated output.
//! - **The potentiometers' tapers and directions** are assumed (open
//!   question 10): A as (32^x - 1)/31, B linear, C the reverse of A, and
//!   every knob clockwise for more.
//! - **Every machine's own spread** of the oscillators' frequencies and
//!   the parts' tolerances is left out: the typical values throughout.
//!
//! # What it costs
//!
//! Every circuit sounding at once renders 8 times faster than real time
//! on one core of a 3.7 GHz Intel Core i9-10900KF (measured 5 December
//! 2026); a circuit
//! that has died away costs nothing until it is struck, and the six
//! oscillators run always.

#[cfg(feature = "synth808")]
mod bass;
#[cfg(feature = "synth808")]
mod clap;
#[cfg(feature = "synth808")]
mod cymbal;
#[cfg(feature = "synth808")]
mod engine;
#[cfg(feature = "synth808")]
mod hats;
pub mod interface;
#[cfg(feature = "synth808")]
pub mod law;
#[cfg(feature = "synth808")]
mod metal;
#[cfg(feature = "synth808")]
pub mod midi;
pub mod patch;
#[cfg(feature = "synth808")]
mod resonator;
#[cfg(feature = "synth808")]
mod rim;
#[cfg(feature = "synth808")]
mod snare;
#[cfg(feature = "synth808")]
mod tom;

#[cfg(feature = "synth808")]
pub use engine::{OUTPUT_GAIN, Probe, Synth808};
pub use patch::{Circuit, Drum, PATCH_BYTES, Patch, PatchFault};
