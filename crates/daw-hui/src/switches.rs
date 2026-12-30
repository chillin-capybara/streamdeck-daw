//! HUI switch addressing. Every button/LED is a (zone, port) pair.
//!
//! Source: reverse-engineered HUI MIDI protocol (SSEI, 2010), cross-checked
//! with the Pro Tools "MIDI Control Surfaces Guide", chapter 3.

/// A HUI switch (button and its LED share the address).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Switch {
    pub zone: u8,
    pub port: u8,
}

impl Switch {
    pub const fn new(zone: u8, port: u8) -> Self {
        Self { zone, port }
    }
}

/// Number of zones (0x00..=0x1D).
pub const ZONE_COUNT: usize = 0x1E;

pub mod zone {
    pub const KEYBOARD: u8 = 0x08;
    pub const WINDOW: u8 = 0x09;
    pub const CHANNEL_SELECTION: u8 = 0x0A;
    pub const ASSIGN_1: u8 = 0x0B;
    pub const ASSIGN_2: u8 = 0x0C;
    pub const TRANSPORT: u8 = 0x0E;
    pub const DSP_EDIT: u8 = 0x1C;
}

/// Ports of a channel strip zone (zones 0x00..=0x07 = strips 1..8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StripPort {
    FaderTouch = 0,
    Select = 1,
    Mute = 2,
    Solo = 3,
    Auto = 4,
    VSel = 5,
    Insert = 6,
    RecReady = 7,
}

impl StripPort {
    pub fn from_port(port: u8) -> Option<Self> {
        Some(match port {
            0 => Self::FaderTouch,
            1 => Self::Select,
            2 => Self::Mute,
            3 => Self::Solo,
            4 => Self::Auto,
            5 => Self::VSel,
            6 => Self::Insert,
            7 => Self::RecReady,
            _ => return None,
        })
    }
}

/// A switch on channel strip `strip` (0..=7).
pub const fn strip(strip: usize, port: StripPort) -> Switch {
    Switch::new(strip as u8, port as u8)
}

// Keyboard shortcuts (zone 0x08)
pub const ALT_FINE: Switch = Switch::new(zone::KEYBOARD, 4);
pub const OPTION_ALL: Switch = Switch::new(zone::KEYBOARD, 5);

// Window (zone 0x09). In Pro Tools, "ALT" here opens/closes the plug-in window.
pub const WINDOW_MIX: Switch = Switch::new(zone::WINDOW, 0);
pub const WINDOW_EDIT: Switch = Switch::new(zone::WINDOW, 1);
pub const WINDOW_PLUGIN: Switch = Switch::new(zone::WINDOW, 5);

// Channel selection (zone 0x0A)
pub const CHANNEL_LEFT: Switch = Switch::new(zone::CHANNEL_SELECTION, 0);
pub const BANK_LEFT: Switch = Switch::new(zone::CHANNEL_SELECTION, 1);
pub const CHANNEL_RIGHT: Switch = Switch::new(zone::CHANNEL_SELECTION, 2);
pub const BANK_RIGHT: Switch = Switch::new(zone::CHANNEL_SELECTION, 3);

// Assignment 1 (zone 0x0B)
pub const OUTPUT: Switch = Switch::new(zone::ASSIGN_1, 0);
pub const INPUT: Switch = Switch::new(zone::ASSIGN_1, 1);
pub const PAN: Switch = Switch::new(zone::ASSIGN_1, 2);

/// SEND A..E (slot 0..=4). Ports run backwards: A = 7 … E = 3.
pub const fn send(slot: u8) -> Switch {
    Switch::new(zone::ASSIGN_1, 7 - slot)
}

/// Inverse of [`send`]: the send slot of an assignment-1 port.
pub const fn send_slot_of_port(port: u8) -> Option<u8> {
    if port >= 3 && port <= 7 { Some(7 - port) } else { None }
}

// Assignment 2 (zone 0x0C)
pub const ASSIGN: Switch = Switch::new(zone::ASSIGN_2, 0);
pub const DEFAULT: Switch = Switch::new(zone::ASSIGN_2, 1);
pub const SUSPEND: Switch = Switch::new(zone::ASSIGN_2, 2);
/// SHIFT = Flip mode in Pro Tools.
pub const FLIP: Switch = Switch::new(zone::ASSIGN_2, 3);
/// Master MUTE: V-SEL switches toggle send mute while lit.
pub const SEND_MUTE: Switch = Switch::new(zone::ASSIGN_2, 4);
pub const MASTER_BYPASS: Switch = Switch::new(zone::ASSIGN_2, 5);

// Transport (zone 0x0E)
pub const REWIND: Switch = Switch::new(zone::TRANSPORT, 1);
pub const FAST_FORWARD: Switch = Switch::new(zone::TRANSPORT, 2);
pub const STOP: Switch = Switch::new(zone::TRANSPORT, 3);
pub const PLAY: Switch = Switch::new(zone::TRANSPORT, 4);
pub const RECORD: Switch = Switch::new(zone::TRANSPORT, 5);

// DSP edit / plug-in section (zone 0x1C)
pub const DSP_INSERT_PARAM: Switch = Switch::new(zone::DSP_EDIT, 0);
pub const DSP_ASSIGN: Switch = Switch::new(zone::DSP_EDIT, 1);
/// SELECT 1..4 under the display (slot 0..=3).
pub const fn dsp_select(slot: usize) -> Switch {
    Switch::new(zone::DSP_EDIT, 2 + slot as u8)
}
pub const DSP_BYPASS: Switch = Switch::new(zone::DSP_EDIT, 6);
pub const DSP_COMPARE: Switch = Switch::new(zone::DSP_EDIT, 7);

/// V-pot numbers for `B0 4p vv` (delta) and `B0 1p vv` (ring).
pub mod vpot {
    /// Channel v-pots 0..=7 are the strips.
    pub const fn strip(strip: usize) -> u8 {
        strip as u8
    }
    /// The four DSP/plug-in parameter knobs (slot 0..=3).
    pub const fn param(slot: usize) -> u8 {
        8 + slot as u8
    }
    /// The SCROLL pot (pages inserts/parameters).
    pub const SCROLL: u8 = 0x0C;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_ports_are_reversed() {
        assert_eq!(send(0), Switch::new(0x0B, 7)); // A
        assert_eq!(send(4), Switch::new(0x0B, 3)); // E
        for slot in 0..5 {
            assert_eq!(send_slot_of_port(send(slot).port), Some(slot));
        }
        assert_eq!(send_slot_of_port(PAN.port), None);
    }

    #[test]
    fn strip_switch_addresses() {
        assert_eq!(strip(4, StripPort::Solo), Switch::new(0x04, 3));
        assert_eq!(strip(0, StripPort::Insert), Switch::new(0x00, 6));
        assert_eq!(StripPort::from_port(5), Some(StripPort::VSel));
        assert_eq!(StripPort::from_port(8), None);
    }

    #[test]
    fn dsp_section_addresses() {
        assert_eq!(dsp_select(0), Switch::new(0x1C, 2));
        assert_eq!(dsp_select(3), Switch::new(0x1C, 5));
        assert_eq!(vpot::param(0), 0x08);
        assert_eq!(vpot::param(3), 0x0B);
    }
}
