# Implementation checklist

Legend: ☐ todo · ◐ in progress · ☑ done

## Foundation
- ☑ Cargo workspace layout and architecture doc
- ☑ `midi-wire`: MIDI message model and streaming parser (running status, SysEx, realtime), with tests
- ☑ `daw-core`: protocol-agnostic model (`MixerModel`), `Intent`s and the `DawDriver` trait (Mackie Control can plug in here later)

## HUI protocol (`daw-hui`)
- ☑ Zone/port switch table and encoders (switches, fader + touch, v-pot deltas, ping reply), with tests
- ☑ Host decoder (LEDs, faders, rings, scribble strip, SELECT-ASSIGN, 40×2 display, character sets), with tests
- ☑ `HuiDriver`: intents → HUI byte sequences (pan L/R toggling, automatic send switching, defaults, fine, plug-in flow, touch auto-release), with tests
- ☑ Approximate Pro Tools fader taper (dB readout), with tests

## Controller logic (`deck-controller`)
- ☑ Modes: Single / Sends / Plug-in / Multi, mapping dial, key and touch input → intents, with tests
- ☑ Gestures: press+rotate = fine, tap vs. rotate, long-press keys, acceleration, with tests
- ☑ View models for 4 dials and 8 keys (labels, values, bars, colours), with tests

## Stream Deck (`streamdeck-sdk`)
- ☑ Launch-argument parsing and registration
- ☑ Inbound event parsing (willAppear, dial, touch, key), with tests
- ☑ Outbound messages (setFeedback, setImage, …) and WebSocket connection thread

## App and packaging
- ☑ `midi-io`: CoreMIDI virtual ports "Stream Deck HUI"
- ☑ Fix from live test: stable CoreMIDI unique IDs, so Pro Tools recognises the ports after restarts
- ☑ `streamdeck-daw` binary: event loop wiring, rendering (touch-strip layout, SVG keys), file log
- ☑ Plugin bundle: manifest, dial layout, icons
- ☑ `hui-sim`: fake Pro Tools host for testing without Pro Tools
- ☑ Dev install script, then install into Stream Deck and confirm the plugin starts
- ☑ Pro Tools setup guide

## Live testing with you (Pro Tools)
- ◐ Connection / ping: verified with `hui-sim` over CoreMIDI; waiting on a Pro Tools test
- ☐ Single mode: volume, Pan L/R, track scroll
- ☐ Sends mode: A–D switching, mute, pre/post
- ☐ Plug-in mode: insert select, parameters, paging, bypass
- ☐ Multi mode: 4 faders, banking, mute/solo/select
- ☐ Calibrate fader dB taper and dial step sizes
