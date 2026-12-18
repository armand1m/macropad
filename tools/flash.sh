#!/bin/sh
# Flash a .bin to the CH552 bootloader, then reset into the new firmware.
# Retries the write while macOS waits for "Allow accessory to connect?".
# The reset step always "fails": the chip reboots before it can reply, so its error
# is ignored.
ERR="$(mktemp)"; BIN="$1"; TOOL="$(dirname "$0")/../.venv/bin/ch55xtool"
for i in $(seq 1 15); do
  if "$TOOL" -f "$BIN" 2>"$ERR"; then
    "$TOOL" -r >/dev/null 2>&1
    echo "Flashed $BIN"; exit 0
  fi
  tail -1 "$ERR" | sed 's/^/  attempt '"$i"': /'
  sleep 2
done
echo "Flashing failed."; exit 1
