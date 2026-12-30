use std::time::{Duration, Instant};

use daw_core::{Intent, MixerModel, PanSide};

use crate::input::{CONTEXT_KEYS, DIALS, Input, KeySlot};
use crate::mode::Mode;

#[derive(Debug, Clone)]
pub struct ControllerConfig {
    /// Fader travel per detent (fraction of full travel).
    pub fader_step: f32,
    /// Fader travel per detent while the dial is held (fine).
    pub fader_fine_step: f32,
    /// Encoder detents → HUI v-pot steps.
    pub vpot_scale: i32,
    /// Key held at least this long = long press.
    pub long_press: Duration,
    /// How long a DAW readout replaces the normal value.
    pub readout_time: Duration,
    /// Max tracks scrolled per dial event.
    pub max_scroll: i32,
}

impl Default for ControllerConfig {
    fn default() -> Self {
        Self {
            fader_step: 1.0 / 160.0,
            fader_fine_step: 1.0 / 1024.0,
            vpot_scale: 1,
            long_press: Duration::from_millis(500),
            readout_time: Duration::from_millis(2000),
            max_scroll: 4,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct DialGesture {
    down: bool,
    rotated: bool,
}

/// Holds the UI state (mode, bank half, held keys …) and turns inputs into intents.
#[derive(Debug, Clone)]
pub struct Controller {
    pub(crate) config: ControllerConfig,
    pub(crate) mode: Mode,
    /// Multi mode: 0 = strips 1–4, 4 = strips 5–8.
    pub(crate) multi_offset: usize,
    /// Sends mode: 0 = A–D, 1 = B–E.
    pub(crate) send_offset: u8,
    /// The send last turned or pressed (target of PRE/POST).
    pub(crate) last_send: u8,
    /// Multi mode: SOLO key held → dial presses solo instead of mute.
    pub(crate) solo_hold: bool,
    dials: [DialGesture; DIALS],
    /// Context keys pressed with a pending short/long decision.
    pending_keys: [Option<Instant>; CONTEXT_KEYS],
    fine: bool,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new(ControllerConfig::default())
    }
}

/// Faster turning → bigger steps. SD reports several ticks per event when spun fast.
fn accelerate(ticks: i32) -> i32 {
    let m = ticks.abs();
    ticks.signum() * (m * m).min(25)
}

impl Controller {
    pub fn new(config: ControllerConfig) -> Self {
        Self {
            config,
            mode: Mode::default(),
            multi_offset: 0,
            send_offset: 0,
            last_send: 0,
            solo_hold: false,
            dials: [DialGesture::default(); DIALS],
            pending_keys: [None; CONTEXT_KEYS],
            fine: false,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Handle one input. `model` is the current DAW state (some actions depend on it).
    pub fn handle(&mut self, input: Input, model: &MixerModel, now: Instant) -> Vec<Intent> {
        let mut out = Vec::new();
        match input {
            Input::DialDown { dial } if dial < DIALS => {
                self.dials[dial] = DialGesture { down: true, rotated: false };
            }
            Input::DialRotate { dial, ticks, pressed } if dial < DIALS && ticks != 0 => {
                if pressed {
                    self.dials[dial].rotated = true;
                    if !self.fine {
                        self.fine = true;
                        out.push(Intent::Fine(true));
                    }
                }
                self.rotate(dial, ticks, pressed, model, &mut out);
            }
            Input::DialUp { dial } if dial < DIALS => {
                let gesture = std::mem::take(&mut self.dials[dial]);
                if gesture.rotated {
                    if self.fine && !self.dials.iter().any(|d| d.down && d.rotated) {
                        self.fine = false;
                        out.push(Intent::Fine(false));
                    }
                } else {
                    self.tap(dial, &mut out);
                }
            }
            Input::DialTouch { dial, .. } if dial < DIALS => self.touch(dial, &mut out),
            Input::KeyDown { key } => self.key_down(key, model, now, &mut out),
            Input::KeyUp { key } => self.key_up(key, model, now, &mut out),
            _ => {}
        }
        out
    }

    fn fader_step(&self, ticks: i32, fine: bool) -> f32 {
        if fine {
            ticks as f32 * self.config.fader_fine_step
        } else {
            accelerate(ticks) as f32 * self.config.fader_step
        }
    }

    fn vpot_steps(&self, ticks: i32, fine: bool) -> i32 {
        let t = if fine { ticks } else { accelerate(ticks) };
        t * self.config.vpot_scale
    }

    fn rotate(&mut self, dial: usize, ticks: i32, fine: bool, model: &MixerModel, out: &mut Vec<Intent>) {
        match self.mode {
            Mode::Single => out.push(match dial {
                0 => Intent::FaderDelta { strip: 0, delta: self.fader_step(ticks, fine) },
                1 => Intent::PanDelta { strip: 0, side: PanSide::Left, delta: self.vpot_steps(ticks, fine) },
                2 => Intent::PanDelta { strip: 0, side: PanSide::Right, delta: self.vpot_steps(ticks, fine) },
                _ => Intent::ScrollTracks(ticks.clamp(-self.config.max_scroll, self.config.max_scroll)),
            }),
            Mode::Sends => {
                let send = self.send_offset + dial as u8;
                self.last_send = send;
                out.push(Intent::SendDelta { strip: 0, send, delta: self.vpot_steps(ticks, fine) });
            }
            Mode::Plugin => {
                if model.plugin.param_mode {
                    out.push(Intent::PluginParamDelta { param: dial, delta: self.vpot_steps(ticks, fine) });
                } else if dial == DIALS - 1 {
                    out.push(Intent::PluginPage(ticks.signum()));
                }
            }
            Mode::Multi => {
                out.push(Intent::FaderDelta { strip: self.multi_offset + dial, delta: self.fader_step(ticks, fine) })
            }
        }
    }

    fn tap(&mut self, dial: usize, out: &mut Vec<Intent>) {
        match self.mode {
            Mode::Single => out.push(match dial {
                0 => Intent::FaderReset { strip: 0 },
                1 => Intent::PanReset { strip: 0, side: PanSide::Left },
                2 => Intent::PanReset { strip: 0, side: PanSide::Right },
                _ => Intent::Select { strip: 0 },
            }),
            Mode::Sends => {
                let send = self.send_offset + dial as u8;
                self.last_send = send;
                out.push(Intent::SendMuteToggle { strip: 0, send });
            }
            Mode::Plugin => out.push(Intent::PluginSlotPress(dial)),
            Mode::Multi => {
                let strip = self.multi_offset + dial;
                out.push(if self.solo_hold { Intent::ToggleSolo { strip } } else { Intent::ToggleMute { strip } });
            }
        }
    }

    fn touch(&mut self, dial: usize, out: &mut Vec<Intent>) {
        match self.mode {
            Mode::Single | Mode::Sends => out.push(Intent::Select { strip: 0 }),
            Mode::Multi => out.push(Intent::Select { strip: self.multi_offset + dial }),
            Mode::Plugin => {}
        }
    }

    /// Context keys that do something different on a long press fire on release.
    fn has_long_press(&self, i: usize) -> bool {
        self.mode == Mode::Plugin && (i == 2 || i == 3)
    }

    fn key_down(&mut self, key: KeySlot, model: &MixerModel, now: Instant, out: &mut Vec<Intent>) {
        match key {
            KeySlot::Mode(i) => {
                if let Some(m) = Mode::from_index(i) {
                    self.set_mode(m, out);
                }
            }
            KeySlot::Context(i) if i < CONTEXT_KEYS => {
                if self.mode == Mode::Multi && i == 3 {
                    self.solo_hold = true;
                } else if self.has_long_press(i) {
                    // Decided on release (short vs. long).
                    self.pending_keys[i] = Some(now);
                } else {
                    self.context(i, false, model, out);
                }
            }
            KeySlot::Context(_) => {}
        }
    }

    fn key_up(&mut self, key: KeySlot, model: &MixerModel, now: Instant, out: &mut Vec<Intent>) {
        let KeySlot::Context(i) = key else { return };
        if i >= CONTEXT_KEYS {
            return;
        }
        if i == 3 && self.solo_hold {
            self.solo_hold = false;
        }
        // Only keys that were waiting for release act here; a key whose press
        // already acted (and maybe changed the mode) does nothing on release.
        if let Some(down) = self.pending_keys[i].take() {
            let long = now.saturating_duration_since(down) >= self.config.long_press;
            self.context(i, long, model, out);
        }
    }

    fn set_mode(&mut self, mode: Mode, out: &mut Vec<Intent>) {
        self.mode = mode;
        self.solo_hold = false;
        self.pending_keys = [None; CONTEXT_KEYS];
        if mode == Mode::Plugin {
            out.push(Intent::PluginShowInserts { strip: 0 });
        }
    }

    fn context(&mut self, i: usize, long: bool, _model: &MixerModel, out: &mut Vec<Intent>) {
        match (self.mode, i) {
            (Mode::Single, 0) => out.push(Intent::ToggleMute { strip: 0 }),
            (Mode::Single, 1) => out.push(Intent::ToggleSolo { strip: 0 }),
            (Mode::Single, 2) => out.push(Intent::ToggleRec { strip: 0 }),
            (Mode::Single, _) => self.set_mode(Mode::Plugin, out),

            (Mode::Sends, 0) => out.push(Intent::ScrollTracks(-1)),
            (Mode::Sends, 1) => out.push(Intent::ScrollTracks(1)),
            (Mode::Sends, 2) => {
                self.send_offset ^= 1;
                self.last_send = self.send_offset;
            }
            (Mode::Sends, _) => out.push(Intent::SendPrePostToggle { strip: 0, send: self.last_send }),

            (Mode::Plugin, 0) => out.push(Intent::PluginPage(-1)),
            (Mode::Plugin, 1) => out.push(Intent::PluginPage(1)),
            (Mode::Plugin, 2) => out.push(if long { Intent::PluginWindow } else { Intent::PluginToggleView }),
            (Mode::Plugin, _) => out.push(if long { Intent::PluginCompare } else { Intent::PluginBypass }),

            (Mode::Multi, 0) => {
                if self.multi_offset == 4 {
                    self.multi_offset = 0;
                } else {
                    self.multi_offset = 4;
                    out.push(Intent::ScrollBank(-1));
                }
            }
            (Mode::Multi, 1) => {
                if self.multi_offset == 0 {
                    self.multi_offset = 4;
                } else {
                    self.multi_offset = 0;
                    out.push(Intent::ScrollBank(1));
                }
            }
            (Mode::Multi, 2) => self.multi_offset = if self.multi_offset == 0 { 4 } else { 0 },
            (Mode::Multi, _) => {} // SOLO hold is handled on key down/up
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rig {
        c: Controller,
        m: MixerModel,
        t0: Instant,
    }

    impl Rig {
        fn new() -> Self {
            Self { c: Controller::default(), m: MixerModel::new(8), t0: Instant::now() }
        }
        fn at(&mut self, input: Input, ms: u64) -> Vec<Intent> {
            self.c.handle(input, &self.m, self.t0 + Duration::from_millis(ms))
        }
        fn go(&mut self, input: Input) -> Vec<Intent> {
            self.at(input, 0)
        }
        fn mode(&mut self, m: usize) -> Vec<Intent> {
            self.go(Input::KeyDown { key: KeySlot::Mode(m) })
        }
        fn rotate(&mut self, dial: usize, ticks: i32) -> Vec<Intent> {
            self.go(Input::DialRotate { dial, ticks, pressed: false })
        }
        fn tap(&mut self, dial: usize) -> Vec<Intent> {
            self.go(Input::DialDown { dial });
            self.go(Input::DialUp { dial })
        }
        fn key(&mut self, i: usize) -> Vec<Intent> {
            let mut v = self.go(Input::KeyDown { key: KeySlot::Context(i) });
            v.extend(self.go(Input::KeyUp { key: KeySlot::Context(i) }));
            v
        }
    }

    #[test]
    fn single_mode_dials() {
        let mut r = Rig::new();
        assert_eq!(r.rotate(0, 1), vec![Intent::FaderDelta { strip: 0, delta: 1.0 / 160.0 }]);
        assert_eq!(r.rotate(1, -1), vec![Intent::PanDelta { strip: 0, side: PanSide::Left, delta: -1 }]);
        assert_eq!(r.rotate(2, 1), vec![Intent::PanDelta { strip: 0, side: PanSide::Right, delta: 1 }]);
        assert_eq!(r.rotate(3, 9), vec![Intent::ScrollTracks(4)]);
        assert_eq!(r.tap(0), vec![Intent::FaderReset { strip: 0 }]);
        assert_eq!(r.tap(2), vec![Intent::PanReset { strip: 0, side: PanSide::Right }]);
        assert_eq!(r.tap(3), vec![Intent::Select { strip: 0 }]);
    }

    #[test]
    fn acceleration() {
        assert_eq!(accelerate(1), 1);
        assert_eq!(accelerate(-2), -4);
        assert_eq!(accelerate(3), 9);
        assert_eq!(accelerate(10), 25);
        let mut r = Rig::new();
        assert_eq!(r.rotate(0, 2), vec![Intent::FaderDelta { strip: 0, delta: 4.0 / 160.0 }]);
    }

    #[test]
    fn press_and_rotate_is_fine_and_suppresses_tap() {
        let mut r = Rig::new();
        assert!(r.go(Input::DialDown { dial: 0 }).is_empty());
        assert_eq!(
            r.go(Input::DialRotate { dial: 0, ticks: 2, pressed: true }),
            vec![Intent::Fine(true), Intent::FaderDelta { strip: 0, delta: 2.0 / 1024.0 }]
        );
        // still fine: no second Fine(true), no acceleration
        assert_eq!(
            r.go(Input::DialRotate { dial: 0, ticks: 3, pressed: true }),
            vec![Intent::FaderDelta { strip: 0, delta: 3.0 / 1024.0 }]
        );
        assert_eq!(r.go(Input::DialUp { dial: 0 }), vec![Intent::Fine(false)]);
    }

    #[test]
    fn sends_mode() {
        let mut r = Rig::new();
        r.mode(1);
        assert_eq!(r.rotate(2, 1), vec![Intent::SendDelta { strip: 0, send: 2, delta: 1 }]);
        assert_eq!(r.key(3), vec![Intent::SendPrePostToggle { strip: 0, send: 2 }]);
        assert_eq!(r.tap(0), vec![Intent::SendMuteToggle { strip: 0, send: 0 }]);
        // B–E
        assert!(r.key(2).is_empty());
        assert_eq!(r.rotate(3, 1), vec![Intent::SendDelta { strip: 0, send: 4, delta: 1 }]);
        assert_eq!(r.key(0), vec![Intent::ScrollTracks(-1)]);
        assert_eq!(r.key(1), vec![Intent::ScrollTracks(1)]);
    }

    #[test]
    fn plugin_mode_entry_and_views() {
        let mut r = Rig::new();
        assert_eq!(r.mode(2), vec![Intent::PluginShowInserts { strip: 0 }]);
        // insert view: only dial 4 pages
        assert!(r.rotate(0, 1).is_empty());
        assert_eq!(r.rotate(3, 3), vec![Intent::PluginPage(1)]);
        assert_eq!(r.tap(1), vec![Intent::PluginSlotPress(1)]);
        // parameter view
        r.m.plugin.param_mode = true;
        assert_eq!(r.rotate(0, -1), vec![Intent::PluginParamDelta { param: 0, delta: -1 }]);
        assert_eq!(r.key(0), vec![Intent::PluginPage(-1)]);
    }

    #[test]
    fn plugin_long_press_keys() {
        let mut r = Rig::new();
        r.mode(2);
        assert!(r.at(Input::KeyDown { key: KeySlot::Context(3) }, 0).is_empty());
        assert_eq!(r.at(Input::KeyUp { key: KeySlot::Context(3) }, 100), vec![Intent::PluginBypass]);
        r.at(Input::KeyDown { key: KeySlot::Context(3) }, 1000);
        assert_eq!(r.at(Input::KeyUp { key: KeySlot::Context(3) }, 1700), vec![Intent::PluginCompare]);
        r.at(Input::KeyDown { key: KeySlot::Context(2) }, 2000);
        assert_eq!(r.at(Input::KeyUp { key: KeySlot::Context(2) }, 2600), vec![Intent::PluginWindow]);
        assert_eq!(r.key(2), vec![Intent::PluginToggleView]);
    }

    #[test]
    fn single_context_keys_fire_on_press() {
        let mut r = Rig::new();
        assert_eq!(r.go(Input::KeyDown { key: KeySlot::Context(0) }), vec![Intent::ToggleMute { strip: 0 }]);
        assert!(r.go(Input::KeyUp { key: KeySlot::Context(0) }).is_empty());
        assert_eq!(r.key(3), vec![Intent::PluginShowInserts { strip: 0 }]);
        assert_eq!(r.c.mode(), Mode::Plugin);
    }

    #[test]
    fn multi_mode_faders_and_banking() {
        let mut r = Rig::new();
        r.mode(3);
        assert_eq!(r.rotate(2, 1), vec![Intent::FaderDelta { strip: 2, delta: 1.0 / 160.0 }]);
        assert_eq!(r.tap(1), vec![Intent::ToggleMute { strip: 1 }]);
        assert_eq!(r.go(Input::DialTouch { dial: 3, hold: false }), vec![Intent::Select { strip: 3 }]);
        // bank right: first to strips 5–8, then the next HUI bank
        assert!(r.key(1).is_empty());
        assert_eq!(r.rotate(0, 1), vec![Intent::FaderDelta { strip: 4, delta: 1.0 / 160.0 }]);
        assert_eq!(r.key(1), vec![Intent::ScrollBank(1)]);
        assert_eq!(r.c.multi_offset, 0);
        // bank left from 1–4 goes to the previous bank's 5–8
        assert_eq!(r.key(0), vec![Intent::ScrollBank(-1)]);
        assert_eq!(r.c.multi_offset, 4);
        assert!(r.key(0).is_empty());
        assert_eq!(r.c.multi_offset, 0);
        // toggle halves
        r.key(2);
        assert_eq!(r.c.multi_offset, 4);
    }

    #[test]
    fn multi_solo_hold() {
        let mut r = Rig::new();
        r.mode(3);
        r.go(Input::KeyDown { key: KeySlot::Context(3) });
        assert_eq!(r.tap(0), vec![Intent::ToggleSolo { strip: 0 }]);
        r.go(Input::KeyUp { key: KeySlot::Context(3) });
        assert_eq!(r.tap(0), vec![Intent::ToggleMute { strip: 0 }]);
    }

    #[test]
    fn out_of_range_inputs_are_ignored() {
        let mut r = Rig::new();
        assert!(r.rotate(7, 1).is_empty());
        assert!(r.go(Input::KeyDown { key: KeySlot::Context(9) }).is_empty());
        assert!(r.go(Input::KeyDown { key: KeySlot::Mode(9) }).is_empty());
    }
}
