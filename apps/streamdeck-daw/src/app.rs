//! Wiring: Stream Deck events → controller → driver → MIDI, and
//! DAW model → views → Stream Deck. No I/O here: outputs are queued and
//! flushed by `main`, which keeps this testable.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use daw_core::{DawDriver, Outbox};
use deck_controller::{CONTEXT_KEYS, Controller, DIALS, Input, KeySlot};
use serde_json::Value;
use streamdeck_sdk::{ControllerKind, Coordinates, Inbound, outbound};

use crate::render;

/// Where an action instance sits, and so what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Dial(usize),
    Key(KeySlot),
}

pub const DIAL_ACTION_SUFFIX: &str = ".dial";
pub const KEY_ACTION_SUFFIX: &str = ".key";

/// Dials map by column. Keys: top row = mode keys, second row = context keys.
pub fn placement_for(action: &str, controller: Option<ControllerKind>, coords: Option<Coordinates>) -> Option<Placement> {
    let c = coords?;
    let col = c.column as usize;
    if action.ends_with(DIAL_ACTION_SUFFIX) || controller == Some(ControllerKind::Encoder) {
        return (col < DIALS).then_some(Placement::Dial(col));
    }
    if action.ends_with(KEY_ACTION_SUFFIX) && col < CONTEXT_KEYS {
        return match c.row {
            0 => Some(Placement::Key(KeySlot::Mode(col))),
            1 => Some(Placement::Key(KeySlot::Context(col))),
            _ => None,
        };
    }
    None
}

/// Re-render at most this often while things change …
const RENDER_INTERVAL: Duration = Duration::from_millis(30);
/// … and at least this often (readouts time out).
const REFRESH_INTERVAL: Duration = Duration::from_millis(500);

pub struct App {
    driver: Box<dyn DawDriver>,
    controller: Controller,
    actions: HashMap<String, Placement>,
    /// Last payload sent per context, to skip unchanged updates.
    rendered: HashMap<String, String>,
    midi_out: Outbox,
    sd_out: Vec<Value>,
    dirty: bool,
    last_render: Option<Instant>,
    was_online: bool,
}

impl App {
    pub fn new(driver: Box<dyn DawDriver>, controller: Controller) -> Self {
        Self {
            driver,
            controller,
            actions: HashMap::new(),
            rendered: HashMap::new(),
            midi_out: Outbox::new(),
            sd_out: Vec::new(),
            dirty: true,
            last_render: None,
            was_online: false,
        }
    }

    pub fn on_streamdeck(&mut self, ev: Inbound, now: Instant) {
        let dial = |ctx: &str, actions: &HashMap<String, Placement>| match actions.get(ctx) {
            Some(Placement::Dial(d)) => Some(*d),
            _ => None,
        };
        let key = |ctx: &str, actions: &HashMap<String, Placement>| match actions.get(ctx) {
            Some(Placement::Key(k)) => Some(*k),
            _ => None,
        };
        match ev {
            Inbound::WillAppear(e) => {
                match placement_for(&e.action, e.payload.controller, e.payload.coordinates) {
                    Some(p) => {
                        log::info!("action {} at {:?} -> {:?}", e.action, e.payload.coordinates, p);
                        self.actions.insert(e.context.clone(), p);
                    }
                    None => log::info!("action {} at {:?} has no function here", e.action, e.payload.coordinates),
                }
                self.rendered.remove(&e.context);
                self.dirty = true;
            }
            Inbound::WillDisappear(e) => {
                self.actions.remove(&e.context);
                self.rendered.remove(&e.context);
            }
            Inbound::KeyDown(e) => {
                if let Some(k) = key(&e.context, &self.actions) {
                    self.input(Input::KeyDown { key: k }, now);
                }
            }
            Inbound::KeyUp(e) => {
                if let Some(k) = key(&e.context, &self.actions) {
                    self.input(Input::KeyUp { key: k }, now);
                }
            }
            Inbound::DialRotate(e) => {
                if let Some(d) = dial(&e.context, &self.actions) {
                    self.input(Input::DialRotate { dial: d, ticks: e.payload.ticks, pressed: e.payload.pressed }, now);
                }
            }
            Inbound::DialDown(e) => {
                if let Some(d) = dial(&e.context, &self.actions) {
                    self.input(Input::DialDown { dial: d }, now);
                }
            }
            Inbound::DialUp(e) => {
                if let Some(d) = dial(&e.context, &self.actions) {
                    self.input(Input::DialUp { dial: d }, now);
                }
            }
            Inbound::TouchTap(e) => {
                if let Some(d) = dial(&e.context, &self.actions) {
                    self.input(Input::DialTouch { dial: d, hold: e.payload.hold }, now);
                }
            }
            Inbound::DeviceDidConnect(_) | Inbound::SystemDidWakeUp => {
                self.rendered.clear();
                self.dirty = true;
            }
            Inbound::DeviceDidDisconnect(_) | Inbound::Unknown => {}
        }
    }

