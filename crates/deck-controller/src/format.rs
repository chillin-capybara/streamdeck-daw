//! Text formatting for dial panels.

/// "−∞ dB", "0.0 dB", "+3.5 dB", "-12.0 dB".
pub fn db(db: f32) -> String {
    if db.is_infinite() && db < 0.0 {
        "-∞ dB".to_string()
    } else if db.abs() < 0.05 {
        "0.0 dB".to_string()
    } else if db > 0.0 {
        format!("+{db:.1} dB")
    } else {
        format!("{db:.1} dB")
    }
}

/// Pan position 0..=1 → "<100" … "C" … "100>".
pub fn pan(position: f32) -> String {
    let v = ((position.clamp(0.0, 1.0) * 2.0 - 1.0) * 100.0).round() as i32;
    match v {
        0 => "C".to_string(),
        v if v < 0 => format!("<{}", -v),
        v => format!("{v}>"),
    }
}

/// A DAW readout that is a level (e.g. "-6.2", "+3.0", "-inf") gets a unit.
pub fn level_readout(text: &str) -> String {
    let t = text.trim();
    let numeric = t.parse::<f32>().is_ok() || t.eq_ignore_ascii_case("-inf");
    if numeric { format!("{t} dB") } else { t.to_string() }
}

/// Send slot 0..=4 → 'A'..='E'.
pub fn send_letter(slot: u8) -> char {
    (b'A' + slot.min(4)) as char
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_formatting() {
        assert_eq!(db(f32::NEG_INFINITY), "-∞ dB");
        assert_eq!(db(0.01), "0.0 dB");
        assert_eq!(db(3.5), "+3.5 dB");
        assert_eq!(db(-12.0), "-12.0 dB");
    }

    #[test]
    fn pan_formatting() {
        assert_eq!(pan(0.5), "C");
        assert_eq!(pan(0.0), "<100");
        assert_eq!(pan(1.0), "100>");
        assert_eq!(pan(0.4), "<20");
    }

    #[test]
    fn readouts() {
        assert_eq!(level_readout("-6.2"), "-6.2 dB");
        assert_eq!(level_readout("-inf"), "-inf dB");
        assert_eq!(level_readout("Verb"), "Verb");
    }

    #[test]
    fn letters() {
        assert_eq!(send_letter(0), 'A');
        assert_eq!(send_letter(4), 'E');
    }
}
