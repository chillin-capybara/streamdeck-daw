# Design: Stream Deck+ HUI controller for Pro Tools

Status: draft for review · 2026-12-22 · target hardware: **Stream Deck+** (4 dials with push, touch strip, 8 keys)

## 1. Core idea

The plugin pretends to be **one Mackie HUI** (8 channel strips plus the DSP-edit section). Pro Tools drives it: names, fader positions, pan/send rings and plug-in parameter text all come back from Pro Tools. The Stream Deck therefore always shows the real state.

- **Focused track** = HUI strip 1. Changing tracks presses HUI *Channel ◀/▶*, which slides the bank by one track. Pro Tools scrolls the Mix and Edit windows to follow.
- **One "mode"** for the whole device. The 4 dials and the lower 4 keys change meaning with the mode. No Stream Deck profile switching is needed.
- You place one generic **"HUI Dial"** action on each of the 4 dial slots. The plugin knows which slot each one is in. Mode and context keys are separate key actions.

## 2. Global key layout (8 keys)

```
┌──────────┬──────────┬──────────┬──────────┐
│  SINGLE  │  SENDS   │ PLUG-IN  │  MULTI   │   row 1: mode keys (active one lit, mode colour)
├──────────┼──────────┼──────────┼──────────┤
│  ctx 1   │  ctx 2   │  ctx 3   │  ctx 4   │   row 2: context keys (change per mode, see below)
└──────────┴──────────┴──────────┴──────────┘
 ╭────────╮ ╭────────╮ ╭────────╮ ╭────────╮
 │ dial 1 │ │ dial 2 │ │ dial 3 │ │ dial 4 │      touch strip: one 200×100 panel per dial
 ╰────────╯ ╰────────╯ ╰────────╯ ╰────────╯
```

Mode colours: Single = blue, Sends = orange, Plug-in = purple, Multi = green. Every touch-strip panel uses the colour of the current mode, so the mode is visible at a glance.

**Touch strip panel (per dial):**
```
┌────────────────────────┐
│ Vocal 1        VOL     │  track name (from Pro Tools) · control label
│        -6.2 dB         │  value
│ ▓▓▓▓▓▓▓▓▓▓▓▓░░░░░░░    │  bar (fader/send) or ●-on-line (pan)
└────────────────────────┘
```
When Pro Tools isn't connected, every panel shows **"Pro Tools offline"**.

**Common dial gestures (all modes):**
| Gesture | Action |
|---|---|
| Rotate | Adjust, with acceleration when turning fast |
| Press + rotate | **Fine** adjust (holds HUI ALT/FINE, which also makes Pro Tools report exact dB/pan values) |
| Press (tap) | Mode-specific, see below |
| Touch-strip tap on a panel | Mode-specific secondary action |

## 3. Modes

### 3.1 Single channel (blue): one track, strip 1

| Dial | Rotate | Press |
|---|---|---|
| 1 **Volume** | Fader strip 1 (touch, move, auto-release about 400 ms after the last tick) | Reset to 0 dB (DEFAULT + SELECT) |
| 2 **Pan L** | Ensures the PAN assignment is on the left side, then turns v-pot 1 | Centre (DEFAULT + V-SEL) |
| 3 **Pan R** | Switches to "PanR" (second PAN press) if needed, then turns v-pot 1. On mono tracks this shows "mono", greyed out | Centre |
| 4 **Track** *(proposal for "Something")* | Previous/next track (Channel ◀/▶, about 1 track per detent, rate-limited) | Select the track in Pro Tools (SELECT strip 1) |

Context keys: **Mute · Solo · Rec · Plug-ins ▸** (the last jumps to Plug-in mode on this track).

Other candidates for dial 4, if you'd rather: Send A level, jog/scrub wheel, or input-trim-style quick access to one plug-in parameter.

### 3.2 Sends (orange): one track, sends A–D

| Dial | Rotate | Press |
|---|---|---|
| 1‥4 **Send A, B, C, D** | If the active assignment isn't this send, presses SEND x, then turns v-pot 1 | Mute that send (master MUTE + V-SEL) |

- The panel shows the send destination (e.g. "Verb") and level bar. An empty send shows "—".
- The plugin switches the HUI send assignment automatically on the first tick of a different dial. Rings for the other sends are cached from the last time each was active.
- Context keys: **◀ Track · Track ▶ · A–D / B–E toggle · Pre/Post** (Pre/Post toggles the send last touched).
- **Option (sub-mode):** "one send across 4 tracks". Dials = Send x on strips 1‥4, and a key cycles A→E. Say if you want this too.

### 3.3 Plug-in (purple): DSP-edit section, 1:1 with the 4 HUI parameter knobs

Entering: presses INSERT on strip 1 (the focused track). Two sub-states:

