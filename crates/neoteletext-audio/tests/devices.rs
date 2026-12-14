//! Several devices on one channel in the engine's own receiver
//! (`neoteletext-common/docs/script-api.md` section 3.5.2, "Several devices
//! on one channel", and section 3.5.13, gap M6; DEC-7904 items 6 and 14;
//! TODO-7831). Before it the receiver held one local sound a channel, and a
//! second start on the channel replaced the first.

#![cfg(all(feature = "synth7", feature = "tapeecho"))]
#![allow(clippy::indexing_slicing, clippy::unwrap_used, reason = "a test reports a failure by panicking")]

use neoteletext_audio::port::{LocalStart, SoundFormat, SoundId, Start, VoiceSink};
use neoteletext_audio::receiver::{CHANNEL_DEVICE, DeviceRefusal, DeviceSlot, Receiver};
use neoteletext_audio::{Codec, local_charge};

/// The page the devices belong to.
const PAGE: u16 = 0x101;
/// Another page.
const OTHER_PAGE: u16 = 0x102;
/// The channel the devices share.
const CHANNEL: u8 = 1;
/// An effect's setup block (MIDI-23): input level 127 from channel 0
/// (controller 20), at tick 0.
const SETUP: [u8; 4] = [0x00, 0xB0, 20, 127];

/// What the sink was told of further devices.
#[derive(Default)]
struct Recorder {
    /// Devices started: channel, device, family.
    started: Vec<(u8, u16, u8)>,
    /// Banks given: channel, device, index, length.
    banks: Vec<(u8, u16, u8, usize)>,
    /// Devices ended: channel, device.
    ended: Vec<(u8, u16)>,
    /// The channels' own local sounds started.
    own: usize,
}

impl VoiceSink for Recorder {
    fn define(&mut self, _: SoundId, _: SoundFormat) {}
    fn samples(&mut self, _: SoundId, _: u32, _: &[i16]) {}
    fn forget(&mut self, _: SoundId) {}
    fn stream(&mut self, _: u8, _: SoundId, _: u32) {}
    fn stream_samples(&mut self, _: u8, _: SoundId, _: &[i16]) {}
    fn end_stream(&mut self, _: u8, _: SoundId) {}
    fn start(&mut self, _: u8, _: Start) {}
    fn stop(&mut self, _: u8, _: u16) {}
    fn gain(&mut self, _: u8, _: u8, _: u16) {}
    fn plays_local(&self) -> bool {
        true
    }
    fn local(&mut self, _: u8, _: LocalStart<'_>) {
        self.own += 1;
    }
    fn local_device_bank(&mut self, channel: u8, device: u16, index: u8, image: &[u8]) {
        self.banks.push((channel, device, index, image.len()));
    }
    fn local_device(&mut self, channel: u8, device: u16, start: LocalStart<'_>) {
        self.started.push((channel, device, start.family));
    }
    fn end_local_device(&mut self, channel: u8, device: u16, _: u16) {
        self.ended.push((channel, device));
    }
}

fn start(family: Codec, setup: &[u8]) -> LocalStart<'_> {
    LocalStart {
        sound: SoundId { handle: 0, generation: 0 },
        family: family.code(),
        variant: 0,
        option: 0,
        split: 0,
        gain: 100,
        fade_ms: 5,
        duck_percent: 100,
        setup,
    }
}

// Verifies gap M6 (script-api.md section 3.5.2): a channel holds several
// devices at once, each by its number, with their banks; a start under a
// number already held replaces only that device; each is listed and ended
// by its number; and none is the channel's own device 0. Fails on the old
// engine, which had no further devices.
#[test]
fn a_channel_holds_several_devices_each_by_its_number() {
    let mut arena = vec![0; 16 * 1024];
    let mut table = [DeviceSlot::EMPTY; 4];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    receiver.add_device_table(&mut table, &mut sink);
    assert_eq!(receiver.limits().local_devices, 4);
    receiver.open_page(Some(PAGE), &mut sink);

    let bank = [0_u8; 4_104];
    assert_eq!(receiver.start_device(CHANNEL, 7, start(Codec::synth7, &[]), &[&bank], &mut sink), Ok(()));
    assert_eq!(receiver.start_device(CHANNEL, 3, start(Codec::tapeecho, &SETUP), &[], &mut sink), Ok(()));
    assert_eq!(receiver.start_device(CHANNEL, 7, start(Codec::synth7, &[]), &[], &mut sink), Ok(()));
    assert_eq!(sink.started, [(CHANNEL, 7, 13), (CHANNEL, 3, 22), (CHANNEL, 7, 13)]);
    assert_eq!(sink.banks, [(CHANNEL, 7, 0, 4_104)]);
    assert_eq!(receiver.devices(CHANNEL).collect::<Vec<_>>(), [7, 3], "the restart replaced device 7 alone");
    assert_eq!(receiver.devices(0).count(), 0);

    let refused = receiver.start_device(CHANNEL, CHANNEL_DEVICE, start(Codec::synth7, &[]), &[], &mut sink);
    assert_eq!(refused, Err(DeviceRefusal::ChannelsOwn));
    assert_eq!(receiver.statistics().local_refused, 1);
    assert_eq!(sink.own, 0, "no further device touches the channel's own sound");

    assert!(receiver.end_device(CHANNEL, 3, 5, &mut sink));
    assert!(!receiver.end_device(CHANNEL, 3, 5, &mut sink));
    assert_eq!(sink.ended, [(CHANNEL, 3)]);
    assert_eq!(receiver.devices(CHANNEL).collect::<Vec<_>>(), [7]);
}

