use std::io;
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tungstenite::{Message, WebSocket};

use crate::args::RegistrationArgs;
use crate::inbound::{Inbound, parse_inbound};
use crate::outbound;

/// Delivered to the plugin's event handler.
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionEvent {
    Message(Inbound),
    /// The app closed the connection (Stream Deck quit): the plugin should exit.
    Closed,
}

/// Handle for sending messages. Cheap to clone; usable from any thread.
#[derive(Debug, Clone)]
pub struct StreamDeck {
    tx: Sender<String>,
}

const POLL: Duration = Duration::from_millis(5);

impl StreamDeck {
    /// Connect, register, and start the I/O thread. `on_event` runs on that thread.
    pub fn connect(
        args: &RegistrationArgs,
        on_event: impl FnMut(ConnectionEvent) + Send + 'static,
    ) -> io::Result<StreamDeck> {
        let stream = TcpStream::connect(("127.0.0.1", args.port))?;
        stream.set_nodelay(true)?;
        let url = format!("ws://127.0.0.1:{}", args.port);
        let (mut ws, _) = tungstenite::client(url.as_str(), stream).map_err(|e| io::Error::other(e.to_string()))?;
        let register = outbound::register(&args.register_event, &args.plugin_uuid).to_string();
        ws.send(Message::text(register)).map_err(io::Error::other)?;
        // Short read timeout: one thread both reads and writes.
        ws.get_ref().set_read_timeout(Some(POLL))?;

        let (tx, rx) = mpsc::channel::<String>();
        thread::Builder::new().name("streamdeck-ws".into()).spawn(move || run(ws, rx, on_event))?;
        Ok(StreamDeck { tx })
    }

    /// Queue a message (any of the [`outbound`] builders).
    pub fn send(&self, message: Value) {
        let _ = self.tx.send(message.to_string());
    }
}

fn run(mut ws: WebSocket<TcpStream>, rx: Receiver<String>, mut on_event: impl FnMut(ConnectionEvent)) {
    loop {
        match ws.read() {
            Ok(Message::Text(text)) => match parse_inbound(text.as_str()) {
                Ok(Inbound::Unknown) => {}
                Ok(ev) => on_event(ConnectionEvent::Message(ev)),
                Err(e) => log::warn!("unparsed Stream Deck message ({e}): {}", text.as_str()),
            },
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(e) => {
                log::error!("Stream Deck connection error: {e}");
                break;
            }
        }
        loop {
            match rx.try_recv() {
                Ok(out) => {
                    if let Err(e) = ws.send(Message::text(out)) {
                        log::error!("Stream Deck send failed: {e}");
                        on_event(ConnectionEvent::Closed);
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
    }
    on_event(ConnectionEvent::Closed);
}
