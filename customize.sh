
# Защита секрета
if [ -f "$MODPATH/secret.txt" ]; then
  chmod 600 "$MODPATH/secret.txt"
  chown 0:0 "$MODPATH/secret.txt" 2>/dev/null || true
fi

# Только arm64
case "$(getprop ro.product.cpu.abi)" in
  arm64*) ;;
  *) abort "This module is arm64-only" ;;
esac

# Явные права на бинарник
set_perm "$MODPATH/tgws" 0 0 0700
[ -f "$MODPATH/secret.txt" ] && set_perm "$MODPATH/secret.txt" 0 0 0600
