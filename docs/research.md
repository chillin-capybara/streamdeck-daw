# Research: Stream Deck+ ↔ Pro Tools over HUI

Status: draft for review · 2026-12-22

## 1. What's on this machine

| Item | Found |
|---|---|
| Stream Deck app | 8.0.0, bundled Node runtime 24.22.1 |
| Devices (from profiles) | **Stream Deck+** (`20GBD9901`: 8 keys, 4 dials, touch strip) and Stream Deck MK.2 (`20GBA9901`: 15 keys) |
| Pro Tools | 2026.11 |
| Rust | 1.82.0 (Oct 2024). Needs `rustup update`: current crates expect a newer compiler |
| Node / npm | not installed (Stream Deck ships its own Node, but there's none for building) |
| Swift | 6.2 |
| Platform | macOS, arm64 |

## 2. How the pieces connect

```
 Stream Deck+ ──USB── Stream Deck app ──WebSocket (JSON)── our plugin process
                                                              │
                                              CoreMIDI virtual ports created by the plugin
                                              ("SD HUI" in / out — no IAC, no loopMIDI)
                                                              │
                                     Pro Tools: Setup ▸ Peripherals ▸ MIDI Controllers
                                                Type = HUI, Receive From / Send To = "SD HUI"
```

- **Nothing extra to buy or install.** The plugin creates the virtual MIDI ports with CoreMIDI, so Pro Tools sees them as a MIDI device.
- Pro Tools still includes HUI as a legacy protocol: Avid stopped developing it after 8.0.5 but kept it. It allows up to 4 HUI devices. **Note:** Pro Tools sends no track metering over HUI while EUCON is enabled. Metering isn't part of the plan, so this doesn't matter yet.
- On Windows, virtual MIDI ports need extra software (loopMIDI or Windows MIDI Services loopback). This plan is **macOS first**.

## 3. Stream Deck SDK

- A plugin is a folder `com.<you>.<name>.sdPlugin` holding a `manifest.json`, the executable and the Property Inspector (settings UI, HTML) files. It installs into `~/Library/Application Support/com.elgato.StreamDeck/Plugins/`.
- The Stream Deck app starts the plugin's `CodePath` executable and passes `-port -pluginUUID -registerEvent -info`. The plugin connects to `ws://127.0.0.1:<port>` and exchanges JSON events.
- **The official SDK (`@elgato/streamdeck`) is Node/TypeScript only.** It needs Node 24 or newer and Stream Deck 7.1 or newer.
- **Native executables are still supported.** `CodePath` / `CodePathMac` can point to any binary. Elgato labels native plugins "advanced / not recommended", meaning you give up the official SDK and its tooling. The protocol itself works the same.
- Events we need for the Stream Deck+: `dialRotate` (with `ticks` and a `pressed` flag), `dialDown` / `dialUp`, `touchTap` (with a `hold` flag), `keyDown` / `keyUp`, `willAppear` / `willDisappear` (gives each action's position, i.e. which dial it is). Outgoing: `setFeedback` and `setFeedbackLayout` (touch strip, one 200×100 px segment per dial, custom layouts allowed), `setImage` / `setTitle` / `setState` (keys).
- The Property Inspector is always HTML/JS, whatever language the plugin is written in.

## 4. Language options

| | **Rust (native binary)** | TypeScript (official Node SDK) | Swift (native) |
|---|---|---|---|
| Stream Deck API | Write the WebSocket JSON protocol ourselves (about 300 lines with `tungstenite` and `serde`). Community crate `openaction` exists, but it targets OpenDeck | Official, typed, hot reload with the Elgato CLI | Write the protocol ourselves |
| MIDI and virtual ports | `midir` 0.11 (CoreMIDI, virtual in/out on macOS) | Needs a native addon (`@julusian/midi`, RtMidi) loaded into Stream Deck's bundled Node | CoreMIDI directly |
| Runtime | One self-contained binary, no runtime | Bundled Node 24 plus a compiled addon (ABI and packaging risk) | One binary |
| Timing | Deterministic, no garbage-collection pauses | Fine for this load | Deterministic |
| Testing | `cargo test` for the HUI codec and mode logic, plus a small host simulator | jest/vitest | XCTest |
| Downsides | No official SDK. Elgato's "not recommended" label (only matters for Marketplace) | Native addon packaging. Node not installed here | macOS only, smaller ecosystem |

**Recommendation: Rust.** The hard part of this project is the HUI and MIDI work, not the Stream Deck API. Rust handles MIDI well (`midir`) and ships as one binary with no native-addon trouble. The Stream Deck protocol surface we need is small. Python and C# also work, but they need a bundled runtime, so they're not worth it here.

## 5. HUI protocol, byte level

Sources: reverse-engineered spec by "theageman" (SSEI, 2010) and Avid's *MIDI Control Surfaces Guide*, chapter 3 (Mackie HUI). All values are hex, MIDI channel 1.

### Keep-alive
- Pro Tools sends `90 00 00` about once a second. **We must reply `90 00 7F`**, otherwise Pro Tools marks the surface offline. Faders only work while online.

### Switches (buttons and LEDs), zone/port addressing
| | We send to Pro Tools | Pro Tools sends to us (LEDs) |
|---|---|---|
| Zone select | `B0 0F zz` | `B0 0C zz` |
| Port on / off | `B0 2F 4p` / `B0 2F 0p` | `B0 2C 4p` / `B0 2C 0p` |

A button press is zone + port-on, and the release is zone + port-off.

| Zone | Ports 0‥7 |
|---|---|
| 00‥07 | channel strip 1‥8: **fader touch**, select, mute, solo, auto, **v-sel**, **insert**, rec/rdy |
| 08 | ctrl/clutch, shift/add, edit mode, undo, **alt/fine**, option/all, edit tool, save |
| 09 | window: mix, edit, transport, mem-loc, status, **alt (opens plug-in window)** |
| 0A | **chan ◀, bank ◀, chan ▶, bank ▶** |
| 0B | assign 1: output, input, **pan, send E, send D, send C, send B, send A** |
| 0C | assign 2: assign, **default**, suspend, **shift (= Flip)**, **mute (send-mute mode)**, bypass, rec/rdy all |
| 0D | cursor: down, left, mode, right, up, scrub, shuttle |
| 0E | transport: talkback, rewind, ffwd, stop, play, record |
| 0F / 10 | rtz, end, online, loop, quick punch / audition, pre, in, out, post |
| 17 / 18 | auto enable (plug-in, pan, fader, send mute, send, mute) / auto mode (trim, latch, read, off, write, touch) |
| 19 / 1A / 1B | status/group / edit (paste, cut, capture, delete, copy, separate) / F1‥F8 |
| 1C | **DSP edit: ins/param, assign, select 1‥4, bypass, compare** |

### Faders (14-bit; the original hardware resolution was about 10 bits)
- Move: `B0 0z hi` + `B0 2z lo`, z = strip 0‥7. Value = `(hi<<7)|lo`, range 0‥3FFF. The same format works in both directions, so Pro Tools tells us where each fader is.
- **Touch first, move, then release.** Touch: `B0 0F 0z  B0 2F 40`. Release: `B0 0F 0z  B0 2F 00`. Without touch, automation and group logic misbehave.

### V-pots / encoders (relative)
- `B0 4p vv`: p = 0‥7 for the channel v-pots, **8‥B for the 4 DSP/plug-in parameter knobs**, C for the SCROLL pot (pages through inserts and parameters).
- Delta: `vv > 40` means +(vv−40) clockwise. `vv < 40` means −vv. So +1 = `41`, −1 = `01`.
- Jog wheel: `B0 0D vv`, same encoding.
- LED rings from Pro Tools: `B0 1y vv`, y = 0‥7 strips, 8‥B params. Values 0‥B are a single dot (pan), 1x is centre-out, 2x is a fill (send level), 3x is a spread. +40 lights the dot under the knob.

### Displays sent by Pro Tools (SysEx header `F0 00 00 66 05 00`)
- 4-character scribble strip: `… 10 yy c1 c2 c3 c4 F7`. yy = 0‥7 strip, **8 = SELECT-ASSIGN display** (shows "Pan", "PanR", "SndA", …).
- 40×2 main display: `… 12 zz <10 chars> [zz <10 chars> …] F7`. Zones 0‥3 are line 1 and 4‥7 are line 2, 10 characters each, so the display splits into **4 columns, one per DSP knob**.
- Timecode: `… 11 d0..d7 F7`. Meters: `A0 0y sv`.
- Character sets are mostly ASCII, with a few special glyphs below 0x20.

## 6. How Pro Tools behaves over HUI (relevant to the design)

| Topic | Behaviour (Avid guide) | Impact |
|---|---|---|
| Stereo pan | Press **PAN** once: v-pot = left pan, SELECT-ASSIGN shows "Pan". Press PAN **again**: right pan, display "PanR", PAN LED flashes | Pan L and Pan R dials are possible. We detect the current side from the "Pan"/"PanR" text |
| Sends | SEND A‥E picks which send *all* 8 v-pots control. V-SEL toggles pre/post. With master MUTE lit, V-SEL toggles send mute | V-pot n always controls strip n's send. To put sends A‥D of one track on 4 dials, we switch the assignment automatically when a dial is turned |
| Flip (SHIFT) | The faders control the selected send level, the v-pots control send pan, MUTE becomes send mute | Alternative way to drive sends |
| Default | DEFAULT + SELECT: fader to 0 dB. DEFAULT + V-SEL: pan centre or send default. DEFAULT + COMPARE: plug-in default | Pressing a dial can reset its control |
| Fine | Holding ALT/FINE while turning gives fine steps. Also shows the numeric pan, or the fader level in dB, on the scribble strip | We can read exact dB and pan values back from Pro Tools |
| Plug-ins | Strip INSERT puts its inserts on the 40×2 display. SELECT n picks an insert (SCROLL pages to inserts 5+), then Parameter mode. **4 DSP knobs = 4 parameters**, SCROLL changes the parameter page, SELECT n toggles switched parameters. Window-ALT opens the plug-in window. **Only the first 8 channels of a bank** can be targeted, but editing focus stays on the track after banking | Maps 1:1 onto 4 dials |
| Channel / bank | Channel ◀▶ shifts by 1, Bank ◀▶ by 8. Pro Tools scrolls its windows to follow the bank (a preference). The bank does *not* follow on-screen track selection | "Focused track" = HUI strip 1. Changing tracks = Channel ◀▶ |
| Faders | HUI has no velocity, the touch protocol is required, and the first fader touched in a mix group becomes group master | Touch on the first tick, release about 400 ms after the last one |

## Sources
- [Elgato SDK: plugin architecture](https://docs.elgato.com/sdk/plugins/architecture) · [SDK overview](https://docs.elgato.com/sdk/) · [manifest schema](https://schemas.elgato.com/streamdeck/plugins/manifest.json) · [@elgato/streamdeck](https://www.github.com/elgatosf/streamdeck)
- [Mackie HUI MIDI protocol, reverse-engineered (PDF, Bome forum)](https://forum.bome.com/uploads/short-url/aX7AWqj6FpgMiEMQi0kACDDTSSi.pdf)
- [Pro Tools MIDI Control Surfaces Guide, chapter 3: Mackie HUI (PDF)](https://eumlab.cn/payload/protools.pdf)
- [Human User Interface Protocol (Wikipedia)](https://en.wikipedia.org/wiki/Human_User_Interface_Protocol)
- [Icon Pro Audio: panning stereo tracks over HUI](https://support.iconproaudio.com/hc/en-us/articles/7112452909581) · [Neyrinck V-Control: HUI/Pro Tools feature notes](https://docs.neyrinck.com/v-control-pro/feature-chart/procontrol-protools/)
- [midir crate](https://crates.io/crates/midir) · [@julusian/midi](https://npmjs.com/package/@julusian/midi)
