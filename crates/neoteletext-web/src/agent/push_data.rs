//! What the push connection carries (REQ-WEB-005): WebSocket frames read
//! into pages of T42, every packet checked and the invalid ones discarded
//! and counted (REQ-1462), and the channel's records read from among them
//! (DOC-1951).

use neoteletext_core::consts::PACKET_HEADER;
use neoteletext_core::packet::{Packet, decode_address, is_valid_stream_packet};
use neoteletext_core::types::Instant;

use super::{Event, Output, PageBytes, PushProblem, PushStop, Sink, Source, T42_PACKET, UserAgent, event};
use crate::bytes::copy_prefix;
use crate::consts::OPCODE_PONG;
use crate::http::MediaType;
use crate::port::RandomSource;
use crate::records::index::Step;
use crate::records::links::Step as LinksStep;
use crate::records::log::MAX_LOG_LINES_PER_PAGE;
use crate::records::subpages::Step as SubPagesStep;
use crate::records::{ChannelRecord, Read};
use crate::url::Url;
use crate::ws::WsMessage;

impl<R: RandomSource> UserAgent<'_, R> {
    /// Reads WebSocket frames. Returns the bytes used, or `None` when the
    /// connection ended.
    pub(super) fn push_frames(&mut self, now: Instant, input: &[u8], sink: &mut Sink<'_>) -> Option<usize> {
        let limit = self.config.push_limit.min(self.buffers.push_message.len());
        let message = self.buffers.push_message.get_mut(..limit).unwrap_or(&mut []);
        let (used, done) = match self.push.frames.feed(message, input) {
            Ok(result) => result,
            Err(error) => {
                self.send_push_close(error.close_code(), sink);
                self.push_lost(now, Some(PushProblem::WebSocket(error)), true, sink);
                return None;
            }
        };
        match done {
            // The push reader is strict, so it never skips a message.
            None | Some(WsMessage::Skipped) => {}
            // DEC-1459: a server sends a channel's receiver T42 alone, so a
            // text message is discarded and counted, never read as a page.
            Some(WsMessage::Text(_)) => self.count_invalid(1, sink),
            Some(WsMessage::Binary(len)) => self.push_packets(len, sink),
            Some(WsMessage::Ping) => {
                let mut payload = [0u8; crate::consts::WS_CONTROL_MAX];
                let len = copy_prefix(&mut payload, self.push.frames.control_payload());
                self.send_push_frame(OPCODE_PONG, payload.get(..len).unwrap_or(&[]), sink);
            }
            Some(WsMessage::Pong) => {
                self.push.healthy = true;
                let mut payload = [0u8; crate::consts::WS_CONTROL_MAX];
                let len = copy_prefix(&mut payload, self.push.frames.control_payload());
                self.round_trip_pong(now, payload.get(..len).unwrap_or(&[]), sink);
            }
            Some(WsMessage::Close(code)) => {
                if self.config.snapshot.is_some() {
                    self.snapshot_closed(code);
                }
                // RFC 6455 section 5.5.1: answer with a close, then end.
                self.send_push_close(code.unwrap_or(crate::consts::CLOSE_NORMAL), sink);
                match code.filter(|&code| crate::consts::close_says_stop(code)) {
                    Some(code) => self.push_stop(PushStop::Closed(code), sink),
                    None => self.push_lost(now, None, true, sink),
                }
                return None;
            }
        }
        Some(used)
    }

    /// Counts `packets` invalid packets (REQ-1462) and tells the port the
    /// new total.
    fn count_invalid(&mut self, packets: usize, sink: &mut Sink<'_>) {
        if packets == 0 {
            return;
        }
        self.push.invalid = self.push.invalid.saturating_add(u64::try_from(packets).unwrap_or(u64::MAX));
        event(sink, Event::InvalidPackets { total: self.push.invalid });
    }

    /// Reads the first `len` bytes of the push message as T42 packets: a
    /// message that is not whole packets is discarded whole; each packet
    /// the stream may not carry is discarded (REQ-1462); the channel's
    /// records among them are read; and the packets kept are passed on.
    /// None of this closes the connection.
    fn push_packets(&mut self, len: usize, sink: &mut Sink<'_>) {
        if !len.is_multiple_of(T42_PACKET) {
            self.count_invalid(len.div_ceil(T42_PACKET), sink);
            return;
        }
        let mut invalid: usize = 0;
        let mut kept: usize = 0;
        let mut page = false;
        for start in (0..len).step_by(T42_PACKET) {
            let end = start.saturating_add(T42_PACKET);
            let Some(bytes) = self.buffers.push_message.get(start..end).and_then(|bytes| bytes.try_into().ok()) else {
                break;
            };
            let packet = Packet { bytes };
            if !is_valid_stream_packet(&packet) {
                invalid = invalid.saturating_add(1);
                continue;
            }
            let header = decode_address(&packet).is_ok_and(|address| address.number == PACKET_HEADER);
            // REQ-6879 item 4: a snapshot reads WELCOME before anything is
            // given on, and gives on nothing once it has found its end.
            if self.config.snapshot.is_some() && !self.snapshot_packet(&packet, header) {
                return;
            }
            if header {
                // A page frame begins: its LOG records are counted afresh
                // (DOC-1956).
                page = true;
                self.push.log_lines = 0;
            }
            invalid = invalid.saturating_add(self.read_record(&packet, sink));
            if self.snapshot_ending() {
                return;
            }
            // REQ-GEN-019: not `copy_within`, whose range check links a panic
            // path into the image.
            let place = self.buffers.push_message.get_mut(kept..kept.saturating_add(T42_PACKET));
            if let Some(place) = place.and_then(|place| <&mut [u8; T42_PACKET]>::try_from(place).ok()) {
                *place = packet.bytes;
            }
            kept = kept.saturating_add(T42_PACKET);
        }
        if kept > 0 {
            self.push.healthy = true;
            self.deliver_push_page(kept, sink);
        }
        if page && core::mem::take(&mut self.connecting) {
            event(sink, Event::ChannelLive);
        }
        self.count_invalid(invalid, sink);
    }

    /// Reads one packet into the channel's records and acts on a record it
    /// completes (DOC-1955 and DOC-1956). Returns the packets found
    /// invalid.
    fn read_record(&mut self, packet: &Packet, sink: &mut Sink<'_>) -> usize {
        let (record, packets) = match self.records.push_counted(packet) {
            (Read::Nothing, _) => return 0,
            // A retired picture type is refused (DEC-7716 item 8, DEC-7792
            // item 8), its packets counted invalid as any refused record's.
            (Read::Invalid(packets) | Read::Retired { packets, .. }, _) => return packets,
            (Read::Record(record), packets) => (record, packets),
        };
        if self.config.snapshot.is_some() && !self.snapshot.record(&record) {
            return 0;
        }
        match record {
            ChannelRecord::Log(log) => {
                if self.push.log_lines < MAX_LOG_LINES_PER_PAGE {
                    self.push.log_lines = self.push.log_lines.saturating_add(1);
                    event(sink, Event::Log { line: log.line, page: log.page });
                }
            }
            ChannelRecord::Index(index) => match self.index.note(&index) {
                Step::Refused => return 1,
                Step::Partial => event(sink, Event::Index(index)),
                Step::Complete => {
                    event(sink, Event::Index(index));
                    event(sink, Event::IndexComplete { generation: index.generation });
                }
            },
            ChannelRecord::Links(links) => match self.links.note(&links, packets) {
                LinksStep::Partial | LinksStep::Complete => event(sink, Event::Links(links)),
                LinksStep::Refused { packets } => {
                    event(sink, Event::LinksRefused { page: links.page, subcode: links.subcode });
                    return packets;
                }
            },
            ChannelRecord::SubPages(list) => match self.subpage_list.note(&list, packets) {
                SubPagesStep::Partial => event(sink, Event::SubPageList(list)),
                SubPagesStep::Complete => {
                    event(sink, Event::SubPageList(list));
                    event(sink, Event::SubPageListComplete { page: list.page, version: list.version });
                }
                SubPagesStep::Refused { packets } => {
                    event(sink, Event::SubPageListRefused { page: list.page, version: list.version });
                    return packets;
                }
            },
            ChannelRecord::Redirect(redirect) => event(sink, Event::Redirect(redirect)),
            ChannelRecord::Denied(denied) => event(sink, Event::Denied(denied)),
            // Viewer state is the port's: the agent holds no key and keeps
            // nothing of it (VS-101, VS-116).
            ChannelRecord::StateChallenge(challenge) => event(sink, Event::StateChallenge(challenge)),
            ChannelRecord::StateEnd(end) => event(sink, Event::StateEnd(end)),
            ChannelRecord::StateKeepOffer => event(sink, Event::StateKeepOffer),
            // The agent passes every packet on; the ReGIS renderer of the
            // program that draws pages reads these (DEC-6335).
            ChannelRecord::Regis(_)
            | ChannelRecord::Naplps(_)
            | ChannelRecord::DrawingLinks(_)
            | ChannelRecord::RegisCursor(_)
            // Nor a page's rule table and its animation, which the port's
            // evaluator and renderers read (page-rules.md RULE-58).
            | ChannelRecord::Rules(_)
            | ChannelRecord::RulesQuery(_)
            | ChannelRecord::Animate(_)
            | ChannelRecord::Sprites(_)
            | ChannelRecord::NaplpsObjects(_)
            | ChannelRecord::Sheet(_)
            | ChannelRecord::Frame(_)
            | ChannelRecord::LocalMidi(_)
            | ChannelRecord::Variable(_)
            | ChannelRecord::Timer(_)
            | ChannelRecord::Report(_)
            | ChannelRecord::Run(_)
            | ChannelRecord::Sequence(_)
            // Nor how a picture's stream is painted, which the port's
            // renderers pace by (DEC-7031 item 1).
            | ChannelRecord::Paint(_)
            // Nor the name of a sub-page's script: a page that comes on a
            // push connection runs none, which the port's decoder holds to
            // by `scripts::page_bytes_may_name_a_script` (DEC-7282 item 10).
            | ChannelRecord::ScriptRef(_) => {}
        }
        0
    }

    /// Delivers the first `len` bytes of the push message as pushed T42.
    fn deliver_push_page(&self, len: usize, sink: &mut Sink<'_>) {
        let url = self.push.url;
        let url_text = url.as_ref().map_or("", Url::as_str);
        let secure = url.as_ref().is_some_and(Url::is_secure);
        let bytes = self.buffers.push_message.get(..len).unwrap_or(&[]);
        sink(Output::PageBytes(PageBytes {
            source: Source::Push,
            media: MediaType::T42,
            url: url_text,
            secure,
            bytes,
        }));
    }
}
