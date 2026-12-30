/// Colours used by the views (hex, `#RRGGBB`).
pub mod palette {
    pub const SINGLE: &str = "#3B82F6";
    pub const SENDS: &str = "#F59E0B";
    pub const PLUGIN: &str = "#A855F7";
    pub const MULTI: &str = "#22C55E";
    pub const MUTE: &str = "#EF4444";
    pub const SOLO: &str = "#EAB308";
    pub const REC: &str = "#DC2626";
    pub const NEUTRAL: &str = "#9CA3AF";
}

/// The device-wide control mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// One track: volume, pan L, pan R, track scroll.
    #[default]
    Single,
    /// One track: sends A–D (or B–E).
    Sends,
    /// Plug-in parameters, 1:1 with the four DSP knobs.
    Plugin,
    /// Four faders.
    Multi,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Single, Mode::Sends, Mode::Plugin, Mode::Multi];

    pub fn from_index(i: usize) -> Option<Mode> {
        Self::ALL.get(i).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Single => "SINGLE",
            Mode::Sends => "SENDS",
            Mode::Plugin => "PLUG-IN",
            Mode::Multi => "MULTI",
        }
    }

    pub fn accent(self) -> &'static str {
        match self {
            Mode::Single => palette::SINGLE,
            Mode::Sends => palette::SENDS,
            Mode::Plugin => palette::PLUGIN,
            Mode::Multi => palette::MULTI,
        }
    }
}
