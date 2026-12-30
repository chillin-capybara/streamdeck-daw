//! Messages the surface (we) sends to the host (Pro Tools).

use daw_core::Outbox;

use crate::switches::{Switch, StripPort, strip};

/// Highest fader value (14 bit).
pub const FADER_MAX: u16 = 0x3FFF;

/// Reply to the host's ping (`90 00 00`).
pub fn ping_reply(out: &mut Outbox) {
    out.push([0x90, 0x00, 0x7F]);
}

/// Switch press (`on = true`) or release, as zone select + port.
pub fn switch(out: &mut Outbox, sw: Switch, on: bool) {
    out.push([0xB0, 0x0F, sw.zone]);
    out.push([0xB0, 0x2F, if on { 0x40 } else { 0x00 } | (sw.port & 0x07)]);
}

/// A full press-and-release.
pub fn press(out: &mut Outbox, sw: Switch) {
    switch(out, sw, true);
    switch(out, sw, false);
}

/// Press `target` while `modifier` is held.
pub fn press_with(out: &mut Outbox, modifier: Switch, target: Switch) {
    switch(out, modifier, true);
    press(out, target);
    switch(out, modifier, false);
}

/// Fader touch / release.
pub fn fader_touch(out: &mut Outbox, strip_index: usize, touched: bool) {
    switch(out, strip(strip_index, StripPort::FaderTouch), touched);
}

/// Fader position, 0..=0x3FFF.
pub fn fader(out: &mut Outbox, strip_index: usize, value: u16) {
    let value = value.min(FADER_MAX);
    let z = strip_index as u8 & 0x07;
    out.push([0xB0, z, (value >> 7) as u8]);
    out.push([0xB0, 0x20 | z, (value & 0x7F) as u8]);
}

/// Encode a relative encoder delta: `0x40 + n` clockwise, `n` counter-clockwise.
/// Magnitude is clamped to 1..=63. Returns `None` for zero.
pub fn delta_byte(delta: i32) -> Option<u8> {
    match delta {
        0 => None,
        d if d > 0 => Some(0x40 | d.min(0x3F) as u8),
        d => Some(d.unsigned_abs().min(0x3F) as u8),
    }
}

/// V-pot rotation (`vpot` = 0..=0x0C, see [`crate::switches::vpot`]).
/// Large deltas are split into several messages.
pub fn vpot_delta(out: &mut Outbox, vpot: u8, delta: i32) {
    let mut remaining = delta;
    while remaining != 0 {
        let step = remaining.clamp(-0x3F, 0x3F);
        if let Some(b) = delta_byte(step) {
            out.push([0xB0, 0x40 | (vpot & 0x0F), b]);
        }
        remaining -= step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switches;

    fn bytes(f: impl FnOnce(&mut Outbox)) -> Vec<u8> {
        let mut o = Outbox::new();
        f(&mut o);
        o.bytes()
    }

    #[test]
    fn ping_reply_bytes() {
        assert_eq!(bytes(ping_reply), vec![0x90, 0x00, 0x7F]);
    }

    #[test]
    fn switch_press_and_release() {
        // Solo on strip 5: zone 04, port 3.
        let sw = switches::strip(4, StripPort::Solo);
        assert_eq!(bytes(|o| switch(o, sw, true)), vec![0xB0, 0x0F, 0x04, 0xB0, 0x2F, 0x43]);
        assert_eq!(bytes(|o| switch(o, sw, false)), vec![0xB0, 0x0F, 0x04, 0xB0, 0x2F, 0x03]);
    }

    #[test]
    fn press_with_modifier_order() {
        let b = bytes(|o| press_with(o, switches::DEFAULT, switches::strip(0, StripPort::Select)));
        assert_eq!(
            b,
            vec![
                0xB0, 0x0F, 0x0C, 0xB0, 0x2F, 0x41, // DEFAULT down
                0xB0, 0x0F, 0x00, 0xB0, 0x2F, 0x41, // SELECT down
                0xB0, 0x0F, 0x00, 0xB0, 0x2F, 0x01, // SELECT up
                0xB0, 0x0F, 0x0C, 0xB0, 0x2F, 0x01, // DEFAULT up
            ]
        );
    }

    #[test]
    fn fader_touch_and_move() {
        assert_eq!(bytes(|o| fader_touch(o, 2, true)), vec![0xB0, 0x0F, 0x02, 0xB0, 0x2F, 0x40]);
        assert_eq!(bytes(|o| fader_touch(o, 2, false)), vec![0xB0, 0x0F, 0x02, 0xB0, 0x2F, 0x00]);
        assert_eq!(bytes(|o| fader(o, 2, 0x3FFF)), vec![0xB0, 0x02, 0x7F, 0xB0, 0x22, 0x7F]);
        assert_eq!(bytes(|o| fader(o, 7, 0x0080)), vec![0xB0, 0x07, 0x01, 0xB0, 0x27, 0x00]);
        // clamped
        assert_eq!(bytes(|o| fader(o, 0, 0xFFFF)), vec![0xB0, 0x00, 0x7F, 0xB0, 0x20, 0x7F]);
    }

    #[test]
    fn delta_encoding() {
        assert_eq!(delta_byte(1), Some(0x41));
        assert_eq!(delta_byte(-1), Some(0x01));
        assert_eq!(delta_byte(5), Some(0x45));
        assert_eq!(delta_byte(-63), Some(0x3F));
        assert_eq!(delta_byte(100), Some(0x7F));
        assert_eq!(delta_byte(0), None);
    }

    #[test]
    fn vpot_messages_split_large_deltas() {
        assert_eq!(bytes(|o| vpot_delta(o, 0, 1)), vec![0xB0, 0x40, 0x41]);
        assert_eq!(bytes(|o| vpot_delta(o, 0x08, -2)), vec![0xB0, 0x48, 0x02]);
        assert_eq!(bytes(|o| vpot_delta(o, 0x0C, 70)), vec![0xB0, 0x4C, 0x7F, 0xB0, 0x4C, 0x47]);
        assert!(bytes(|o| vpot_delta(o, 0, 0)).is_empty());
    }
}
