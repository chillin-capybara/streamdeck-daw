# streamdeck-daw

Native (Rust) Stream Deck plugin that turns a **Stream Deck+** into a Pro Tools controller over **HUI**. No extra software or plugins: the plugin creates its own CoreMIDI ports.

Modes: **Single** (volume, pan L/R, track scroll) · **Sends** (A–D of one track) · **Plug-in** (4 parameters, paging, bypass) · **Multi** (4 faders).

- Setup and test guide: [docs/setup.md](docs/setup.md)
- Architecture (and how to add Mackie Control later): [docs/architecture.md](docs/architecture.md)
- Design / research: [docs/design.md](docs/design.md), [docs/research.md](docs/research.md)
- Progress: [docs/checklist.md](docs/checklist.md)

```
cargo test --workspace
scripts/install-dev.sh
```
