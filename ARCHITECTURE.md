# neoteletext — Architecture

This document describes how the code of neoteletext is divided into layers, what each layer owns, how data flows between them, and the rules that keep them apart.

- The specification in `docs/spec/` is the authority. This document explains how the requirements are organised in code.
- The layer rules here are made mandatory by REQ-ARCH-011.
- Where this document and the specification disagree, the specification wins, and this document shall be corrected.

---

## 1. The idea in one paragraph

Every source of teletext becomes the same thing: a 42-byte packet. The sources include broadcast recordings, raw video samples, page files and web servers. From there, one decoder builds stored pages. A pure function turns a stored page into a grid of cells, and another pure function turns a row of cells into palette indices in a buffer the port supplies.

Everything below the application layer is free of input and output ("sans-IO"). It is also free of the operating system (`no_std`) and of hidden state. That is what makes it portable to every target, fuzzable, and safe to sandbox.

---

## 2. The layers

Dependencies point **downward only**. A layer may use the layers below it and the cross-cutting modules. It may never use a layer above it.

```
 ┌───────────────────────────────────────────────────────────────────────────┐
 │ L9  Applications & ports      neottx CLI · WASM host · ports              │  std / platform
 ├───────────────────────────────────────────────────────────────────────────┤
 │ L8  Platform interface        traits: DataSource · Transport · Clock ·      │  the port boundary
 │                               Keys                                          │
 ├───────────────┬───────────────────────────────────────────────────────────┤
 │ L7  Web user  │ URL parser · origin · HTTP/1.1 · WebSocket ·                │  sans-IO, no_std
 │     agent     │ viewer state · cache · descriptor · channels                │
 ├───────────────┴───────────────────────────────────────────────────────────┤
 │ L6  Interaction               viewer FSM · navigation · history · input ·   │  no_std
 │                               status area                                   │
 ├───────────────────────────────────────────────────────────────────────────┤
 │ L5  Output adapters           pixel formats · PNG/PPM · text/ANSI (sanitised)│  helpers no_std
 ├───────────────────────────────────────────────────────────────────────────┤
 │ L4  Rendering                 cell raster · row renderer · palette ·        │  no_std, pure
 │                               glyph data, G3 included · change tracking ·   │
 │                               resolved colour mode                          │
 ├───────────────────────────────────────────────────────────────────────────┤
 │ L3  Presentation model        charset resolution · Level 1 row machine ·    │  no_std, pure
 │                               double height · Level 1.5 walk · colour map · │
 │                               Level 2.5/3.5 walk · objects ·                │
 │                               → CELL GRID                                   │
 ├───────────────────────────────────────────────────────────────────────────┤
 │ L2  Acquisition               magazine FSMs · page lifecycle · page store · │  no_std, no alloc
 │                               magazine data · service data · stats · events │
 ├───────────────────────────────────────────────────────────────────────────┤
 │ L1  Packet decoding           MRAG · header · rows · X/26 · X/27 · X/28 ·   │  no_std, pure
 │                               M/29 · 8/30  → typed Decoded                  │
 ├───────────────────────────────────────────────────────────────────────────┤
 │ L0  Ingress                   T42 variants · TS/PES demux · V4L2 sliced ·   │  no_std readers
 │     (bytes → Packet)          raw VBI → SLICER · TTI/EP1/edit.tf → ENCODER  │
 ├───────────────────────────────────────────────────────────────────────────┤
 │ Foundation                    constants · parity · Hamming 8/4, 24/18 ·     │  no_std, const tables
 │                               CRC · bit reversal · fixed collections · types│
 └───────────────────────────────────────────────────────────────────────────┘
   Cross-cutting (usable by every layer; depend only on Foundation):
   Security policy · Configuration & profiles · Diagnostics & state-machine trace
```

The Web user agent (L7) sits beside the lower layers rather than above them in the usual sense. It only hands bytes to the Ingress layer (L0), and receives requests from the Interaction layer (L6) through events that the application passes on (section 4.4). From the decoding layers it takes only `packet` in L1: the packet value, a packet's address and kind, and rebuilding and cross-checking a packet. It uses nothing above L1 (section 9, DEC-2118).

---

## 3. What each layer owns

Each module named below is one concept. Since the reorganisation of 24 October 2026 (`docs/spec/design/reorganisation-2026-10-24.md`), a module with parts is a file of its own name holding the concept's spine (the type, its construction and the `mod` lines) beside a directory of that name holding the parts, one concept per file, in the 2018 layout (no `mod.rs`); section 7 gives one sentence per directory. A module's unit tests are its `tests.rs`, declared `#[cfg(test)] mod tests;` as the parent's last item. The module names, and so the layer table of section 9, are unchanged, and every public path is kept by re-exports.

### Foundation — `neoteletext-core::{consts, ecc, limits, types}`

