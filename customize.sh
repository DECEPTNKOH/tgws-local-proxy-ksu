umask 077
[ "$KSU" = true ] || abort 'KernelSU installation is required.'
[ "$ARCH" = arm64 ] || abort 'This build supports arm64 only.'

old=/data/adb/modules/tgws_local_proxy
if [ -f "$old/secret.txt" ] && [ ! -L "$old/secret.txt" ]; then
  . "$MODPATH/key.sh"
  old_key=$(load_key "$old/secret.txt") || abort 'Existing key is invalid.'
  printf '%s\n' "$old_key" > "$MODPATH/secret.txt" || abort 'Cannot preserve key.'
  unset old_key
else
  if [ -d "$old" ]; then
    [ ! -e "$old/secret.txt" ] && [ ! -L "$old/secret.txt" ] &&
      grep -qx 'version=0\.3\.9' "$old/module.prop" ||
      abort 'Existing key unavailable; refusing to replace it.'
    ui_print 'Repairing 0.3.9 installation with missing key. Reconnect Telegram after reboot.'
  fi
  new_key=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n\r')
  case "$new_key" in ''|*[!0-9a-f]*) abort 'Key generation failed.' ;; esac
  [ "${#new_key}" -eq 32 ] || abort 'Key generation failed.'
  printf '%s\n' "$new_key" > "$MODPATH/secret.txt" || abort 'Cannot save key.'
  unset new_key
fi
if [ -f "$old/manual.stop" ]; then
  : > "$MODPATH/manual.stop" || abort 'Cannot preserve manual stop state.'
  chmod 600 "$MODPATH/manual.stop" || abort 'Cannot secure manual stop state.'
fi
chmod 600 "$MODPATH/secret.txt" || abort 'Cannot secure secret file.'

mkdir -p "$MODPATH/cache" || abort 'Cannot create cache directory.'
chmod 700 "$MODPATH/cache" || abort 'Cannot secure cache directory.'
for f in key.sh common.sh customize.sh service.sh control.sh action.sh uninstall.sh tgws; do
  chmod 700 "$MODPATH/$f" || abort "Cannot set permissions for $f."
done
ui_print 'TG WS Local Proxy for KernelSU (arm64) installed.'
ui_print 'Reboot to start the local proxy service.'
