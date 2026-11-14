#!/usr/bin/env bash
# Accounts and quotas (M4.5); run through run.sh. A new person starts with an
# empty personal workspace and the default quota; writes over it are refused
# (507), before an upload starts too; the instance admin doubles one person's
# quota and closes sign-up.
set -uo pipefail
fails=0
pass() { echo "ok   $1"; }
fail() { echo "FAIL $1: $2"; fails=$((fails + 1)); }
expect() { if [ "$2" = "$3" ]; then pass "$1"; else fail "$1" "expected [$2], got [$3]"; fi; }
json() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
J=(-H 'content-type: application/json')
register() {
  curl -s -X POST "$BASE/api/platform/auth/register" "${J[@]}" -d "{\"email\":\"$1\",\"password\":\"correct horse battery\"}"
}

ADMIN=$(register boss@example.com | json "d['token']")
$STILLA_ADMIN grant boss@example.com >/dev/null || fail "admin grant" "see above"
A=(-H "authorization: Bearer $ADMIN")
expect "default quota set to 1 MB" 200 "$(code "${A[@]}" "${J[@]}" -X POST "$BASE/api/instance/settings" -d '{"default_quota_bytes":1048576}')"

TOKEN=$(register small@example.com | json "d['token']")
ORG=$(curl -s "$BASE/api/platform/organization" -H "authorization: Bearer $TOKEN" | json "d[0]['id']")
H=(-H "authorization: Bearer $TOKEN" -H "x-organization: $ORG")
FS="$BASE/api/fs"
expect "a new person starts empty" "[]" "$(curl -s "${H[@]}" "$FS/list?path=/" | json "[e['name'] for e in d['entries'] if e['name'] != 'Users']")"
expect "with the default quota" "1048576 0" "$(curl -s "${H[@]}" "$BASE/api/me/storage" | json "f\"{d['quota_bytes']} {d['used_bytes']}\"")"
expect "a member does not see accounts" 403 "$(code "${H[@]}" "$BASE/api/instance")"

head -c 700000 /dev/urandom >/tmp/stilla-q-$$
expect "a write within it" 201 "$(code "${H[@]}" -X PUT "$FS/raw?path=/a.bin" --data-binary @/tmp/stilla-q-$$)"
expect "a write over it is refused" 507 "$(code "${H[@]}" -X PUT "$FS/raw?path=/b.bin" --data-binary @/tmp/stilla-q-$$)"
expect "saying what is left" True "$(curl -s "${H[@]}" -X PUT "$FS/raw?path=/b.bin" --data-binary @/tmp/stilla-q-$$ | json "'left' in d.get('error','')")"
expect "an upload over it is refused before it starts" 507 "$(code "${H[@]}" "${J[@]}" -X POST "$FS/uploads" -d '{"path":"/c.bin","size":700000}')"
expect "replacing a file counts only the difference" 200 "$(code "${H[@]}" -X PUT "$FS/raw?path=/a.bin" --data-binary @/tmp/stilla-q-$$)"
expect "nothing over it reached the disk" "['a.bin']" "$(curl -s "${H[@]}" "$FS/list?path=/" | json "[e['name'] for e in d['entries'] if e['name'].endswith('.bin')]")"

USER=$(curl -s "${A[@]}" "$BASE/api/instance" | json "[u['user_id'] for u in d['users'] if u['email']=='small@example.com'][0]")
expect "the admin sees the use" True "$(curl -s "${A[@]}" "$BASE/api/instance" | json "[u['used_bytes'] for u in d['users'] if u['email']=='small@example.com'][0] >= 700000")"
expect "and doubles the quota" 2097152 "$(curl -s "${A[@]}" "${J[@]}" -X POST "$BASE/api/instance/users/$USER/quota" -d '{"quota_bytes":2097152}' | json "d['quota_bytes']")"
expect "then the write fits" 201 "$(code "${H[@]}" -X PUT "$FS/raw?path=/b.bin" --data-binary @/tmp/stilla-q-$$)"
rm -f /tmp/stilla-q-$$

expect "sign-up closed" False "$(curl -s "${A[@]}" "${J[@]}" -X POST "$BASE/api/instance/settings" -d '{"signup_open":false}' | json "d['signup_open']")"
expect "the sign-in page is told" False "$(curl -s "$BASE/api/instance/signup" | json "d['open']")"
expect "a new account is refused" 403 "$(code -X POST "$BASE/api/platform/auth/register" "${J[@]}" -d '{"email":"late@example.com","password":"correct horse battery"}')"
curl -s -o /dev/null "${A[@]}" "${J[@]}" -X POST "$BASE/api/instance/settings" -d '{"signup_open":true,"default_quota_bytes":0}'
expect "open again" 201 "$(code -X POST "$BASE/api/platform/auth/register" "${J[@]}" -d '{"email":"late@example.com","password":"correct horse battery"}')"

[ "$fails" = 0 ] && echo "quota tests passed" || { echo "quota tests FAILED ($fails)"; exit 1; }