- **Owns:**
  - every teletext constant, each defined once (REQ-GEN-014), with both bit orders side by side where two exist;
  - in `limits`, every number of area NUM, written once (REQ-NUM-031, decisions E.122 and E.130): magazines, page numbers, the null page address, the reserved and recommended page numbers, the counts (2,022 page numbers, 800 keyable, 8,192 sub-codes, 8,190 sub-pages, 8,069 above 0079, 3,199 decimal, 3,120 decimal above 0079), the three sub-code layouts (a display page's; an enhancement data page's nnXs, Annex A.1; a data broadcasting page's, EN 300 708 clause 4.3.1.2), and the numbering `sub_code_of(place, count)` with its inverse `place_of`. It depends on nothing, not even the rest of the core, and has no feature gate, so the server and the browser take it from `neoteletext-core` with the default features off; `consts` re-exports the names it had before;
  - odd parity;
  - Hamming 8/4 and 24/18, with tables generated at compile time from the equations of EN 300 706;
  - the page checksum;
  - bit reversal;
  - the small shared types: `Magazine`, `PageNo`, `SubCode` and `Instant` (microseconds);
  - fixed-capacity collections.
- **Must not know about:** anything above it.
- **Requirements:** GEN-014, ECC.

### L0 Ingress — `neoteletext-formats`, `neoteletext-slicer`

- **Owns:** turning any byte or sample source into `Packet { bytes: [u8; 42], meta: PacketMeta }`. This covers:
  - T42 and its variants;
  - transport streams and elementary-stream demultiplexing;
  - Linux sliced records;
  - raw VBI samples, through the slicer;
  - page files (TTI, EP1, edit.tf addresses and screen dumps), through the page encoder, so that page files take the same path as broadcasts (REQ-ARCH-004);
  - format detection;
  - the links a page file's TTI Link Extension lines give a receiver (`links`, feature `pages`): each key's, page number's and text run's destination with its service resolved, and the row 24 the receiver draws (REQ-NAV-011), drawn by the same code as the encoder's broadcast row (decision E.108). `neoteletext-app::extras` and NeoTeletext's decoder both use it.
  - the text writer (`write_text`, feature `write-text`): Unicode text in any language to a page's codes and triplets, through the core's `charset` tables (section 4.6; REQ-2148, REQ-2214).
- **Must not know about:** rendering or the web; characters only through the core's `charset` tables, in the page encoder and the text writer.
- **Key types:** `Packet`, `PacketMeta`, `Reader` (streaming, fed bytes in any chunk size), `Encoder`.
- **Requirements:** INP, SLC, FSM-002.

### L1 Packet decoding — `neoteletext-core::packet`

- **Owns:** validated, typed fields of a single packet:
  - the magazine and row address;
  - the page header;
  - display rows;
  - enhancement triplets;
  - Fastext links;
  - page and magazine enhancement data;
  - broadcast service data.
- **Must not know about:** the page being assembled, time, characters.
- **Key types:** `Decoded::{Header, Row, Enhancement, Links, LinksRaw, CompositionalLinks, PageData, Magazine, Service, Ignored}`, `TripletFunction`, `ObjectPacket`, `PacketError`.
- **Requirements:** PKT.

### L2 Acquisition — `neoteletext-core::{acq, fsm, service}`

- **Owns:**
  - which packets belong to which page (the magazine state machines);
  - the page lifecycle;
  - the page store (cache mode, and request mode in Phase 2);
  - magazine data;
  - service data;
  - statistics;
  - the events raised to the application;
  - at Levels 2.5 and 3.5, the enhancement pages (object pages, the Magazine Organization Table, and any other page whose function is not a basic Level 1 page), stored as received in a part of the store with its own capacity, and the read-only lookup through which the presentation layer reaches them (decision E.56).
- **Must not know about:** characters, pixels, the web.
- **Key types:** `Decoder<const PAGES: usize>`, `PageStore`, `StoredPage`, `MagState`, `PageState`, `Event`, `EnhancementStore`, `EnhancementLookup`.
- **Sub-pages through the store:** `PageStore` lists, counts and steps a page's sub-pages (`subcodes`, `subpage_count`, `first_subpage`, `next_subpage`, `previous_subpage`, `last_subpage`, `subpage_place`), each a bounded pass over the caller's slots, holding no list, so a page may have every one of its 8,190 sub-pages and a port's stack does not grow with the maximum (REQ-NAV-005, REQ-NUM-030). Only a display page's sub-pages are listed: a page its Magazine Inventory Page marks as keeping its latest version (code 79) or as a data page, or whose page function is not a basic page, is not (`StoredPage::numbering`, REQ-NUM-021 to REQ-NUM-028). The MIP is kept in the enhancement store and read through `Decoder::inventory_code` and `Decoder::inventory_sub_pages` (REQ-NUM-026). A reserved page number (mFD, mFE, mFF, 1BE, 1F0) never reaches the page store (REQ-NUM-010).
- **Requirements:** ACQ, SVC, FSM-003, FSM-004.

### L3 Presentation model — `neoteletext-core::{charset, level1, level15, colour, objects, sprites, enhance, joining}`

- **Owns:** one pure function, from a stored page, the magazine data and the viewer state to a `Grid` of 25 by 40 cells at every level (REQ-1644). Along the way it performs:
  - character set resolution;
  - the per-cell attribute machine;
  - double height;
  - the Level 1.5 overwrite walk, in `level15`, used at Level 1.5 only;
  - at Levels 2.5 and 3.5, the enhancement processor and the modules it uses, described in section 4.5;
  - for neoteletext's own Arabic-script sets, the joining pass of `joining`, run after the level's pass (REQ-CHR-015, section 4.6).

  Every teletext feature that crosses rows is resolved here, so rows are independent from here upward (decision E.29). At Levels 2.5 and 3.5 that includes objects and row colours.
- **The modules of Levels 2.5 and 3.5:**
  - `colour`: the Colour Map of 32 entries, the colour index type, and the re-mapping table. Its default values are the Table 30 constants of `consts`.
  - `objects`: finds objects. It reads the links of X/27/4, X/27/5 and the Magazine Organization Table, the pointer tables of object pages and the local definitions, and checks each definition (area OBJ).
  - `joining` (feature `extended-sets`): gives each letter of a group 1001 set its joined form from its neighbours in the row, after X/26 has been applied (decision E.79). It reads and writes only the grid's cells.
  - `sprites`: teletext sprites and the receiver's animation state (animation.md ANIM-6 to ANIM-8, ANIM-13, ANIM-14; REQ-6529). `Sprites` checks what a SPRITES record gives; `Animation` folds `Operation`s into the state of sprites and controls and advances frame cycles by the caller's tick; `Placements` is the shown sprites in drawing order, each with its window of cells and its bounding rectangle in dots. `compose::compose_sprites` draws them over the page's own grid, which the caller keeps apart, by invoking each sprite's object after the page's own enhancement data (`enhance`), and puts the page's own cells back everywhere outside the sprites.
  - `enhance`: the enhancement processor. It runs after the Level 1 grid is built, walks the local enhancement data, objects and default objects (REQ-FSM-011), resolves each row (REQ-FSM-012), and builds the page's Colour Map and screen and row colours (area L25).
- **Must not know about:** where the page came from, pixels, buffering. Stored bytes are decoded only through the decoders of L1, and enhancement pages are reached only through the read-only lookup of L2.
- **Key types:** `Grid`, `Cell`, `CharRef`, `RowState`, `ColourMap`, `ColourIndex`, `ObjectRef`.
- **Character sets.** `charset` holds the standard's tables and, behind the feature `extended-sets`, neoteletext's own: the designations of the reserved values and the G0 and G2 tables of decisions E.78 to E.81 (section 4.6). Every one is constant data generated from a reviewed file.
- **How a page's sets were chosen.** `level1::designation_report` says, for diagnostics, how the sets of a page were chosen (decision E.4, REQ-CHR-003): the header's C12 to C14, the group and the packet it came from (X/28/0, X/28/4, M/29/0 or M/29/4 in the order of Annex C.4, or the configured default), the national option and its source, the Table 32 value looked up, whether the fallback for a reserved value was used, the second G0 set, and the rows holding an ESC.
- **Requirements:** CHR, L1, L15, L25, OBJ, DRC, FSM-006, FSM-007, FSM-011, FSM-012.

### L4 Rendering — `neoteletext-core::{render, glyphs}`

- **Owns:**
  - the cell raster: one line of one cell becomes 12 dots plus foreground and background indices;
  - the row renderer: a row or line becomes palette indices in a caller buffer, pulled by the port;
  - the palette, with flash and reveal as palette changes, for Levels 1 and 1.5;
  - the resolved colour mode of Levels 2.5 and 3.5, which resolves flash and conceal at render time into Colour Map indices (decision E.55), and draws the receiver's own cells (the status area and a receiver-drawn row 24) in eight fixed indices after the Colour Map's 32, which no page can redefine, so a port's palette for this mode has 40 entries (DEC-2464);
  - double width and underline, all inside the cell raster;
  - the glyph data, which is replaceable, including the G3 data generated by `xtask` from the project's own geometry (decision E.50);
  - fonts loaded at run time (area FNT): `glyphs::LoadedFont` borrows a checked table of `types::FontGlyph`, and a `GlyphSet` carries the font in use and, for each of the 55 sets of `glyphs::conformance::FONT_SETS` (the standard's 24 and neoteletext's own), an optional font for that set, tried in that order before its own glyphs (REQ-FNT-005). The cell raster draws their 12 by 10 glyphs with each line repeated, and their 12 by 20 glyphs line for line (decision E.77), in rows 1 to 24 only (REQ-FNT-005, REQ-FNT-008);
  - a font's conformance (`glyphs::conformance`, REQ-FNT-011, decision E.75): from the glyph table alone, which sets a loaded font conforms for, how many positions it draws, the first rule it fails and whether it meets the SAA5050 cell profile; `neottx font sets` reports it and writes a font library's `c` line from it;
  - the optional glyph line cache;
  - change tracking, including the rows that flash or conceal.
- **Must not know about:** pixel formats, screens, buffering strategy, timing of display.
- **Key functions:** `cell_line()`, `render_row()`, `render_line()`, `changed_rows()`, `palette()`, `flash_unit()`, `FlashPhase::at_tick()`, `next_flash_tick()`.
- **Requirements:** RND-011 to RND-028, RND-030 to RND-041.

### L5 Output adapters — `neoteletext-image`, text output in `neoteletext-cli`

- **Owns:**
  - conversion of palette indices to RGB565, RGB888, RGBA8888, grey and 1-bit, with byte order, stride and rotation;
  - PNG, PPM and Sixel writers;
  - text and ANSI output, which always passes the sanitising rules of REQ-SEC-010;
  - terminal graphics output in the kitty, Sixel and iTerm2 protocols, with detection and fallback to ANSI output (decision E.37).
- **Must not know about:** teletext rules.
- **Requirements:** RND-005 to RND-009, RND-029, SEC-010.

### L6 Interaction — `neoteletext-core::{viewer, nav}`

- **Owns:**
  - the viewer state machine: `viewer_transition` in `viewer/machine.rs`, one pure function from a `ViewerMachine` (the state and the digits being entered) and a `ViewerInput` (a decoder event, or a key with the facts it needs already resolved by `viewer/keys.rs`) to the next state and a `ViewerAction`, which `Viewer` applies; the viewer keeps its transitions for the trace until the port takes them (`Viewer::take_trace`);
  - page number entry;
  - Fastext, index, home and sub-page navigation;
  - back and forward history;
  - reveal, mix and zoom;
  - the contents of the receiver-owned status area in row 0, columns 0 to 7, including every security indicator.
- **Must not know about:** HTTP, sockets, how pages are fetched.
- **Key types:** `Viewer`, `ViewerState`, `ViewerMachine`, `ViewerInput`, `ViewerAction`, `History<const N: usize>`, `Key`, `Action`.
- **Requirements:** NAV, FSM-005, SEC-005. The form model of Appendix C was here until the TTI Form Extension was withdrawn on 27 October 2026 (decision E.126).

### L7 Web user agent — `neoteletext-web`

- **Owns:** everything web-specific, as sans-IO state machines:
  - the strict address parser;
  - origins;
  - the minimal user agent profile;
  - HTTP/1.1;
  - WebSocket;
  - viewer state (`viewer_state`, DEC-6471): the canonical channel identity, the bytes a viewer key signs and the key identifier, used by the browser and the server alike; the engine holds no key, signs nothing and keeps no cookie;
  - validators and caching;
  - the service descriptor;
  - channels: which addresses name a channel's folder and files, and the checks a channel's file must pass (`channel`, decision E.70);
  - the contents file's reader (`contents`, REQ-WEB-025);
  - a font library's index, `fonts.txt` (`font_library`, REQ-124, DEC-2428): its bounded reader of `f` and `c` lines, which checks a `c` line's set names with a function the port passes (the names are the core's glyph layer's, which this crate may not use), the address a listed font is fetched from, and the check of a font's bytes against the SHA-256 its library names (REQ-123);
  - a page's list of sub-pages in parts, `NNN/P.sub` (`subpages`, REQ-1888): its bounded reader and its writer, the validator of a file and a page's version, and, with the feature `std`, the layout of a channel's pages as files (`NNN.t42`, and in the page's folder `NNN/SSSS.t42` and the parts `NNN/P.sub`, with an `index.t42` of first sub-pages); the agent asks for a part of a page's list when the port asks, and then for a sub-page's own file only when that sub-page is asked for (REQ-WEB-019);
  - discovery's link-pointer reader (`discovery`, REQ-2476, DEC-2475): the pointers an ordinary web page gives to its channel, read from its `Link` header fields and from the `<link>` elements in the first 8,192 bytes of its body by two bounded byte loops that allocate nothing, and each target checked and resolved against the address that answered; the browser's discovery uses it, and nothing in the engine calls it;
  - resources fetched outside any channel (`Input::FetchResource`, `agent::resource`): discovery's page (REQ-2476) and a font named by its address (REQ-123), each one `GET` on a connection of its own, and redirects to any origin within the local-network and downgrade checks;
  - push subscriptions;
  - the channel's records on the push connection (`records`, DOC-1951): the index, LOG, LINKS, SUBPAGES, REDIRECT, DENIED and viewer state's `STATE_CHALLENGE`, `STATE_END` and `STATE_KEEP_OFFER` (types 18 to 20) records' encoders and readers, the last three given to the port as events, the reassembly of a record from its fragments (`RecordReader`), and the one reassembly of each kind of sending that spans records, which every receiver uses in place of its own: `index::Progress`, `links::Sending`, held to a sub-page's totals of links over its parts (DOC-1958), and `subpages::Sending`, held to a page's list's count and order over its parts (DOC-1959); a sending that breaks its totals is refused and its packets counted invalid (REQ-1462);
  - the return channel on the push WebSocket (REQ-WEB-035, decision E.133): the frames of one input written together as one send, a contact's move held in its slot while the port reports the socket's unsent bytes at or over `PUSH_UNSENT_BOUND`, and the round trip by ping and pong (`Input::MeasureRoundTrip`, `Event::RoundTrip`);
  - snapshot mode (`Config::snapshot`, `agent::snapshot`, REQ-6880, DEC-6875): one page as a stranger sees it, for the browser's tab thumbnails. The agent opens the channel it is given once; for a live channel it opens one push connection, sends `neoteletext_input::snapshot`'s request itself (HELLO offering `SNAPSHOT_OFFER`, then one SELECT), closes at once on a WELCOME that does not agree `SNAPSHOT_CAP`, and treats any viewer-state record as the server breaking the protocol; for a static channel it fetches the target's file and no bundle, contents or list. It never reconnects, sends no conditional request, refuses every input message its caller gives it, ends by `SNAPSHOT_TIME_LIMIT_US`, and reports its end once as `Event::SnapshotEnded`;
  - the zxnet live feed.

  It is fed received bytes, the time and requests. It produces bytes to send, timers, TTI or T42 bytes for Ingress, and events.
- **Must not know about:** teletext decoding. Pages leave it only as bytes.
- **Key types:** `Url`, `Origin`, `UserAgent`, `ChannelIdentity`, `Input`, `Output::{Send, Timer, PageBytes, Event}`.
- **Requirements:** WEB, INP-022, SEC-006 to SEC-008, SEC-010 to SEC-013.

### L8 Platform interface — traits in `neoteletext-core::port` and `neoteletext-web::port`

- **Owns:** the complete porting contract (REQ-ARCH-009), and nothing else:
  - `DataSource`;
  - `Transport`, following the `embedded-io` traits, with `unsent`, the bytes a connection has not yet sent (decision E.133);
  - `Clock`;
  - `Keys`;
- **Must not know about:** any implementation.

### L9 Applications and ports — `neoteletext-app`, `neoteletext-cli`, the WebAssembly host, `neoteletext-ffi`, users' ports

- **Owns:**
  - real input and output;
  - the event loop;
  - operating-system sandboxing;
  - the privilege-separated fetcher and decoder processes;
  - the C interface.
- **This is the only layer allowed to touch the operating system** (REQ-SEC-016).
- **The split between `neoteletext-app` and `neoteletext-cli`:**
  - `neoteletext-app` holds what any program needs. That is the session, reading inputs, both processes of live mode, sandboxing, conversion and slicing, and the `Source` trait a viewer reads pages through.
  - `neoteletext-cli` holds argument parsing, terminal output and the terminal viewer.
  - `neoteletext-app` also holds what viewers share: the row 24 messages (`interact`), and text and raster output (`present`), the reading of a terminal's replies to the graphics queries (`terminal_reply`, DEC-2459), and the line of `-vv`'s packet trace (`packet_trace`, REQ-CLI-002), made of the packet decoder's fields alone; `neottx` sends the queries and draws kitty, Sixel (`neoteletext-image::sixel`) or iTerm2 images.
  - `neoteletext-app::write_text` (feature `write-text`) is `neoteletext-formats::write_text` under the name `neottx write-text` uses (decision E.82, REQ-CLI-010); the writer itself is in L0 (section 4.6).
- **Requirements:** CLI, SEC-017 to SEC-019, GEN-018.

### Audio — `neoteletext-audio`, `neoteletext-audio-mix`, `neoteletext-opus` (area AUD)

