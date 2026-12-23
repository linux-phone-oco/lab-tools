#!/bin/sh
# A program that runs on a phone built static for aarch64, so it runs in a ramdisk with no libraries and goes on
# running in a root it enters. The way of google-walleye-lab's build/build-petter-bin.sh at b9c3b999.
#   build-static.sh PACKAGE BINARY OUT_DIR   writes OUT_DIR/BINARY and OUT_DIR/BINARY.sha256; the package's tests run
#                                            first and stop the build when one fails
# The std library is built from the toolchain's own source (rust-src) for aarch64-unknown-linux-gnu, linked static against
# the cross glibc (aarch64-linux-gnu-gcc); paths are remapped, so the same source gives the same bytes.
# Needs: cargo, rust-src, aarch64-linux-gnu-gcc with its static libc. The crates come from the cargo registry (Cargo.lock pins them).
set -eu
PACKAGE=${1:?usage: build-static.sh PACKAGE BINARY OUT_DIR}
BINARY=${2:?usage: build-static.sh PACKAGE BINARY OUT_DIR}
OUT=${3:?usage: build-static.sh PACKAGE BINARY OUT_DIR}
HERE=$(cd "$(dirname "$0")/.." && pwd)
command -v aarch64-linux-gnu-gcc >/dev/null || { echo "build-static: no aarch64-linux-gnu-gcc" >&2; exit 1; }
cargo test --locked --quiet --manifest-path "$HERE/Cargo.toml" -p "$PACKAGE" >&2
BASE=${CARGO_TARGET_DIR:-$HERE/target}
mkdir -p "$BASE"
BASE=$(cd "$BASE" && pwd)
T=$(mktemp -d "$BASE/static-bin.XXXXXX"); trap 'rm -rf "$T"' EXIT
export RUSTC_BOOTSTRAP=1   # build-std is a nightly flag; the stable compiler takes it with this
CARGO_PROFILE_RELEASE_PANIC=abort \
CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$HERE=/src --remap-path-prefix=$T=/target --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$(rustc --print sysroot)=/rustc" \
  cargo build --locked --release --manifest-path "$HERE/Cargo.toml" -p "$PACKAGE" --bin "$BINARY" --target aarch64-unknown-linux-gnu -Zbuild-std=std,panic_abort --target-dir "$T/target" >&2
mkdir -p "$OUT"
cp "$T/target/aarch64-unknown-linux-gnu/release/$BINARY" "$OUT/$BINARY"
(cd "$OUT" && sha256sum "$BINARY" | tee "$BINARY.sha256")
