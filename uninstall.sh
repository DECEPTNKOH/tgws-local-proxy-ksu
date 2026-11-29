#!/system/bin/sh
. "$(dirname -- "$0")/common.sh"
/system/bin/sh "$MODDIR/control.sh" stop >/dev/null 2>&1
rc=$?
[ "$rc" -eq 0 ] || {
  printf '%s\n' 'Stop not confirmed. Reboot before reinstalling.' >&2
  exit 1
}
rm -rf "$RUNDIR"