Sound carried with teletext sits beside the page layers, as the web user agent does: it shares only the packet type and the Hamming 8/4 decoder of L1 and Foundation, and the EN 300 708 constants of `consts`. The port passes each packet to `neoteletext_audio::receiver::Receiver::push_packet` before the decoder, a push WebSocket's binary message to `Receiver::push_message`, and a `.ttau` file to `Receiver::push_file` (REQ-AUD-008); the decoder keeps ignoring packet 31 (REQ-PKT-008). The receiver reassembles records (`idl`), frames a file's records (`ttau`), parses them (`record`), keeps sounds compressed (`store`), applies each channel's latest command (`control`), decodes PCM16 and IMA ADPCM (`ima`) or Opus, fades either side of a block that has not arrived and reports it `concealed` (REQ-AUD-013), and drives the port's voice sink (`port::VoiceSink`, the L8 contract for sound), giving a sink that decodes IMA ADPCM itself the blocks undecoded with their fades (DEC-2449). Each codec is a feature: the desktop builds leave out PCM16 and IMA ADPCM, which microcontroller builds keep (decision E.131). It mixes nothing and touches no hardware. `neoteletext-audio-mix` is a mixer a desktop or phone port may use as its sink's engine; a microcontroller port maps the sink onto the tellyboy driver instead. The voices exist as time-aligned samples only in that mixer, so it is where one voice can be made from others (DEC-7022 item 1): it keeps each voice's last 128 output samples after gain and ducking (the taps, `mixer/taps`) and gives them to the port's `Pull` source beside each block a pulled voice is asked for, letting a voice read only the voices numbered below its own, so that no loop forms; and the source's take mask names the lower voices whose direct path the pulled voice replaces in the sum, crossfaded by that voice's own gain ramp. A local sound's source ignores the taps and takes nothing. The design is `docs/spec/design/audio.md` and `audio-platforms.md`.

