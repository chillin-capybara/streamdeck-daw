//! Stream Deck plugin: the Stream Deck+ as a Pro Tools controller over HUI.
//!
//! Threads: the Stream Deck WebSocket thread and the CoreMIDI callback both
//! feed one channel. This main loop owns all state.

mod app;
mod logger;
mod render;

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use daw_hui::HuiDriver;
use deck_controller::Controller;
use midi_io::MidiSend;
use streamdeck_sdk::{ConnectionEvent, RegistrationArgs, StreamDeck};

use crate::app::App;

/// Name of the virtual MIDI ports that Pro Tools sees.
pub const MIDI_PORT_NAME: &str = "Stream Deck HUI";
const TICK: Duration = Duration::from_millis(10);

enum Event {
    StreamDeck(ConnectionEvent),
    Midi(Vec<u8>),
}

fn is_ping(bytes: &[u8]) -> bool {
    bytes == [0x90, 0x00, 0x00] || bytes == [0x90, 0x00, 0x7F]
}

fn main() {
    logger::init(log::LevelFilter::Debug);
    log::info!("streamdeck-daw {} starting", env!("CARGO_PKG_VERSION"));

    let args = match RegistrationArgs::from_env() {
        Ok(a) => a,
        Err(e) => {
            log::error!("{e}");
            eprintln!("{e}\nThis program is started by the Stream Deck app.");
            std::process::exit(2);
        }
    };

    let (tx, rx) = mpsc::channel::<Event>();

    let sd_tx = tx.clone();
    let sd = match StreamDeck::connect(&args, move |ev| {
        let _ = sd_tx.send(Event::StreamDeck(ev));
    }) {
        Ok(sd) => sd,
        Err(e) => {
            log::error!("cannot connect to Stream Deck on port {}: {e}", args.port);
            std::process::exit(1);
        }
    };

    let midi_tx = tx.clone();
    let mut midi = match midi_io::create_virtual(MIDI_PORT_NAME, move |bytes| {
        let _ = midi_tx.send(Event::Midi(bytes.to_vec()));
    }) {
        Ok(p) => Some(p),
        Err(e) => {
            log::error!("cannot create MIDI ports: {e}");
            sd.send(streamdeck_sdk::outbound::log_message(&format!("streamdeck-daw: cannot create MIDI ports: {e}")));
            None
        }
    };
    drop(tx);

    let mut app = App::new(Box::new(HuiDriver::default()), Controller::default());

    loop {
        match rx.recv_timeout(TICK) {
            Ok(Event::StreamDeck(ConnectionEvent::Closed)) => {
                log::info!("Stream Deck closed the connection, exiting");
                break;
            }
            Ok(Event::StreamDeck(ConnectionEvent::Message(m))) => app.on_streamdeck(m, Instant::now()),
            Ok(Event::Midi(bytes)) => {
                if !is_ping(&bytes) {
                    log::debug!("DAW -> {bytes:02X?}");
                }
                app.on_midi(&bytes, Instant::now());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        app.tick(Instant::now());

        for msg in app.take_midi() {
            if !is_ping(&msg) {
                log::debug!("-> DAW {msg:02X?}");
            }
            if let Some(m) = midi.as_mut()
                && let Err(e) = m.send(&msg)
            {
                log::error!("MIDI send failed: {e}");
            }
        }
        for msg in app.take_streamdeck() {
            sd.send(msg);
        }
    }
}
