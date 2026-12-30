//! MIDI port I/O (CoreMIDI on macOS: `coremidi` for virtual ports, `midir` for connecting).
//!
//! - [`create_virtual`]: a virtual source + destination that other apps
//!   (Pro Tools) see as a MIDI device, with stable unique IDs. Used by the plugin.
//! - [`ConnectedPorts`]: connect to existing ports by name. Used by test tools
//!   such as `hui-sim`.

use std::fmt;

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

#[derive(Debug)]
pub struct MidiError(String);

impl fmt::Display for MidiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MidiError {}

fn err(e: impl fmt::Display) -> MidiError {
    MidiError(e.to_string())
}

/// Something MIDI bytes can be sent to.
pub trait MidiSend {
    fn send(&mut self, message: &[u8]) -> Result<(), MidiError>;
}

/// A pair of MIDI ports with a receive callback.
pub struct Ports {
    out: MidiOutputConnection,
    _input: MidiInputConnection<()>,
}

impl MidiSend for Ports {
    fn send(&mut self, message: &[u8]) -> Result<(), MidiError> {
        self.out.send(message).map_err(err)
    }
}

pub type ConnectedPorts = Ports;

fn new_input(client: &str) -> Result<MidiInput, MidiError> {
    let mut input = MidiInput::new(client).map_err(err)?;
    input.ignore(Ignore::None); // we need SysEx (displays)
    Ok(input)
}

/// A stable CoreMIDI unique ID for one of our endpoints. Apps such as Pro
/// Tools remember devices by this ID, so it must not change between runs.
pub fn stable_unique_id(name: &str, kind: &str) -> i32 {
    // FNV-1a, 32 bit
    let mut h: u32 = 0x811C_9DC5;
    for b in format!("streamdeck-daw/{name}/{kind}").bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h as i32
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{MidiError, MidiSend, stable_unique_id};
    use coremidi::{Client, PacketBuffer, PacketList, VirtualDestination, VirtualSource};

    /// Virtual source + destination created through CoreMIDI directly, so we
    /// can give them stable unique IDs (midir does not expose that).
    pub struct VirtualPorts {
        // Field order = drop order: endpoints before their client.
        source: VirtualSource,
        _destination: VirtualDestination,
        _client: Client,
    }

    impl MidiSend for VirtualPorts {
        fn send(&mut self, message: &[u8]) -> Result<(), MidiError> {
            let packets = PacketBuffer::new(0, message);
            self.source.received(&packets).map_err(|s| MidiError(format!("MIDIReceived failed: {s}")))
        }
    }

    fn set_unique_id(endpoint: &coremidi::Endpoint, name: &str, kind: &str) {
        let id = stable_unique_id(name, kind);
        match endpoint.set_property_integer("uniqueID", id) {
            Ok(()) => log::info!("MIDI {kind} \"{name}\" unique ID {id}"),
            Err(s) => log::warn!("could not set unique ID {id} on {kind} \"{name}\" (OSStatus {s}); using a random one"),
        }
    }

    pub fn create_virtual(name: &str, mut on_receive: impl FnMut(&[u8]) + Send + 'static) -> Result<VirtualPorts, MidiError> {
        fn os(what: &'static str) -> impl Fn(coremidi::OSStatus) -> MidiError {
            move |s| MidiError(format!("{what} failed: OSStatus {s}"))
        }
        let client = Client::new(name).map_err(os("MIDIClientCreate"))?;
        let destination = client
            .virtual_destination(name, move |list: &PacketList| {
                for packet in list.iter() {
                    on_receive(packet.data());
                }
            })
            .map_err(os("MIDIDestinationCreate"))?;
        let source = client.virtual_source(name).map_err(os("MIDISourceCreate"))?;
        set_unique_id(&source, name, "source");
        set_unique_id(&destination, name, "destination");
        log::info!("created virtual MIDI ports \"{name}\"");
        Ok(VirtualPorts { source, _destination: destination, _client: client })
    }
}

#[cfg(target_os = "macos")]
pub use mac::{VirtualPorts, create_virtual};

/// Create a virtual MIDI source and destination named `name`.
/// `on_receive` gets the bytes other apps send to us.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn create_virtual(name: &str, mut on_receive: impl FnMut(&[u8]) + Send + 'static) -> Result<VirtualPorts, MidiError> {
    use midir::os::unix::{VirtualInput, VirtualOutput};
    let input = new_input(&format!("{name} in"))?
        .create_virtual(name, move |_ts, bytes, _| on_receive(bytes), ())
        .map_err(err)?;
    let out = MidiOutput::new(&format!("{name} out")).map_err(err)?.create_virtual(name).map_err(err)?;
    log::info!("created virtual MIDI ports \"{name}\"");
    Ok(Ports { out, _input: input })
}

#[cfg(all(unix, not(target_os = "macos")))]
pub type VirtualPorts = Ports;

/// Connect to existing ports whose names contain `name`.
pub fn connect(name: &str, client: &str, mut on_receive: impl FnMut(&[u8]) + Send + 'static) -> Result<ConnectedPorts, MidiError> {
    let input = new_input(client)?;
    let in_port = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).is_ok_and(|n| n.contains(name)))
        .ok_or_else(|| MidiError(format!("no MIDI source named \"{name}\"")))?;
    let input = input.connect(&in_port, client, move |_ts, bytes, _| on_receive(bytes), ()).map_err(err)?;

    let output = MidiOutput::new(client).map_err(err)?;
    let out_port = output
        .ports()
        .into_iter()
        .find(|p| output.port_name(p).is_ok_and(|n| n.contains(name)))
        .ok_or_else(|| MidiError(format!("no MIDI destination named \"{name}\"")))?;
    let out = output.connect(&out_port, client).map_err(err)?;
    Ok(Ports { out, _input: input })
}

/// Names of all MIDI sources and destinations (for diagnostics).
pub fn port_names() -> (Vec<String>, Vec<String>) {
    let sources = MidiInput::new("probe")
        .map(|i| i.ports().iter().filter_map(|p| i.port_name(p).ok()).collect())
        .unwrap_or_default();
    let destinations = MidiOutput::new("probe")
        .map(|o| o.ports().iter().filter_map(|p| o.port_name(p).ok()).collect())
        .unwrap_or_default();
    (sources, destinations)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_ids_are_stable_and_distinct() {
        let a = stable_unique_id("Stream Deck HUI", "source");
        assert_eq!(a, stable_unique_id("Stream Deck HUI", "source"));
        assert_ne!(a, stable_unique_id("Stream Deck HUI", "destination"));
        assert_ne!(a, stable_unique_id("Stream Deck MCU", "source"));
    }
}
