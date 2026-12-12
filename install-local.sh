#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --locked
base="$HOME/.local"
# Quote the shell path. Desktop entries treat quotes in Icon= as literal characters.
Icon="$base/share/icons/hicolor/scalable/apps/r10-lights.svg"
install -Dm755 target/release/r10-lights "$base/bin/r10-lights"
install -Dm644 r10-lights.svg "$Icon"
mkdir -p "$base/share/applications"
cat > "$base/share/applications/r10-lights.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=R10 Lights
Comment=Control Alienware Aurora case lighting
Exec="$base/bin/r10-lights" gui
Icon=$Icon
Terminal=false
Categories=Utility;
Keywords=Alienware;AlienFX;LED;RGB;Aurora;
DESKTOP
