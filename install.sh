#!/bin/sh
# Install pruf from GitHub Releases.
#
#   curl -fsSL https://github.com/claudeskillspro/pruf/releases/latest/download/install.sh | sh
#
# Environment:
#   PRUF_VERSION      version to install, e.g. 0.1.0 (default: latest)
#   PRUF_INSTALL_DIR  where to put the binary (default: ~/.local/bin)

set -eu

REPO="claudeskillspro/pruf"
INSTALL_DIR="${PRUF_INSTALL_DIR:-$HOME/.local/bin}"

say() { printf 'pruf: %s\n' "$1"; }
die() { printf 'pruf: error: %s\n' "$1" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "needs '$1'"; }

need uname
need tar
if command -v curl >/dev/null 2>&1; then
  fetch() { curl -fsSL "$1" -o "$2"; }
elif command -v wget >/dev/null 2>&1; then
  fetch() { wget -qO "$2" "$1"; }
else
  die "needs curl or wget"
fi

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=darwin ;;
  *) die "unsupported OS $(uname -s). On Windows use: npx @claudeskillspro/pruf (or cargo install pruf)" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=arm64 ;;
  *) die "unsupported CPU $(uname -m). Try: cargo install pruf" ;;
esac

asset="pruf-${os}-${arch}.tar.gz"
if [ -n "${PRUF_DOWNLOAD_BASE:-}" ]; then
  base="$PRUF_DOWNLOAD_BASE" # mirrors / testing
elif [ -n "${PRUF_VERSION:-}" ]; then
  base="https://github.com/${REPO}/releases/download/v${PRUF_VERSION#v}"
else
  base="https://github.com/${REPO}/releases/latest/download"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM

say "downloading ${asset}"
fetch "${base}/${asset}" "${tmp}/${asset}" || die "download failed: ${base}/${asset}"
fetch "${base}/${asset}.sha256" "${tmp}/${asset}.sha256" || die "checksum download failed"

expected="$(cut -d ' ' -f 1 < "${tmp}/${asset}.sha256")"
if command -v sha256sum >/dev/null 2>&1; then
  actual="$(sha256sum "${tmp}/${asset}" | cut -d ' ' -f 1)"
elif command -v shasum >/dev/null 2>&1; then
  actual="$(shasum -a 256 "${tmp}/${asset}" | cut -d ' ' -f 1)"
else
  die "needs sha256sum or shasum to verify the download"
fi
[ "$expected" = "$actual" ] || die "checksum mismatch for ${asset}"

tar -xzf "${tmp}/${asset}" -C "$tmp"
mkdir -p "$INSTALL_DIR"
install -m 755 "${tmp}/pruf" "${INSTALL_DIR}/pruf" 2>/dev/null || {
  cp "${tmp}/pruf" "${INSTALL_DIR}/pruf"
  chmod 755 "${INSTALL_DIR}/pruf"
}

say "installed $("${INSTALL_DIR}/pruf" --version) to ${INSTALL_DIR}/pruf"
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *) say "add ${INSTALL_DIR} to your PATH, e.g.: export PATH=\"${INSTALL_DIR}:\$PATH\"" ;;
esac
say "run 'pruf' in a project to check its skills"
