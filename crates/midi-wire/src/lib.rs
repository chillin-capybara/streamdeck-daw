//! MIDI 1.0 wire format.
//!
//! - [`MidiMessage`]: a decoded MIDI message.
//! - [`Parser`]: a streaming parser that copes with running status, SysEx split
//!   across packets, and realtime bytes interleaved anywhere.
//!
//! Knows nothing about any control-surface protocol.

/// A decoded MIDI message. Channels are 0-based (0 = MIDI channel 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MidiMessage {
    NoteOff { channel: u8, note: u8, velocity: u8 },
    NoteOn { channel: u8, note: u8, velocity: u8 },
    PolyPressure { channel: u8, note: u8, pressure: u8 },
    ControlChange { channel: u8, controller: u8, value: u8 },
    ProgramChange { channel: u8, program: u8 },
    ChannelPressure { channel: u8, pressure: u8 },
    /// 14-bit value, 0x2000 = centre.
    PitchBend { channel: u8, value: u16 },
    /// SysEx payload, without the leading `F0` and trailing `F7`.
    SysEx(Vec<u8>),
    /// System common or realtime message, raw bytes including status.
    System(Vec<u8>),
}

impl MidiMessage {
    /// Encode to bytes (always with a full status byte, never running status).
    pub fn to_bytes(&self) -> Vec<u8> {
        match *self {
            MidiMessage::NoteOff { channel, note, velocity } => vec![0x80 | (channel & 0x0F), note & 0x7F, velocity & 0x7F],
            MidiMessage::NoteOn { channel, note, velocity } => vec![0x90 | (channel & 0x0F), note & 0x7F, velocity & 0x7F],
            MidiMessage::PolyPressure { channel, note, pressure } => {
                vec![0xA0 | (channel & 0x0F), note & 0x7F, pressure & 0x7F]
            }
            MidiMessage::ControlChange { channel, controller, value } => {
                vec![0xB0 | (channel & 0x0F), controller & 0x7F, value & 0x7F]
            }
            MidiMessage::ProgramChange { channel, program } => vec![0xC0 | (channel & 0x0F), program & 0x7F],
            MidiMessage::ChannelPressure { channel, pressure } => vec![0xD0 | (channel & 0x0F), pressure & 0x7F],
            MidiMessage::PitchBend { channel, value } => {
                vec![0xE0 | (channel & 0x0F), (value & 0x7F) as u8, ((value >> 7) & 0x7F) as u8]
            }
            MidiMessage::SysEx(ref payload) => {
                let mut v = Vec::with_capacity(payload.len() + 2);
                v.push(0xF0);
                v.extend(payload.iter().map(|b| b & 0x7F));
                v.push(0xF7);
                v
            }
            MidiMessage::System(ref raw) => raw.clone(),
        }
    }

    /// Shorthand for a control change on channel 1.
    pub const fn cc(controller: u8, value: u8) -> Self {
        MidiMessage::ControlChange { channel: 0, controller, value }
    }
}

/// Number of data bytes that follow a status byte, or `None` for SysEx
/// start/end and undefined statuses.
fn data_len(status: u8) -> Option<usize> {
    match status {
        0x80..=0xBF | 0xE0..=0xEF => Some(2),
        0xC0..=0xDF => Some(1),
        0xF1 | 0xF3 => Some(1),
        0xF2 => Some(2),
        0xF6 | 0xF8..=0xFF => Some(0),
        _ => None, // F0, F7, F4, F5
    }
}

fn build(status: u8, data: &[u8]) -> MidiMessage {
    let channel = status & 0x0F;
    match status & 0xF0 {
        0x80 => MidiMessage::NoteOff { channel, note: data[0], velocity: data[1] },
        0x90 => MidiMessage::NoteOn { channel, note: data[0], velocity: data[1] },
        0xA0 => MidiMessage::PolyPressure { channel, note: data[0], pressure: data[1] },
        0xB0 => MidiMessage::ControlChange { channel, controller: data[0], value: data[1] },
        0xC0 => MidiMessage::ProgramChange { channel, program: data[0] },
        0xD0 => MidiMessage::ChannelPressure { channel, pressure: data[0] },
        0xE0 => MidiMessage::PitchBend { channel, value: (data[0] as u16) | ((data[1] as u16) << 7) },
        _ => {
            let mut raw = vec![status];
            raw.extend_from_slice(data);
            MidiMessage::System(raw)
        }
    }
}

