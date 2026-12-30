//! Minimal native Stream Deck plugin SDK.
//!
//! The Stream Deck app starts the plugin with `-port -pluginUUID
//! -registerEvent -info`. The plugin connects to `ws://127.0.0.1:<port>`,
//! registers, then exchanges JSON events. This crate covers what a
//! keypad + encoder plugin needs:
//!
//! - [`RegistrationArgs`]: launch arguments.
//! - [`Inbound`]: typed events from the app.
//! - [`outbound`]: message builders.
//! - [`StreamDeck`]: the WebSocket connection, on its own thread.

mod args;
mod connection;
mod inbound;
pub mod outbound;

pub use args::{ArgsError, RegistrationArgs};
pub use connection::{ConnectionEvent, StreamDeck};
pub use inbound::{
    ActionEvent, AppearPayload, ControllerKind, Coordinates, DeviceEvent, DialPayload, DialRotatePayload, Inbound,
    KeyPayload, TouchTapPayload, parse_inbound,
};
