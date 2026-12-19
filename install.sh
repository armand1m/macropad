#!/bin/sh
# Install push4 and p4-lsp from a GitHub release on macOS or Linux.
#
#   curl -fsSL https://github.com/armand1m/macropad/releases/latest/download/install.sh | sh
#   curl -fsSL https://github.com/armand1m/macropad/releases/latest/download/install.sh | sh -s -- --version v0.1.0
#
# The archive is checked against the release's SHA256SUMS before anything is
# installed. Nothing needs sudo; the default destination is ~/.local/bin.
set -eu

RELEASES_URL="${PUSH4_RELEASES_URL:-https://github.com/armand1m/macropad/releases}"
VERSION="${PUSH4_VERSION:-latest}"
INSTALL_DIR="${PUSH4_INSTALL_DIR:-$HOME/.local/bin}"

say() {
    printf '%s\n' "$*"
}

die() {
    printf 'install.sh: %s\n' "$*" >&2
    exit 1
}

usage() {
    cat <<'EOF'
Install push4 and p4-lsp from a Push-4 release.

Usage: install.sh [options]

Options:
  --version VERSION     Release to install (default: latest; accepts 0.1.0 or v0.1.0)
  --install-dir DIR     Where to put push4 and p4-lsp (default: ~/.local/bin)
  -h, --help            Show this help

Environment:
  PUSH4_VERSION         Same as --version
  PUSH4_INSTALL_DIR     Same as --install-dir
  PUSH4_RELEASES_URL    Base URL for releases (for mirrors or local testing)

Supported: macOS (arm64, x86_64) and Linux (x86_64, arm64, glibc).
On Windows use install.ps1. No sudo is needed.
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --version)
            [ "$#" -ge 2 ] || die "--version needs a value"
            VERSION="$2"
            shift 2
            ;;
        --version=*)
            VERSION="${1#*=}"
            shift
            ;;
        --install-dir)
            [ "$#" -ge 2 ] || die "--install-dir needs a value"
            INSTALL_DIR="$2"
            shift 2
            ;;
        --install-dir=*)
            INSTALL_DIR="${1#*=}"
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "unknown option '$1' (try --help)"
            ;;
    esac
done

[ -n "$INSTALL_DIR" ] || die "the install directory is empty"

RELEASES_URL="${RELEASES_URL%/}"
case "$VERSION" in
    latest)
        BASE_URL="$RELEASES_URL/latest/download"
        ;;
    v*)
        BASE_URL="$RELEASES_URL/download/$VERSION"
        ;;
    [0-9]*)
        BASE_URL="$RELEASES_URL/download/v$VERSION"
        ;;
    *)
        die "invalid version '$VERSION' (expected latest, 0.1.0 or v0.1.0)"
        ;;
esac

os="$(uname -s 2>/dev/null || true)"
arch="$(uname -m 2>/dev/null || true)"
case "$os" in
    Darwin)
        case "$arch" in
            arm64) target="aarch64-apple-darwin" ;;
            x86_64) target="x86_64-apple-darwin" ;;
            *) die "macOS architecture '$arch' has no prebuilt release. Build from source: see https://armand1m.github.io/macropad/#install" ;;
        esac
        ;;
    Linux)
        case "$arch" in
            x86_64|amd64) target="x86_64-unknown-linux-gnu" ;;
            aarch64|arm64) target="aarch64-unknown-linux-gnu" ;;
            *) die "Linux architecture '$arch' has no prebuilt release. Build from source: see https://armand1m.github.io/macropad/#install" ;;
        esac
        ;;
    MINGW*|MSYS*|CYGWIN*|Windows_NT)
        die "this installer is for macOS and Linux. On Windows run install.ps1 from the release."
        ;;
    *)
        die "unsupported operating system '$os'. Build from source: see https://armand1m.github.io/macropad/#install"
        ;;
esac

asset="push4-$target.tar.gz"

if command -v curl >/dev/null 2>&1; then
    download() {
        curl -fLsS --retry 3 --connect-timeout 20 -o "$2" "$1"
    }
elif command -v wget >/dev/null 2>&1; then
    download() {
        wget -q -O "$2" "$1"
    }
else
    die "curl or wget is required to download the release"
fi

tmp="$(mktemp -d "${TMPDIR:-/tmp}/push4-install.XXXXXX")" || die "could not create a temporary directory"
stage=""
cleanup() {
    rm -rf "$tmp"
    if [ -n "$stage" ]; then
        rm -rf "$stage"
    fi
}
trap cleanup EXIT HUP INT TERM

say "Downloading $asset from $BASE_URL"
download "$BASE_URL/$asset" "$tmp/$asset" || die "download failed. Check your connection and that version '$VERSION' exists."
download "$BASE_URL/SHA256SUMS" "$tmp/SHA256SUMS" || die "could not download SHA256SUMS; refusing to install unverified files."

expected="$(awk -v file="$asset" '$2 == file { print $1; exit }' "$tmp/SHA256SUMS")"
[ -n "$expected" ] || die "SHA256SUMS has no entry for $asset"

if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$tmp/$asset" | awk '{ print $1 }')"
elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$tmp/$asset" | awk '{ print $1 }')"
elif command -v openssl >/dev/null 2>&1; then
    actual="$(openssl dgst -sha256 "$tmp/$asset" | awk '{ print $NF }')"
else
    die "no SHA-256 tool found (need sha256sum, shasum or openssl); refusing to install unverified files."
fi

expected="$(printf '%s' "$expected" | tr '[:upper:]' '[:lower:]')"
actual="$(printf '%s' "$actual" | tr '[:upper:]' '[:lower:]')"
[ "$actual" = "$expected" ] || die "checksum mismatch for $asset (expected $expected, got $actual). Nothing was installed."

mkdir -p "$tmp/unpack"
tar -xzf "$tmp/$asset" -C "$tmp/unpack" || die "could not unpack $asset"
[ -f "$tmp/unpack/push4" ] || die "$asset does not contain push4"
[ -f "$tmp/unpack/p4-lsp" ] || die "$asset does not contain p4-lsp"

umask 022
mkdir -p "$INSTALL_DIR" 2>/dev/null || die "cannot create install directory '$INSTALL_DIR'. Choose one with --install-dir."
[ -w "$INSTALL_DIR" ] || die "install directory '$INSTALL_DIR' is not writable. Choose one with --install-dir."
stage="$(mktemp -d "$INSTALL_DIR/.push4-install.XXXXXX")" || die "could not create a staging directory in '$INSTALL_DIR'"
cp "$tmp/unpack/push4" "$stage/push4"
cp "$tmp/unpack/p4-lsp" "$stage/p4-lsp"
chmod 0755 "$stage/push4" "$stage/p4-lsp"
mv -f "$stage/push4" "$INSTALL_DIR/push4"
mv -f "$stage/p4-lsp" "$INSTALL_DIR/p4-lsp"
rmdir "$stage" 2>/dev/null || true
stage=""

say "Installed push4 and p4-lsp to $INSTALL_DIR"
"$INSTALL_DIR/push4" --version || true
"$INSTALL_DIR/p4-lsp" --version || true

case ":${PATH:-}:" in
    *":$INSTALL_DIR:"*)
        ;;
    *)
        say ""
        say "Note: $INSTALL_DIR is not on your PATH yet. Add it to your shell profile:"
        say "  export PATH=\"$INSTALL_DIR:\$PATH\""
        say "Then open a new terminal (and restart your editor)."
        ;;
esac