/// Streaming MIDI parser. Feed it bytes as they arrive, in any chunking.
#[derive(Debug, Default)]
pub struct Parser {
    /// Current status (running status for channel messages).
    status: Option<u8>,
    data: Vec<u8>,
    sysex: Option<Vec<u8>>,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed bytes and append every complete message to `out`.
    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<MidiMessage>) {
        for &b in bytes {
            self.feed_byte(b, out);
        }
    }

    /// Convenience: feed bytes and return the complete messages.
    pub fn parse(&mut self, bytes: &[u8]) -> Vec<MidiMessage> {
        let mut out = Vec::new();
        self.feed(bytes, &mut out);
        out
    }

    fn feed_byte(&mut self, b: u8, out: &mut Vec<MidiMessage>) {
        // Realtime: may appear anywhere, touches no state.
        if b >= 0xF8 {
            out.push(MidiMessage::System(vec![b]));
            return;
        }
        match b {
            0xF0 => {
                self.sysex = Some(Vec::new());
                self.status = None;
                self.data.clear();
            }
            0xF7 => {
                if let Some(payload) = self.sysex.take() {
                    out.push(MidiMessage::SysEx(payload));
                }
            }
            0x80..=0xF6 => {
                // Any other status aborts an unterminated SysEx.
                self.sysex = None;
                self.data.clear();
                match data_len(b) {
                    Some(0) => {
                        out.push(MidiMessage::System(vec![b]));
                        self.status = None;
                    }
                    Some(_) => self.status = Some(b),
                    None => self.status = None,
                }
            }
            _ => {
                // Data byte.
                if let Some(sysex) = self.sysex.as_mut() {
                    sysex.push(b);
                    return;
                }
                let Some(status) = self.status else { return };
                self.data.push(b);
                if Some(self.data.len()) == data_len(status) {
                    out.push(build(status, &self.data));
                    self.data.clear();
                    if status >= 0xF0 {
                        // System common messages do not set running status.
                        self.status = None;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_control_change() {
        let mut p = Parser::new();
        assert_eq!(p.parse(&[0xB0, 0x0C, 0x05]), vec![MidiMessage::cc(0x0C, 0x05)]);
    }

    #[test]
    fn running_status_repeats_previous_status() {
        let mut p = Parser::new();
        let msgs = p.parse(&[0xB0, 0x0C, 0x08, 0x2C, 0x40, 0x2C, 0x41]);
        assert_eq!(msgs, vec![MidiMessage::cc(0x0C, 0x08), MidiMessage::cc(0x2C, 0x40), MidiMessage::cc(0x2C, 0x41)]);
    }

    #[test]
    fn messages_split_across_feeds() {
        let mut p = Parser::new();
        assert!(p.parse(&[0x90, 0x00]).is_empty());
        assert_eq!(p.parse(&[0x00]), vec![MidiMessage::NoteOn { channel: 0, note: 0, velocity: 0 }]);
    }

    #[test]
    fn sysex_across_feeds_with_realtime_inside() {
        let mut p = Parser::new();
        let mut out = Vec::new();
        p.feed(&[0xF0, 0x00, 0x00, 0x66], &mut out);
        p.feed(&[0xF8, 0x05, 0x00, 0xF7], &mut out);
        assert_eq!(out, vec![MidiMessage::System(vec![0xF8]), MidiMessage::SysEx(vec![0x00, 0x00, 0x66, 0x05, 0x00])]);
    }

    #[test]
    fn sysex_clears_running_status() {
        let mut p = Parser::new();
        let msgs = p.parse(&[0xB0, 0x01, 0x02, 0xF0, 0x01, 0xF7, 0x03, 0x04]);
        assert_eq!(msgs, vec![MidiMessage::cc(1, 2), MidiMessage::SysEx(vec![1])]);
    }

    #[test]
    fn unterminated_sysex_is_dropped_on_new_status() {
        let mut p = Parser::new();
        let msgs = p.parse(&[0xF0, 0x01, 0x02, 0xB0, 0x07, 0x7F]);
        assert_eq!(msgs, vec![MidiMessage::cc(7, 0x7F)]);
    }

    #[test]
    fn stray_data_bytes_are_ignored() {
        let mut p = Parser::new();
        assert!(p.parse(&[0x01, 0x02, 0x03]).is_empty());
    }

    #[test]
    fn system_common_does_not_set_running_status() {
        let mut p = Parser::new();
        let msgs = p.parse(&[0xF3, 0x05, 0x06, 0x07]);
        assert_eq!(msgs, vec![MidiMessage::System(vec![0xF3, 0x05])]);
    }

    #[test]
    fn pitch_bend_roundtrip() {
        let m = MidiMessage::PitchBend { channel: 3, value: 0x2000 };
        let mut p = Parser::new();
        assert_eq!(p.parse(&m.to_bytes()), vec![m]);
    }

    #[test]
    fn encode_roundtrip_all_channel_messages() {
        let msgs = vec![
            MidiMessage::NoteOff { channel: 1, note: 60, velocity: 10 },
            MidiMessage::NoteOn { channel: 15, note: 0, velocity: 127 },
            MidiMessage::PolyPressure { channel: 0, note: 3, pressure: 0x1C },
            MidiMessage::ControlChange { channel: 2, controller: 0x47, value: 0x41 },
            MidiMessage::ProgramChange { channel: 4, program: 9 },
            MidiMessage::ChannelPressure { channel: 5, pressure: 77 },
            MidiMessage::SysEx(vec![0x00, 0x00, 0x66, 0x05, 0x00, 0x10]),
        ];
        let bytes: Vec<u8> = msgs.iter().flat_map(MidiMessage::to_bytes).collect();
        let mut p = Parser::new();
        assert_eq!(p.parse(&bytes), msgs);
    }
}
