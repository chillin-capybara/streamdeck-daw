#!/usr/bin/env bash
# Render plugin/assets/*.svg to the PNG sizes Stream Deck expects (1x and @2x).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/plugin/assets"
OUT="$ROOT/plugin/com.majorturtle.streamdeck-daw.sdPlugin/imgs"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$OUT"
render() { # name size
  local name=$1 size=$2
  for scale in 1 2; do
    local px=$((size * scale)) suffix=""
    [ "$scale" = 2 ] && suffix="@2x"
    sed "s/SIZE/$px/g" "$SRC/$name.svg" > "$TMP/$name.svg"
    sips -s format png "$TMP/$name.svg" --out "$OUT/$name$suffix.png" >/dev/null
  done
}
render plugin 256
render category 28
render action-dial 20
render action-key 20
render dial 72
render key 72
echo "icons written to $OUT"
