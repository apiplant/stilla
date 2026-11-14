#!/usr/bin/env bash
# Development loop: rebuild on change, and restart the server only when the
# build succeeds (a broken build leaves the previous server running).
#
#   scripts/dev.sh            # serves ./data on :8640, logs in data/dev.log
#
# Watches crates/, web/ sources and Cargo.toml; the web app is rebuilt by
# Vite in watch mode and embedded on the next cargo build.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p data
[ -f .env.local ] && { set -a; . ./.env.local; set +a; }

restart() {
  if CARGO_INCREMENTAL=0 cargo build -q -p stilla 2>data/build.log; then
    [ -f data/stilla.pid ] && kill "$(cat data/stilla.pid)" 2>/dev/null && sleep 0.5 || true
    # STILLA_HOST=0.0.0.0 in .env.local serves the local network too
    # (arch.internal.apiplant.com from a phone); the default stays local-only.
    nohup ./target/debug/stilla serve --data-dir ./data --host "${STILLA_HOST:-127.0.0.1}" >>data/dev.log 2>&1 &
    echo $! >data/stilla.pid
    echo "[dev] $(date +%T) restarted (pid $!)"
  else
    echo "[dev] $(date +%T) build failed, previous server still running:"
    grep -E '^error' -A5 data/build.log | head -20
  fi
}

if [ "${1:-}" = "--restart" ]; then restart; exit 0; fi

pnpm -C web/shell exec vite build --watch --logLevel warn >data/vite.log 2>&1 &
VITE=$!
trap 'kill $VITE 2>/dev/null' EXIT
restart
exec watchexec --postpone --debounce 1500ms \
  -w crates -w web/shell/dist -w web/plugins -w Cargo.toml \
  -e rs,toml,js,css,html,sql \
  -- scripts/dev.sh --restart