**a) Insert select:** the panels show insert names (e.g. "EQ3 7B", "Pro-C 2"), 4 per page.
| Control | Action |
|---|---|
| Dial n press | Select insert n, go to parameters |
| Dial 4 rotate | Page inserts 1‥4 / 5‥8 / 9‥10 (SCROLL pot) |

**b) Parameters:** panels show **parameter name + value** (parsed from the 40×2 display, one 10-character column per dial) and the ring position.
| Control | Action |
|---|---|
| Dial n rotate | Parameter n (DSP v-pot CC 0x48+n). Press + rotate = fine |
| Dial n press | SELECT n: toggles a switched parameter (e.g. band in/out) |

Context keys: **◀ Page · Page ▶ · Inserts ⇄ Params · Bypass**.
Long-press **Bypass** = Compare. Long-press **Inserts ⇄ Params** = open/close the plug-in window.

### 3.4 Multi channel (green): 4 faders

| Dial | Rotate | Press | Touch tap |
|---|---|---|---|
| 1‥4 | Fader of strips 1‥4 (or 5‥8) | Mute | Select track |

Panels: name, dB, bar. Red tint when muted, yellow when soloed.
Context keys: **◀ Bank · Bank ▶ · 1–4 ⇄ 5–8 · Solo-mode** (while held, dial presses toggle solo instead of mute).
Bank = 4 tracks: steps through halves of the HUI's 8-strip bank, then banks by 8.

### 3.5 Optional: the 15-key MK.2

Not required. A small set of fixed key actions (Play, Stop, Record, Loop, RTZ, Undo, Save, Mix/Edit window, automation modes) can sit on the MK.2 or on a second page of the Stream Deck+. All of them are plain HUI switches, so adding them costs little. Their scope is up to you.

## 4. Software design (Rust)

```
 streamdeck-hui (one binary)
 ├─ sd/        WebSocket client, JSON events in/out, action registry (which dial slot = which index)
 ├─ hui/       pure codec: encode switches/faders/v-pots; decode LEDs, rings, faders, SysEx displays
 ├─ surface/   mirror of the HUI surface state (8 strips, rings, LEDs, SELECT-ASSIGN text, 40×2 text, online)
 ├─ modes/     Single / Sends / Plugin / Multi: map dial/key events → HUI commands, surface → feedback
 ├─ render/    touch-strip layouts and feedback payloads, key images (SVG data URIs)
 └─ midi/      midir virtual ports "SD HUI", ping reply, MIDI-in parser thread
```

- **Threads and channels, no async:** WebSocket reader, MIDI-in callback and a 20 ms timer (touch-release timeouts, display throttling) all feed one channel into a single core loop that owns the state. No locks.
- Crates: `midir`, `tungstenite`, `serde` / `serde_json`, `crossbeam-channel`, `log`. Nothing exotic.
- Packaging: `com.majorturtle.prohui.sdPlugin/` with `manifest.json` (actions: HUI Dial [Encoder], Mode Key, Context Key; `CodePathMac` = binary), a minimal Property Inspector (global settings: port name, step size and acceleration, dial-4 role), and images. Dev install = symlink into the Plugins folder, then restart Stream Deck.
- **Testing:**
  1. Unit tests for the HUI codec (byte-exact against the spec tables) and each mode's dial→bytes mapping.
  2. `hui-sim`: a small CLI acting as Pro Tools. It pings, sends fake names, faders and displays, and logs what the plugin sends. This lets us check the plugin without Pro Tools.
  3. Live test with you in Pro Tools. A verbose MIDI log is written to `~/Library/Logs/` so your feedback can be matched to bytes.

## 5. Risks and things to verify live

| Risk | Plan |
|---|---|
| Automatic send-assignment switching (Sends mode) may flicker or lag | Measure live. Fallback: Flip mode, or "one send across 4 tracks" |
| Pan R state on mono tracks / exact pan-side detection | Use the SELECT-ASSIGN "Pan"/"PanR" text plus the ring state. Verify live |
| Fader dB readout | Read exact dB via ALT/FINE when available, otherwise a calibrated taper curve (calibrated with you) |
| Plugin restart recreates the virtual ports, and Pro Tools may need the port re-selected | Test. If needed, keep the ports alive across restarts or document the re-select step |
| HUI is a "legacy" protocol in Pro Tools | It's still shipped in 2026.11. Nothing to do |

## 6. Decisions I need from you

1. **Language:** Rust (recommended), TypeScript, or Swift?
2. **Dial 4 in Single mode:** Track scroll (proposed), Send A, jog/scrub, or something else?
3. **Sends mode:** "Sends A–D of one track" (proposed), "one send across 4 tracks", or both?
4. **Extra keys/MK.2 transport actions:** in scope for v1 or later?
5. OK to run `rustup update` (Rust 1.82 → current)?
