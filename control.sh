#!/system/bin/sh
. "$(dirname -- "$0")/common.sh"

fail() { printf '%s\n' "$*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || fail 'Root is required.'
[ "$MODDIR" = /data/adb/modules/tgws_local_proxy ] || fail 'Unexpected module path.'

cmd=${1:-}
case "$cmd" in
  status|secret|start|stop|toggle|connect|diagnostics) [ "$#" -eq 1 ] || fail 'Unexpected arguments.' ;;
  *) fail 'Usage: control.sh status|secret|start|stop|toggle|connect|diagnostics' ;;
esac

status() {
  supervisor=no
  daemon=no
  if supervisor_alive; then supervisor=yes; fi
  if daemon_alive; then daemon=yes; fi

  listener=$(listener_state)

  desired=running
  [ ! -f "$MODDIR/manual.stop" ] || desired=stopped
  lifecycle=enabled
  [ ! -f "$MODDIR/disable" ] || lifecycle=disabled
  [ ! -f "$MODDIR/remove" ] || lifecycle=removal_pending
  [ ! -d /data/adb/modules_update/tgws_local_proxy ] || lifecycle=update_pending

  operation=idle
  if [ -e "$RUNDIR/control.lock" ]; then
    "$MODDIR/tgws" check-lock-fd 8 8<"$RUNDIR/control.lock" 2>/dev/null
    case "$?" in 0) ;; 75) operation=locked ;; *) operation=unknown ;; esac
  fi
  key=invalid
  load_key "$MODDIR/secret.txt" >/dev/null 2>&1 && key=valid

  result=stopped
  [ "$desired" = stopped ] || result=starting
  [ "$daemon" != yes ] || result=process_only
  if [ "$supervisor" = yes ] && [ "$daemon" = yes ] && [ "$listener" = loopback ]; then
    result=ready
  fi
  if [ "$result" = starting ]; then
    case "$(cat "$RUNDIR/start.error" 2>/dev/null)" in
      port_busy) result=port_busy ;;
      invalid_key) result=invalid_key ;;
    esac
  fi
  [ "$key" = valid ] || result=invalid_key
  [ "$lifecycle" = enabled ] || result=$lifecycle
  [ "$operation" = idle ] || result=busy

  version=$(sed -n 's/^version=//p' "$MODDIR/module.prop")
  printf 'version=%s\ndesired=%s\nsupervisor=%s\ndaemon=%s\nlistener=%s\nkey=%s\nlifecycle=%s\noperation=%s\nresult=%s\n' \
    "$version" "$desired" "$supervisor" "$daemon" "$listener" "$key" "$lifecycle" "$operation" "$result"
}

case "$cmd" in
  status) status; exit $? ;;
  diagnostics)
    status || exit 1
    last_route=''
    if daemon_alive; then
      pid=$(read_pid "$RUNDIR/daemon.pid")
      if read -r owner route 2>/dev/null < "$RUNDIR/route" && [ "$owner" = "$pid" ]; then
        case "$route" in tcp|worker-ws|cf-ws|direct-ws) last_route="route=$route" ;; esac
      fi
    fi
    printf '%s\n' "${last_route:-route=unknown}"
    if [ -n "${pid:-}" ] && read -r owner mode 2>/dev/null < "$RUNDIR/netwatch" && [ "$owner" = "$pid" ]; then
      case "$mode" in active|unavailable|stopped) printf 'netwatch=%s\n' "$mode" ;; esac
    fi
    for sample in cf_setup cf_media_setup; do
      if [ -n "${pid:-}" ] && read -r owner ms mode 2>/dev/null < "$RUNDIR/$sample" && [ "$owner" = "$pid" ]; then
        case "$ms" in ''|*[!0-9]*) ;; *) printf '%s_ms=%s\n' "$sample" "$ms" ;; esac
        case "$mode" in warm|cold) printf '%s_mode=%s\n' "$sample" "$mode" ;; esac
      fi
    done
    if daemon_alive; then "$MODDIR/tgws" attempts || printf '%s\n' 'cf_snapshot=unavailable'; fi
    printf 'daemon_sha256='
    sha256sum "$MODDIR/tgws" | cut -d ' ' -f 1
    exit $?
    ;;
esac

read_key() {
  KEY=$(load_key "$MODDIR/secret.txt")
}

