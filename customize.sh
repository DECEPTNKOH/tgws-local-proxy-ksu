
# Защита секрета
if [ -f "$MODPATH/secret.txt" ]; then
  chmod 600 "$MODPATH/secret.txt"
  chown 0:0 "$MODPATH/secret.txt" 2>/dev/null || true
fi
