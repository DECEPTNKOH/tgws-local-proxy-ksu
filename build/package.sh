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

# Список обязательных файлов
required="module.prop skip_mount action.sh key.sh common.sh control.sh customize.sh service.sh uninstall.sh webroot/index.html webroot/style.css webroot/app.js LICENSE LICENSE-FLOWSEAL"

for f in $required; do
  if [ ! -f "$f" ]; then
    echo "Missing required file: $f" >&2
    exit 1
  fi
done

chmod 700 tgws
rm -f "$MODULE" "$SOURCE"

zip -q -X "$MODULE" $required tgws
zip -q -X "$SOURCE" $required README.md BUILD_INFO.md CHANGELOG.md update.json .gitignore .github/workflows/build.yml build/build-native.sh build/package.sh \
  source/native/Cargo.toml source/native/Cargo.lock source/native/LICENSE source/native/src/*.rs

echo "Wrote $MODULE and $SOURCE"
