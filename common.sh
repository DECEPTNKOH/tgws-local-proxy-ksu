MODDIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P) || exit 1
RUNDIR=/dev/.tgws_local_proxy
export PATH=/system/bin:/system/xbin:/data/adb/ksu/bin
umask 077

. "$MODDIR/key.sh"

read_pid() {
  local value
  value=$(cat "$1" 2>/dev/null) || return 1
  case "$value" in ''|*[!0-9]*) return 1 ;; esac
  [ "$value" -gt 1 ] 2>/dev/null || return 1
  printf '%s\n' "$value"
}

proc_start() {
  local line rest IFS
  case "$1" in ''|*[!0-9]*) return 1 ;; esac
  IFS= read -r line 2>/dev/null < "/proc/$1/stat" || return 1
  rest=${line##*) }
  [ "$rest" != "$line" ] || return 1
  IFS=' '
  set -- $rest
  [ "$#" -ge 20 ] || return 1
  shift 19
  case "$1" in ''|*[!0-9]*) return 1 ;; esac
  printf '%s\n' "$1"
}

daemon_alive() {
  local pid stamp
  pid=$(read_pid "$RUNDIR/daemon.pid") || return 1
  stamp=$(cat "$RUNDIR/daemon.start" 2>/dev/null)
  [ -n "$stamp" ] && [ "$stamp" = "$(proc_start "$pid")" ] &&
    [ "$(readlink "/proc/$pid/exe" 2>/dev/null)" = "$MODDIR/tgws" ]
}

listener_state() {
  local index local_address remote_address state rest found IFS
  [ -r /proc/net/tcp ] || { printf 'unknown\n'; return; }
  found=none
  while IFS=' ' read -r index local_address remote_address state rest; do
    [ "$state" = 0A ] || continue
    case "$local_address" in
      0100007F:05A3) found=loopback; break ;;
      *:05A3) found=other ;;
    esac
  done < /proc/net/tcp
  printf '%s\n' "$found"
}

supervisor_alive() {
  local pid stamp
  pid=$(read_pid "$RUNDIR/supervisor.pid") || return 1
  stamp=$(cat "$RUNDIR/supervisor.start" 2>/dev/null)
  [ -n "$stamp" ] && [ "$stamp" = "$(proc_start "$pid")" ] &&
    tr '\000' '\n' < "/proc/$pid/cmdline" 2>/dev/null |
      grep -Fqx "$MODDIR/service.sh"
}

atomic() {
  printf '%s\n' "$2" > "$1.tmp" || return 1
  chmod 600 "$1.tmp" || return 1
  mv -f "$1.tmp" "$1"
}

stop_requested() {
  [ -f "$MODDIR/manual.stop" ] || [ -f "$MODDIR/disable" ] ||
    [ -f "$MODDIR/remove" ]
}

module_available() {
  [ ! -f "$MODDIR/disable" ] && [ ! -f "$MODDIR/remove" ] &&
    [ ! -d /data/adb/modules_update/tgws_local_proxy ]
}

prepare_runtime() {
  mkdir -m 700 "$RUNDIR" 2>/dev/null || {
    [ ! -L "$RUNDIR" ] && [ -d "$RUNDIR" ] &&
      [ "$(stat -c '%u:%a' "$RUNDIR" 2>/dev/null)" = 0:700 ]
  }
}
