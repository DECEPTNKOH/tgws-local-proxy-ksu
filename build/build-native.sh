#!/bin/sh
set -eu

ROOT=$(dirname "$0")/..
ROOT=$(cd "$ROOT" && pwd)
NATIVE="$ROOT/source/native"

if [ -z "${ANDROID_NDK_ROOT:-}" ]; then
  echo "Set ANDROID_NDK_ROOT" >&2
  exit 1
fi

HOST_TAG=${ANDROID_NDK_HOST_TAG:-linux-x86_64}
NDK_BIN="$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/$HOST_TAG/bin"
CLANG="$NDK_BIN/aarch64-linux-android24-clang"

if [ ! -x "$CLANG" ]; then
  echo "Clang not found: $CLANG" >&2
  exit 1
fi

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CLANG"
export CC_aarch64_linux_android="$CLANG"
export AR_aarch64_linux_android="$NDK_BIN/llvm-ar"

cargo rustc --locked --manifest-path "$NATIVE/Cargo.toml" --release \
  --target aarch64-linux-android --bin tgws -- \
  -C link-arg=-Wl,-z,max-page-size=16384 \
  -C link-arg=-Wl,-z,common-page-size=16384

cp "$NATIVE/target/aarch64-linux-android/release/tgws" "$ROOT/tgws"
echo "Build complete"
