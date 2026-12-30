/// Number of dials on a Stream Deck+.
pub const DIALS: usize = 4;
/// Number of context keys (bottom row).
pub const CONTEXT_KEYS: usize = 4;

/// What a key does, derived from where it sits on the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeySlot {
    /// Top row: mode selector 0..=3.
    Mode(usize),
    /// Bottom row: context key 0..=3, meaning depends on the mode.
    Context(usize),
}

impl KeySlot {
    /// Index into [`crate::DeckView::keys`] (modes 0..=3, context 4..=7).
    pub fn index(self) -> usize {
        match self {
            KeySlot::Mode(i) => i,
            KeySlot::Context(i) => CONTEXT_KEYS + i,
        }
    }
}

/// A user action on the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// `pressed` = the dial was held down while turning.
    DialRotate { dial: usize, ticks: i32, pressed: bool },
    DialDown { dial: usize },
    DialUp { dial: usize },
    /// Tap on the touch-strip panel above a dial.
    DialTouch { dial: usize, hold: bool },
    KeyDown { key: KeySlot },
    KeyUp { key: KeySlot },
}
