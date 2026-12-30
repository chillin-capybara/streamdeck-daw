//! Protocol-agnostic DAW control domain.
//!
//! Every DAW control protocol (HUI today, maybe Mackie Control later)
//! implements [`DawDriver`]:
//!
//! - It receives high-level [`Intent`]s ("move strip 1's fader", "nudge the
//!   right pan of strip 1") and turns them into protocol bytes, including
//!   any mode switching the protocol needs.
//! - It decodes the DAW's feedback into the shared [`MixerModel`], which the
//!   UI layer renders.
//!
//! The UI layer (`deck-controller`) depends only on this crate, so a new
//! protocol never changes the UI and a new control surface never changes a
//! protocol.

mod driver;
mod intent;
mod model;

pub use driver::{DawDriver, Outbox};
pub use intent::Intent;
pub use model::{
    MixerModel, PanSide, PluginColumn, PluginState, Ring, RingStyle, StripState, TimedText, VpotAssignment,
};
