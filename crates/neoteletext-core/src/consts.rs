//! Every teletext constant, defined once (REQ-GEN-014).
//!
//! No other module may restate, round, bit-reverse or re-derive a teletext
//! value. Where a value exists in two forms, both are defined here side by
//! side with the conversion stated, and a test asserts that they agree.
//!
//! Sources are cited by clause or table of ETSI EN 300 706 V1.2.1 unless
//! another standard is named.

mod audio;
mod character_sets;
mod coding;
mod colour;
mod enhancement_packets;
mod geometry;
mod inventory;
mod link;
mod object_pages;
mod packet_layout;
mod packets;
mod pages;
mod script;
mod signal;
mod sound_file;
mod spacing_attributes;
// Named in animation.md ANIM-1 as `consts::timing`, so the path is public.
pub mod timing;
mod triplets;

pub use audio::*;
pub use character_sets::*;
pub use coding::*;
pub use colour::*;
pub use enhancement_packets::*;
pub use geometry::*;
pub use inventory::*;
pub use link::*;
pub use object_pages::*;
pub use packet_layout::*;
pub use packets::*;
pub use pages::*;
pub use script::*;
pub use signal::*;
pub use sound_file::*;
pub use spacing_attributes::*;
pub use timing::*;
pub use triplets::*;

#[cfg(test)]
mod tests;
