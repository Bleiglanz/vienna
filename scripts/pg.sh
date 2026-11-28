#!/usr/bin/env bash
# User-level PostgreSQL on 127.0.0.1:54329 without Docker or sudo (start|stop|status).
set -euo pipefail
cd "$(dirname "$0")/.."
PGBIN=$(ls -d /usr/lib/postgresql/*/bin 2>/dev/null | sort -V | tail -1 || true)
[ -n "$PGBIN" ] || { echo "no PostgreSQL binaries found" >&2; exit 1; }
DATA=.cache/pg/data
case "${1:-start}" in
  start)
    mkdir -p .cache/pg/sock
    [ -d "$DATA" ] || "$PGBIN/initdb" -D "$DATA" -U vienna --auth=trust -E UTF8 >/dev/null
    if ! "$PGBIN/pg_ctl" -D "$DATA" status >/dev/null 2>&1; then
      "$PGBIN/pg_ctl" -D "$DATA" -l .cache/pg/log.txt -o "-p 54329 -k $PWD/.cache/pg/sock -c listen_addresses=127.0.0.1" start >/dev/null
      sleep 1
    fi
    "$PGBIN/createdb" -h 127.0.0.1 -p 54329 -U vienna vienna 2>/dev/null || true
    echo "postgres://vienna:vienna@127.0.0.1:54329/vienna" ;;
  stop) "$PGBIN/pg_ctl" -D "$DATA" stop ;;
  status) "$PGBIN/pg_ctl" -D "$DATA" status ;;
esac
