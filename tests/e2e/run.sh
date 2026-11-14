#!/usr/bin/env bash
# End-to-end tests: a real `stilla serve` against Postgres.
#
#   tests/e2e/run.sh            # API suite
#   CHROME=/usr/bin/google-chrome tests/e2e/run.sh   # + browser smoke test
#   CHROME=… ONLY=media tests/e2e/run.sh              # one browser suite
#
# Needs: a built target/debug/stilla (with the web app built into it),
# Postgres reachable at $PGURL (default postgres://postgres@127.0.0.1:5432),
# curl, git, OpenSSH client tools and python3. Uses a throwaway database and data directory.
set -euo pipefail
cd "$(dirname "$0")/../.."
PGURL="${PGURL:-postgres://postgres@127.0.0.1:5432}"
PORT="${PORT:-8650}"
DB="stilla_e2e_$$"
WORK="$(mktemp -d)"
export BASE="http://127.0.0.1:$PORT"

psql "$PGURL/postgres" -qc "CREATE DATABASE $DB"
cleanup() {
  [ -n "${SERVER:-}" ] && kill "$SERVER" 2>/dev/null || true
  [ -n "${OIDC:-}" ] && kill "$OIDC" 2>/dev/null || true
  wait 2>/dev/null || true
  psql "$PGURL/postgres" -qc "DROP DATABASE IF EXISTS $DB" || true
  rm -rf "$WORK"
}
trap cleanup EXIT

# The podcast-rss example, installed as an admin would (tests/e2e/plugins.sh).
mkdir -p "$WORK/data/plugins"
tar -xzf "$(scripts/package-plugin.sh examples/plugins/podcast-rss --debug | tail -1)" -C "$WORK/data/plugins"

# A mock OpenID Connect provider, named in stilla.toml (tests/e2e/auth.sh).
OIDC_PORT=$((20000 + RANDOM % 20000))
python3 tests/e2e/oidc_mock.py "$OIDC_PORT" &
OIDC=$!
for _ in $(seq 40); do curl -sf -o /dev/null "http://127.0.0.1:$OIDC_PORT/.well-known/openid-configuration" && break; sleep 0.25; done
cat >"$WORK/data/stilla.toml" <<TOML
public_url = "$BASE"
[oauth.mock]
issuer = "http://127.0.0.1:$OIDC_PORT"
client_id = "stilla-test"
client_secret = "s3cret"
label = "Test provider"
TOML

STILLA_DOWNLOADS_ALLOW_PRIVATE=1 STILLA_JWT_SECRET=e2e-secret-e2e-secret-e2e-secret ./target/debug/stilla serve \
  --data-dir "$WORK/data" --port "$PORT" --git-ssh-port 0 --database-url "$PGURL/$DB" >"$WORK/serve.log" 2>&1 &
SERVER=$!
for _ in $(seq 120); do curl -sf -o /dev/null "$BASE/api/plugins" && break; sleep 0.5; done
curl -sf -o /dev/null "$BASE/api/plugins" || { cat "$WORK/serve.log"; exit 1; }

export DATA_DIR="$WORK/data"
status=0
# ONLY=media (a browser suite) or ONLY=quotas (an API one) runs just that.
if [ -n "${ONLY:-}" ]; then
  if [ -f "tests/e2e/$ONLY.sh" ]; then
    STILLA_ADMIN="./target/debug/stilla admin --data-dir $WORK/data --database-url $PGURL/$DB" bash "tests/e2e/$ONLY.sh" || status=$?
  else
    STILLA_ADMIN="$PWD/target/debug/stilla admin --data-dir $WORK/data --database-url $PGURL/$DB" bash -c 'cd web && node "e2e/$0.mjs"' "$ONLY" || status=$?
  fi
  [ "$status" != 0 ] && { echo "--- server log"; tail -50 "$WORK/serve.log"; }
  exit "$status"
fi
bash tests/e2e/api.sh || status=$?
[ "$status" = 0 ] && { bash tests/e2e/auth.sh || status=$?; }
[ "$status" = 0 ] && { bash tests/e2e/access.sh || status=$?; }
[ "$status" = 0 ] && { bash tests/e2e/git.sh || status=$?; }
[ "$status" = 0 ] && { bash tests/e2e/shares.sh || status=$?; }
[ "$status" = 0 ] && { STILLA_ADMIN="./target/debug/stilla admin --data-dir $WORK/data --database-url $PGURL/$DB" bash tests/e2e/plugins.sh || status=$?; }
[ "$status" = 0 ] && { STILLA_ADMIN="./target/debug/stilla admin --data-dir $WORK/data --database-url $PGURL/$DB" bash tests/e2e/quotas.sh || status=$?; }
if [ "$status" = 0 ] && [ -n "${CHROME:-}" ]; then
  (cd web && node e2e/smoke.mjs) || status=$?
  [ "$status" = 0 ] && { (cd web && node e2e/docs.mjs) || status=$?; }
  [ "$status" = 0 ] && { (cd web && node e2e/editor.mjs) || status=$?; }
  [ "$status" = 0 ] && { (cd web && node e2e/tasks.mjs) || status=$?; }
  [ "$status" = 0 ] && { (cd web && node e2e/people.mjs) || status=$?; }
  [ "$status" = 0 ] && { (cd web && node e2e/gallery-access.mjs) || status=$?; }
  [ "$status" = 0 ] && command -v ffmpeg >/dev/null && { (cd web && node e2e/media.mjs) || status=$?; }
fi
if [ "$status" != 0 ]; then
  echo "--- server log"; tail -50 "$WORK/serve.log"
fi
exit "$status"
