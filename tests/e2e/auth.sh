#!/usr/bin/env bash
# Signing in through an OpenID Connect provider (doc 12): run.sh starts
# tests/e2e/oidc_mock.py on $OIDC_PORT and names it in stilla.toml as `mock`.
set -uo pipefail
fails=0
pass() { echo "ok   $1"; }
fail() { echo "FAIL $1: $2"; fails=$((fails + 1)); }
expect() { if [ "$2" = "$3" ]; then pass "$1"; else fail "$1" "expected [$2], got [$3]"; fi; }
json() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
JAR=$(mktemp); trap 'rm -f "$JAR"' EXIT

expect "the login page learns the provider" "Test provider" \
  "$(curl -s "$BASE/api/platform/auth/oauth" | json "d['providers'][0]['label']")"
FINAL=$(curl -s -o /dev/null -L -c "$JAR" -b "$JAR" -w '%{url_effective}' "$BASE/api/platform/auth/oauth/mock/start?return_to=/f/")
expect "the browser lands on the files" "$BASE/f/" "${FINAL%%#*}"
expect "signed in by cookie as the provider's account" "oidc@example.com" \
  "$(ME=$(curl -s -b "$JAR" "$BASE/api/platform/auth/me" | json "d['user_id']"); curl -s -b "$JAR" "$BASE/api/platform/user/$ME" | json "d['email']")"

if [ "$fails" -gt 0 ]; then echo "$fails sign-in tests FAILED"; exit 1; fi
echo "sign-in tests passed"
