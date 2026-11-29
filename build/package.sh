#!/bin/sh
set -eu

ROOT=$(dirname "$0")/..
ROOT=$(cd "$ROOT" && pwd)
cd "$ROOT"

VERSION=$(sed -n 's/^version=//p' module.prop)
NAME="TG-WS-Local-Proxy-KSU-$VERSION"
MODULE="../$NAME-arm64.zip"
SOURCE="../$NAME-source.zip"

if [ ! -s tgws ]; then
  echo "Missing tgws binary" >&2
  exit 1
fi

chmod 700 tgws

rm -f "$MODULE" "$SOURCE"

zip -q -X "$MODULE" \
  module.prop skip_mount action.sh key.sh common.sh control.sh customize.sh service.sh uninstall.sh \
  webroot/index.html webroot/style.css webroot/app.js \
  LICENSE LICENSE-FLOWSEAL \
  tgws

zip -q -X "$SOURCE" \
  module.prop skip_mount action.sh key.sh common.sh control.sh customize.sh service.sh uninstall.sh \
  webroot/index.html webroot/style.css webroot/app.js \
  LICENSE LICENSE-FLOWSEAL \
  README.md BUILD_INFO.md \
  build/build-native.sh build/package.sh \
  source/native/Cargo.toml source/native/Cargo.lock source/native/LICENSE \
  source/native/src/*.rs

echo "Wrote $MODULE and $SOURCE"
