//! Several devices on one channel (`neoteletext-common/docs/script-api.md`
//! section 3.5.2, "Several devices on one channel", and section 3.5.13,
//! gap M6; DEC-7904 item 6).
//!
//! A channel's own local sound, device 0, is the one a play starts
//! (RULE-60), the one a rule's `LOCAL_MIDI` reaches (RULE-21) and the one
//! [`Receiver::local_sound`] names. Beside it a channel holds any number of
//! further devices, numbered from 1 by their starter (a page's script names
//! each by its local id), summed into the channel's strip by the sink: the
//! channel's gain, fade and ducking act on their sum, and an effect hears
//! the channel as one source. A further device belongs to the page open
//! when it started, as a local sound does, and ends with it.
//!
//! The receiver holds no allocator, so the further devices are kept in a
//! table its port lends it ([`Receiver::add_device_table`]), sized from the
//! port's memory as its store is ([`DeviceSlot::BYTES`]): no count of
//! devices is set by the receiver (DEC-7904 item 14). Each device is
//! charged as a local sound is ([`crate::local_charge`]), and on a port
//! with no clock the sum of every device's charge, the channels' own and
//! the further ones together, is held to the port's capacity (DEC-7888
//! item 2).

use super::{Receiver, bump};
use crate::control::fade;
use crate::port::{LocalStart, VoiceSink};
use crate::{CHANNELS, Codec, MOST_BANKS};

/// The device number of a channel's own local sound, the one a play starts
/// and a rule reaches (`neoteletext_rules::table::CHANNEL_DEVICE`). A
/// further device is numbered from 1.
pub const CHANNEL_DEVICE: u16 = 0;

/// One place in a port's table of further devices ([`Receiver::add_device_table`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DeviceSlot {
    held: Option<Held>,
}

/// A further device the table holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Held {
    /// Its audio channel.
    channel: u8,
    /// Its number on the channel, from 1.
    device: u16,
    /// What it costs the thread that renders it ([`crate::local_charge`]).
    charge: u64,
}

impl DeviceSlot {
    /// A place holding no device.
    pub const EMPTY: Self = Self { held: None };
    /// The bytes one place takes, for a port sizing its table from memory.
    pub const BYTES: usize = size_of::<Self>();
}

/// Why a further device was not started. Each refusal is also counted in
/// [`super::Statistics::local_refused`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeviceRefusal {
    /// Device [`CHANNEL_DEVICE`] is the channel's own, which a play starts
    /// (RULE-60), not this.
    ChannelsOwn,
    /// The channel is past the last, or past the sink's channels
    /// (REQ-AUD-016).
    Channel,
    /// No page is open, or the viewer turned page sounds off: a device
    /// belongs to the page open when it starts (RULE-60, REQ-AUD-012).
    NoPage,
    /// The sink plays no local sound, or the family is no local sound's
    /// (it has no charge).
    NotLocal,
    /// On a port with no clock, its charge and every other device's would
    /// pass the port's capacity (DEC-7888 item 2).
    Capacity,
    /// Every place of the port's table holds a device: the port's memory,
    /// not a count the receiver sets.
    TableFull,
}

impl<'a, const OBJECTS: usize, const SLOTS: usize> Receiver<'a, OBJECTS, SLOTS> {
    /// Lends the receiver `table` to hold further devices in, sized from
    /// the port's memory ([`DeviceSlot::BYTES`]); its length is published
    /// as [`crate::ReceiverLimits::local_devices`]. Every further device the
    /// receiver held in a table lent before is ended first.
    pub fn add_device_table(&mut self, table: &'a mut [DeviceSlot], sink: &mut dyn VoiceSink) {
        self.end_devices(sink);
        table.fill(DeviceSlot::EMPTY);
        self.devices = table;
    }

