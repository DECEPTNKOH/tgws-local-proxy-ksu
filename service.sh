#!/system/bin/sh
. "$(dirname -- "$0")/common.sh"
cd "$MODDIR" || exit 1
stop_requested && exit 0

boot=0
while [ "$(getprop sys.boot_completed)" != 1 ]; do
  stop_requested && exit 0
  [ "$boot" -lt 180 ] || exit 1
  sleep 2
  boot=$((boot + 1))
done
stop_requested && exit 0

prepare_runtime || exit 1
exec 9>>"$RUNDIR/supervisor.lock"
"\( MODDIR/tgws" lock-fd 9 9>&9 || exit " \)?"
stop_requested && exit 0
daemon_alive && exit 0

CHILD=''
CHILD_START=''
STOPPING=0
SELF_START=$(proc_start "\[ ") || exit 1
atomic "$RUNDIR/supervisor.pid" " \]" || exit 1
atomic "$RUNDIR/supervisor.start" "$SELF_START" || exit 1

log_event() {
  /system/bin/log -t TgWsProxy "$*"
}

child_alive() {
  [ -n "$CHILD" ] && [ -n "$CHILD_START" ] &&
    [ "$(proc_start "$CHILD")" = "$CHILD_START" ] &&
    [ "$(readlink "/proc/$CHILD/exe" 2>/dev/null)" = "$MODDIR/tgws" ]
}

stop_child() {
  [ -n "$CHILD" ] || return 0
  if child_alive; then
    kill -TERM "$CHILD" 2>/dev/null
    tries=0
    while child_alive && [ "$tries" -lt 15 ]; do
      sleep 1
      tries=$((tries + 1))
    done
    child_alive && kill -KILL "$CHILD" 2>/dev/null
  fi
  wait "$CHILD" 2>/dev/null
  if [ "$(cat "$RUNDIR/daemon.pid" 2>/dev/null)" = "$CHILD" ]; then
    rm -f "$RUNDIR/daemon.pid" "$RUNDIR/daemon.start"
  fi
  CHILD=''
  CHILD_START=''
}

request_stop() {
  STOPPING=1
  child_alive && kill -TERM "$CHILD" 2>/dev/null
}

cleanup() {
  trap - EXIT HUP INT TERM
  stop_child
  if [ "$(cat "$RUNDIR/supervisor.pid" 2>/dev/null)" = "$$" ]; then
    rm -f "$RUNDIR/supervisor.pid" "$RUNDIR/supervisor.start"
  fi
}

trap cleanup EXIT
trap request_stop HUP INT TERM

rm -f "$RUNDIR/start.error"
BACKOFF=2
monotonic_seconds() {
  IFS=' ' read -r uptime rest < /proc/uptime || return 1
  printf '%s\n' "${uptime%%.*}"
}
while [ "$STOPPING" -eq 0 ]; do
  stop_requested && break
  rm -f "$RUNDIR/route" "$RUNDIR/cf_setup" "$RUNDIR/cf_media_setup"
  started=$(monotonic_seconds) || started=''
  "$MODDIR/tgws" 9>&- </dev/null >/dev/null 2>&1 &
  CHILD=$!
  CHILD_START=$(proc_start "$CHILD")
  if [ -n "$CHILD_START" ]; then
    atomic "$RUNDIR/daemon.start" "$CHILD_START" || break
    atomic "$RUNDIR/daemon.pid" "$CHILD" || break
  fi
  log_event 'Native runtime launched.'

  [ "$STOPPING" -eq 0 ] && ! stop_requested || break
  wait "$CHILD"
  child_status=$?
  [ "$STOPPING" -eq 0 ] || break
  CHILD=''
  CHILD_START=''
  rm -f "$RUNDIR/daemon.pid" "$RUNDIR/daemon.start"
  stop_requested && break

  case "$child_status" in
    78) atomic "$RUNDIR/start.error" invalid_key; break ;;
    98) atomic "$RUNDIR/start.error" port_busy; break ;;
  esac
  finished=$(monotonic_seconds) || finished=''
  if [ -n "$started" ] && [ -n "\( finished" ] && [ " \)((finished - started))" -ge 60 ]; then
    BACKOFF=2
  fi
  log_event "Native runtime exited; retry in ${BACKOFF}s."
  sleep "$BACKOFF" 9>&- &
  sleeper=$!
  if [ "$STOPPING" -eq 0 ]; then wait "$sleeper"; fi
  if [ "$STOPPING" -ne 0 ]; then
    kill "$sleeper" 2>/dev/null
    wait "$sleeper" 2>/dev/null
    break
  fi
  BACKOFF=$((BACKOFF * 2))
  [ "$BACKOFF" -le 30 ] || BACKOFF=30
done
exit 0
