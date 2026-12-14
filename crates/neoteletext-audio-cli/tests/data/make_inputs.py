"""Writes the Standard MIDI Files the render tests play, as they are
committed beside this script. Run it with `python3 make_inputs.py` here.

Each file is format 0, one track, so that the engine's own render
examples, which read the first track alone, played the same events when
the reference renders were made. The format is the MIDI Manufacturers
Association's "Standard MIDI Files 1.0" (RP-001).
"""

import struct

DIVISION = 96  # ticks a quarter note


def quantity(value):
    """A variable-length quantity (SMF, "Conventions")."""
    out = [value & 0x7F]
    value >>= 7
    while value:
        out.append(0x80 | (value & 0x7F))
        value >>= 7
    return bytes(reversed(out))


def smf(events, end):
    """A format-0 file of `events`, (tick, bytes) in order, ended at `end`."""
    track = b""
    now = 0
    for tick, data in events:
        track += quantity(tick - now) + data
        now = tick
    track += quantity(end - now) + b"\xff\x2f\x00"
    header = b"MThd" + struct.pack(">IHHH", 6, 0, 1, DIVISION)
    return header + b"MTrk" + struct.pack(">I", len(track)) + track


def tempo(microseconds):
    return b"\xff\x51\x03" + microseconds.to_bytes(3, "big")


def on(key, velocity, channel=0):
    return bytes([0x90 | channel, key, velocity])


def off(key, channel=0):
    return bytes([0x80 | channel, key, 0])


def control(number, value, channel=0):
    return bytes([0xB0 | channel, number, value])


def bend(value, channel=0):
    return bytes([0xE0 | channel, value & 0x7F, value >> 7])


def sysex(after_start):
    """A system exclusive event: F0, its length, the bytes after F0."""
    return b"\xf0" + quantity(len(after_start)) + after_start


def asid(registers):
    """An ASID register data message, `registers` by ASID ID: the mask of
    IDs present and of high bits, seven IDs a byte, then the low seven
    bits of each value in ID order."""
    mask = [0, 0, 0, 0]
    high = [0, 0, 0, 0]
    data = b""
    for ident in sorted(registers):
        value = registers[ident]
        mask[ident // 7] |= 1 << (ident % 7)
        if value & 0x80:
            high[ident // 7] |= 1 << (ident % 7)
        data += bytes([value & 0x7F])
    return bytes([0x2D, 0x4E] + mask + high) + data + b"\xf7"


# A monophonic line: an accent, a slide (a note on while one is held), a
# pitch bend and a tempo change.
MONO = smf(
    [
        (0, tempo(500_000)),
        (0, on(36, 80)),
        (48, off(36)),
        (48, on(43, 110)),
        (96, on(45, 80)),
        (120, off(43)),
        (144, off(45)),
        (144, tempo(400_000)),
        (150, bend(0x2800)),
        (192, bend(0x2000)),
        (192, on(36, 100)),
        (240, off(36)),
    ],
    288,
)

# Chords: three notes, the modulation wheel, the sustain pedal over their
# release, and a last note.
POLY = smf(
    [
        (0, on(60, 90)),
        (0, on(64, 90)),
        (0, on(67, 90)),
        (48, control(1, 64)),
        (96, control(64, 127)),
        (144, off(60)),
        (144, off(64)),
        (144, off(67)),
        (192, control(64, 0)),
        (192, control(1, 0)),
        (240, on(72, 120)),
        (300, off(72)),
    ],
    336,
)

# A bar of drums on the General MIDI keys, one accented.
DRUMS = smf(
    [
        (0, on(36, 127)),
        (12, off(36)),
        (24, on(42, 80)),
        (36, off(42)),
        (48, on(38, 90)),
        (60, off(38)),
        (72, on(42, 80)),
        (84, off(42)),
        (96, on(46, 100)),
        (108, off(46)),
        (120, on(39, 110)),
        (132, off(39)),
        (144, on(45, 90)),
        (156, off(45)),
    ],
    192,
)

# The sound chip, played as a tracker plays it: register writes. Voice 1 a
# sawtooth at about middle C, through the low-pass filter; then its gate
# off. IDs: 0 and 1 voice 1's frequency, 4 its attack and decay, 5 its
# sustain and release, 18 and 19 the cutoff, 20 resonance and routing, 21
# mode and volume, 22 voice 1's control register.
synth6581 = smf(
    [
        (0, sysex(asid({0: 0x67, 1: 0x11, 4: 0x09, 5: 0xA8, 18: 0x00, 19: 0x40, 20: 0xF1, 21: 0x1F, 22: 0x21}))),
        (48, sysex(asid({19: 0x60}))),
        (96, sysex(asid({0: 0xD6, 1: 0x1C}))),
        (144, sysex(asid({22: 0x20}))),
    ],
    192,
)

for name, data in [("mono.mid", MONO), ("poly.mid", POLY), ("drums.mid", DRUMS), ("synth6581.mid", synth6581)]:
    with open(name, "wb") as file:
        file.write(data)