start_proxy() {
  module_available || fail 'Module unavailable or update pending.'
  read_key || fail 'Secret file is missing or invalid.'
  unset KEY
  if ! supervisor_alive; then
    if daemon_alive; then fail 'Unmanaged native process found; stop it first.'; fi
    port_state=$(listener_state)
    if [ "$port_state" = loopback ] || [ "$port_state" = other ]; then
      atomic "$RUNDIR/start.error" port_busy
      fail 'Port 1443 is already in use.'
    fi
    rm -f "$MODDIR/manual.stop" "$RUNDIR/start.error"
    if command -v setsid >/dev/null 2>&1; then
      setsid /system/bin/sh "$MODDIR/service.sh" 8>&- </dev/null >/dev/null 2>&1 &
    else
      nohup /system/bin/sh "$MODDIR/service.sh" 8>&- </dev/null >/dev/null 2>&1 &
    fi
  fi
  count=0
  while [ "$count" -lt 30 ]; do
    case "$(cat "$RUNDIR/start.error" 2>/dev/null)" in
      port_busy) fail 'Port 1443 is already in use.' ;;
      invalid_key) fail 'Secret file is missing or invalid.' ;;
    esac
    if supervisor_alive && daemon_alive && [ "$(listener_state)" = loopback ]; then
      return 0
    fi
    sleep 1
    count=$((count + 1))
  done
  fail 'Startup was not confirmed; refresh status before retrying.'
}

stop_proxy() {
  : > "$MODDIR/manual.stop" || fail 'Cannot save manual stop state.'
  chmod 600 "$MODDIR/manual.stop"
  if supervisor_alive; then
    spid=$(read_pid "$RUNDIR/supervisor.pid") || fail 'Supervisor identity unavailable.'
    saved=$(cat "$RUNDIR/supervisor.start" 2>/dev/null)
    [ -n "$saved" ] && [ "\( saved" = " \)(proc_start "$spid")" ] || fail 'Supervisor identity changed.'
    kill -TERM "$spid" 2>/dev/null || fail 'Cannot signal supervisor.'
  elif daemon_alive; then
    dpid=$(read_pid "$RUNDIR/daemon.pid") || fail 'Daemon identity unavailable.'
    saved=$(cat "$RUNDIR/daemon.start" 2>/dev/null)
    [ -n "$saved" ] && [ "\( saved" = " \)(proc_start "$dpid")" ] || fail 'Daemon identity changed.'
    [ "$(readlink "/proc/$dpid/exe" 2>/dev/null)" = "$MODDIR/tgws" ] || fail 'Daemon identity changed.'
    kill -TERM "$dpid" 2>/dev/null || fail 'Cannot signal daemon.'
  fi
  count=0
  while [ "$count" -lt 30 ]; do
    if ! supervisor_alive && ! daemon_alive; then return 0; fi
    sleep 1
    count=$((count + 1))
  done
  fail 'Stop was not confirmed; process records were retained.'
}

case "$cmd" in
  start|stop|toggle)
    prepare_runtime || fail 'Cannot prepare runtime directory.'
    exec 8>>"$RUNDIR/control.lock"
    "$MODDIR/tgws" lock-fd 8 8>&8 || fail 'Cannot acquire control lock.'
    if [ "$cmd" = toggle ]; then
      if supervisor_alive || daemon_alive; then cmd=stop; else cmd=start; fi
    fi
    ;;
esac

case "$cmd" in
  secret)
    read_key || fail 'Secret file is missing or invalid.'
    printf 'dd%s\n' "$KEY"
    unset KEY
    ;;
  start)
    start_proxy
    printf 'Native proxy started; Telegram connectivity is not tested.\n'
    ;;
  stop)
    stop_proxy
    printf 'Proxy stopped.\n'
    ;;
  connect)
    module_available || fail 'Module unavailable or update pending.'
    daemon_alive && [ "$(listener_state)" = loopback ] ||
      fail 'Start the proxy before connecting Telegram.'
    read_key || fail 'Secret file is missing or invalid.'
    url="tg://proxy?server=127.0.0.1&port=1443&secret=dd$KEY"
    unset KEY
    am start --user current -a android.intent.action.VIEW \
      -c android.intent.category.BROWSABLE -d "$url" >/dev/null 2>&1 || fail 'Cannot open Telegram proxy settings.'
    unset url
    printf 'Confirm the proxy settings in Telegram.\n'
    ;;
esac