    /// The table lent by [`Receiver::add_device_table`], given back to the
    /// port, which may lend it to the next receiver, as
    /// [`Receiver::take_arena`] gives back the arena. Every further device
    /// is forgotten without telling a sink (the receiver is being given up
    /// with its sink), the table comes back empty, and the receiver is left
    /// with no table, so a device started after is refused
    /// ([`DeviceRefusal::TableFull`]).
    #[must_use]
    pub fn take_device_table(&mut self) -> &'a mut [DeviceSlot] {
        self.forget_devices();
        core::mem::take(&mut self.devices)
    }

    /// Starts device `device`, from 1, on audio channel `channel` beside
    /// whatever the channel plays (gap M6): the sink is given its banks
    /// (`banks`, at most [`MOST_BANKS`], each through
    /// [`VoiceSink::local_device_bank`]) and then its start
    /// ([`VoiceSink::local_device`]), and sums it into the channel's strip.
    /// A device already started under the same number on the channel is
    /// replaced. It belongs to the page open now and ends when that page is
    /// left ([`Receiver::end_local_sounds`] and a change of page).
    ///
    /// # Errors
    /// A [`DeviceRefusal`] saying why, each counted in
    /// [`super::Statistics::local_refused`]; nothing is sent to the sink.
    pub fn start_device(
        &mut self,
        channel: u8,
        device: u16,
        start: LocalStart<'_>,
        banks: &[&[u8]],
        sink: &mut dyn VoiceSink,
    ) -> Result<(), DeviceRefusal> {
        let place = self.admit_device(channel, device, start.family, &*sink);
        let (place, charge) = match place {
            Ok(admitted) => admitted,
            Err(refusal) => {
                bump(&mut self.statistics.local_refused);
                return Err(refusal);
            }
        };
        if let Some(slot) = self.devices.get_mut(place) {
            slot.held = Some(Held { channel, device, charge });
        }
        for (index, image) in (0_u8..).zip(banks.iter().take(MOST_BANKS)) {
            sink.local_device_bank(channel, device, index, image);
        }
        sink.local_device(channel, device, start);
        Ok(())
    }

    /// Ends device `device` on audio channel `channel` with a fade of
    /// `fade_ms` (at least [`crate::MIN_FADE_MS`]): its notes are released
    /// and it leaves the channel's strip ([`VoiceSink::end_local_device`]).
    /// Answers whether it was held.
    pub fn end_device(&mut self, channel: u8, device: u16, fade_ms: u16, sink: &mut dyn VoiceSink) -> bool {
        let found = self
            .devices
            .iter_mut()
            .find(|slot| slot.held.is_some_and(|held| held.channel == channel && held.device == device));
        let Some(slot) = found else { return false };
        slot.held = None;
        sink.end_local_device(channel, device, fade(fade_ms));
        true
    }

    /// The further devices audio channel `channel` holds, by number, in
    /// the order of the table's places.
    pub fn devices(&self, channel: u8) -> impl Iterator<Item = u16> + '_ {
        self.devices
            .iter()
            .filter_map(|slot| slot.held)
            .filter(move |held| held.channel == channel)
            .map(|held| held.device)
    }

    /// Ends every further device: its page was left, or the receiver
    /// starts over.
    pub(super) fn end_devices(&mut self, sink: &mut dyn VoiceSink) {
        for slot in self.devices.iter_mut() {
            if let Some(held) = slot.held.take() {
                sink.end_local_device(held.channel, held.device, crate::MIN_FADE_MS);
            }
        }
    }

    /// Forgets every further device without telling the sink, which has
    /// already dropped them.
    pub(super) fn forget_devices(&mut self) {
        self.devices.fill(DeviceSlot::EMPTY);
    }

    /// What the further devices cost together, all but device `except` on
    /// its channel, which a start replaces.
    pub(super) fn devices_charge(&self, except: Option<(u8, u16)>) -> u64 {
        self.devices
            .iter()
            .filter_map(|slot| slot.held)
            .filter(|held| except != Some((held.channel, held.device)))
            .map(|held| held.charge)
            .fold(0, u64::saturating_add)
    }

    /// The place device `device` on `channel` would take, and its charge;
    /// or why it may not start.
    fn admit_device(
        &self,
        channel: u8,
        device: u16,
        family: u8,
        sink: &dyn VoiceSink,
    ) -> Result<(usize, u64), DeviceRefusal> {
        if device == CHANNEL_DEVICE {
            return Err(DeviceRefusal::ChannelsOwn);
        }
        if channel >= CHANNELS || channel >= sink.channels() {
            return Err(DeviceRefusal::Channel);
        }
        if self.opened.is_none() || !self.page_sounds {
            return Err(DeviceRefusal::NoPage);
        }
        let charge = Codec::from_code(family).and_then(crate::local_charge).filter(|_| sink.plays_local());
        let Some(charge) = charge else { return Err(DeviceRefusal::NotLocal) };
        let own = self.local.iter().flatten().map(|&sound| self.charge(sound)).fold(0, u64::saturating_add);
        let others = own.saturating_add(self.devices_charge(Some((channel, device))));
        if self.local_capacity.is_some_and(|capacity| others.saturating_add(charge) > capacity) {
            return Err(DeviceRefusal::Capacity);
        }
        let same = self
            .devices
            .iter()
            .position(|slot| slot.held.is_some_and(|held| held.channel == channel && held.device == device));
        let place = same.or_else(|| self.devices.iter().position(|slot| slot.held.is_none()));
        place.map(|place| (place, charge)).ok_or(DeviceRefusal::TableFull)
    }
}
