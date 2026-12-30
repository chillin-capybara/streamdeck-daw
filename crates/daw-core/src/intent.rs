use crate::model::PanSide;

/// A high-level request from the UI, independent of any protocol.
///
/// Strip indices are surface-relative (0 = leftmost strip of the current
/// bank). Encoder deltas are in detents (positive = clockwise). Fader deltas
/// are fractions of the full fader travel.
#[derive(Debug, Clone, PartialEq)]
pub enum Intent {
    // Faders
    FaderDelta { strip: usize, delta: f32 },
    FaderReset { strip: usize },

    // Pan
    PanDelta { strip: usize, side: PanSide, delta: i32 },
    PanReset { strip: usize, side: PanSide },

    // Sends (send 0 = A)
    SendDelta { strip: usize, send: u8, delta: i32 },
    SendReset { strip: usize, send: u8 },
    SendMuteToggle { strip: usize, send: u8 },
    SendPrePostToggle { strip: usize, send: u8 },

    // Strip switches
    ToggleMute { strip: usize },
    ToggleSolo { strip: usize },
    ToggleRec { strip: usize },
    Select { strip: usize },

    // Navigation
    /// Shift the visible strips by n tracks (negative = left).
    ScrollTracks(i32),
    /// Shift by n whole banks.
    ScrollBank(i32),

    /// Hold or release fine-adjust.
    Fine(bool),

    // Plug-ins
    /// Show the inserts of a strip so one can be picked.
    PluginShowInserts { strip: usize },
    /// Slot switch 0..=3: picks an insert (insert view) or toggles a
    /// switched parameter (parameter view).
    PluginSlotPress(usize),
    PluginParamDelta { param: usize, delta: i32 },
    /// Page through inserts/parameters.
    PluginPage(i32),
    PluginToggleView,
    PluginBypass,
    PluginCompare,
    PluginWindow,
}
