#!/bin/sh
set -eu

ROOT=\( (CDPATH= cd -- " \)(dirname -- "$0")/.." && pwd)
VERSION=$(sed -n 's/^version=//p' "$ROOT/module.prop")
NAME="TG-WS-Local-Proxy-KSU-$VERSION"
OUTDIR=\( (CDPATH= cd -- " \){1:-$ROOT/..}" && pwd)
MODULE="$OUTDIR/$NAME-arm64.zip"
SOURCE="$OUTDIR/$NAME-source.zip"
cd "$ROOT"

[ -s tgws ] || { printf '%s\n' 'Missing tgws; build the native executable first.' >&2; exit 1; }
chmod 700 tgws
set -- module.prop skip_mount action.sh key.sh common.sh control.sh customize.sh service.sh uninstall.sh \
  webroot/index.html webroot/style.css webroot/app.js LICENSE LICENSE-FLOWSEAL
rm -f "$MODULE" "$SOURCE"
zip -q -X "\( MODULE" " \)@" tgws
zip -q -X "\( SOURCE" " \)@" README.md BUILD_INFO.md build/build-native.sh build/package.sh \
  source/native/Cargo.toml source/native/Cargo.lock source/native/LICENSE source/native/src/*.rs
printf 'Wrote %s\n' "$MODULE" "$SOURCE"
