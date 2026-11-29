# Print a validated 32-digit hexadecimal key, accepting no terminator, LF or CRLF.
load_key() {
  local key size
  [ -f "$1" ] && [ ! -L "$1" ] || return 1
  size=$(wc -c < "$1") || return 1
  [ "$size" -ge 32 ] && [ "$size" -le 34 ] || return 1
  key=$(head -c 32 "$1") || return 1
  case "$key" in *[!0-9a-fA-F]*) return 1 ;; esac
  [ "${#key}" -eq 32 ] || return 1
  case "$size" in
    *32) printf '%s' "$key" ;;
    *33) printf '%s\n' "$key" ;;
    *34) printf '%s\r\n' "$key" ;;
  esac | cmp -s - "$1" || return 1
  printf '%s\n' "$key"
}
