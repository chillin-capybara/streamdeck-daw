#!/usr/bin/env bash
# Build the plugin, link it into Stream Deck's plugin folder and restart Stream Deck.
#   scripts/install-dev.sh               build (release), link, restart Stream Deck
#   scripts/install-dev.sh --no-restart  build and link only
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ID="com.majorturtle.streamdeck-daw"
SRC="$ROOT/plugin/$ID.sdPlugin"
PLUGINS="$HOME/Library/Application Support/com.elgato.StreamDeck/Plugins"
DEST="$PLUGINS/$ID.sdPlugin"

cargo build --release -p streamdeck-daw --manifest-path "$ROOT/Cargo.toml"
mkdir -p "$SRC/bin"
cp "$ROOT/target/release/streamdeck-daw" "$SRC/bin/streamdeck-daw"

if [ -L "$DEST" ]; then
  echo "already linked: $DEST"
elif [ -e "$DEST" ]; then
  echo "error: $DEST exists and is not a symlink; remove it first" >&2
  exit 1
else
  ln -s "$SRC" "$DEST"
  echo "linked $DEST -> $SRC"
fi

if [ "${1:-}" != "--no-restart" ]; then
  echo "restarting Stream Deck…"
  osascript -e 'quit app "Elgato Stream Deck"' >/dev/null 2>&1 || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do pgrep -x "Stream Deck" >/dev/null || break; sleep 0.5; done
  open -a "Elgato Stream Deck"
fi
echo "done. Plugin log: ~/Library/Logs/streamdeck-daw/plugin.log"
