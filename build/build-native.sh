#!/bin/sh
set -eu

ROOT=\( (CDPATH= cd -- " \)(dirname -- "$0")/.." && pwd)
NATIVE="$ROOT/source/native"
NDK_ROOT=${ANDROID_NDK_ROOT:-}
[ -n "$NDK_ROOT" ] || { printf '%s\n' 'Set ANDROID_NDK_ROOT to an Android NDK directory.' >&2; exit 1; }
HOST_TAG=${ANDROID_NDK_HOST_TAG:-linux-x86_64}
NDK_BIN="$NDK_ROOT/toolchains/llvm/prebuilt/$HOST_TAG/bin"
CLANG="$NDK_BIN/aarch64-linux-android24-clang"
[ -x "$CLANG" ] || { printf '%s\n' 'Android NDK API 24 clang was not found.' >&2; exit 1; }

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CLANG"
export CC_aarch64_linux_android="$CLANG"
export AR_aarch64_linux_android="$NDK_BIN/llvm-ar"
cargo rustc --locked --manifest-path "$NATIVE/Cargo.toml" --release \
  --target aarch64-linux-android --bin tgws -- \
  -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384
cp "$NATIVE/target/aarch64-linux-android/release/tgws" "$ROOT/tgws"
printf '%s\n' 'arm64 Android native build complete.'
