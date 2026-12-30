//! HUI v-pot LED ring values (`B0 1y vv`) → [`Ring`].
//!
//! 11 LEDs (0..=10). Low nibble = position, bits 4-5 = mode, bit 6 = the
//! small LED under the knob (ignored).

use daw_core::{Ring, RingStyle};

pub fn decode_ring(value: u8) -> Ring {
    let pos = (value & 0x0F).min(0x0B) as f32;
    match (value >> 4) & 0x03 {
        // 0x01..=0x0B: single dot, 0x00: all off
        0 => Ring { position: ((pos - 1.0) / 10.0).clamp(0.0, 1.0), lit: pos > 0.0, style: RingStyle::Dot },
        // 0x11..=0x1B: boost/cut from centre (0x16 = centre only)
        1 => Ring { position: ((pos - 1.0) / 10.0).clamp(0.0, 1.0), lit: pos > 0.0, style: RingStyle::CenterOut },
        // 0x20..=0x2B: fill from the left (0x20 = nothing lit, e.g. -inf)
        2 => Ring { position: pos / 11.0, lit: true, style: RingStyle::Fill },
        // 0x30..=0x36: spread from centre
        _ => Ring { position: (pos / 6.0).min(1.0), lit: pos > 0.0, style: RingStyle::Spread },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn dot_mode_pan() {
        let r = decode_ring(0x06);
        assert!(close(r.position, 0.5) && r.lit && r.style == RingStyle::Dot);
        assert!(close(decode_ring(0x01).position, 0.0));
        assert!(close(decode_ring(0x0B).position, 1.0));
        assert!(!decode_ring(0x00).lit);
    }

    #[test]
    fn fill_mode_send() {
        let r = decode_ring(0x2B);
        assert!(close(r.position, 1.0) && r.style == RingStyle::Fill);
        assert!(close(decode_ring(0x20).position, 0.0));
    }

    #[test]
    fn under_led_bit_ignored() {
        assert_eq!(decode_ring(0x46), decode_ring(0x06));
    }

    #[test]
    fn center_and_spread() {
        assert_eq!(decode_ring(0x16).style, RingStyle::CenterOut);
        assert!(close(decode_ring(0x16).position, 0.5));
        assert!(close(decode_ring(0x36).position, 1.0));
        assert!(!decode_ring(0x30).lit);
    }
}