    fn input(&mut self, input: Input, now: Instant) {
        let intents = self.controller.handle(input, self.driver.model(), now);
        for intent in &intents {
            log::debug!("{input:?} -> {intent:?}");
            self.driver.on_intent(intent, now, &mut self.midi_out);
        }
        self.dirty = true;
    }

    pub fn on_midi(&mut self, bytes: &[u8], now: Instant) {
        if self.driver.on_midi(bytes, now, &mut self.midi_out) {
            self.dirty = true;
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if self.driver.on_tick(now, &mut self.midi_out) {
            self.dirty = true;
        }
        let online = self.driver.model().online;
        if online != self.was_online {
            log::info!("{} {}", self.driver.name(), if online { "online (DAW is pinging)" } else { "offline" });
            self.was_online = online;
        }
        let since = self.last_render.map(|t| now.saturating_duration_since(t));
        let due = match since {
            None => true,
            Some(s) => (self.dirty && s >= RENDER_INTERVAL) || s >= REFRESH_INTERVAL,
        };
        if due {
            self.render(now);
        }
    }

    fn render(&mut self, now: Instant) {
        let view = self.controller.view(self.driver.model(), now);
        for (ctx, placement) in &self.actions {
            let (msg, fingerprint) = match *placement {
                Placement::Dial(d) => {
                    let payload = render::dial_payload(&view.dials[d]);
                    let fp = payload.to_string();
                    (outbound::set_feedback(ctx, payload), fp)
                }
                Placement::Key(k) => {
                    let Some(kv) = view.key(k) else { continue };
                    let image = render::key_image(kv);
                    (outbound::set_image(ctx, &image), image)
                }
            };
            if self.rendered.get(ctx) != Some(&fingerprint) {
                self.rendered.insert(ctx.clone(), fingerprint);
                self.sd_out.push(msg);
            }
        }
        self.dirty = false;
        self.last_render = Some(now);
    }

    /// MIDI messages to send to the DAW.
    pub fn take_midi(&mut self) -> Vec<Vec<u8>> {
        self.midi_out.drain()
    }

    /// Messages to send to the Stream Deck app.
    pub fn take_streamdeck(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.sd_out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_hui::HuiDriver;
    use streamdeck_sdk::parse_inbound;

    fn ev(json: &str) -> Inbound {
        parse_inbound(json).unwrap()
    }

    fn appear(ctx: &str, action: &str, controller: &str, col: u8, row: u8) -> Inbound {
        ev(&format!(
            r#"{{"action":"{action}","context":"{ctx}","device":"d","event":"willAppear","payload":{{"controller":"{controller}","coordinates":{{"column":{col},"row":{row}}},"settings":{{}}}}}}"#
        ))
    }

    fn rig() -> (App, Instant) {
        let mut app = App::new(Box::new(HuiDriver::default()), Controller::default());
        let t0 = Instant::now();
        for c in 0..4u8 {
            app.on_streamdeck(appear(&format!("dial{c}"), "com.x.dial", "Encoder", c, 0), t0);
            app.on_streamdeck(appear(&format!("mode{c}"), "com.x.key", "Keypad", c, 0), t0);
            app.on_streamdeck(appear(&format!("ctx{c}"), "com.x.key", "Keypad", c, 1), t0);
        }
        (app, t0)
    }

    #[test]
    fn placements() {
        let c = |column, row| Some(Coordinates { column, row });
        assert_eq!(placement_for("a.dial", Some(ControllerKind::Encoder), c(2, 0)), Some(Placement::Dial(2)));
        assert_eq!(placement_for("a.key", Some(ControllerKind::Keypad), c(1, 0)), Some(Placement::Key(KeySlot::Mode(1))));
        assert_eq!(placement_for("a.key", Some(ControllerKind::Keypad), c(3, 1)), Some(Placement::Key(KeySlot::Context(3))));
        assert_eq!(placement_for("a.key", Some(ControllerKind::Keypad), c(4, 0)), None); // MK.2 column 5
        assert_eq!(placement_for("a.key", Some(ControllerKind::Keypad), c(0, 2)), None);
        assert_eq!(placement_for("a.key", None, None), None);
    }

    #[test]
    fn first_tick_renders_everything_then_nothing_unchanged() {
        let (mut app, t0) = rig();
        app.tick(t0);
        let out = app.take_streamdeck();
        assert_eq!(out.len(), 12);
        assert_eq!(out.iter().filter(|m| m["event"] == "setFeedback").count(), 4);
        assert_eq!(out.iter().filter(|m| m["event"] == "setImage").count(), 8);
        app.tick(t0 + Duration::from_secs(1));
        assert!(app.take_streamdeck().is_empty());
    }

    #[test]
    fn ping_goes_online_and_rerenders_dials() {
        let (mut app, t0) = rig();
        app.tick(t0);
        app.take_streamdeck();
        app.on_midi(&[0x90, 0x00, 0x00], t0 + Duration::from_millis(100));
        assert_eq!(app.take_midi(), vec![vec![0x90, 0x00, 0x7F]]);
        app.tick(t0 + Duration::from_millis(200));
        let out = app.take_streamdeck();
        assert_eq!(out.iter().filter(|m| m["event"] == "setFeedback").count(), 4);
    }

    #[test]
    fn dial_rotation_reaches_midi() {
        let (mut app, t0) = rig();
        app.on_streamdeck(
            ev(r#"{"action":"com.x.dial","context":"dial1","device":"d","event":"dialRotate","payload":{"coordinates":{"column":1,"row":0},"ticks":1,"pressed":false,"settings":{}}}"#),
            t0,
        );
        let midi: Vec<u8> = app.take_midi().concat();
        // Pan L from unknown assignment: PAN press, then v-pot 1 +1
        assert!(midi.ends_with(&[0xB0, 0x40, 0x41]));
        assert!(midi.starts_with(&[0xB0, 0x0F, 0x0B, 0xB0, 0x2F, 0x42]));
    }

    #[test]
    fn mode_key_switches_mode_and_updates_keys() {
        let (mut app, t0) = rig();
        app.tick(t0);
        app.take_streamdeck();
        app.on_streamdeck(
            ev(r#"{"action":"com.x.key","context":"mode3","device":"d","event":"keyDown","payload":{"coordinates":{"column":3,"row":0},"settings":{}}}"#),
            t0,
        );
        app.tick(t0 + Duration::from_millis(100));
        let out = app.take_streamdeck();
        // both old and new mode keys + all 4 context keys change
        assert!(out.iter().filter(|m| m["event"] == "setImage").count() >= 6);
    }

    #[test]
    fn disappeared_actions_are_not_rendered() {
        let (mut app, t0) = rig();
        app.on_streamdeck(
            ev(r#"{"action":"com.x.dial","context":"dial0","device":"d","event":"willDisappear","payload":{"controller":"Encoder","coordinates":{"column":0,"row":0},"settings":{}}}"#),
            t0,
        );
        app.tick(t0);
        let out = app.take_streamdeck();
        assert!(out.iter().all(|m| m["context"] != "dial0"));
        assert_eq!(out.len(), 11);
    }
}
