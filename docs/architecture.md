# Architecture

```
                         ┌──────────────────── apps/streamdeck-daw (binary) ───────────────────┐
 Stream Deck app ◄─WS──► │ streamdeck-sdk ─► App ─► deck-controller ─► Intent ─► dyn DawDriver │ ◄─MIDI─► Pro Tools
                         │                    ▲            │                         (daw-hui)  │   (midi-io,
                         │                    └── render ◄─┴── DeckView ◄── MixerModel ◄──────┘    virtual ports)
                         └─────────────────────────────────────────────────────────────────────┘
```

| Crate | Knows about | Doesn't know about |
|---|---|---|
| `midi-wire` | MIDI 1.0 bytes (parser with running status and SysEx) | anything else |
| `daw-core` | Protocol-agnostic domain: `MixerModel`, `Intent`, `DawDriver` trait | MIDI details, Stream Deck |
| `daw-hui` | HUI protocol: switch table, encode/decode, `HuiDriver` | Stream Deck |
| `deck-controller` | Modes, gestures, views for 4 dials + 8 keys | HUI, Stream Deck SDK |
| `streamdeck-sdk` | Stream Deck WebSocket protocol | DAWs |
| `midi-io` | CoreMIDI ports via `midir` | protocols |
| `apps/streamdeck-daw` | Wiring, SVG rendering, logging | — |
| `apps/hui-sim` | Fake Pro Tools host for manual testing | — |

## Rules

- **Drivers and the controller are pure state machines.** No I/O, no threads. Time comes in as `Instant`. That is why nearly everything is unit-tested.
- **One owner of state.** The main loop owns the `App`. The WebSocket thread and the CoreMIDI callback only send events into a channel.
- **Intents are protocol-neutral.** "Pan right of strip 1 by +2" is one intent. *How* that happens (HUI: press PAN twice, then turn v-pot 1) is the driver's job.
- **The model is DAW truth.** Views are always computed from `MixerModel`, so the device shows what the DAW reports. The only exceptions are optimistic updates while we touch a fader.

## Adding another protocol (e.g. Mackie Control)

1. New crate `crates/daw-mcu` depending on `daw-core` and `midi-wire`.
2. Implement `DawDriver` for an `McuDriver`. Map each `Intent` to MCU messages (faders are pitch bend, v-pots are CC 0x10–0x17, buttons are notes). Fill `MixerModel` from MCU feedback (LCD SysEx, LEDs, rings).
3. Choose the driver in `apps/streamdeck-daw/src/main.rs`, e.g. from a global setting. Nothing in `deck-controller`, `streamdeck-sdk` or the renderer changes.

## Testing

```
cargo test --workspace         # unit tests
cargo clippy --workspace --all-targets
cargo run -p hui-sim           # fake Pro Tools against the running plugin
PREVIEW_DIR=/tmp/p cargo test -p streamdeck-daw preview -- --ignored   # panel/key SVGs
```
