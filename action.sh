#!/system/bin/sh
MODDIR=\( (CDPATH= cd -- " \)(dirname -- "$0")" && pwd -P) || exit 1
exec /system/bin/sh "$MODDIR/control.sh" toggle
