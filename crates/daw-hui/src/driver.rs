use std::time::{Duration, Instant};

use daw_core::{DawDriver, Intent, MixerModel, Outbox, PanSide, TimedText, VpotAssignment};

use crate::decode::{HostDecoder, HostEvent};
use crate::encode::{self, FADER_MAX};
use crate::ring::decode_ring;
use crate::switches::{self, StripPort, ZONE_COUNT, vpot, zone};
use crate::taper;

/// A HUI has 8 channel strips.
pub const STRIPS: usize = 8;

#[derive(Debug, Clone)]
pub struct HuiConfig {
    /// Release a fader touch this long after the last move.
    pub touch_release: Duration,
    /// Go offline when no ping arrives for this long (Pro Tools pings ~1/s).
    pub offline_after: Duration,
    /// Scribble text that arrives this soon after we worked a strip is a
    /// temporary readout, not the track name.
    pub info_window: Duration,
}

impl Default for HuiConfig {
    fn default() -> Self {
        Self {
            touch_release: Duration::from_millis(400),
            offline_after: Duration::from_secs(3),
            info_window: Duration::from_millis(1500),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Touch {
    value: u16,
    release_at: Instant,
}

/// HUI implementation of [`DawDriver`].
pub struct HuiDriver {
    config: HuiConfig,
    model: MixerModel,
    decoder: HostDecoder,
    events: Vec<HostEvent>,
    leds: [[bool; 8]; ZONE_COUNT],
    touches: [Option<Touch>; STRIPS],
    strip_activity: [Option<Instant>; STRIPS],
    /// After pressing SEND x, scribble texts are that send's destinations until the deadline.
    send_display: Option<(u8, Instant)>,
    fine_held: bool,
    last_ping: Option<Instant>,
}

impl Default for HuiDriver {
    fn default() -> Self {
        Self::new(HuiConfig::default())
    }
}

impl HuiDriver {
    pub fn new(config: HuiConfig) -> Self {
        Self {
            config,
            model: MixerModel::new(STRIPS),
            decoder: HostDecoder::new(),
            events: Vec::new(),
            leds: [[false; 8]; ZONE_COUNT],
            touches: [None; STRIPS],
            strip_activity: [None; STRIPS],
            send_display: None,
            fine_held: false,
            last_ping: None,
        }
    }

    /// LED state as last reported by the host.
    pub fn led(&self, sw: switches::Switch) -> bool {
        self.leds.get(sw.zone as usize).and_then(|z| z.get(sw.port as usize)).copied().unwrap_or(false)
    }

    // ---- host → surface -------------------------------------------------

    fn apply(&mut self, ev: HostEvent, now: Instant, out: &mut Outbox) -> bool {
        match ev {
            HostEvent::Ping => {
                encode::ping_reply(out);
                self.last_ping = Some(now);
                let changed = !self.model.online;
                self.model.online = true;
                changed
            }
            HostEvent::Led { zone, port, on } => {
                if let Some(z) = self.leds.get_mut(zone as usize) {
                    z[port as usize & 7] = on;
                }
                self.apply_led(zone, port, on)
            }
            HostEvent::Fader { strip, value } => {
                if strip >= STRIPS || self.touches[strip].is_some() {
                    return false;
                }
                let s = &mut self.model.strips[strip];
                s.fader = value as f32 / FADER_MAX as f32;
                s.fader_db = Some(taper::position_to_db(s.fader));
                true
            }
            HostEvent::Ring { index, value } => {
                let ring = decode_ring(value);
                if index < STRIPS {
                    self.model.rings.insert((self.model.assignment, index), ring);
                } else if let Some(col) = self.model.plugin.columns.get_mut(index - STRIPS) {
                    col.ring = ring;
                }
                true
            }
            HostEvent::SmallDisplay { index: 8, text } => {
                let t = text.trim().to_string();
                if t.starts_with("PanR") {
                    self.model.assignment = VpotAssignment::Pan(PanSide::Right);
                } else if t == "Pan" {
                    self.model.assignment = VpotAssignment::Pan(PanSide::Left);
                }
                self.model.assignment_text = t;
                true
            }
            HostEvent::SmallDisplay { index, text } if index < STRIPS => {
                self.apply_scribble(index, text.trim().to_string(), now);
                true
            }
            HostEvent::MainDisplay { zone, text } => {
                let (line, col) = (zone / 4, zone % 4);
                let row = &mut self.model.main_display[line];
                let mut chars: Vec<char> = row.chars().collect();
                chars.resize(40, ' ');
                for (i, c) in text.chars().take(10).enumerate() {
                    chars[col * 10 + i] = c;
                }
                *row = chars.into_iter().collect();
                let column = &mut self.model.plugin.columns[col];
                if line == 0 {
                    column.top = text.trim().to_string();
                } else {
                    column.bottom = text.trim().to_string();
                }
                true
            }
            HostEvent::SmallDisplay { .. } | HostEvent::Meter { .. } | HostEvent::Timecode(_) => false,
        }
    }

    fn apply_led(&mut self, z: u8, port: u8, on: bool) -> bool {
        match z {
            0..=7 => {
                let s = &mut self.model.strips[z as usize];
                match StripPort::from_port(port) {
                    Some(StripPort::Select) => s.select = on,
                    Some(StripPort::Mute) => s.mute = on,
                    Some(StripPort::Solo) => s.solo = on,
                    Some(StripPort::Auto) => s.auto = on,
                    Some(StripPort::VSel) => s.vsel = on,
                    Some(StripPort::Insert) => s.insert = on,
                    Some(StripPort::RecReady) => s.rec = on,
                    Some(StripPort::FaderTouch) | None => return false,
                }
                true
            }
            zone::ASSIGN_1 if on => {
                self.model.assignment = match port {
                    2 => match self.model.assignment {
                        VpotAssignment::Pan(side) => VpotAssignment::Pan(side),
                        _ => VpotAssignment::Pan(PanSide::Left),
                    },
                    p => match switches::send_slot_of_port(p) {
                        Some(slot) => VpotAssignment::Send(slot),
                        None => VpotAssignment::Other,
                    },
                };
                true
            }
            zone::ASSIGN_2 if port == switches::SEND_MUTE.port => {
                self.model.send_mute_mode = on;
                true
            }
            zone::DSP_EDIT => {
                let p = &mut self.model.plugin;
                match port {
                    0 => p.param_mode = on,
                    2..=5 => p.columns[port as usize - 2].switch_on = on,
                    6 => p.bypass = on,
                    7 => p.compare = on,
                    _ => return false,
                }
                true
            }
            _ => false,
        }
    }

    fn apply_scribble(&mut self, index: usize, text: String, now: Instant) {
        let window = self.config.info_window;
        let info = TimedText { text: text.clone(), at: now };
        if text == self.model.strips[index].name {
            // The DAW put the track name back: any readout is over.
            self.model.strips[index].info = None;
            return;
        }
        if let Some((slot, until)) = self.send_display
            && now <= until
        {
            self.model.send_names.insert((slot, index), text);
            self.model.strips[index].info = Some(info);
            return;
        }
        let recent = self.strip_activity[index].is_some_and(|at| now.saturating_duration_since(at) <= window);
        let strip = &mut self.model.strips[index];
        if recent {
            strip.info = Some(info);
        } else {
            strip.name = text;
            strip.info = None;
        }
    }

    // ---- surface → host -------------------------------------------------

    fn touch_activity(&mut self, strip: usize, now: Instant) {
        if let Some(a) = self.strip_activity.get_mut(strip) {
            *a = Some(now);
        }
    }

    fn ensure_pan(&mut self, side: PanSide, out: &mut Outbox) {
        let presses = match (self.model.assignment, side) {
            (VpotAssignment::Pan(current), wanted) if current == wanted => 0,
            (VpotAssignment::Pan(_), _) => 1, // toggles L <-> R
            (_, PanSide::Left) => 1,
            (_, PanSide::Right) => 2,
        };
        for _ in 0..presses {
            encode::press(out, switches::PAN);
        }
        self.model.assignment = VpotAssignment::Pan(side);
    }

    fn ensure_send(&mut self, slot: u8, now: Instant, out: &mut Outbox) {
        if self.model.assignment != VpotAssignment::Send(slot) {
            encode::press(out, switches::send(slot));
            self.model.assignment = VpotAssignment::Send(slot);
            self.send_display = Some((slot, now + self.config.info_window));
        }
    }

    fn fader_delta(&mut self, strip: usize, delta: f32, now: Instant, out: &mut Outbox) {
        if strip >= STRIPS {
            return;
        }
        let touch = match self.touches[strip] {
            Some(t) => t,
            None => {
                encode::fader_touch(out, strip, true);
                let value = (self.model.strips[strip].fader * FADER_MAX as f32).round() as u16;
                Touch { value, release_at: now }
            }
        };
        let new = (touch.value as f32 + delta * FADER_MAX as f32).round().clamp(0.0, FADER_MAX as f32) as u16;
        encode::fader(out, strip, new);
        self.touches[strip] = Some(Touch { value: new, release_at: now + self.config.touch_release });
        let s = &mut self.model.strips[strip];
        s.fader = new as f32 / FADER_MAX as f32;
        s.fader_db = Some(taper::position_to_db(s.fader));
        s.touched = true;
        self.touch_activity(strip, now);
    }

    fn scroll(&mut self, n: i32, left: switches::Switch, right: switches::Switch, out: &mut Outbox) {
        let sw = if n < 0 { left } else { right };
        for _ in 0..n.unsigned_abs() {
            encode::press(out, sw);
        }
        // New tracks arrive with new names: those are not readouts.
        self.strip_activity = [None; STRIPS];
    }
}

impl DawDriver for HuiDriver {
    fn name(&self) -> &'static str {
        "HUI"
    }

    fn model(&self) -> &MixerModel {
        &self.model
    }

    fn on_midi(&mut self, bytes: &[u8], now: Instant, out: &mut Outbox) -> bool {
        let mut events = std::mem::take(&mut self.events);
        events.clear();
        self.decoder.feed(bytes, &mut events);
        let mut changed = false;
        for ev in events.drain(..) {
            changed |= self.apply(ev, now, out);
        }
        self.events = events;
        changed
    }

    fn on_intent(&mut self, intent: &Intent, now: Instant, out: &mut Outbox) {
        use switches::strip as sw;
        match *intent {
            Intent::FaderDelta { strip, delta } => self.fader_delta(strip, delta, now, out),
            Intent::FaderReset { strip } => {
                encode::press_with(out, switches::DEFAULT, sw(strip, StripPort::Select));
                self.touch_activity(strip, now);
            }
            Intent::PanDelta { strip, side, delta } => {
                self.ensure_pan(side, out);
                encode::vpot_delta(out, vpot::strip(strip), delta);
                self.touch_activity(strip, now);
            }
            Intent::PanReset { strip, side } => {
                self.ensure_pan(side, out);
                encode::press_with(out, switches::DEFAULT, sw(strip, StripPort::VSel));
                self.touch_activity(strip, now);
            }
            Intent::SendDelta { strip, send, delta } => {
                self.ensure_send(send, now, out);
                encode::vpot_delta(out, vpot::strip(strip), delta);
                self.touch_activity(strip, now);
            }
            Intent::SendReset { strip, send } => {
                self.ensure_send(send, now, out);
                encode::press_with(out, switches::DEFAULT, sw(strip, StripPort::VSel));
                self.touch_activity(strip, now);
            }
            Intent::SendMuteToggle { strip, send } | Intent::SendPrePostToggle { strip, send } => {
                self.ensure_send(send, now, out);
                // V-SEL toggles mute while master MUTE is lit, pre/post otherwise.
                let want_mute_mode = matches!(intent, Intent::SendMuteToggle { .. });
                let flip_mode = self.model.send_mute_mode != want_mute_mode;
                if flip_mode {
                    encode::press(out, switches::SEND_MUTE);
                }
                encode::press(out, sw(strip, StripPort::VSel));
                if flip_mode {
                    encode::press(out, switches::SEND_MUTE);
                }
                self.touch_activity(strip, now);
            }
            Intent::ToggleMute { strip } => encode::press(out, sw(strip, StripPort::Mute)),
            Intent::ToggleSolo { strip } => encode::press(out, sw(strip, StripPort::Solo)),
            Intent::ToggleRec { strip } => encode::press(out, sw(strip, StripPort::RecReady)),
            Intent::Select { strip } => encode::press(out, sw(strip, StripPort::Select)),
            Intent::ScrollTracks(n) => self.scroll(n, switches::CHANNEL_LEFT, switches::CHANNEL_RIGHT, out),
            Intent::ScrollBank(n) => self.scroll(n, switches::BANK_LEFT, switches::BANK_RIGHT, out),
            Intent::Fine(on) => {
                if on != self.fine_held {
                    encode::switch(out, switches::ALT_FINE, on);
                    self.fine_held = on;
                }
            }
            Intent::PluginShowInserts { strip } => {
                if strip < STRIPS && !self.model.strips[strip].insert {
                    encode::press(out, sw(strip, StripPort::Insert));
                }
            }
            Intent::PluginSlotPress(slot) => encode::press(out, switches::dsp_select(slot.min(3))),
            Intent::PluginParamDelta { param, delta } => encode::vpot_delta(out, vpot::param(param.min(3)), delta),
            Intent::PluginPage(n) => encode::vpot_delta(out, vpot::SCROLL, n),
            Intent::PluginToggleView => encode::press(out, switches::DSP_INSERT_PARAM),
            Intent::PluginBypass => encode::press(out, switches::DSP_BYPASS),
            Intent::PluginCompare => encode::press(out, switches::DSP_COMPARE),
            Intent::PluginWindow => encode::press(out, switches::WINDOW_PLUGIN),
        }
    }

    fn on_tick(&mut self, now: Instant, out: &mut Outbox) -> bool {
        let mut changed = false;
        for strip in 0..STRIPS {
            if let Some(t) = self.touches[strip]
                && now >= t.release_at
            {
                encode::fader_touch(out, strip, false);
                self.touches[strip] = None;
                self.model.strips[strip].touched = false;
                changed = true;
            }
        }
        if self.model.online
            && self.last_ping.is_none_or(|p| now.saturating_duration_since(p) > self.config.offline_after)
        {
            self.model.online = false;
            changed = true;
        }
        if self.send_display.is_some_and(|(_, until)| now > until) {
            self.send_display = None;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switches::Switch;

    const MS: Duration = Duration::from_millis(1);

    fn sysex(cmd: u8, body: &[u8]) -> Vec<u8> {
        let mut v = vec![0xF0, 0x00, 0x00, 0x66, 0x05, 0x00, cmd];
        v.extend_from_slice(body);
        v.push(0xF7);
        v
    }

    fn scribble(index: u8, text: &str) -> Vec<u8> {
        let mut body = vec![index];
        body.extend_from_slice(format!("{text:<4}").as_bytes());
        sysex(0x10, &body)
    }

    fn led(sw: Switch, on: bool) -> Vec<u8> {
        vec![0xB0, 0x0C, sw.zone, 0xB0, 0x2C, if on { 0x40 } else { 0 } | sw.port]
    }

    fn press_bytes(sw: Switch) -> Vec<u8> {
        let mut o = Outbox::new();
        encode::press(&mut o, sw);
        o.bytes()
    }

    struct Rig {
        d: HuiDriver,
        t0: Instant,
    }

    impl Rig {
        fn new() -> Self {
            Self { d: HuiDriver::default(), t0: Instant::now() }
        }
        fn host(&mut self, bytes: &[u8], at_ms: u64) -> Vec<u8> {
            let mut o = Outbox::new();
            self.d.on_midi(bytes, self.t0 + MS * at_ms as u32, &mut o);
            o.bytes()
        }
        fn intent(&mut self, i: Intent, at_ms: u64) -> Vec<u8> {
            let mut o = Outbox::new();
            self.d.on_intent(&i, self.t0 + MS * at_ms as u32, &mut o);
            o.bytes()
        }
        fn tick(&mut self, at_ms: u64) -> Vec<u8> {
            let mut o = Outbox::new();
            self.d.on_tick(self.t0 + MS * at_ms as u32, &mut o);
            o.bytes()
        }
        fn m(&self) -> &MixerModel {
            self.d.model()
        }
    }

    #[test]
    fn ping_reply_and_offline_timeout() {
        let mut r = Rig::new();
        assert_eq!(r.host(&[0x90, 0x00, 0x00], 0), vec![0x90, 0x00, 0x7F]);
        assert!(r.m().online);
        r.tick(2000);
        assert!(r.m().online);
        r.tick(3500);
        assert!(!r.m().online);
    }

    #[test]
    fn fader_touch_move_release() {
        let mut r = Rig::new();
        r.host(&[0xB0, 0x00, 0x40, 0xB0, 0x20, 0x00], 0); // host: fader 1 at 0x2000
        let b = r.intent(Intent::FaderDelta { strip: 0, delta: 0.01 }, 10);
        // touch + move (0x2000 + 164 = 0x20A4)
        assert_eq!(b, vec![0xB0, 0x0F, 0x00, 0xB0, 0x2F, 0x40, 0xB0, 0x00, 0x41, 0xB0, 0x20, 0x24]);
        assert!(r.m().strips[0].touched);
        // second move: no second touch
        let b = r.intent(Intent::FaderDelta { strip: 0, delta: -0.01 }, 100);
        assert_eq!(b, vec![0xB0, 0x00, 0x40, 0xB0, 0x20, 0x00]);
        // host echo while touched is ignored
        r.host(&[0xB0, 0x00, 0x00, 0xB0, 0x20, 0x00], 150);
        assert!((r.m().strips[0].fader - 0.5).abs() < 0.001);
        // release 400 ms after the last move
        assert!(r.tick(400).is_empty());
        assert_eq!(r.tick(500), vec![0xB0, 0x0F, 0x00, 0xB0, 0x2F, 0x00]);
        assert!(!r.m().strips[0].touched);
    }

    #[test]
    fn fader_clamps_at_limits() {
        let mut r = Rig::new();
        r.intent(Intent::FaderDelta { strip: 1, delta: -1.0 }, 0);
        assert_eq!(r.m().strips[1].fader, 0.0);
        assert_eq!(r.m().strips[1].fader_db, Some(f32::NEG_INFINITY));
        r.intent(Intent::FaderDelta { strip: 1, delta: 5.0 }, 10);
        assert_eq!(r.m().strips[1].fader, 1.0);
    }

    #[test]
    fn pan_right_from_unknown_presses_pan_twice() {
        let mut r = Rig::new();
        let b = r.intent(Intent::PanDelta { strip: 0, side: PanSide::Right, delta: 1 }, 0);
        let mut expected = press_bytes(switches::PAN);
        expected.extend(press_bytes(switches::PAN));
        expected.extend([0xB0, 0x40, 0x41]);
        assert_eq!(b, expected);
        // already on the right side: just the v-pot
        assert_eq!(r.intent(Intent::PanDelta { strip: 0, side: PanSide::Right, delta: -2 }, 10), vec![0xB0, 0x40, 0x02]);
        // back to left: one toggle press
        let mut expected = press_bytes(switches::PAN);
        expected.extend([0xB0, 0x40, 0x41]);
        assert_eq!(r.intent(Intent::PanDelta { strip: 0, side: PanSide::Left, delta: 1 }, 20), expected);
    }

    #[test]
    fn assignment_follows_host_feedback() {
        let mut r = Rig::new();
        r.host(&led(switches::PAN, true), 0);
        assert_eq!(r.m().assignment, VpotAssignment::Pan(PanSide::Left));
        r.host(&scribble(8, "PanR"), 10);
        assert_eq!(r.m().assignment, VpotAssignment::Pan(PanSide::Right));
        // PAN LED flashing (on again) keeps the right side
        r.host(&led(switches::PAN, false), 20);
        r.host(&led(switches::PAN, true), 30);
        assert_eq!(r.m().assignment, VpotAssignment::Pan(PanSide::Right));
        r.host(&led(switches::send(2), true), 40);
        assert_eq!(r.m().assignment, VpotAssignment::Send(2));
        // pan left now needs one press only
        let b = r.intent(Intent::PanDelta { strip: 0, side: PanSide::Left, delta: 1 }, 50);
        assert!(b.starts_with(&press_bytes(switches::PAN)) && b.len() == 12 + 3);
    }

    #[test]
    fn send_delta_switches_assignment_once() {
        let mut r = Rig::new();
        let b = r.intent(Intent::SendDelta { strip: 0, send: 1, delta: 3 }, 0);
        let mut expected = press_bytes(switches::send(1));
        expected.extend([0xB0, 0x40, 0x43]);
        assert_eq!(b, expected);
        assert_eq!(r.intent(Intent::SendDelta { strip: 0, send: 1, delta: 1 }, 10), vec![0xB0, 0x40, 0x41]);
        let b = r.intent(Intent::SendDelta { strip: 0, send: 0, delta: 1 }, 20);
        assert!(b.starts_with(&press_bytes(switches::send(0))));
    }

    #[test]
    fn send_destinations_are_captured_after_switching() {
        let mut r = Rig::new();
        r.host(&scribble(0, "Vox"), 0);
        r.intent(Intent::SendDelta { strip: 0, send: 0, delta: 1 }, 5000);
        r.host(&scribble(0, "Verb"), 5100);
        assert_eq!(r.m().send_name(0, 0), Some("Verb"));
        assert_eq!(r.m().strips[0].name, "Vox");
        // name returns → info cleared
        r.host(&scribble(0, "Vox"), 6000);
        assert!(r.m().strips[0].info.is_none());
    }

    #[test]
    fn send_mute_toggle_wraps_master_mute() {
        let mut r = Rig::new();
        r.intent(Intent::SendDelta { strip: 0, send: 0, delta: 1 }, 0); // already on send A
        let b = r.intent(Intent::SendMuteToggle { strip: 0, send: 0 }, 10);
        let mut expected = press_bytes(switches::SEND_MUTE);
        expected.extend(press_bytes(switches::strip(0, StripPort::VSel)));
        expected.extend(press_bytes(switches::SEND_MUTE));
        assert_eq!(b, expected);
        // pre/post with mute mode off: just V-SEL
        assert_eq!(
            r.intent(Intent::SendPrePostToggle { strip: 0, send: 0 }, 20),
            press_bytes(switches::strip(0, StripPort::VSel))
        );
    }

    #[test]
    fn scribble_name_vs_readout() {
        let mut r = Rig::new();
        r.host(&scribble(0, "Kick"), 0);
        assert_eq!(r.m().strips[0].name, "Kick");
        r.intent(Intent::FaderDelta { strip: 0, delta: 0.01 }, 1000);
        r.host(&scribble(0, "-6.2"), 1100);
        assert_eq!(r.m().strips[0].name, "Kick");
        assert_eq!(r.m().strips[0].info.as_ref().unwrap().text, "-6.2");
        // much later: a new name (e.g. renamed track)
        r.host(&scribble(0, "Kik2"), 5000);
        assert_eq!(r.m().strips[0].name, "Kik2");
    }

    #[test]
    fn scrolling_clears_activity_so_new_names_stick() {
        let mut r = Rig::new();
        r.intent(Intent::FaderDelta { strip: 0, delta: 0.01 }, 0);
        let b = r.intent(Intent::ScrollTracks(-2), 10);
        let mut expected = press_bytes(switches::CHANNEL_LEFT);
        expected.extend(press_bytes(switches::CHANNEL_LEFT));
        assert_eq!(b, expected);
        r.host(&scribble(0, "Bass"), 20);
        assert_eq!(r.m().strips[0].name, "Bass");
    }

    #[test]
    fn fader_reset_uses_default_plus_select() {
        let mut r = Rig::new();
        let mut o = Outbox::new();
        encode::press_with(&mut o, switches::DEFAULT, switches::strip(3, StripPort::Select));
        assert_eq!(r.intent(Intent::FaderReset { strip: 3 }, 0), o.bytes());
    }

    #[test]
    fn fine_is_latched() {
        let mut r = Rig::new();
        assert_eq!(r.intent(Intent::Fine(true), 0), vec![0xB0, 0x0F, 0x08, 0xB0, 0x2F, 0x44]);
        assert!(r.intent(Intent::Fine(true), 1).is_empty());
        assert_eq!(r.intent(Intent::Fine(false), 2), vec![0xB0, 0x0F, 0x08, 0xB0, 0x2F, 0x04]);
    }

    #[test]
    fn strip_leds_update_model() {
        let mut r = Rig::new();
        r.host(&led(switches::strip(2, StripPort::Mute), true), 0);
        r.host(&led(switches::strip(2, StripPort::Solo), true), 0);
        r.host(&led(switches::strip(2, StripPort::Insert), true), 0);
        let s = &r.m().strips[2];
        assert!(s.mute && s.solo && s.insert && !s.rec);
    }

    #[test]
    fn plugin_display_and_leds() {
        let mut r = Rig::new();
        let mut body = vec![0x00];
        body.extend_from_slice(b"Threshold ");
        body.push(0x04);
        body.extend_from_slice(b"  -12.0 dB");
        body.push(0x01);
        body.extend_from_slice(b"Ratio     ");
        r.host(&sysex(0x12, &body), 0);
        let p = &r.m().plugin;
        assert_eq!(p.columns[0].top, "Threshold");
        assert_eq!(p.columns[0].bottom, "-12.0 dB");
        assert_eq!(p.columns[1].top, "Ratio");
        assert_eq!(r.m().main_display[0].len(), 40);
        assert!(r.m().main_display[0].starts_with("Threshold Ratio"));

        r.host(&led(switches::DSP_INSERT_PARAM, true), 10);
        r.host(&led(switches::dsp_select(1), true), 10);
        r.host(&led(switches::DSP_BYPASS, true), 10);
        let p = &r.m().plugin;
        assert!(p.param_mode && p.columns[1].switch_on && p.bypass);
        r.host(&[0xB0, 0x19, 0x26], 20); // param 2 ring: fill, 6/11
        assert!((r.m().plugin.columns[1].ring.position - 6.0 / 11.0).abs() < 1e-4);
    }

    #[test]
    fn rings_are_stored_per_assignment() {
        let mut r = Rig::new();
        r.host(&led(switches::PAN, true), 0);
        r.host(&[0xB0, 0x10, 0x06], 0);
        r.host(&led(switches::send(0), true), 0);
        r.host(&[0xB0, 0x10, 0x25], 0);
        let pan = r.m().ring(VpotAssignment::Pan(PanSide::Left), 0).unwrap();
        let send = r.m().ring(VpotAssignment::Send(0), 0).unwrap();
        assert!((pan.position - 0.5).abs() < 1e-4);
        assert!((send.position - 5.0 / 11.0).abs() < 1e-4);
    }

    #[test]
    fn plugin_intents() {
        let mut r = Rig::new();
        assert_eq!(
            r.intent(Intent::PluginShowInserts { strip: 0 }, 0),
            press_bytes(switches::strip(0, StripPort::Insert))
        );
        r.host(&led(switches::strip(0, StripPort::Insert), true), 5);
        assert!(r.intent(Intent::PluginShowInserts { strip: 0 }, 10).is_empty());
        assert_eq!(r.intent(Intent::PluginParamDelta { param: 2, delta: -1 }, 20), vec![0xB0, 0x4A, 0x01]);
        assert_eq!(r.intent(Intent::PluginPage(1), 30), vec![0xB0, 0x4C, 0x41]);
        assert_eq!(r.intent(Intent::PluginSlotPress(3), 40), press_bytes(switches::dsp_select(3)));
        assert_eq!(r.intent(Intent::PluginWindow, 50), press_bytes(switches::WINDOW_PLUGIN));
    }
}
