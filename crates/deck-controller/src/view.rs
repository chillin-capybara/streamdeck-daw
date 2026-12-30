use std::time::Instant;

use daw_core::{MixerModel, PanSide, Ring, RingStyle, StripState, VpotAssignment};

use crate::controller::Controller;
use crate::format;
use crate::input::{CONTEXT_KEYS, DIALS, KeySlot};
use crate::mode::{Mode, palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarKind {
    /// Fills from the left (fader, send level).
    Fill,
    /// Position around a centre (pan, boost/cut).
    Pan,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    /// 0.0 ..= 1.0
    pub value: f32,
    pub kind: BarKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DialState {
    #[default]
    Normal,
    /// Not available (offline, no pan on this track, …).
    Dimmed,
    Muted,
    Soloed,
}

/// One touch-strip panel.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DialView {
    /// Top-left: usually the track name.
    pub title: String,
    /// Top-right: what the dial controls.
    pub label: String,
    /// Big centre text.
    pub value: String,
    pub bar: Option<Bar>,
    pub accent: &'static str,
    pub state: DialState,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct KeyView {
    pub label: String,
    pub sub: String,
    pub accent: &'static str,
    pub lit: bool,
}

impl KeyView {
    fn new(label: impl Into<String>, sub: impl Into<String>, accent: &'static str, lit: bool) -> Self {
        Self { label: label.into(), sub: sub.into(), accent, lit }
    }
}

/// Everything the device should show.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeckView {
    pub dials: [DialView; DIALS],
    /// 0..=3 mode keys, 4..=7 context keys (see [`KeySlot::index`]).
    pub keys: [KeyView; 2 * CONTEXT_KEYS],
}

impl DeckView {
    pub fn key(&self, slot: KeySlot) -> Option<&KeyView> {
        self.keys.get(slot.index())
    }
}

fn strip_title(strip: Option<&StripState>, index: usize) -> String {
    match strip {
        Some(s) if !s.name.is_empty() => s.name.clone(),
        _ => format!("Ch {}", index + 1),
    }
}

fn strip_state(strip: Option<&StripState>) -> DialState {
    match strip {
        Some(s) if s.mute => DialState::Muted,
        Some(s) if s.solo => DialState::Soloed,
        _ => DialState::Normal,
    }
}

fn ring_bar(ring: Ring) -> Bar {
    let kind = match ring.style {
        RingStyle::Dot | RingStyle::CenterOut => BarKind::Pan,
        RingStyle::Fill | RingStyle::Spread => BarKind::Fill,
    };
    Bar { value: ring.position, kind }
}

impl Controller {
    /// Build the full device view from the DAW model.
    pub fn view(&self, model: &MixerModel, now: Instant) -> DeckView {
        let accent = self.mode.accent();
        let dials = std::array::from_fn(|d| {
            if model.online {
                self.dial_view(d, model, now)
            } else {
                DialView {
                    title: "Pro Tools".into(),
                    value: "offline".into(),
                    accent,
                    state: DialState::Dimmed,
                    ..Default::default()
                }
            }
        });
        let mut keys: [KeyView; 2 * CONTEXT_KEYS] = Default::default();
        for (i, m) in Mode::ALL.iter().enumerate() {
            keys[i] = KeyView::new(m.label(), "", m.accent(), *m == self.mode);
        }
        for i in 0..CONTEXT_KEYS {
            keys[CONTEXT_KEYS + i] = self.context_key(i, model);
        }
        DeckView { dials, keys }
    }

    fn readout<'a>(&self, strip: Option<&'a StripState>, now: Instant) -> Option<&'a str> {
        strip.and_then(|s| s.fresh_info(now, self.config.readout_time))
    }

    fn fader_dial(&self, index: usize, label: String, model: &MixerModel, now: Instant) -> DialView {
        let strip = model.strip(index);
        let value = match (self.readout(strip, now), strip.and_then(|s| s.fader_db)) {
            (Some(r), _) => format::level_readout(r),
            (None, Some(db)) => format::db(db),
            (None, None) => "—".into(),
        };
        DialView {
            title: strip_title(strip, index),
            label,
            value,
            bar: strip.map(|s| Bar { value: s.fader, kind: BarKind::Fill }),
            accent: self.mode.accent(),
            state: strip_state(strip),
        }
    }

    fn pan_dial(&self, side: PanSide, model: &MixerModel, now: Instant) -> DialView {
        let strip = model.strip(0);
        let assignment = VpotAssignment::Pan(side);
        let label = match side {
            PanSide::Left => "PAN L",
            PanSide::Right => "PAN R",
        };
        let mut v = DialView {
            title: strip_title(strip, 0),
            label: label.into(),
            value: "—".into(),
            bar: None,
            accent: self.mode.accent(),
            state: DialState::Normal,
        };
        match model.ring(assignment, 0) {
            Some(r) if r.lit => {
                v.value = format::pan(r.position);
                v.bar = Some(Bar { value: r.position, kind: BarKind::Pan });
            }
            Some(_) => {
                v.value = if side == PanSide::Right { "mono".into() } else { "no pan".into() };
                v.state = DialState::Dimmed;
            }
            None => {}
        }
        if model.assignment == assignment
            && let Some(r) = self.readout(strip, now)
        {
            v.value = r.to_string();
        }
        v
    }

    fn send_dial(&self, dial: usize, model: &MixerModel, now: Instant) -> DialView {
        let send = self.send_offset + dial as u8;
        let letter = format::send_letter(send);
        let strip = model.strip(0);
        let assignment = VpotAssignment::Send(send);
        let mut v = DialView {
            title: model.send_name(send, 0).map_or_else(|| format!("Send {letter}"), str::to_string),
            label: format!("SEND {letter}"),
            value: String::new(),
            bar: model.ring(assignment, 0).map(ring_bar),
            accent: self.mode.accent(),
            state: DialState::Normal,
        };
        if model.assignment == assignment
            && let Some(r) = self.readout(strip, now)
        {
            if model.send_name(send, 0) == Some(r) {
                v.value = strip_title(strip, 0);
            } else {
                v.value = r.to_string();
            }
        } else {
            v.value = strip_title(strip, 0);
        }
        v
    }

    fn plugin_dial(&self, dial: usize, model: &MixerModel) -> DialView {
        let p = &model.plugin;
        let col = &p.columns[dial];
        let label = if p.param_mode {
            format!("P{}", dial + 1)
        } else if dial == DIALS - 1 {
            "INS 4 ⟳".into()
        } else {
            format!("INS {}", dial + 1)
        };
        let empty = col.top.is_empty() && col.bottom.is_empty();
        DialView {
            title: if empty { "—".into() } else { col.top.clone() },
            label,
            value: col.bottom.clone(),
            bar: (p.param_mode && !empty && col.ring.lit).then(|| ring_bar(col.ring)),
            accent: self.mode.accent(),
            state: if p.bypass { DialState::Dimmed } else { DialState::Normal },
        }
    }

    fn dial_view(&self, d: usize, model: &MixerModel, now: Instant) -> DialView {
        match self.mode {
            Mode::Single => match d {
                0 => self.fader_dial(0, "VOL".into(), model, now),
                1 => self.pan_dial(PanSide::Left, model, now),
                2 => self.pan_dial(PanSide::Right, model, now),
                _ => DialView {
                    title: "Track".into(),
                    label: "TRACK".into(),
                    value: strip_title(model.strip(0), 0),
                    bar: None,
                    accent: self.mode.accent(),
                    state: strip_state(model.strip(0)),
                },
            },
            Mode::Sends => self.send_dial(d, model, now),
            Mode::Plugin => self.plugin_dial(d, model),
            Mode::Multi => {
                let index = self.multi_offset + d;
                let selected = model.strip(index).is_some_and(|s| s.select);
                let label = if selected { format!("● {}", index + 1) } else { format!("CH {}", index + 1) };
                self.fader_dial(index, label, model, now)
            }
        }
    }

    fn context_key(&self, i: usize, model: &MixerModel) -> KeyView {
        let strip = model.strip(0);
        let flag = |f: fn(&StripState) -> bool| strip.is_some_and(f);
        match (self.mode, i) {
            (Mode::Single, 0) => KeyView::new("MUTE", "", palette::MUTE, flag(|s| s.mute)),
            (Mode::Single, 1) => KeyView::new("SOLO", "", palette::SOLO, flag(|s| s.solo)),
            (Mode::Single, 2) => KeyView::new("REC", "", palette::REC, flag(|s| s.rec)),
            (Mode::Single, _) => KeyView::new("PLUG-INS", "▸", palette::PLUGIN, false),

            (Mode::Sends, 0) => KeyView::new("◀ TRACK", "", palette::NEUTRAL, false),
            (Mode::Sends, 1) => KeyView::new("TRACK ▶", "", palette::NEUTRAL, false),
            (Mode::Sends, 2) => {
                let label = if self.send_offset == 0 { "A–D" } else { "B–E" };
                KeyView::new(label, "sends", palette::SENDS, self.send_offset == 1)
            }
            (Mode::Sends, _) => {
                KeyView::new("PRE/POST", format!("Send {}", format::send_letter(self.last_send)), palette::SENDS, false)
            }

            (Mode::Plugin, 0) => KeyView::new("◀ PAGE", "", palette::NEUTRAL, false),
            (Mode::Plugin, 1) => KeyView::new("PAGE ▶", "", palette::NEUTRAL, false),
            (Mode::Plugin, 2) => {
                let label = if model.plugin.param_mode { "INSERTS" } else { "PARAMS" };
                KeyView::new(label, "hold: window", palette::PLUGIN, false)
            }
            (Mode::Plugin, _) => KeyView::new("BYPASS", "hold: compare", palette::MUTE, model.plugin.bypass),

            (Mode::Multi, 0) => KeyView::new("◀ BANK", "", palette::NEUTRAL, false),
            (Mode::Multi, 1) => KeyView::new("BANK ▶", "", palette::NEUTRAL, false),
            (Mode::Multi, 2) => {
                let label = if self.multi_offset == 0 { "1–4" } else { "5–8" };
                KeyView::new(label, "strips", palette::MULTI, self.multi_offset == 4)
            }
            (Mode::Multi, _) => KeyView::new("SOLO", "hold", palette::SOLO, self.solo_hold),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;
    use daw_core::TimedText;
    use std::time::Duration;

    fn online_model() -> MixerModel {
        let mut m = MixerModel::new(8);
        m.online = true;
        for (i, n) in ["Kick", "Snr", "Bass", "Vox", "Gtr", "Keys", "Pad", "FX"].iter().enumerate() {
            m.strips[i].name = n.to_string();
        }
        m
    }

    #[test]
    fn offline_view() {
        let c = Controller::default();
        let v = c.view(&MixerModel::new(8), Instant::now());
        assert!(v.dials.iter().all(|d| d.value == "offline" && d.state == DialState::Dimmed));
        assert!(v.keys[0].lit); // Single is active
    }

    #[test]
    fn single_view() {
        let c = Controller::default();
        let mut m = online_model();
        m.strips[0].fader = 0.775;
        m.strips[0].fader_db = Some(0.0);
        m.strips[0].mute = true;
        m.rings.insert((VpotAssignment::Pan(PanSide::Left), 0), Ring { position: 0.3, lit: true, style: RingStyle::Dot });
        m.rings.insert((VpotAssignment::Pan(PanSide::Right), 0), Ring { position: 0.0, lit: false, style: RingStyle::Dot });
        let v = c.view(&m, Instant::now());
        assert_eq!(v.dials[0].title, "Kick");
        assert_eq!(v.dials[0].label, "VOL");
        assert_eq!(v.dials[0].value, "0.0 dB");
        assert_eq!(v.dials[0].state, DialState::Muted);
        assert_eq!(v.dials[1].value, "<40");
        assert_eq!(v.dials[1].bar, Some(Bar { value: 0.3, kind: BarKind::Pan }));
        assert_eq!(v.dials[2].value, "mono");
        assert_eq!(v.dials[2].state, DialState::Dimmed);
        assert_eq!(v.dials[3].value, "Kick");
        assert_eq!(v.keys[4].label, "MUTE");
        assert!(v.keys[4].lit);
    }

    #[test]
    fn fader_readout_replaces_value_while_fresh() {
        let c = Controller::default();
        let mut m = online_model();
        let t0 = Instant::now();
        m.strips[0].fader_db = Some(-6.0);
        m.strips[0].info = Some(TimedText { text: "-6.2".into(), at: t0 });
        assert_eq!(c.view(&m, t0 + Duration::from_millis(500)).dials[0].value, "-6.2 dB");
        assert_eq!(c.view(&m, t0 + Duration::from_secs(5)).dials[0].value, "-6.0 dB");
    }

    #[test]
    fn sends_view_uses_destination_names() {
        let mut c = Controller::default();
        let mut m = online_model();
        c.handle(Input::KeyDown { key: KeySlot::Mode(1) }, &m, Instant::now());
        m.send_names.insert((0, 0), "Verb".into());
        m.rings.insert((VpotAssignment::Send(0), 0), Ring { position: 0.5, lit: true, style: RingStyle::Fill });
        let v = c.view(&m, Instant::now());
        assert_eq!(v.dials[0].title, "Verb");
        assert_eq!(v.dials[0].label, "SEND A");
        assert_eq!(v.dials[0].value, "Kick");
        assert_eq!(v.dials[0].bar, Some(Bar { value: 0.5, kind: BarKind::Fill }));
        assert_eq!(v.dials[1].title, "Send B");
        assert!(v.dials[1].bar.is_none());
        assert_eq!(v.keys[7].sub, "Send A");
    }

    #[test]
    fn plugin_view_columns() {
        let mut c = Controller::default();
        let mut m = online_model();
        c.handle(Input::KeyDown { key: KeySlot::Mode(2) }, &m, Instant::now());
        m.plugin.param_mode = true;
        m.plugin.columns[0].top = "Thresh".into();
        m.plugin.columns[0].bottom = "-12.0".into();
        m.plugin.columns[0].ring = Ring { position: 0.4, lit: true, style: RingStyle::Fill };
        let v = c.view(&m, Instant::now());
        assert_eq!(v.dials[0].title, "Thresh");
        assert_eq!(v.dials[0].value, "-12.0");
        assert_eq!(v.dials[0].label, "P1");
        assert!(v.dials[0].bar.is_some());
        assert_eq!(v.dials[1].title, "—");
        assert_eq!(v.keys[6].label, "INSERTS");
        assert!(v.keys[2].lit);
    }

    #[test]
    fn multi_view_offsets_and_selection() {
        let mut c = Controller::default();
        let mut m = online_model();
        c.handle(Input::KeyDown { key: KeySlot::Mode(3) }, &m, Instant::now());
        m.strips[5].select = true;
        c.handle(Input::KeyDown { key: KeySlot::Context(2) }, &m, Instant::now());
        let v = c.view(&m, Instant::now());
        assert_eq!(v.dials[0].title, "Gtr");
        assert_eq!(v.dials[1].label, "● 6");
        assert_eq!(v.dials[2].label, "CH 7");
        assert_eq!(v.keys[6].label, "5–8");
    }
}