`neoteletext-opus` decodes Opus (RFC 6716) for one profile, mono, one 20 ms frame a packet, 48 kHz out (decision E.123): an integer-only port of libopus 1.5.2's fixed-point decoder, bit-exact with it, `no_std`, with no allocation and no dependency. A packet outside the profile is refused before the decoder changes; a lost packet is concealed; in-band FEC is read past, never decoded. Its interface is `Decoder::decode`, `Decoder::conceal` and `Decoder::final_range`; the decoder holds its own scratch, about 28 KB, and a decode needs about 2.5 KB of stack. It reads packets and writes samples, and is the audio profile's decoder for its code 2 once that is wired (issue #223).

### Input — `neoteletext-input` (area INT)

The input system's protocol (DOC-1781 of `neoteletext-common/PROTOCOL.html`), beside the page layers as audio is: it shares the packet type with L1 and the record frame and data-line carriage with `neoteletext-audio`. `no_std`, with no allocation, so a microcontroller can be a receiver or a channel. `event` encodes and decodes the input stream, MOUSE's device and gone, HOVER, TOUCH and RESUME among it; `cursor` and `control` the channel's records, WELCOME with a session's token; `session::SessionOf` is a receiver's side of a session, the rate and the input count, and with RESUME the unacknowledged messages kept to send again (`ResumableSession`; `Session` keeps none); `pace::Pacer` paces the pointer's moves at 60 a second, one slot a contact, and `contacts::Contacts` numbers a touch screen's contacts (decision E.133). The browser's trusted core and `neottx` use them alike; the web agent carries the messages and knows only that a message is a contact's move.

### Page rules — `neoteletext-rules` (REQ-6526)

The page rule table (neoteletext-common's `docs/page-rules.md`, DEC-6522, in its second form, DEC-6587 and DEC-6635) sits beside the page layers and shares nothing with them: `neoteletext-rules` has no dependency, not even the core, so that the server checks a table with the code every receiver decodes it with, on every target (RULE-56). It is `no_std`, allocates nothing and uses integers only. A rule binds events to one group of protocol commands, the same records the server can send.
- `limits`: every bound of RULE-57 (rdm REQ-6608), each defined once, with the table `RULE_57` of names and values.
- `table`: the decoded table in fixed arrays — rectangles, binding rows of one parameter `p`, rules, groups (their checked bytes, framed) and sequences; `decode`, `encode` and `check` of the image (format 2) a RULES record carries, for one page and sub-code; what a table reads and names (`Index`: the watch list, the interest mask, and the drawings and the page its `painted` triggers name, at most `MAX_PAINT_WATCHED` drawings, DEC-7031); and the channel default table `default_send_all`. Its triggers are codes 1 to 16, 21 `cue` and 22 `painted` (the end of the painting of the page's whole picture or of one ReGIS numbered drawing, DEC-7031 item 4).
- `command`: the bodies of the records of types 28 to 33 (`LOCAL_MIDI`, `VARIABLE`, `TIMER`, `REPORT`, `RUN`, `SEQUENCE`), the bindings of a command's fields, and the check of each command of a group; the bodies of `CONTROL`, `SPRITES` and `NAPLPS_OBJECTS` are read through the `BodyCheck` the caller passes, which `neoteletext-web` provides (`records::body_check`).
- `animate`: the animation operations an ANIMATE record carries, the animation state they fold into, and frame cycling (neoteletext-common's `docs/animation.md`, ANIM-6 and ANIM-14).
- `evaluator`: one rule state, changed in handlings (RULE-5): `Evaluator::handle` takes an event — an input, a record of the server's, a cue, a painting finished (`Event::Painted`, which only the receiver gives) or a state query — and applies every command of the groups it fires at once, within the present tick's budgets; `Evaluator::tick` runs what time drives (`open`, timers, sequences, `becomes`, frame cycling); `Evaluator::close` the `close` rules. It reads the page and gives its outputs through the `World` trait, which the receiver implements.
- `state`: the PAGE_STATE payload. `names`: the program protocol's words for each code, for the JSON readers. `clock`: which ticks of the presentation clock are due.

`neoteletext-input` carries its reports (RULE_EVENT, PAGE_STATE, RULES_FAULT) and `neoteletext-web` its records (RULES and its `Assembler`, RULES_QUERY, ANIMATE, SHEET, the six commands, and PAINT, type 35, which states the line speed and the default paint rate of one generation of a page's ReGIS or NAPLPS stream, with the line's constants and `line_bytes` in `consts`, DEC-7031 item 1); both read a target, a value and a command with this crate's functions. `neottx rules-run` (`neoteletext-cli`) reads a table as an image or as the program protocol's `rules` message (`rules_json`, with `serde_json`).

### Pictures — `neoteletext-picture`, `neoteletext-picture-cli` (DEC-2325)

The picture-to-page converter sits beside the page layers, as audio and input do: it writes pages, and shares only Foundation's constants with the core and the TTI reader and T42 writer with L0. `neoteletext-picture` is a sans-IO `std` library (REQ-2327): `convert` takes a picture file's bytes and an `Options` value and returns the page as TTI text, and `Page::t42` the same page as T42 packets. `decode` reads the five formats of DEC-2114 through the `image` crate within fixed bounds (REQ-2330), `raster` holds the picture and its fixed-point resampler, `fit` places it on the page and averages the sixels (REQ-2331 to REQ-2334), `quant` reduces it to starting palettes, `level1` and `enhanced` are the encoders of Levels 1 and 1.5 and of 2.5 and 3.5 (REQ-2335), and `tti` writes the page file. It opens nothing, so a program may run it in a confined process, as the browser does. `neoteletext-picture-cli` is the program `neottx-picture` (REQ-2337), which reads the file and writes the page; it is not part of `neottx` (DEC-2325 item 2).

For renderer parity (REQ-6763, PAR-9 and PAR-11) `convert_raster` takes pixels already decoded, the path the server's mosaic fallback uses; the decoders are behind the default feature `decode`, so the server links the converter without them. `languages` (feature `picture-languages`, default) writes a picture as ReGIS or NAPLPS: fitted to the language's canvas with `fit`, reduced by `quant`, each row's runs merged into rectangles, ReGIS shortened by the ReGIS repository's minifier, and both checked by drawing with the project's own renderers.

The teletext sixel bitmap of the script API (neoteletext-common's `docs/script-api.md` section 5.7, DEC-7245, DEC-7355) is the module `bitmap`: `bitmap::present` takes an 80 by 69 raster of Colour Map entries over rows 1 to 23, the cells reserved for characters, the level, the Colour Map and the X/26 triplets the page has left, and makes a `BitmapFrame` (each row's Level 1 codes, each cell as drawn, the column triplets) what the raster shows, reporting only the rows and cells that differ from the frame before. `cells` holds the cell rule and a small receiver that says what a row shows, `spacing` the Level 1 rule (the least-error row, by a dynamic programme over the row's attribute states) and `nonspacing` the rule of Levels 2.5 and 3.5. It allocates nothing and keeps nothing between calls; the browser's script host keeps the two buffers.

### Pictures in other languages — `regis`, `naplps` and the picture text encoder (REQ-6761 to REQ-6763)

ReGIS and NAPLPS pictures are drawn by the project's own renderers, the `regis` and `naplps` crates of their repositories, pinned by commit (DEC-6579, DEC-6760). The engine does not draw them in its core: `neoteletext-formats::picture_text` (feature `picture-text`) writes a program's Unicode text into a picture in the 55 provided sets, choosing the sets by calling into `write_text`'s run encoder (`visual_characters`, `visual_stretches`), and `neoteletext-core::glyphs::joining` gives the renderers the joining data of the plain Arabic-script sets from the compiled glyph table. `neoteletext-input::caps` names ReGIS's capability, `REGIS_CAP`; NAPLPS has none, its record types 38 and 39 saying what it is, and its old bit 24 is `RETIRED_NAPLPS_BIT`, never set and ignored when a peer sets it (DEC-7716 item 8). `SNAPSHOT_CAP` (bit 25) is the capability of a snapshot connection, which asks for one page as a stranger sees it and nothing else (REQ-6879; `neoteletext-input::snapshot` writes its request). `neottx` (`neoteletext-cli`'s `picture` module and `commands/picture.rs`) draws picture files and the pictures a `.t42` file's records carry, 960 by 540 in either language, checks them, writes them into a static channel's sub-page, and writes text as pictures; `commands/picture_convert.rs` is `regis-convert` and `naplps-convert`, which convert pictures drawn for the old screens with the renderers' own conversions, `regis::widen` and `naplps::widen` (DEC-7792, DEC-7716 item 15), and rewrite a `.t42` file's records of the retired types 14 and 17 as types 40 and 38.

### Cross-cutting modules — `neoteletext-core::{policy, config, trace}`

| Module | Contents |
|---|---|
| `policy` | Every security decision, as pure functions asked by the layers that need them. Examples: "is this address blocked?", "are these the same origin?", "is this a downgrade?". No layer reimplements a policy decision. |
| `config` | The configuration struct, its defaults and the named profiles. |
| `trace` | The state-machine transition trace (REQ-FSM-010): `TraceEntry`, `Machine`, and `TraceSink` for machines with no event queue of their own. |

They depend only on Foundation.

---

## 4. The flows

### 4.1 Receiving

```
source bytes ──► L0 Reader ──► Packet ──► L1 decode ──► Decoded ──► L2 Decoder::push ──► StoredPage
                                                                          └──► Event ──► L6 / L9
```

Web pages take exactly this path: L7 delivers the fetched TTI or T42 bytes to an L0 reader.

### 4.2 Displaying

```
port asks L4 changed_rows()
   └─► L3 build Grid (stored page + magazine data + viewer state from L6)
          └─► L4 render_row(grid, row, mode, field, port_buffer)   ← palette indices
                 └─► L5 convert (optional) ──► port's hardware layer
```

The port pulls; the library never pushes pixels.

### 4.5 Building the grid at Levels 2.5 and 3.5

```
L3 level1: Level 1 grid from the stored page's rows
   └─► L3 enhance (presentation level 2.5 or 3.5; at 1.5, level15 runs instead)
          ├─ colour:  Colour Map from Table 30, X/28/0, X/28/4, M/29/0, M/29/4
          ├─ walk (REQ-FSM-011) over local X/26, decoded by L1 packet
          │     └─ objects: links (X/27/4, X/27/5, MOT) and definitions
          │           └─ L2 EnhancementLookup (read-only) ──► stored POP, GPOP and MOT bytes ──► L1 decoders
          └─ row resolution (REQ-FSM-012) ──► Grid: cells, Colour Map,
                                               screen and row colours
L4 render_row(grid, row, mode, field, flash unit, reveal, port_buffer)  ← Colour Map indices
```

- **After the Level 1 grid.** The enhancement processor starts from the grid that `level1` built, and changes its characters and attributes (decision E.42).
- **Read-only lookup.** Object pages and the Magazine Organization Table are read through the lookup of L2 (REQ-ACQ-020), and decoded only by the decoders of L1. Nothing in L3 changes the store.
- **Everything travels with the grid.** The Colour Map and the screen and row colours the page uses are part of the `Grid`. A row is therefore still rendered from the grid and the viewer state alone (decision E.29).
- **Rendering.** At Levels 2.5 and 3.5 the row renderer uses the resolved colour mode (decision E.55) and draws G3 characters from the generated G3 glyph data.
- **Redrawing.** When an enhancement page that the displayed page uses arrives or changes, L2 raises an event, the grid is built again, and change tracking reports the rows that changed (REQ-ACQ-022).

#### Interfaces for the enhancement phases

The foundation phase built the types and stores below. Three phases build on them: (a) the enhancement walk and objects, in `enhance` and `objects`; (b) the G3 glyphs and the renderer; (c) the TTI formats and the test-page encoder.

**Packet layer (`packet`).** Every decoder works on a `Packet` or, for stored enhancement pages, on the 40 stored data bytes.

| What | Where |
|---|---|
| Triplet functions of Tables 28 and 29 (REQ-PKT-010) | `Triplet::function() -> TripletFunction`; the inverse is `TripletFunction::to_triplet()`. Fields: `ColourData` (index and D6 D5), `ObjectSource`, `ObjectKind`, `ObjectNumber` (`subpage`, `pointer_packet_index`, `pointer_group`, `pointer_odd` for POP and GPOP; `n8`, `designation`, `triplet` for local objects), `ObjectUsage`, `DisplayAttributes`, `FontStyleData`. |
| X/27/4 and X/27/5 (REQ-PKT-011) | `Decoded::CompositionalLinks`; `CompositionalLink` with `is_format_1()` and `is_null()`. Roles by position (Table 16) are for `objects` to apply. |
| X/28/0, X/28/3, X/28/4 (REQ-PKT-012, 014, 015) | `Decoded::PageData { packet: PagePacket::{Format1, PageFunction, Level35} }`; `PageEnhancement { format: Option<PageFormat>, fields: PresentationFields }`; of X/28/3 only its `PageFormat`. X/28/1 is ignored (decision E.95). |
| M/29/0, M/29/4 (REQ-PKT-016) | `Decoded::Magazine { packet: MagazinePacket::{Data, Level35} }`; M/29/1 is ignored. |
| Object pages (REQ-PKT-017) | `ObjectPacket::new(&[u8; 40])` with `byte_6`, `triplets`, `carries_pointers()`, `pointer(triplet, odd)`; `triplet_location(number) -> TripletLocation`. |
| Magazine Organization Table (REQ-PKT-018) | `mot_position(page)`, `mot_page_entry`, `mot_object_link(row, link)`, `mot_totals`, `mot_fallback`. |
| Encoders, for tests and phase (c) | `packet::encode`: `compositional_links`, `page_enhancement`, `magazine_enhancement`, `page_function` (X/28/3), `triplet_packet` (X/26 and object page packets), `pointer_triplet`, `nibble_packet` (table packets), and `mot_page_entry`, `mot_object_link`, `mot_totals`, which give the 4-bit values to place before coding. |

Field groups shared with the presentation layer are foundation types in `types`: `Rgb12`, `ColourWords`, `Designations`, `SidePanelFields`, `DefaultColourFields`, `PresentationFields` (each group an `Option`, `None` when damaged: decision E.44), and `FallbackFields`. The side-panel fields of X/28, M/29 and the Magazine Organization Table are kept in `SidePanelFields` and `FallbackFields` so that packets round-trip; nothing reads them (REQ-1644).

**Acquisition (`acq`).**

| What | Where |
|---|---|
| A page's own enhancement packets | `StoredPage`: `enhancements` (X/26 triplets, as before), `compositional_links[0]` and `[1]` (X/27/4 and X/27/5), `page_data` (X/28/0), `page_data_level35` (X/28/4). |
| Magazine packets | `MagazineData`: `data` (M/29/0), `level35` (M/29/4); discarded on a new network identification or `Decoder::start_new_input` (REQ-ACQ-018). |
| Enhancement pages, stored as received | `Decoder::with_enhancement_store(pages, EnhancementStore::new(&mut sub_pages, &mut packets), config)`. Capacity is the length of the packet pool (Annex E.8: `ENHANCEMENT_PACKETS_LEVEL_25`, `ENHANCEMENT_PACKETS_LEVEL_35`). `Decoder::new` keeps no enhancement pages. |
| The read-only lookup (REQ-ACQ-020) | `Decoder::enhancement_lookup() -> EnhancementLookup`: `sub_page(magazine, page, s1)`, `magazine_organization_table(magazine)` (page mFE, S1 = 0 only), `magazine_data(magazine)`. An `EnhancementPage` gives `row(packet)`, `enhancement(designation)`, `received()`, `format()`, `subcode()`, `last_packet()`, `control()` and `generation()`, which changes with the content or S2. |
| Redrawing (REQ-ACQ-022) | `Event::EnhancementPageChanged(EnhancementKey)` at the end of a reception that changed a sub-page, and `Event::MagazineData(magazine)`. |
| Enhancement faults in the statistics (REQ-L25-051, REQ-ARCH-007) | `Statistics::enhancement: EnhancementFaults`, one count per kind of fault. The caller adds a build's faults with `Decoder::record_enhancement(PageBuild, &EnhancementFaults)` after building, when the lookup's borrow has ended. A `PageBuild` is the page, its reception count and the level asked for; the build recorded last is not counted again, so redraws of a page add nothing. The types live in `acq` because L2 may not use L3. |

**Presentation model (`colour`, `level1`) and configuration.**

| What | Where |
|---|---|
| The presentation level | `config::PresentationLevel` (`is_enhanced`, `is_level35`) in `Config::level`. The Level 1 Flash code keeps the SAA5050's timing of decision E.12 at every level (`flash_visible`, `FlashRate::Level1`). Everything shown is timed in ticks of the presentation clock (`PRESENTATION_TICKS_PER_SECOND`, `FLASH_SHOWN_TICKS`, `FLASH_HIDDEN_TICKS`; `FlashPhase::at_tick`). The timing of the Additional Flash Functions (decision E.48) is `FLASH_UNIT_TICKS`, `FLASH_UNITS`, `FLASH_SLOW_ON_UNITS`, `FLASH_FAST_HALF_UNITS`, `FLASH_PHASES` and `FLASH_FAST_OFF_UNITS` in `consts`. |
| Page-level presentation data | `colour::resolve(&PresentationSources, level, &base) -> PagePresentation`: `colour_map`, `default_screen`, `default_row`, `black_background_substitution`, `remapping` (`Remapping::foreground` and `background` give the index of a Level 1 colour). The caller fills `PresentationSources` with the page's X/28/0 (only for a displayed page), X/28/4, M/29/0, M/29/4 and the POP link's `FallbackFields`. |
| Colours | `ColourIndex` (0 to 31), `colour_index(clut, entry)`, `ColourMap` (`DEFAULT` from Table 30, `entry`, `rgb888`, `set_cluts`, `is_transparent`). |
| A cell | `level1::Cell`: `foreground` and `background` are Colour Map indices; `attributes: CellAttributes` packs `width`, `flash_mode`, `flash_rate`, `underline`, `invert`, `font` and `source`, read with those methods and set with the matching `with_*` methods. G3 characters are `Glyph::Char` of `CharSet::G3`. |
| The grid | `level1::Grid`: `colour_map`, `screen_colour`, `row_colours`, and `clear()`, which empties a grid in place. |

**What each phase built.**

- Phase (a): `compose::compose_level` dispatches on `Config::level` (through `PresentationLevel::available`, decision E.61): nothing at Level 1, `level15::apply` at Level 1.5, and `enhance::apply` at Levels 2.5 and 3.5; `viewer::Viewer::compose` and the command-line program's `Session::grid` both call it, and `ComposeContext` carries the `EnhancementLookup`. `enhance::apply` returns an `acq::EnhancementReport`: the `PageBuild`, the `EnhancementFaults` it met, the objects it ran and the triplets it read. `Viewer::compose` returns it in `Composed::Built`, for the port to record; `Session::grid` records it itself, and `neottx list` builds every page once to show the counts. Building a grid also sets `Grid::designation_fallback` when the page's Table 32 entry is reserved; the port passes it, with the page's `PageBuild`, to `Decoder::record_designation`, which counts it in `Statistics::designation_fallbacks` once per build at every level (REQ-72).
- Trace (REQ-FSM-010): `compose::compose_level_traced`, `level15::apply_traced` and `enhance::apply_traced` take a `trace::TraceSink` (the build time and a `&mut dyn FnMut(TraceEntry)`) and, when `Config::trace` is on, report the transitions of `Machine::TripletWalk` or of the page-level run of `Machine::EnhancementWalk`, with state, event and action names from `level15::walk_*_name`, `enhance::walk_*_name` and `TripletFunction::name`. A transition that met a fault names it as its action. The untraced functions are unchanged; `Session::grid` uses the traced one, so that `neottx -vv` prints the walk with the other traces. `level1::build_grid_traced` reports each cell's step of the row attribute machine as `Machine::RowAttributes(row)` when `Config::trace_cells` is on as well (`neottx -vvv`); `decode_row` is generic over its `CellTrace`, so the untraced `build_grid` is an instance given `NoTrace` and costs nothing. The row resolution of Levels 2.5 and 3.5 (REQ-FSM-012) is not traced cell by cell (DEC-2447).
- `enhance::apply` rebuilds each shown row from `level1::row_codes` and the walk's events, keeping row 0 columns 0 to 7 from the Level 1 grid. The walk runs once for the page-level colours and once for each row that has events, keeping only that row's events, so that a grid needs one row of event storage (decision E.41, principle 5); the limits of Annex A.8 are checked before an object is looked for, which bounds the work by `enhance::MAX_WALK_STEPS`. `objects` finds links, definitions and bodies.
- `level1::resolve_designation` follows the order of Annex C.4 and decision E.50 at each level, and the Level 1.5 pass reads every triplet through `TripletFunction` (REQ-PKT-010).
- Phase (b): `render` has the resolved colour mode (`ColourMode::Resolved(FlashPhase)`, chosen by `RenderOptions::for_level`), rows of `PAGE_WIDTH` pixels at every level, double width and size, underline, invert and the flash timing of decision E.48. The G3 glyphs are generated by `cargo xtask glyphs` from geometry into `glyphs/g3.txt` and `glyphs/g3.rs`. The image writers take the 32-entry palette of `colour_map_palette`.
- Phase (c): `neoteletext-formats` reads and writes enhancement data and enhancement pages in TTI by page coding, sends them in the order of Annexes B.2 and B.7, and has the authoring builder of REQ-INP-025 (`author`, features `std` and `tti`), whose `streams::stream()` is the authored Level 2.5/3.5 stream; `cargo xtask level25-stream` writes it.
- Checks: `tests/golden/authored-level25.txt` pins the rendered stream (REQ-TST-024); the `enhancement` fuzz target builds grids from fuzzed page sets (REQ-TST-042).

### 4.3 Interacting

```
key ──► L6 Viewer ──► Action::{RequestPage, History, Toggle…}
            └─► RequestPage → L2 (broadcast source) or, through L9, → L7 (web source)
```

### 4.4 Web

```
L9 event loop:
   request from L6 ──► L7 UserAgent::handle(Input::Request)
   L7 Output::Send(bytes) ──► port Transport ──► network
   network ──► port Transport ──► L7 UserAgent::handle(Input::Received(bytes))
   L7 Output::PageBytes ──► L0 Reader ──► (flow 4.1)
   L7 Output::Event(Unencrypted | FormOrigin | …) ──► L6 status area
```

In privilege-separated mode (REQ-SEC-018), the dashed line between L7 and L0 is a pipe between two processes, carrying only TTI or T42 bytes and a small, fixed set of framed control messages.

### 4.6 Languages beyond the standard's sets

Decisions E.77 to E.82 extend the receiver to about 55 more languages without changing how a page is sent (rdm decisions DEC-601 to DEC-606 hold the design, its reasons and its sources). Every row of every new set is still one byte per cell, read as EN 300 706 defines, so the flows above do not change. This is where each part lives:

| Part | Layer and module | Notes |
|---|---|---|
| Designations of the reserved values (REQ-CHR-012) | L3, `charset` (`charset/extended_designations.rs`) | New rows in the Table 32, 33 and 34 lookups. Each new designation names Latin English as its second G0 set. Behind the core feature `extended-sets`; without it the values stay reserved and fall back as REQ-CHR-003 describes. |
| The new G0 and G2 code tables (REQ-CHR-013, REQ-CHR-016) | L3, `charset` | Constant tables like the standard's, one per set. `G0Set` and `G2Set` gain variants, and `NationalOption` gains the African Latin options (`NationalOption::EXTENDED`). Characters stay a set and a 7-bit code (REQ-CHR-001). |
| Marks from the page's G2 set (REQ-CHR-014) | L3, `charset`, used by `level15` and `enhance` | Column 4 of each G2 set that holds marks; the Vietnamese set's 4/C is the hook above. |
| Arabic-script joining (REQ-CHR-015) | L3, new module `joining` | One bounded pass per row after the presentation level's pass, called from `compose`. It records each letter's form in the cell, and `glyphs` maps the letter and form to a presentation-form or private-use code point. |
| Japanese in rōmaji and kana (REQ-2185, REQ-2188) | L3, `charset` only | A Latin national option and two whole G0 sets in group 1101, each kana set the other's second set. No receiver rule. |
| The row set triplet (REQ-2180) | L3, `enhance` (`walk/placement.rs`, `row.rs`) | Column mode 01010 in the local enhancement data changes the set the row resolver reads the row's own codes in, from its column; `Config::row_set_triplets` turns it off. |
| The table of languages (REQ-2181) | L3, `charset::language` | Each language and script with its set's Table 32 value, and the standard's own set where there is one; the subtitle input's region comes from it. |
| 12 × 20 loaded glyphs (REQ-FNT-002, REQ-FNT-008) | Foundation `types::FontGlyph`, L4 `glyphs` and `render`, L0 `bdf` | A glyph holds ten or twenty 12-bit rows; `LoadedGlyph` records which, and the cell raster draws a 20-row glyph line for line. |
| The Noto-derived fonts (REQ-FNT-012) | Data in `third_party/noto/`, not code | Loaded at run time like any font. `xtask check-noto` checks them; the converter is a Python tool beside them, outside the workspace. |
| The X11 misc-fixed 6x10 font (REQ-2223) | Data in `third_party/misc-fixed/`, not code | The original and its 12 × 20 conversion, loaded at run time like any font and never compiled in. `xtask misc-fixed` writes the conversion and `xtask check-misc-fixed` checks it; both share `xtask/src/font_folders.rs` with `check-noto`. |
| Writing pages from text (REQ-CLI-010, REQ-2148) | L0, `neoteletext-formats::write_text` | The one encoder of Unicode text, behind the feature `write-text`, which brings in the `unicode-bidi` crate (`no_std` with `alloc`). It turns text into a page in any set, named by its set or by a language tag through the core's `charset::language` table (REQ-2181): it encodes with the core's `charset` tables, reorders right-to-left text, joins the letters of the standard's Arabic set itself (REQ-2190), takes half-width katakana and voicing marks as the kana sets hold them (REQ-2188), writes tones and rarer marks as X/26 triplets, and on pages for NeoTeletext's own receivers writes text in other sets as row set runs (REQ-2180). `write_runs` writes runs of text at their places over a program's page and merges their triplets with the program's in Annex A.4's order, for the server (REQ-2214); `write_text`, with `std` and `tti`, writes whole pages as TTI through the page builders and the TTI writer, for `neottx write-text`. It is in L0 because the server, which depends on no application crate, needs it; section 9 lets `neoteletext-formats` use `charset`. |

```
UTF-8 text ──► L0 write_text (encode with L3 charset tables; reorder with unicode-bidi;
                                 X/26 tones and G2 marks)
               └─► L0 author::DisplayPage ──► TTI writer ──► page file
page file ──► flow 4.1 ──► L3 compose (level pass, then joining) ──► L4 (Noto 12 × 20 glyphs)
```

---

## 5. Interfaces between neighbouring layers

Each boundary is one narrow type. Nothing reaches past its neighbour.

| Boundary | Type | Direction |
|---|---|---|
| L0 → L1 | `Packet` (42 bytes plus metadata) | down to up |
| L1 → L2 | `Decoded` | down to up |
| L2 → L3 | `&StoredPage`, `&MagazineData`, and at Levels 2.5 and 3.5 `&EnhancementLookup` (all read-only) | down to up |
| L6 → L3 | `&ViewerState` (read-only) | across |
| L3 → L4 | `&Grid` | down to up |
| L4 → L5 | a row of palette indices plus `&Palette` | down to up |
| L7 → L0 | page bytes (TTI or T42) | across, through L9 |
| L6 ↔ L7 | `Action` and `Event`, passed by L9 | across, through L9 |
| Any layer → L9 | `Event` callbacks and return values | up |
| L9 → L0, L2, L4, L6 and L7 | calls through the public interface | down |

---

## 6. Trust boundaries

| Boundary | What crosses it | Protection |
|---|---|---|
| Untrusted bytes into L0 readers | Files, streams, samples, page files | Strict streaming parsers, size limits, fuzzing (REQ-SEC-003, REQ-TST-040) |
| Untrusted bytes into L7 | HTTP, WebSocket, descriptors, a channel's records on its push connection (index, LOG, LINKS, SUBPAGES, REDIRECT, DENIED, `STATE_CHALLENGE`, `STATE_END`, `STATE_KEEP_OFFER`; DOC-1951) | The user agent profile, the strict address parser, policy checks, fuzzing (REQ-WEB-014 to REQ-WEB-016, SEC-006 to SEC-011) |
| L7 to L0 across processes | TTI or T42 bytes and framed control messages | Both sides validate; the decoder process has no rights (REQ-SEC-018) |
| L5 to the terminal | Text and escape sequences | Allow-list sanitising (REQ-SEC-010) |
| Fonts from a file | BDF files and library indexes | Read by strict, bounded, fuzzed readers; the decoder checks the glyph table's shape before drawing with it (REQ-FNT-002, REQ-FNT-003, REQ-FNT-008) |
| Untrusted picture files into `neoteletext-picture` | PNG, JPEG, GIF, BMP and WebP bytes | Bounded file, sides and decoder memory before pixels are decoded; no panicking constructs on the input's sizes; fuzzing (REQ-2330) |
| Untrusted bytes into the audio receiver | Independent data lines, records from a network or a file | Bounded records and fragments, CRCs, no panicking constructs, fuzzing (REQ-AUD-021) |
| L8, the port contract | Everything the platform supplies | Narrow traits; the library holds no ambient authority (REQ-SEC-016) |

**Bounded work (REQ-SEC-012).** Whatever crosses these boundaries, the work it causes is bounded in one of two ways, and nothing grows faster:
- **Per packet, a fixed bound.** `Decoder::push` makes at most four passes over the page store's slots, five over the enhancement store's directory and two over its pool, all fixed for a build by the caller's slices; the test `the_work_for_one_packet_is_bounded_by_the_store_size` (`crates/neoteletext-core/src/acq/tests.rs`) counts the visits on worst-case streams with each capacity grown alone and together. Building a grid is bounded by `MAX_WALK_STEPS` (`worst_case_page_is_bounded` in `crates/neoteletext-core/tests/objects.rs`).
- **Per message, proportional to its size.** Every reader of L0 and L7 is one streaming pass with bounded state per byte and a bounded message (`MAX_FRAME` for the pipe between `neottx`'s processes, the record bounds of `neoteletext-web::records`, the head and body bounds of the HTTP and WebSocket readers), and the packets a message yields each cost the per-packet bound; `the_work_for_a_message_is_proportional_to_its_size` checks that a stream twice as long costs at most twice as much.

---

## 7. Crates

| Crate | Layers | Environment |
|---|---|---|
| `neoteletext-core` | Foundation, L1, L2, L3, L4, L6, L8 (core traits), cross-cutting | `no_std`, no allocation |
| `neoteletext-formats` | L0: readers, detection, encoder; the picture text encoder behind `picture-text`, which links the `regis` and `naplps` renderer crates | `no_std` readers; `std` writers |
| `neoteletext-slicer` | L0: raw samples to packets | `no_std` |
| `neoteletext-web` | L7 and L8 (web traits). Besides the core and `embedded-io`, it depends on `neoteletext-audio` (feature `idl`: the record frame and data-line carriage a channel's records share with sound) and `neoteletext-formats` (feature `tti`: the `LG` line and link target rules its LOG and LINKS records share with TTI files), as DEC-2346 decides | `no_std`, sans-IO |
| `neoteletext-image` | L5 | Helpers `no_std`; writers `std` |
| `neoteletext-audio` | Audio (area AUD, section 3, "Audio"): carriage, records, store, control, PCM16, IMA ADPCM and Opus | `no_std`, no allocation; the `encode` feature allocates |
| `neoteletext-audio-mix` | Audio: the software mixer for ports with an operating system's audio output | `no_std` with `alloc` |
| `neoteletext-audio-devices` | Audio: the devices (REQ-6412): synth6581, synth7, the seven analogue synthesizers (synth106, synthd, synth53, synth8, synth80, synth303 and the drum machine synth808) and the effects, each rendered from its own input to samples, with its patches, banks, settings and MIDI interface | `no_std`, no allocation, integer only, no dependency |
| `neoteletext-audio-instruments` | Audio: the profile's layer over `neoteletext-audio-devices`: the codec codes, blocks, restatement, what a page's rules read, local sounds and patches both ways; `neoteletext-audio` plays them behind its `synth6581` and `synth7` features and the feature of each synthesizer | `no_std`, no allocation, integer only |
| `neoteletext-opus` | Audio: the Opus decoder of the audio profile (decision E.123) | `no_std`, no allocation, integer only |
| `neoteletext-rules` | Page rules (section 3, "Page rules"): the rule table's codec, checks and evaluator, and the animation operations | `no_std`, no allocation, integer only, no dependency |
| `neoteletext-http3` | HTTP/3 without input or output (REQ-6986): QUIC's variable-length integers, RFC 9114's frames, stream types and SETTINGS, RFC 9204's QPACK with no dynamic table, and the extended CONNECT of RFC 9220 at either end; it reads byte slices and writes byte vectors, so `neoteletext-transport` and the NeoTeletext server read a peer's bytes with the same code | `no_std` with `alloc`, no dependency |
| `neoteletext-local-access` | The one local access rule (REQ-7487, the browser's DEC-7466, DEC-7467 and DEC-7470): the address spaces with embedded IPv4 unwrapped, the local names refused before lookup, the `--allow-local-ips` list and the decision, shared by the engine's agent and connector and by the browser's gateway and broker | `no_std`, no allocation, no dependency |
| `neoteletext-picture` | Pictures (section 3, "Pictures"): pictures to pages, and to ReGIS and NAPLPS (`picture-languages`, linking `regis`, `regis-minify` and `naplps`) | `std`, sans-IO |
| `neoteletext-picture-cli` | L9: the program `neottx-picture` | `std` |
| `neoteletext-audio-cli` | L9: the program `neottx-audio`, the devices on the command line: MIDI files rendered and WAV files put through an effect, to WAV files, and patches written; kept so that the devices' renders are checked against the engine's references (`tests/engine_equality.rs`) | `std` |
| `neoteletext-transport` | L9: a client's sockets: the reader thread, the TLS pump, the blocking writes and the connection through a proxy, shared by `neoteletext-app`, `neoteletext-qrkeyboard` and the browser's fetcher (DEC-1905); and a client's HTTP/3 connection over QUIC, on which each WebSocket is a stream (REQ-6985, DEC-6988: `quinn-proto` driven by this crate's threads, with `neoteletext-http3`) | `std` |
| `neoteletext-app` | L9: the application layer of `neottx` and any other viewer program: sessions, inputs, live mode's two processes, sandboxing | `std` |
| `neoteletext-cli` | L9 (and text output of L5) | `std` |
| `neoteletext-ffi` | L9: the C interface (Phase 2) | The only crate with `unsafe` |
| `xtask` | Tooling, not shipped | `std` |

### Module layout

Where each crate's code lives, one sentence per directory (the reorganisation of 24 October 2026). The `tests.rs` files and `tests/` directories under `src/` hold unit tests and are not listed.

**`neoteletext-core`**
- `consts/`: the constants by the clause that defines them: signal framing, packets, pages, coding, triplets, enhancement packets, object pages, the Magazine Inventory Page, character sets, spacing attributes, colour, geometry, timing and audio.
- `limits.rs`: the numbers of area NUM and the numbering of a page's sub-pages, depending on nothing.
- `types/`: the shared types: addresses, the fixed-capacity collection, a loaded font's glyph and the X/28 and M/29 field groups.
- `packet/`: one file per packet kind: the header, X/26 triplets and their fields and functions, editorial and compositional links, X/28 and M/29, the Magazine Organization Table, the Magazine Inventory Page, object pages, broadcast service data, and the encoders.
- `acq/`: the decoder's parts: reception of packets, the stored page, the cache-mode store, the enhancement pages and their store, the events and the statistics.
- `charset/`: one file per table of clause 15 (Latin and national options, the standard's other G0 sets, G2, G3, mosaics, diacritics, designation, composition) and neoteletext's own sets (the extended designations, the extended G0 sets, Arabic script, Japanese), with the code-table lookup and the table of languages (`language.rs`).
- `level1/`: the cell, the grid, page assembly, the choice of character sets and the row attribute machine.
- `colour/`: the page-level presentation data beside the Colour Map.
- `objects/`: an object's links, its definition and where its triplets come from.
- `enhance/`: the enhancement processor's parts: its entry points, the attributes, enhancement characters, display planes, the walk's machine, row resolution and the size rules; `enhance/walk/` holds object invocation and the placement of column triplets.
- `glyphs/`: the generated Noto Teletext and G3 tables, a font loaded at run time and a font's conformance per set.
- `render/`: the render options, the cell raster, the row renderer, the colours, flash and change tracking.
- `viewer/`: the viewer's keys, its screen and the status area of row 0.

**`neoteletext-formats`**
- `page/`: the records a page file carries beyond its rows: packets, links, the interaction lines and the reader's issues.
- `tti/`: the TTI reader's line dispatcher, argument grammar, row text, packed lines, link lines and link targets.
- `encode/`: the page encoder's parts: one page in transmission order, the rows, X/28/0, packed triplets, the link row, the checksum and the order of a set of pages.
- `transport/`: the transport stream reader, with PSI sections and the PAT and PMT in `transport/reader/`.
- `pes/`: the PES packet header and its teletext data units.
- `sliced/`: the Linux sliced VBI reader.
- `detect/`: the detector's scoring, the automatic reader and the stand-in for any reader compiled in.
- `edittf/`: edit.tf addresses: the base64url codec, the parser and the writer.
- `bdf/`: the BDF reader, the converter's source fonts and the font converter.
- `write/`: the TTI writer, the T42 page writer and the font writer.
- `author/`: the authored Level 2.5 and 3.5 stream: display pages, object pages, the MOT and triplets, with `author/streams/` holding one file per magazine of the stream.
- `write_text/`: the writer's set table and encoding, right-to-left lines, and `runs`, text runs at their places with their triplets merged into a program's.

**`neoteletext-slicer`**
- `slicer/`: the line slicer's parts: the line, its settings, black level, run-in, framing code, the lines expected to carry teletext (`expected.rs`, DEC-1092), bits, the transition driver and the outcome.
- `generator/`: the test-signal generator's noise source.

**`neoteletext-image`**
- `png/`: the PNG writer's deflate encoder.

**`neoteletext-picture`**
- `bitmap/`: the sixel bitmap's cell rule and receiver model (`cells`), its Level 1 rule (`spacing`) and its rule of Levels 2.5 and 3.5 (`nonspacing`).
- `raster/`: the resampler's tests against stored output.

**`neoteletext-web`**
- `http/`: the response head parser, the head as the profile reads it, and the body's framing.
- `url/`: the strict address parser's lexical pass, host grammar and path grammar.
- `proxy/`: the HTTP `CONNECT` and SOCKS5 handshakes, and the blocking tunnel over `std::io` (feature `std`).
- `descriptor/`: the descriptor's member grammar, its page address template, its links to other sites, and the member `scripts` of a channel's `channel.ttx` (`scripts`, neoteletext-common's DEC-7254), whose entries `page_scripts` gives from the file's bytes.
- `subpages/`: a channel's pages laid out as files (feature `std`).
- `records/`: a channel's records on its push connection (DOC-1951), one file a record type, each with its encoder and its bounded reader: `index`, `log`, `links`, `subpages`, `state` (viewer state's three records), `redirect` and `denied`, those of the page rule table and animation, and `paint` (how a picture's stream is painted, DEC-7031), and for the index, LINKS and SUBPAGES records the progress of a sending; `RecordReader` reassembles a push stream's fragments and reads the records they carry. `script_ref` is the record that names a sub-page's script in a T42 file (type 37, DEC-7287 item 10); type 36 is left unassigned.
- `zxnet/`: the live feed's channel, vocabulary, messages, page walk and connection.
- `agent/`: the user agent's parts: configuration, vocabulary, entry point, service opening, requests, responses, pages, the memory of hosts reached securely (`secure`), the fetch and push connections, and snapshot mode (`snapshot`). `script` keeps the table of the open channel's scripts and fetches each from the channel's folder; `sound` fetches the sound files a script loads by name from the same folder (neoteletext-common's DEC-7649).
- `scripts`: every rule on a channel's scripts, each in one function: where a script may come from (`script_url`, `may_load`; DEC-7264 item 5), what its file must be (`media_accepted`), that a live channel and a push connection run none, and which of two references wins; and the table of a channel's pages' scripts. A script's name itself is the core's `ScriptName`.
- `sounds`: every rule on a channel's sound files, the `.ttau` files a script loads or streams (neoteletext-common's DEC-7649), each in one function: where one may come from (`sound_url`, `may_load`, by the scripts' rule) and what media type its answer must have (`media_accepted`). A sound file's name itself is the core's `SoundName`.

**`neoteletext-audio`, `neoteletext-audio-mix`**
- `idl/`: record reassembly from fragments.
- `record/`: the record frame every record type shares.
- `store/`: the arena sounds are defined in, and a live sound's ring.
- `receiver/`: the broadcast and network carriages, the file carriage, starting plays, sending samples to the sink, the fades at a lost block (`fade`) and the `concealed` report (`loss`), the handles reserved for a port's own sounds (`reserve`), the end of a live sound its port says (`end`), the further devices a channel holds beside its own local sound, kept in a table the port lends (`devices`; script-api.md 3.5.2, gap M6), and the Opus decoders, the receiver's own two and those its port lends sized from its memory (`opus`, `OpusDecoder`; gap M8).
- `ttau`: the `.ttau` file's records, framed by their lengths.
- `sound_file`: the two kinds of `.ttau` file a JavaScript page loads (neoteletext-common's DEC-7649): a sound file of labelled stored sounds, checked with the receiver's own reader (`check_sounds`), and a stream file of one live Opus sound in records of one length, whose record for any block is found by arithmetic (`Stream`, `check_stream`).
- `ogg` (features `encode` and `opus`): an encoder's Ogg Opus file read into the profile's packets for `neottx sound`, every page bounded and checked (DEC-2448); `read_ogg_opus_stream` allows a stream file's longer count of packets.
- `mixer/` (`neoteletext-audio-mix`): live sounds in the mixer (`stream`), pulled voices and the take mask (`pulled`), the taps a pulled voice reads the lower voices from (`taps`, DEC-7022), cue marks (`cues`) and the voices' peaks (`meter`).
- `stretch` (`neoteletext-audio-mix`): a stream's playback rate from 0.5 to 2.0 with its pitch kept, by waveform-similarity overlap-add, integer-only and allocation-free after its making, bypassed bit for bit at 1.0; the browser's decoder runs it between a stream's decoded samples and the sound helper (DEC-8301 item 1). Its crossfade table is written by `examples/stretch_tables.rs`.
- The mixer's octave band meter (`neoteletext-audio-mix`, `mixer::spectrum`): each watched voice's ten octave band levels at the ISO 266 centres, fourth-order band-passes of two state-variable sections each, taken where the voice's peak is (after its gain, ramp and ducking, before the master volume and the mute) and run only while a voice is metered; what a page reads as a channel's `"bands"` (DEC-8301 item 3.2, REQ-8320). Its filter table is written by `examples/spectrum_tables.rs`.
- `receiver/instruments` (features `synth6581` and `synth7`): the instruments that follow instrument sounds in order, as the Opus decoders follow Opus sounds, a budget of blocks a call (REQ-6411).
- `receiver/instruments/analogue` (features `synth106`, `synthd`, `synth53`, `synth8`, `synth80`, `synth303` and `synth808`): the analogue synthesizers, played as synth7 is, from its block of slots under a codec each and a patch bank of the instrument's family (DEC-6429).

**`neoteletext-audio-devices`**
- `synth6581/`: synth6581 and synth8580, written from the chip's public documentation (DEC-6418): oscillators and envelopes each chip cycle, the filter and output stage every fourth, and a decimating filter to 48,000 Hz.
- `synth7/`: the patch and bank readers, the sound kernel built as the instrument's chip is, and the rack of sixteen parts and sixteen notes; all the crate's own.
- `synth7/msfa/`: the instrument's envelopes, pitch envelope, LFO, scaling and frequency tables, translated from Google's music-synthesizer-for-android and kept under Apache-2.0, each file with its notice (DEC-6420).
- `synth303/` (feature `synth303`; codec 20): synth303, written under the clean-room procedure from the instrument's filed documents and circuit simulations (DEC-7018, DEC-7076): `voice` is the oscillator, the diode ladder filter of `analog/diode`, the envelopes, the accent and the slide; `law` every constant with its source; `midi` the instrument as the receiver plays it; `patch` the panel's eight bytes and their controllers; and `interface`, built under the feature `interface` too, what the server needs with no synthesis: which messages it takes, the patch's and the bank's checks, the tracker that writes its restatement and the table of fields a page's rules read (`neoteletext-common/docs/audio/synth303.md`).
- `synth808/` (feature `synth808`; codec 21): synth808, the eleven voice circuits of a drum machine, written under the clean-room procedure from the instrument's filed documents and circuit simulations (DEC-7018, DEC-7774, DEC-7788): `bass`, `snare`, `tom`, `rim`, `clap`, `metal` (the six oscillators and the cowbell), `cymbal` and `hats` the circuits, `resonator` the bridged-T resonator they share; `engine` strikes them from the drum map and sums them; `law` the trigger, the tapers and the swing-type amplifier; `midi` the instrument as the receiver plays it; `patch` the panel's 22 bytes, their controllers and the drum map; and `interface`, built under the feature `interface` too, what the server needs with no synthesis (`neoteletext-common/docs/audio/synth808.md`).
- `effects/` (feature `effects`; the features `tapeecho`, `hallreverb`, `bandvocoder` and `graphicequaliser` build the effects of codes 22 to 25, DEC-7769, DEC-8301 item 2): the effect path's framework (`neoteletext-common/docs/audio/effects.md`): the `Kernel` trait an effect family implements over storage its caller hands it, `common` (the controllers 7, 20 to 25, 120, 121 and 123 every family shares, their laws and slews), `effect` (a kernel behind them, from the taps of the lower channels to samples: the input stage, the mix, the return level and the fade of an all sound off), `family` (the families by code and name, and an effect of any of them, which `local::Local` holds), `passthrough` (a kernel for testing the path, never a codec), `interface` (built under the feature `interface` too: each family's settings as a page's rules read them, with the tracker the watched state keeps, page-rules.md appendix A.11 to A.14; the graphic equaliser's bands have a second table for the rules, which read controller values where a script reads decibels), and `MOST_EFFECT_BYTES`, the one bound on effect memory, with `memory` (`EffectMemory`, the bound enforced as a sum of each effect's storage, and `most_effect_bytes`, the bound sized from a machine's memory; gap M8).
- `effects/tapeecho/` (feature `tapeecho`; codec 22): the tape echo, NeoTeletext's own design (DEC-7770): `tape` the ring of 16-bit cells with a 32-bit tape coordinate every 64 cells and the four playback heads that follow it by the tape equation; `record` the record path (half-band interpolator, the `tanh` curve, half-band decimator, hiss, tone, low cut, the write rounded toward zero); `motion` the time's inertia, the speed and its wow and flutter; `spring` (feature `spring`) the optional spring, one dispersive all-pass loop; `tables` the curve and the control laws, written by `examples/tapeecho_tables.rs`.
- `effects/hallreverb/` (feature `hallreverb`; codec 23): the hall reverb, NeoTeletext's own design (DEC-7771): `design` the line, all-pass, diffuser and early-tap lengths worked out once at the fixed size 0.80, with no early tap sooner than 16 ms after the input; `laws` the controllers' laws and the decay formula; `parts` the products rounding toward zero, the one-pole of the input cuts and the shelves, the Schroeder all-passes, the cubic read and the 5 ms ramps; `mod` the kernel and its Hadamard transform, mono, every loop product rounding toward zero so a tail ends at exact zero.
- `effects/bandvocoder/` (feature `bandvocoder`; codec 24): the channel vocoder, NeoTeletext's own design (DEC-7772): `bank` the fourth-order band-passes of two state-variable sections and the two-stage followers; `carrier` the own eight-voice carrier of band-limited oscillators; `tables` the band and follower coefficients for every band count, written by `examples/bandvocoder_tables.rs`; `mod` the kernel: the unvoiced measure with its sibilance and air, formant shift, the level law, freeze and the gate.
- `effects/graphicequaliser/` (feature `graphicequaliser`; codec 25): the ten-band graphic equaliser (`neoteletext-common/docs/audio/graphicequaliser.md`, DEC-8301 item 2): `tables` each band's band-shelving section coefficients for every whole decibel from −12 to +12, written by `examples/graphicequaliser_tables.rs`; `mod` the kernel: ten trapezoidal state-variable sections in series, each band stepping a decibel a pulled block toward its setting and skipped at 0 dB.

**`neoteletext-audio-instruments`**
- The audio devices themselves, every instrument and effect with its synthesis, patches, banks, settings tables, common MIDI behaviours and per-family interface, are `neoteletext-audio-devices`, this crate's one dependency, which has none of its own. Each module of this crate (`analog`, `effects`, `midi` and one a family, `synth6581/` to `synth808/`) re-exports the devices' module of the same name whole, and adds beside it only what is NeoTeletext's own, so a caller names one path.
- `midi/`: the audio profile's codec codes (`family`), a block's event list read and written (`block`: MIDI-23 to MIDI-38, with the real-time escape `F7 01` of MIDI-23 as amended), `play_block`, the rules' channel messages and the performance they read (`state`), and each part's state as the sender keeps it and restates it (`restate`, MIDI-93 to MIDI-99).
- each family's `interface`: the restatement's tracker for the server, over the core's own (synth106 and synth60, synth8 add their live settings and the transport's stop, MIDI-93, S8-29, S106-40); `synth6581/midi` adds the block budget of S6581-42 to the core's instrument.
- `watch`: what a page's rules read of a sound (RULE-28 to RULE-33): appendix A's fields (`fields`), the core's whole table (`settings`), the family's message bound (`most_message_bytes`, gap M7) and the trackers a watched sound keeps.
- `local`: a local sound, a script's instrument or effect (RULE-60), with real-time messages, the most voices of DEC-7888 and its polyphony.
- `inline`: a family's patch as the messages it stands for (MIDI-54, MIDI-60).
- `packing`: a family's patch packed from its settings and read back to them (script-api.md 3.5.4, operations 26 and 27).
- `placed`: messages placed at their sample inside a rendered pull by their time `at` (script-api.md 3.5.3, gap M2), which `local::Local::render_placed` and `render_effect_placed` render.

**`neoteletext-opus`**
- `packet`: the profile's packets (RFC 6716 §3.1), refused before anything changes.
- `decoder`: the Opus layer (RFC 6716 §4.5): SILK, CELT or both, redundant frames, transitions and concealment.
- `range`: the range decoder (RFC 6716 §4.1).
- `silk/`: SILK (RFC 6716 §4.2): side information, excitation, synthesis, concealment, comfort noise and the resampler to 48 kHz.
- `celt/`: CELT (RFC 6716 §4.3): energies, allocation, the pyramid vector quantiser, bands, the inverse MDCT and FFT, the post-filter and concealment.
- `fixed`, `math`: the reference's fixed-point arithmetic and approximations, one function a macro.

**`neoteletext-input`**
- `event/`: encoding and decoding the input stream.
- `keys/`: the one-byte key codes and the United States layout.
- `session/`: the acknowledged count and the messages kept to send again, the filter of what goes and the rate limit.
- `pace/`: the tests of the pointer's pace (`pace.rs`; `contacts.rs` numbers the contacts).

**`neoteletext-http3`**
- `varint`, `frame`, `settings`, `stream`: the integers, the frames read as a stream's bytes arrive, the SETTINGS payload, and the control stream and a request stream's order of frames.
- `qpack/`: field sections with the static table and the Huffman code; a reference to the dynamic table is a connection error.
- `message`: a request's control data and a response's, each read strictly.
- `client`: the extended CONNECT that opens a WebSocket, the streams a server opens read from their first byte, and a WebSocket's stream once answered.
- `limits`, `error`: every bound, and the codes of RFC 9114 section 8.1.

**`neoteletext-local-access`**
- `space`: the address space of an address, by one table for each family and the five prefixes that embed an IPv4 address; and whether a whole range is loopback or local.
- `name`: a host before any lookup: an address written out, a name to resolve, or one refused as local, numeric or not a name.
- `list`: the `--allow-local-ips` list in a fixed array, its reading with every refusal, and its matching; the messages behind the feature `messages`.
- `decide`: the decision in its one order, and the outcome the callers log.

**`neoteletext-transport`**
- `connection`: an open connection: its reader thread, what it read taken plain or through TLS, and the blocking writes.
- `tls`: the client configuration, Mozilla's roots and the handshake over any blocking stream.
- `reach`: the `Connector` trait, the one way to the network, which every caller passes and the browser implements with its gateway and broker (REQ-7488); `SystemConnector`, the engine's own, which refuses local names before lookup, resolves through the system resolver, refuses an answer holding any refused address, checks the address reached, and through a proxy asks for the checked address (DEC-637 version 4); `through_proxy` for a connector that opens the proxy's socket itself. Clippy forbids every other direct resolve or outgoing socket in both workspaces.
- `quic`: `Http3Connection`, one QUIC connection carrying HTTP/3 that its owners share (neoteletext-common's DEC-6979), over a UDP socket a connector connected (`connect`) or one handed over (`connect_on`): a thread waits on its UDP socket and another drives `quinn-proto` and its timers; `open_websocket` sends an extended CONNECT (RFC 9220) and gives a `WebSocketStream`, whose content is the WebSocket's bytes in DATA frames. Its bounds are the module's constants. Never through a proxy.

**`neoteletext-qrkeyboard`**
- `crypto/`: SPAKE2 pairing and sealed frames.
- `net/`: the relay's HTTP request and WebSocket, over `neoteletext-transport`.
- `screen/`: the screen's wait, the relay's control text and the phone's frames.

**`neoteletext-app`**
- `input/`: the live feed's inputs beside the file and pipe reading of the parent, and `select.rs` (feature `live`), the one-shot commands' input session on a live channel, which says HELLO and selects the page wanted (DEC-2445; the reason `neoteletext-app` uses `neoteletext-input`).
- `pipe/`: the frames' wire form between the two processes of live mode.
- `fetch/`: the fetcher process: the engine's network port over `neoteletext-transport` (`transport.rs`: each connection opened on a thread of its own, and written by a writer thread, `transport/writer.rs`, so that neither connecting nor sending blocks the loop, REQ-490, DEC-2490), its wakes, the pipe to the decoder, the zxnet and web loops, the table of the services a web session opened (`services.rs`), by whose numbers the decoder returns to one in its history (`Frame::Reopen`, REQ-295) without ever naming an address, and the font fetch of `neottx render --font ADDRESS` (`font.rs`, REQ-123, DEC-2481), which sends one font file as a `Frame::Font` and ends.
- `live/`: the decoder side of live mode: starting the fetcher (and, in `fetch_font`, the fetcher of one font), which pages a response may fill, a live channel's index records (for `neottx list`) and LINKS records (as a page file's link lines), and `list.rs`: the parts of the list of sub-pages of the page asked for that stepping has needed (REQ-1888), with their rows' validators, by which a sub-page held is not asked for again while its row is unchanged (REQ-523), and a live page's whole list from its SUBPAGES records (DOC-1959), held in the port because the `no_std` viewer holds no list (decision E.122).
- `present/`: the palette-index raster and the receiver-drawn page.
- `convert/`: stored pages back to page files; `convert/channel.rs` (feature `live`) writes them as a static channel's folder through `neoteletext-web`'s `subpages::ChannelFiles` (DEC-2413).
- `sandbox/`: the Linux sandbox and the platforms without one.

**`neoteletext-cli`** (the program is the library `lib.rs`; `main.rs` calls its `run`)
- `args/`: the tests of the command-line specification `args.rs`.
- `commands/`: one file per `neottx` command; `commands/sound/` and `commands/write_text/` hold the commands' code for a build that has them, under an ungated parent that answers in every build.
- `view/`: the terminal viewer's keys, terminal side and typing into a channel.

**`xtask`**
- `checks/`: the four source checks, one file each: layers, dependencies, constants and operating-system access.
- `test_code/`: telling test code from production code, by module and by item, for the checks.
- `g3/`: the G3 geometry and the Table 48 shape list.
- `glyphs/`: the generated Noto Teletext table, G3 table and required-character lists.
- `size/`: the ELF reader of the size check.

### Features: a build contains only the parts it uses

Decision E.61 makes each crate's optional areas Cargo features, all on by default, because the linker cannot remove code reachable through a run-time choice. The rules that keep them safe:

- **Additive and coarse:** one feature per requirement area (the `REQ-<AREA>` codes in rdm), never one per function.
- **Types and acquisition are never optional.** Only processing is behind a feature, so enabling one never breaks code written without it, and Level 1.5 keeps reading the character set designations of X/28 and M/29.
- **Crates name what they use.** The workspace dependencies have default features off, so feature unification never brings an area back into a build that left it out.
- **A request a build cannot serve is answered, never ignored or panicked on:**
  - a configured level that is not compiled in falls back (`PresentationLevel::available`);
  - a format that is not compiled in gives `FormatNotCompiled`;
  - push gives its `NotCompiledIn` value;
  - a `neottx` command whose area is left out says so and exits with the usage status.

| Crate | Features |
|---|---|
| `neoteletext-core` | Default (decision E.105): `level15`, `level25`, `nonspacing-attributes`, `level25-32colors`, `level35-32colors`, `render`, `viewer`, `extended-sets` (neoteletext's own character sets, the joining pass and the part of the compiled font only they use, decision E.78, REQ-FNT-001). Not default: the capabilities `objects` and `additional-flash-functions` (decision E.71), and the profile `modern-classic` |
| `neoteletext-formats` | `transport`, `sliced`, `pages`, `tti`, `ep1`, `edittf`, `dump`, `check`, `bdf` (the font reader of REQ-FNT-002), and, not default, `std` and `write-text` (the text writer and its `unicode-bidi` dependency) |
| `neoteletext-web` | `push`; not default: `error-trait`, `alloc` and `std` |
| `neoteletext-app` | `live`, `slice`, `write-text` (`neoteletext-formats`' text writer, for `neottx write-text`) |
| `neoteletext-audio` | `idl`, `ima`, `pcm16`, `opus`, and `encode` (not default). The desktop builds name `idl` and `opus` alone: PCM16 and IMA ADPCM are compiled out of them and kept for microcontrollers (decision E.131) |
| `neoteletext-opus` | None: the profile is the whole decoder |
| `neoteletext-transport` | None: a program that has no network leaves the whole crate out, as `neoteletext-app` does without `live` |
| `neoteletext-cli` | `view`, `live`, `slice`, `write-text`, `sound` |

**Two checks keep this true:**
- `cargo xtask features` lints and tests each crate with no optional area and with each area alone.
- `cargo xtask size` links the microcontroller test image in `firmware/test-image` for a fixed set of builds, measures them against the flash budget of REQ-GEN-009, and fails on floating-point, compare-and-swap or panic routines (REQ-GEN-019).

If `neoteletext-core` grows unwieldy, the natural split is `core` (Foundation to L2) and `present` (L3, L4 and L6), with the stored page as the interface between them. The layer rules do not change.

---

## 8. The rules, and how they are enforced

1. **Downward dependencies only.** Between crates this is enforced by the crate graph. Within `neoteletext-core`, `cargo xtask check-layers` reads each module's paths, however a `use` is written, and compares them with the allowed-dependency table in section 9; it does the same for each library crate's use of the core against the table of crates there. The push gate fails on any violation (REQ-ARCH-011). This check and those of `check-constants` and `check-io` read production code only: a file whose module is declared for tests is skipped whole, and a test-only item anywhere else is skipped where it stands (`xtask/src/test_code.rs`).
2. **One narrow type per boundary** (section 5). Types from two or more layers down shall not appear in a layer's public interface. No check sees the types of a public signature, so this rule is held by the review of each change to a public interface (DEC-2408).
3. **No input or output below L9.** Layers 0 to 7 are sans-IO and pure (REQ-SEC-016), enforced by `cargo xtask check-io`, which finds a forbidden item however it is written.
4. **Security decisions in one place.** Only `policy` decides: whether a column is the receiver's, whether an address may be contacted, whether two origins are the same, whether a move is a downgrade, and whether a character or a file name's byte may be written. Other layers call it, which the tables of section 9 allow everywhere. A function elsewhere that decided the same again cannot be told from ordinary code by a check of paths, so that is for review (DEC-2408).
5. **Pure presentation.** L3 and L4 are pure functions of their inputs (REQ-ARCH-006). They can be recomputed or cached at will without touching acquisition.
6. **Data, not code, for what changes.** Glyphs, character tables and profiles are data (REQ-RND-020): the bundled font is a generated table, and every other font is a file loaded at run time (area FNT, decision E.72). The Noto-derived fonts are such files, kept in `third_party/noto/` and checked by `xtask check-noto` (decision E.77), as is the X11 misc-fixed 6x10 font, kept in `third_party/misc-fixed/` and checked by `xtask check-misc-fixed` (REQ-2223). neoteletext's own character tables are generated from reviewed data files, as the standard's are.
7. **Every state machine lives in the layer that owns its state:**
   - the slicer machine in L0;
   - the magazine and page machines in L2;
   - the row and Level 1.5 machines, and the enhancement walk and row resolution of Levels 2.5 and 3.5, in L3;
   - the viewer machine in L6;
   - the protocol machines in L7.
8. **No panics on outside input.** Every crate root carries one no-panic deny list (indexing and slicing, string slicing, `unwrap`, `expect`, `panic!`, arithmetic with side effects, `unreachable!`, `todo!`, `unimplemented!`), and `scripts/check.sh commit` fails when a root lacks it or its list differs (REQ-SEC-003, `DEVELOPMENT.md` section 6). Tests allow what they need, with the reason.

---

## 9. Allowed dependencies inside `neoteletext-core`

A module may use the modules listed for it, and nothing else. The cross-cutting modules (`policy`, `config`, `trace`) may be used by any module, and may themselves use only Foundation. `cargo xtask check-layers` reads this table, so it and the check cannot differ (REQ-ARCH-011); every module of the core has a row.

| Module | Layer | May use |
|---|---|---|
| `consts`, `ecc`, `limits`, `types` | Foundation | — (`limits` uses nothing, not even the other Foundation modules) |
| `policy`, `config`, `trace` | Cross-cutting | Foundation |
| `packet` | L1 | Foundation |
| `fsm` | L2 | Foundation, `packet` |
| `acq` | L2 | Foundation, `packet`, `fsm` |
| `service` | L2 | Foundation, `packet` |
| `charset` | L3 | Foundation |
| `level1` | L3 | Foundation, `charset`, `acq` (read-only stored page types), `colour` (colour index and Colour Map types) |
| `level15` | L3 | Foundation, `charset`, `level1` (grid types), `packet` (triplet types) |
| `colour` | L3 | Foundation |
| `objects` | L3 | Foundation, `packet` (triplet, link and table types), `acq` (read-only stored page types and enhancement lookup) |
| `sprites` | L3 | Foundation, `packet` (the object source, type and number of a sprite's frame; animation.md ANIM-7) |
| `joining` | L3 | Foundation, `charset`, `level1` (grid types) |
| `enhance` | L3 | Foundation, `charset`, `level1` (grid types and the Level 1 row machine), `packet` (triplet and X/28 field types), `acq` (read-only stored page types and enhancement lookup), `colour`, `objects`, `sprites` (the placements it invokes after the page's own data; ANIM-8) |
| `compose` | L3 | Foundation, `acq` (read-only stored page types), `level1`, `level15`, `enhance`, `joining` (the grid of a page at its level, then joined; REQ-CHR-015), `sprites` (the placements composed over the page's own grid; ANIM-8) |
| `glyphs` | L4 | Foundation, `charset` (character references) |
| `render` | L4 | Foundation, `glyphs`, `level1` (grid types), `colour` (Colour Map) |
| `viewer` | L6 | Foundation, `acq`, `level1`, `compose` (the grid of the page on screen), `colour`, `render` (change tracking), `service`, `nav`, `charset` (the receiver's own text) |
| `nav` | L6 | Foundation, `acq` (the stored pages it steps through), `packet` (the editorial link type whose meaning `link_target` gives, DEC-2344) |
| `controls` | L6 | Foundation, `acq` (read-only stored page types), `objects` (the local enhancement data's triplets and row addresses), `packet` (triplet functions), `level1` (grid types, for the looks; decision E.127), `sprites` (the animation state of a control: hidden, or a forced look; ANIM-6) |
| `port` | L8 | Foundation |

What each library crate may use of `neoteletext-core`, which `cargo xtask check-layers` reads from this table (DEC-2118). Words in brackets say why; what is not named is forbidden.

| Crate | May use of `neoteletext-core` |
|---|---|
| `neoteletext-formats` | Foundation, `packet`, `charset` (the page encoder's default second G0 set), `colour` (the Colour Map index a page author names), `glyphs` (only `glyphs::conformance`'s `FONT_SET_COUNT` and `font_set_of`, behind `picture-text`: a provided set's number in a picture is its place in `FONT_SETS`, REQ-6762, REQ-6668) |
| `neoteletext-slicer` | Foundation, `packet`, `trace` (the slicer's trace entries) |
| `neoteletext-web` | Foundation, `policy`, `config`, `packet` (the packet value, a packet's address and kind, rebuilding and cross-checking a packet; REQ-1462, REQ-INP-022) |
| `neoteletext-image` | Foundation, `colour`, `render`, `glyphs`, `packet`, `acq`, `level1`, `compose`, `config` (the last five for `raster`'s picture of a whole page from its packets, for a program with no decoder of its own) |
| `neoteletext-audio` | Foundation, `packet` |
| `neoteletext-input` | Foundation, `packet` |
| `neoteletext-audio-mix` | — |
| `neoteletext-audio-devices` | — |
| `neoteletext-audio-instruments` | — |
| `neoteletext-opus` | — |
| `neoteletext-rules` | — |
| `neoteletext-http3` | — |
| `neoteletext-local-access` | — |
| `neoteletext-picture` | Foundation (the page's geometry, attributes, triplet fields and the Colour Map's defaults) |

The application crates use whatever they need of it.

`level15` remains the Level 1.5 pass, used only at Level 1.5. The modules `colour`, `objects` and `enhance` serve Levels 2.5 and 3.5 (section 4.5); `drcs` was removed on 20 October 2026 (decision E.95). The G3 glyph data generated by `xtask` belongs to `glyphs`, whose dependencies do not change. A new module gets its row here in the change that creates it, or `cargo xtask check-layers` fails.