// Verifies gap M6 with RULE-60: a further device belongs to the page open
// when it started and ends when the page is left; with no page open, or
// with page sounds off, none starts.
#[test]
fn a_device_ends_with_its_page() {
    let mut arena = vec![0; 16 * 1024];
    let mut table = [DeviceSlot::EMPTY; 4];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    receiver.add_device_table(&mut table, &mut sink);
    assert_eq!(
        receiver.start_device(CHANNEL, 1, start(Codec::synth7, &[]), &[], &mut sink),
        Err(DeviceRefusal::NoPage)
    );
    receiver.open_page(Some(PAGE), &mut sink);
    receiver.start_device(CHANNEL, 1, start(Codec::synth7, &[]), &[], &mut sink).unwrap();
    receiver.start_device(2, 2, start(Codec::synth7, &[]), &[], &mut sink).unwrap();
    receiver.open_page(Some(OTHER_PAGE), &mut sink);
    assert_eq!(sink.ended, [(CHANNEL, 1), (2, 2)]);
    assert_eq!(receiver.devices(CHANNEL).count() + receiver.devices(2).count(), 0);
    receiver.set_page_sounds(false, &mut sink);
    assert_eq!(
        receiver.start_device(CHANNEL, 1, start(Codec::synth7, &[]), &[], &mut sink),
        Err(DeviceRefusal::NoPage)
    );
}

// Verifies gap M6 with DEC-7888 item 2: on a port with no clock every
// device's charge counts toward its capacity, the further devices with the
// channels' own; the port's table, sized from its memory, is the only
// other bound, and a full table refuses.
#[test]
fn every_device_counts_toward_the_capacity_and_the_table_is_the_ports() {
    let synth7 = local_charge(Codec::synth7).unwrap();
    let mut arena = vec![0; 16 * 1024];
    let mut table = [DeviceSlot::EMPTY; 2];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    receiver.add_device_table(&mut table, &mut sink);
    receiver.open_page(Some(PAGE), &mut sink);
    receiver.set_local_capacity(Some(synth7 * 2));
    receiver.start_device(0, 1, start(Codec::synth7, &[]), &[], &mut sink).unwrap();
    receiver.start_device(0, 2, start(Codec::synth7, &[]), &[], &mut sink).unwrap();
    // A restart of a held device replaces its charge rather than adding.
    receiver.start_device(0, 2, start(Codec::synth7, &[]), &[], &mut sink).unwrap();
    assert_eq!(receiver.start_device(1, 3, start(Codec::synth7, &[]), &[], &mut sink), Err(DeviceRefusal::Capacity));
    receiver.set_local_capacity(None);
    assert_eq!(receiver.start_device(1, 3, start(Codec::synth7, &[]), &[], &mut sink), Err(DeviceRefusal::TableFull));
    assert_eq!(receiver.statistics().local_refused, 2);
    const { assert!(DeviceSlot::BYTES > 0) };
}

// Verifies Receiver::take_device_table, the counterpart of take_arena
// (TODO-7831): the port is given its table back empty, the receiver it came
// from refuses a further device after, and the table lent to the next
// receiver holds devices again. The browser's engines, made one after
// another, hand the table back to their spare pool this way (TODO-7448).
#[test]
fn the_device_table_is_given_back_empty_for_the_next_receiver() {
    let mut first_arena = vec![0; 16 * 1024];
    let mut table = [DeviceSlot::EMPTY; 2];
    let mut sink = Recorder::default();
    let mut first = Receiver::<8, 2>::new(&mut first_arena);
    first.add_device_table(&mut table, &mut sink);
    first.open_page(Some(PAGE), &mut sink);
    first.start_device(CHANNEL, 1, start(Codec::synth7, &[]), &[], &mut sink).unwrap();
    let taken = first.take_device_table();
    assert_eq!(taken.len(), 2);
    assert!(taken.iter().all(|slot| *slot == DeviceSlot::EMPTY), "the table comes back empty");
    assert_eq!(first.limits().local_devices, 0);
    assert_eq!(
        first.start_device(CHANNEL, 2, start(Codec::synth7, &[]), &[], &mut sink),
        Err(DeviceRefusal::TableFull)
    );
    assert!(sink.ended.is_empty(), "taking the table tells no sink");

    let mut second_arena = vec![0; 16 * 1024];
    let mut second = Receiver::<8, 2>::new(&mut second_arena);
    second.add_device_table(taken, &mut sink);
    second.open_page(Some(PAGE), &mut sink);
    assert_eq!(second.start_device(CHANNEL, 1, start(Codec::synth7, &[]), &[], &mut sink), Ok(()));
    assert_eq!(second.devices(CHANNEL).collect::<Vec<_>>(), [1]);
}
