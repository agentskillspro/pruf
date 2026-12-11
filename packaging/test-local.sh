#!/usr/bin/env bash
# Build and install pruf's Homebrew formula and AUR package in containers, from
# a locally built Linux binary. Run before changing packaging/render.py.
#
#   packaging/test-local.sh            (needs docker and cargo-zigbuild)
#
# Homebrew: brew style, brew audit --strict, brew install, brew test.
# AUR: makepkg --printsrcinfo must equal .SRCINFO; makepkg; pacman -U; pruf --version.
# Scoop and winget only run on Windows; packaging/validate.py checks their
# manifests against the official schemas, and CI builds the Windows zip.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
version="$(cargo metadata --no-deps --format-version 1 --manifest-path "$root/Cargo.toml" | python3 -c 'import json,sys;print([p for p in json.load(sys.stdin)["packages"] if p["name"]=="pruf"][0]["version"])')"

cargo zigbuild --release --locked --target x86_64-unknown-linux-musl -p pruf --manifest-path "$root/Cargo.toml"
mkdir -p "$work/artifacts" "$work/bin"
cp "$root/target/x86_64-unknown-linux-musl/release/pruf" "$work/bin/"
tar -czf "$work/artifacts/pruf-linux-x86_64.tar.gz" -C "$work/bin" pruf
# The other platforms only need to exist for the checksums.
for n in darwin-arm64 darwin-x86_64 linux-arm64; do echo "$n" | gzip > "$work/artifacts/pruf-$n.tar.gz"; done
python3 -c "import zipfile,sys; z=zipfile.ZipFile(sys.argv[1],'w'); z.writestr('pruf.exe','x'); z.close()" "$work/artifacts/pruf-windows-x86_64.zip"
cp "$root/LICENSE" "$work/artifacts/"
python3 "$root/packaging/render.py" "$work/artifacts" "$version" "$work/out" --base-url file:///artifacts

echo "== AUR"
docker run --rm -v "$work/artifacts:/artifacts:ro" -v "$work/out/aur:/aur:ro" archlinux:latest bash -c '
  set -e
  pacman -Sy --noconfirm --needed base-devel >/dev/null
  useradd -m b && cp -r /aur /home/b/pkg && chown -R b /home/b/pkg && cd /home/b/pkg
  su b -c "makepkg --printsrcinfo" | diff - .SRCINFO
  su b -c "makepkg -f --noconfirm" >/dev/null
  pacman -U --noconfirm pruf-bin-*.pkg.tar.zst >/dev/null
  pruf --version && test -f /usr/share/licenses/pruf-bin/LICENSE'

echo "== Homebrew"
docker run --rm -v "$work/artifacts:/artifacts:ro" -v "$work/out/homebrew:/hb:ro" \
  -e HOMEBREW_NO_AUTO_UPDATE=1 -e HOMEBREW_NO_ANALYTICS=1 -e HOMEBREW_NO_INSTALL_FROM_API=1 \
  homebrew/brew:latest bash -c '
  set -e
  brew tap-new --no-git agentskillspro/test >/dev/null
  cp /hb/Formula/pruf.rb "$(brew --repository agentskillspro/test)/Formula/"
  brew style agentskillspro/test/pruf
  brew audit --strict --formula agentskillspro/test/pruf
  brew install agentskillspro/test/pruf
  brew test agentskillspro/test/pruf
  pruf --version'
echo "Homebrew and AUR packages for pruf $version work."
