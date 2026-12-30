//! Mackie HUI protocol, as spoken by Pro Tools.
//!
//! - [`switches`]: zone/port address table.
//! - [`encode`]: surface → host messages.
//! - [`decode`]: host → surface messages.
//! - [`HuiDriver`]: implements [`daw_core::DawDriver`] on top of them.

pub mod charset;
pub mod decode;
mod driver;
pub mod encode;
pub mod ring;
pub mod switches;
pub mod taper;

pub use driver::{HuiConfig, HuiDriver, STRIPS};
