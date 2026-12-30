//! hui-sim: a tiny fake Pro Tools HUI host.
//!
//! Connects to the plugin's virtual MIDI ports, pings, sends track names,
//! faders and LED state, reacts roughly like Pro Tools to presses, and
//! prints everything the surface sends. Run it while the plugin is
//! running in Stream Deck (and Pro Tools is *not* using the ports):
//!
//! ```text
//! cargo run -p hui-sim
//! ```

use std::sync::mpsc;
use std::time::{Duration, Instant};

use daw_hui::switches::{self, Switch};
use midi_io::MidiSend;
use midi_wire::{MidiMessage, Parser};

const PORT: &str = "Stream Deck HUI";
const NAMES: [&str; 12] = ["Kick", "Snr", "HiHt", "Bass", "Gtr", "Keys", "Pad", "Vox", "BVox", "FX1", "FX2", "Mstr"];

fn sysex(cmd: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![0xF0, 0x00, 0x00, 0x66, 0x05, 0x00, cmd];
    v.extend_from_slice(body);
    v.push(0xF7);
    v
}

fn small_display(index: u8, text: &str) -> Vec<u8> {
    let mut body = vec![index];
    body.extend(format!("{text:<4.4}").bytes());
    sysex(0x10, &body)
}

fn led(sw: Switch, on: bool) -> Vec<u8> {
    vec![0xB0, 0x0C, sw.zone, 0xB0, 0x2C, if on { 0x40 } else { 0 } | sw.port]
}

struct Host {
    bank: usize,
    faders: Vec<u16>,
    pans: Vec<u8>,
    pan_right: bool,
    assign: Option<u8>,
    zone: Option<u8>,
    fader_msb: [u8; 8],
    param_mode: bool,
}

impl Host {
    fn new() -> Self {
        Self {
            bank: 0,
            faders: vec![0x2F00; NAMES.len()],
            pans: vec![6; NAMES.len()],
            pan_right: false,
            assign: None,
            zone: None,
            fader_msb: [0; 8],
            param_mode: false,
        }
    }

    fn full_state(&self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for s in 0..8 {
            let track = self.bank + s;
            out.push(small_display(s as u8, NAMES.get(track).copied().unwrap_or("")));
            let v = self.faders.get(track).copied().unwrap_or(0);
            out.push(vec![0xB0, s as u8, (v >> 7) as u8, 0xB0, 0x20 | s as u8, (v & 0x7F) as u8]);
            out.push(vec![0xB0, 0x10 | s as u8, self.pans.get(track).copied().unwrap_or(0)]);
        }
        out
    }

    fn on_switch(&mut self, zone: u8, port: u8, on: bool, out: &mut Vec<Vec<u8>>) {
        let sw = Switch::new(zone, port);
        println!("  switch zone {zone:02X} port {port} {}", if on { "DOWN" } else { "up" });
        if !on {
            return;
        }
        if sw == switches::CHANNEL_RIGHT || sw == switches::CHANNEL_LEFT || sw == switches::BANK_RIGHT || sw == switches::BANK_LEFT {
            let step = if sw.port.is_multiple_of(2) { 1 } else { 8 };
            self.bank = if sw.port >= 2 {
                (self.bank + step).min(NAMES.len() - 1)
            } else {
                self.bank.saturating_sub(step)
            };
            println!("  -> bank starts at track {} ({})", self.bank + 1, NAMES[self.bank]);
            out.extend(self.full_state());
        } else if sw == switches::PAN {
            if self.assign == Some(2) {
                self.pan_right = !self.pan_right;
            } else {
                self.pan_right = false;
            }
            self.assign = Some(2);
            out.push(led(switches::PAN, true));
            out.push(small_display(8, if self.pan_right { "PanR" } else { "Pan" }));
        } else if zone == switches::zone::ASSIGN_1 && port >= 3 {
            if let Some(old) = self.assign {
                out.push(led(Switch::new(zone, old), false));
            }
            self.assign = Some(port);
            out.push(led(sw, true));
            out.push(small_display(8, &format!("Snd{}", (b'A' + (7 - port)) as char)));
            for s in 0..8 {
                out.push(small_display(s, "Bus1"));
            }
        } else if zone < 8 && port == 2 {
            out.push(led(sw, true)); // mute (no toggle tracking, demo only)
        } else if zone < 8 && port == 6 {
            out.push(led(sw, true));
            let mut body = Vec::new();
            for (z, t) in [(0u8, "EQ3 7-Band"), (1, "Dyn3 Comp"), (2, "D-Verb"), (3, "")] {
                body.push(z);
                body.extend(format!("{t:<10.10}").bytes());
            }
            out.push(sysex(0x12, &body));
        } else if sw == switches::dsp_select(0) || sw == switches::DSP_INSERT_PARAM {
            self.param_mode = sw == switches::dsp_select(0) || !self.param_mode;
            out.push(led(switches::DSP_INSERT_PARAM, self.param_mode));
            let mut body = Vec::new();
            for (z, t) in [(0u8, "Input"), (1, "Low Gain"), (2, "Low Freq"), (3, "Low Q"), (4, "0.0 dB"), (5, "+2.5 dB"), (6, "120 Hz"), (7, "1.00")] {
                body.push(z);
                body.extend(format!("{t:<10.10}").bytes());
            }
            out.push(sysex(0x12, &body));
        }
    }

