//! Messages the host (Pro Tools) sends to the surface (us).

use midi_wire::{MidiMessage, Parser};

use crate::charset;

/// HUI SysEx header after `F0`: Mackie (00 00 66), HUI (05), 00.
pub const SYSEX_HEADER: [u8; 5] = [0x00, 0x00, 0x66, 0x05, 0x00];

/// A decoded host → surface event.
#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    Ping,
    Led { zone: u8, port: u8, on: bool },
    /// Fader position, 0..=0x3FFF.
    Fader { strip: usize, value: u16 },
    /// V-pot LED ring: index 0..=7 strips, 8..=11 plug-in params; raw value.
    Ring { index: usize, value: u8 },
    /// 4-character display: index 0..=7 strips, 8 = SELECT-ASSIGN.
    SmallDisplay { index: usize, text: String },
    /// Main display zone 0..=7 (0..=3 = line 1, 4..=7 = line 2), 10 chars.
    MainDisplay { zone: usize, text: String },
    Meter { strip: usize, side: u8, level: u8 },
    /// Timecode digits, rightmost first (raw).
    Timecode(Vec<u8>),
}

/// Stateful decoder: tracks the selected zone and pending fader MSBs.
#[derive(Debug, Default)]
pub struct HostDecoder {
    parser: Parser,
    zone: Option<u8>,
    fader_msb: [u8; 8],
    scratch: Vec<MidiMessage>,
}

impl HostDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<HostEvent>) {
        self.scratch.clear();
        self.parser.feed(bytes, &mut self.scratch);
        let msgs = std::mem::take(&mut self.scratch);
        for m in &msgs {
            self.decode(m, out);
        }
        self.scratch = msgs;
    }

    fn decode(&mut self, msg: &MidiMessage, out: &mut Vec<HostEvent>) {
        match *msg {
            MidiMessage::NoteOn { note: 0, velocity: 0, .. } => out.push(HostEvent::Ping),
            MidiMessage::ControlChange { controller, value, .. } => self.decode_cc(controller, value, out),
            MidiMessage::PolyPressure { note, pressure, .. } if note < 8 => out.push(HostEvent::Meter {
                strip: note as usize,
                side: (pressure >> 4) & 1,
                level: pressure & 0x0F,
            }),
            MidiMessage::SysEx(ref data) => decode_sysex(data, out),
            _ => {}
        }
    }

    fn decode_cc(&mut self, cc: u8, value: u8, out: &mut Vec<HostEvent>) {
        match cc {
            0x00..=0x07 => self.fader_msb[cc as usize] = value,
            0x20..=0x27 => {
                let strip = (cc - 0x20) as usize;
                let v = ((self.fader_msb[strip] as u16) << 7) | value as u16;
                out.push(HostEvent::Fader { strip, value: v });
            }
            0x0C => self.zone = Some(value),
            0x2C => {
                if let Some(zone) = self.zone {
                    out.push(HostEvent::Led { zone, port: value & 0x07, on: value & 0x40 != 0 });
                }
            }
            0x10..=0x1B => out.push(HostEvent::Ring { index: (cc - 0x10) as usize, value }),
            _ => {}
        }
    }
}

fn decode_sysex(data: &[u8], out: &mut Vec<HostEvent>) {
    let Some(body) = data.strip_prefix(&SYSEX_HEADER[..]) else { return };
    let Some((&cmd, rest)) = body.split_first() else { return };
    match cmd {
        0x10 => {
            if let Some((&index, chars)) = rest.split_first()
                && index <= 8
                && chars.len() >= 4
            {
                out.push(HostEvent::SmallDisplay { index: index as usize, text: charset::decode_small(&chars[..4]) });
            }
        }
        0x12 => {
            for chunk in rest.as_chunks::<11>().0 {
                let zone = chunk[0] as usize;
                if zone < 8 {
                    out.push(HostEvent::MainDisplay { zone, text: charset::decode_large(&chunk[1..]) });
                }
            }
        }
        0x11 => out.push(HostEvent::Timecode(rest.to_vec())),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> Vec<HostEvent> {
        let mut d = HostDecoder::new();
        let mut out = Vec::new();
        d.feed(bytes, &mut out);
        out
    }

    #[test]
    fn ping() {
        assert_eq!(decode(&[0x90, 0x00, 0x00]), vec![HostEvent::Ping]);
    }

    #[test]
    fn led_with_running_status() {
        assert_eq!(
            decode(&[0xB0, 0x0C, 0x08, 0x2C, 0x40, 0x2C, 0x02]),
            vec![HostEvent::Led { zone: 8, port: 0, on: true }, HostEvent::Led { zone: 8, port: 2, on: false }]
        );
    }

    #[test]
    fn led_without_zone_is_ignored() {
        assert!(decode(&[0xB0, 0x2C, 0x41]).is_empty());
    }

    #[test]
    fn fader_msb_lsb() {
        assert_eq!(decode(&[0xB0, 0x03, 0x7F, 0xB0, 0x23, 0x60]), vec![HostEvent::Fader { strip: 3, value: 0x3FE0 }]);
        assert_eq!(decode(&[0xB0, 0x00, 0x7F, 0x20, 0x7F]), vec![HostEvent::Fader { strip: 0, value: 0x3FFF }]);
    }

    #[test]
    fn rings() {
        assert_eq!(decode(&[0xB0, 0x10, 0x06]), vec![HostEvent::Ring { index: 0, value: 6 }]);
        assert_eq!(decode(&[0xB0, 0x1B, 0x2B]), vec![HostEvent::Ring { index: 11, value: 0x2B }]);
    }

    #[test]
    fn scribble_strip_and_select_assign() {
        let mut b = vec![0xF0, 0x00, 0x00, 0x66, 0x05, 0x00, 0x10, 0x02];
        b.extend_from_slice(b"Vox1");
        b.push(0xF7);
        assert_eq!(decode(&b), vec![HostEvent::SmallDisplay { index: 2, text: "Vox1".into() }]);

        let mut b = vec![0xF0, 0x00, 0x00, 0x66, 0x05, 0x00, 0x10, 0x08];
        b.extend_from_slice(b"PanR");
        b.push(0xF7);
        assert_eq!(decode(&b), vec![HostEvent::SmallDisplay { index: 8, text: "PanR".into() }]);
    }

    #[test]
    fn main_display_multiple_zones() {
        let mut b = vec![0xF0, 0x00, 0x00, 0x66, 0x05, 0x00, 0x12, 0x00];
        b.extend_from_slice(b"Threshold ");
        b.push(0x04);
        b.extend_from_slice(b"  -12.0 dB");
        b.push(0xF7);
        assert_eq!(
            decode(&b),
            vec![
                HostEvent::MainDisplay { zone: 0, text: "Threshold ".into() },
                HostEvent::MainDisplay { zone: 4, text: "  -12.0 dB".into() },
            ]
        );
    }

    #[test]
    fn foreign_sysex_is_ignored() {
        assert!(decode(&[0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7]).is_empty());
    }

    #[test]
    fn meters() {
        assert_eq!(decode(&[0xA0, 0x02, 0x1C]), vec![HostEvent::Meter { strip: 2, side: 1, level: 0x0C }]);
    }
}
