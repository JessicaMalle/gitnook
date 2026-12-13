#!/bin/sh
set -e
DATA_DIR="${GITNOOK_DATA_DIR:-/data}"
mkdir -p "$DATA_DIR"
if [ "$(id -u)" = "0" ]; then
  chown -R gitnook:gitnook "$DATA_DIR"
  chmod 700 "$DATA_DIR"
  exec gosu gitnook "$@"
fi
exec "$@"
