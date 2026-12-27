#!/bin/sh
set -eu
case "${1-}" in
  --check) [ "$#" -eq 1 ] || exit 2 ;;
  *) printf '%s\n' 'Only --check is supported for Aha Studio channel artwork.' >&2; exit 2 ;;
esac
exec python3 -IB "$(dirname "$0")/aha_icons.py"
