use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Left or right pan of a stereo track (mono tracks only have `Left`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanSide {
    Left,
    Right,
}

/// What the channel v-pots currently control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VpotAssignment {
    Pan(PanSide),
    /// Send slot, 0 = A … 4 = E.
    Send(u8),
    #[default]
    Other,
}

/// How a ring of LEDs around an encoder is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RingStyle {
    /// One LED (e.g. pan position).
    #[default]
    Dot,
    /// Fills from the centre outward (boost/cut).
    CenterOut,
    /// Fills from the left (e.g. a send level).
    Fill,
    /// Spreads symmetrically from the centre (e.g. width or Q).
    Spread,
}

/// State of an encoder's LED ring.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ring {
    /// 0.0 ..= 1.0.
    pub position: f32,
    /// `false` when all LEDs are off (e.g. no pan on this track).
    pub lit: bool,
    pub style: RingStyle,
}

/// A short-lived message from the DAW (e.g. a value readout that replaces the
/// track name for a moment).
#[derive(Debug, Clone, PartialEq)]
pub struct TimedText {
    pub text: String,
    pub at: Instant,
}

impl TimedText {
    pub fn fresh(&self, now: Instant, max_age: Duration) -> bool {
        now.saturating_duration_since(self.at) <= max_age
    }
}

/// One mixer channel strip as seen through the control surface.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StripState {
    pub name: String,
    /// Temporary readout (value, send destination, …) shown instead of the name.
    pub info: Option<TimedText>,
    /// Fader position, 0.0 ..= 1.0.
    pub fader: f32,
    /// Fader level in dB if the driver knows it. `-inf` = silence.
    pub fader_db: Option<f32>,
    /// `true` while *we* are touching the fader.
    pub touched: bool,
    pub select: bool,
    pub mute: bool,
    pub solo: bool,
    pub rec: bool,
    /// Insert/plug-in edit focus on this strip.
    pub insert: bool,
    pub vsel: bool,
    pub auto: bool,
}

impl StripState {
    /// The info text if it is still fresh.
    pub fn fresh_info(&self, now: Instant, max_age: Duration) -> Option<&str> {
        self.info.as_ref().filter(|i| i.fresh(now, max_age)).map(|i| i.text.as_str())
    }
}

/// One of the four plug-in parameter slots (or insert slots in insert view).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PluginColumn {
    /// Upper display line (parameter or insert name).
    pub top: String,
    /// Lower display line (parameter value).
    pub bottom: String,
    pub ring: Ring,
    /// LED of the switch under this slot (e.g. a switched parameter is on).
    pub switch_on: bool,
}

/// Plug-in editing state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PluginState {
    /// `true` = parameter view, `false` = insert selection view.
    pub param_mode: bool,
    pub bypass: bool,
    pub compare: bool,
    pub columns: [PluginColumn; 4],
}

/// Everything the UI may show, mirrored from the DAW.
#[derive(Debug, Clone, PartialEq)]
pub struct MixerModel {
    pub online: bool,
    pub strips: Vec<StripState>,
    pub assignment: VpotAssignment,
    /// Text of the assignment indicator (e.g. "Pan", "PanR").
    pub assignment_text: String,
    /// Last known ring per (assignment, strip). Lets the UI show e.g. the pan
    /// position while sends are assigned.
    pub rings: HashMap<(VpotAssignment, usize), Ring>,
    /// Send destination names per (send slot, strip), when the DAW reported them.
    pub send_names: HashMap<(u8, usize), String>,
    /// Pressing a strip's v-pot switch toggles the send's mute (instead of pre/post).
    pub send_mute_mode: bool,
    pub plugin: PluginState,
    /// Main text display, if the protocol has one (HUI: 2 × 40 characters).
    pub main_display: [String; 2],
}

impl MixerModel {
    pub fn new(strip_count: usize) -> Self {
        Self {
            online: false,
            strips: vec![StripState::default(); strip_count],
            assignment: VpotAssignment::Other,
            assignment_text: String::new(),
            rings: HashMap::new(),
            send_names: HashMap::new(),
            send_mute_mode: false,
            plugin: PluginState::default(),
            main_display: [String::new(), String::new()],
        }
    }

    pub fn strip(&self, index: usize) -> Option<&StripState> {
        self.strips.get(index)
    }

    pub fn ring(&self, assignment: VpotAssignment, strip: usize) -> Option<Ring> {
        self.rings.get(&(assignment, strip)).copied()
    }

    pub fn send_name(&self, send: u8, strip: usize) -> Option<&str> {
        self.send_names.get(&(send, strip)).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_model_has_strips_and_is_offline() {
        let m = MixerModel::new(8);
        assert_eq!(m.strips.len(), 8);
        assert!(!m.online);
        assert_eq!(m.assignment, VpotAssignment::Other);
    }

    #[test]
    fn fresh_info_expires() {
        let t0 = Instant::now();
        let s = StripState { info: Some(TimedText { text: "-6.2".into(), at: t0 }), ..Default::default() };
        assert_eq!(s.fresh_info(t0 + Duration::from_millis(500), Duration::from_secs(1)), Some("-6.2"));
        assert_eq!(s.fresh_info(t0 + Duration::from_secs(2), Duration::from_secs(1)), None);
    }

    #[test]
    fn ring_lookup_by_assignment() {
        let mut m = MixerModel::new(8);
        let r = Ring { position: 0.5, lit: true, style: RingStyle::Dot };
        m.rings.insert((VpotAssignment::Pan(PanSide::Left), 0), r);
        assert_eq!(m.ring(VpotAssignment::Pan(PanSide::Left), 0), Some(r));
        assert_eq!(m.ring(VpotAssignment::Pan(PanSide::Right), 0), None);
    }
}
