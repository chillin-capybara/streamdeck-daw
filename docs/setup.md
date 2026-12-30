# Setup and first test

## 1. Install the plugin (dev)

```
scripts/install-dev.sh
```
This builds the release binary, links `plugin/com.majorturtle.streamdeck-daw.sdPlugin` into Stream Deck's plugin folder and restarts Stream Deck. Re-run it after every code change.

## 2. Place the actions (Stream Deck+)

In the Stream Deck app, select the **Stream Deck +**. A new profile or page named "Pro Tools" is a good place for this. In the action list, category **DAW Control**:

- Drag **DAW Dial** onto **each of the 4 dials**.
- Drag **DAW Key** onto **all 8 keys**. The top row becomes the mode keys (SINGLE · SENDS · PLUG-IN · MULTI) and the bottom row the context keys.

The function comes from the position, so there is nothing to configure.

## 3. Pro Tools

1. **Setup ▸ MIDI ▸ Input Devices…**: make sure **Stream Deck HUI** is ticked. Otherwise it does not appear under "Receive From".
2. **Setup ▸ Peripherals ▸ MIDI Controllers**
3. Row #1: **Type** = `HUI`, **Receive From** = `Stream Deck HUI`, **Send To** = `Stream Deck HUI`, **# Ch's** = 8.
4. OK. The dials should switch from "offline" to track names within about a second.

Notes:
- The plugin creates the MIDI ports when Stream Deck starts it. If Pro Tools was already open when the plugin (re)started, re-select the ports above or restart Pro Tools.
- *Preferences ▸ Mixing ▸ Controllers* decides whether the Edit/Mix windows follow bank changes.

## 4. What to try and report

| Mode | Try | Expect |
|---|---|---|
| any | Open a session | Dials show track 1 name, keys light up |
| SINGLE | Turn dial 1 | Volume of the first track in the bank; panel shows dB |
| SINGLE | Hold dial 1 + turn | Fine steps. Pro Tools shows the exact dB, which then appears on the panel |
| SINGLE | Press dial 1 | Volume → 0 dB |
| SINGLE | Dial 2 / dial 3 on a stereo track | Left / right pan. Press = centre |
| SINGLE | Turn dial 4 | Next/previous track; the panels follow |
| SINGLE | Keys: MUTE · SOLO · REC · PLUG-INS | Toggle on the focused track |
| SENDS | Turn dials 1–4 | Send A–D level of the focused track; title = destination |
| SENDS | Press a dial / PRE/POST key | Send mute / pre-post |
| PLUG-IN | Press a dial in the insert view | Opens that insert's parameters |
| PLUG-IN | Turn dials, ◀ PAGE / PAGE ▶ | Parameters 1–4, paging |
| PLUG-IN | BYPASS (tap / hold), INSERTS⇄PARAMS (tap / hold = window) | |
| MULTI | Turn dials 1–4, press, tap the touch strip | 4 faders, mute, select |
| MULTI | ◀ BANK / BANK ▶ / 1–4⇄5–8, hold SOLO + press dial | Banking, solo |

When something is off, tell me what you did and what happened. The plugin log has every MIDI byte in both directions:
`~/Library/Logs/streamdeck-daw/plugin.log` (times in UTC).