    fn on_message(&mut self, m: &MidiMessage, out: &mut Vec<Vec<u8>>) {
        let MidiMessage::ControlChange { controller, value, .. } = *m else {
            if let MidiMessage::NoteOn { note: 0, velocity: 0x7F, .. } = m {
                return; // ping reply
            }
            println!("  other: {m:?}");
            return;
        };
        match controller {
            0x0F => self.zone = Some(value),
            0x2F => {
                if let Some(z) = self.zone {
                    self.on_switch(z, value & 7, value & 0x40 != 0, out);
                }
            }
            0x00..=0x07 => self.fader_msb[controller as usize] = value,
            0x20..=0x27 => {
                let s = (controller - 0x20) as usize;
                let v = ((self.fader_msb[s] as u16) << 7) | value as u16;
                if let Some(f) = self.faders.get_mut(self.bank + s) {
                    *f = v;
                }
                println!("  fader {} = {v:#06X} ({:.0}%)", s + 1, v as f32 / 163.83);
            }
            0x40..=0x4C => {
                let delta = if value > 0x40 { (value - 0x40) as i32 } else { -(value as i32) };
                println!("  v-pot {:#04X} delta {delta:+}", controller - 0x40);
                if controller < 0x48 {
                    let s = (controller - 0x40) as usize;
                    if let Some(p) = self.pans.get_mut(self.bank + s) {
                        *p = (*p as i32 + delta).clamp(1, 11) as u8;
                        out.push(vec![0xB0, 0x10 | s as u8, *p]);
                    }
                }
            }
            _ => println!("  cc {controller:#04X} = {value:#04X}"),
        }
    }
}

fn main() {
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let mut ports = match midi_io::connect(PORT, "hui-sim", move |b| {
        let _ = tx.send(b.to_vec());
    }) {
        Ok(p) => p,
        Err(e) => {
            let (src, dst) = midi_io::port_names();
            eprintln!("{e}\nMIDI sources: {src:?}\nMIDI destinations: {dst:?}\nIs the plugin running in Stream Deck?");
            std::process::exit(1);
        }
    };
    println!("hui-sim connected to \"{PORT}\". Ctrl-C to quit.");

    let mut host = Host::new();
    let mut parser = Parser::new();
    let send_all = |ports: &mut midi_io::ConnectedPorts, msgs: Vec<Vec<u8>>| {
        for m in msgs {
            let _ = ports.send(&m);
        }
    };
    send_all(&mut ports, host.full_state());
    let mut last_ping = Instant::now() - Duration::from_secs(2);
    loop {
        if last_ping.elapsed() >= Duration::from_secs(1) {
            let _ = ports.send(&[0x90, 0x00, 0x00]);
            last_ping = Instant::now();
        }
        if let Ok(bytes) = rx.recv_timeout(Duration::from_millis(20)) {
            let mut out = Vec::new();
            for m in parser.parse(&bytes) {
                host.on_message(&m, &mut out);
            }
            send_all(&mut ports, out);
        }
    }
}
