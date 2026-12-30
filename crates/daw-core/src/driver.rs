use std::time::Instant;

use crate::intent::Intent;
use crate::model::MixerModel;

/// MIDI messages a driver wants sent to the DAW, in order. Each entry is
/// one complete message.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Outbox {
    messages: Vec<Vec<u8>>,
}

impl Outbox {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, message: impl Into<Vec<u8>>) {
        self.messages.push(message.into());
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    pub fn messages(&self) -> &[Vec<u8>] {
        &self.messages
    }

    /// Take all queued messages, leaving the outbox empty.
    pub fn drain(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.messages)
    }

    /// All queued bytes concatenated (handy in tests).
    pub fn bytes(&self) -> Vec<u8> {
        self.messages.concat()
    }
}

/// A DAW control protocol (HUI, Mackie Control, …).
///
/// Implementations are plain state machines: no I/O, no threads, no clocks.
/// Time comes in through `now`, so they are fully unit-testable.
pub trait DawDriver: Send {
    /// Protocol name, for logs.
    fn name(&self) -> &'static str;

    /// Current mirrored DAW state.
    fn model(&self) -> &MixerModel;

    /// Bytes received from the DAW (any chunking). Returns `true` if the model changed.
    fn on_midi(&mut self, bytes: &[u8], now: Instant, out: &mut Outbox) -> bool;

    /// Carry out a UI request.
    fn on_intent(&mut self, intent: &Intent, now: Instant, out: &mut Outbox);

    /// Called periodically (every ~20 ms) for timeouts. Returns `true` if the model changed.
    fn on_tick(&mut self, now: Instant, out: &mut Outbox) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outbox_collects_and_drains() {
        let mut o = Outbox::new();
        o.push(vec![0x90, 0x00, 0x7F]);
        o.push([0xB0u8, 0x0F, 0x00]);
        assert_eq!(o.bytes(), vec![0x90, 0x00, 0x7F, 0xB0, 0x0F, 0x00]);
        assert_eq!(o.drain().len(), 2);
        assert!(o.is_empty());
    }
}
