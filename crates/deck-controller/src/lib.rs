//! Stream Deck+ control logic, independent of the Stream Deck SDK and of
//! the DAW protocol.
//!
//! ```text
//!  Input (dial/key/touch) ──► Controller ──► Intent ──► DawDriver
//!                                │
//!  MixerModel (from driver) ─────┴──► DeckView (4 dials + 8 keys) ──► renderer
//! ```

mod controller;
mod format;
mod input;
mod mode;
mod view;

pub use controller::{Controller, ControllerConfig};
pub use input::{CONTEXT_KEYS, DIALS, Input, KeySlot};
pub use mode::{Mode, palette};
pub use view::{Bar, BarKind, DeckView, DialState, DialView, KeyView};
