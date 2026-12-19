#!/usr/bin/env bash
# Install the pinned SDCC (compiler, assembler, makebin, s51 simulator) for Linux x86-64,
# for CI. Firmware sizes are only comparable when built by the same SDCC, and this is
# the version the firmware is developed with (`sdcc -v`: 4.6.0 #16555).
#
#   tools/install-sdcc.sh DEST      then add DEST/bin to PATH
set -euo pipefail
VERSION=4.6.0
SHA256=f6b929c62ed3082a26087885e0f1f9bf41878602ef1f57e40b11b4a01bf4f366
DEST=${1:?usage: install-sdcc.sh DEST}
if [ -x "$DEST/bin/sdcc" ]; then
  echo "SDCC already in $DEST"
  exit 0
fi
URL="https://sourceforge.net/projects/sdcc/files/sdcc-linux-amd64/$VERSION/sdcc-$VERSION-amd64-unknown-linux2.5.tar.bz2/download"
TMP=$(mktemp -d)
curl -fsSL --retry 5 --retry-delay 5 -o "$TMP/sdcc.tar.bz2" "$URL"
echo "$SHA256  $TMP/sdcc.tar.bz2" | sha256sum -c -
mkdir -p "$DEST"
tar xjf "$TMP/sdcc.tar.bz2" -C "$DEST" --strip-components=1
rm -rf "$TMP"
"$DEST/bin/sdcc" -v | head -1
