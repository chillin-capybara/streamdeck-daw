//! HUI display character sets → Unicode.

/// 4-character scribble strips and the SELECT-ASSIGN display.
pub fn small_char(b: u8) -> char {
    const LOW: [char; 32] = [
        'ì', '↑', '→', '↓', '←', '¿', 'à', 'Ø', 'ø', 'ò', 'ù', 'Ň', 'Ç', 'ê', 'É', 'é', //
        'è', 'Æ', 'æ', 'Å', 'å', 'Ä', 'ä', 'Ö', 'ö', 'Ü', 'ü', '℃', '℉', 'ß', '£', '¥',
    ];
    match b {
        0x00..=0x1F => LOW[b as usize],
        0x7F => '░',
        0x20..=0x7E => b as char,
        _ => ' ',
    }
}

/// The 2×40 main (DSP edit) display.
pub fn large_char(b: u8) -> char {
    match b {
        0x10..=0x18 => '▮', // bar-graph segments
        0x19 => '♪',
        0x1A => '℃',
        0x1B => '℉',
        0x1C => '▼',
        0x1D => '►',
        0x1E => '◄',
        0x1F => '▲',
        0x7E => '→',
        0x7F => '←',
        0x20..=0x7D => b as char,
        _ => ' ',
    }
}

pub fn decode_small(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| small_char(b)).collect()
}

pub fn decode_large(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| large_char(b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_passes_through() {
        assert_eq!(decode_small(b"Vox1"), "Vox1");
        assert_eq!(decode_large(b"Threshold "), "Threshold ");
    }

    #[test]
    fn special_glyphs() {
        assert_eq!(small_char(0x01), '↑');
        assert_eq!(small_char(0x7F), '░');
        assert_eq!(large_char(0x1D), '►');
        assert_eq!(large_char(0x00), ' ');
    }
}
