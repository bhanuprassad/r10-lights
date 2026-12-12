#!/bin/sh
# Run from an x86-64 Linux host with Rust, Cargo and nFPM installed.
set -eu
cd "$(dirname "$0")/.."
test "$(uname -sm)" = "Linux x86_64"
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
export VERSION
if [ -n "${R10_LIB_DIR:-}" ]; then
    cargo rustc --release --locked --bin r10-lights -- -L "native=$R10_LIB_DIR"
else
    cargo build --release --locked
fi
bin=target/release/r10-lights
# The dependency declarations in nfpm.yaml promise glibc 2.35 compatibility.
required=$(readelf --version-info "$bin" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)
if [ "$(printf '%s\n' "$required" GLIBC_2.35 | sort -V | tail -1)" != GLIBC_2.35 ]; then
    echo "Build needs $required. Use a toolchain targeting glibc 2.35 or older." >&2
    exit 1
fi
out="target/packages/v$VERSION"
mkdir -p "$out"
package() {
    nfpm package --config packaging/nfpm.yaml --packager "$1" --target "$out/$2"
}
package deb "r10-lights_${VERSION}-1_amd64.deb"
package rpm "r10-lights-$VERSION-1.x86_64.rpm"
package archlinux "r10-lights-$VERSION-1-x86_64.pkg.tar.zst"
cd "$out"
sha256sum ./*.deb ./*.rpm ./*.pkg.tar.zst > SHA256SUMS
sha256sum -c SHA256SUMS
