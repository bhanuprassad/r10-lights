#!/bin/sh
set -eu
base="${HOME:?HOME must be set}/.local"
rm -f -- "$base/bin/r10-lights" \
    "$base/share/applications/r10-lights.desktop" \
    "$base/share/icons/hicolor/scalable/apps/r10-lights.svg"
