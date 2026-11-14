#!/usr/bin/env bash
# Workspaces, members, roles and path grants (doc 12); run through run.sh.
set -uo pipefail
fails=0
pass() { echo "ok   $1"; }
fail() { echo "FAIL $1: $2"; fails=$((fails + 1)); }
expect() { if [ "$2" = "$3" ]; then pass "$1"; else fail "$1" "expected [$2], got [$3]"; fi; }
json() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
J=(-H 'content-type: application/json')
register() {
  curl -s -X POST "$BASE/api/platform/auth/register" "${J[@]}" \
    -d "{\"email\":\"$1\",\"password\":\"correct horse battery\"}" | json "d['token']"
}
OWNER=$(register owner@example.com)
VIEWER=$(register viewer@example.com)
ORG=$(curl -s "$BASE/api/platform/organization" -H "authorization: Bearer $OWNER" | json "d[0]['id']")
O=(-H "authorization: Bearer $OWNER" -H "x-organization: $ORG")
V=(-H "authorization: Bearer $VIEWER" -H "x-organization: $ORG")
FS="$BASE/api/fs"
VID=$(curl -s -H "authorization: Bearer $VIEWER" "$BASE/api/platform/auth/me" | json "d['user_id']")

for f in /Public/readme.txt /Secret/plans.txt /Drop/.keep; do
  curl -s -o /dev/null "${O[@]}" -X PUT "$FS/raw?path=$f&parents=true" --data-binary "text of $f"
done

expect "not a member yet" 403 "$(code "${V[@]}" "$FS/list?path=/")"
expect "only an admin adds members" 403 "$(code "${V[@]}" "${J[@]}" -X POST "$BASE/api/workspace/members" -d '{"email":"viewer@example.com"}')"
expect "an unknown email is a clear 404" 404 "$(code "${O[@]}" "${J[@]}" -X POST "$BASE/api/workspace/members" -d '{"email":"nobody@example.com"}')"
expect "the owner adds a viewer" 201 "$(code "${O[@]}" "${J[@]}" -X POST "$BASE/api/workspace/members" -d '{"email":"viewer@example.com","role":"viewer"}')"
expect "members list roles" "admin,viewer" "$(curl -s "${O[@]}" "$BASE/api/workspace/members" | json "','.join(sorted(m['role'] for m in d['members']))")"

expect "a viewer reads" "text of /Public/readme.txt" "$(curl -s "${V[@]}" "$FS/raw?path=/Public/readme.txt")"
expect "a viewer cannot write" 403 "$(code "${V[@]}" -X PUT "$FS/raw?path=/Public/new.txt" --data-binary x)"
expect "nor delete" "403" "$(curl -s "${V[@]}" "${J[@]}" -X POST "$FS/delete" -d '{"paths":["/Public/readme.txt"]}' | json "d['results'][0]['status']")"
expect "what the viewer may do" "read" "$(curl -s "${V[@]}" "$BASE/api/access?path=/Public" | json "d['access']")"

expect "a grant hides a folder from viewers" 201 "$(code "${O[@]}" "${J[@]}" -X POST "$BASE/api/access/grants" -d '{"path":"/Secret","subject":"role:viewer","access":"none"}')"
expect "it is not listed" "Drop,Public" "$(curl -s "${V[@]}" "$FS/list?path=/" | json "','.join(sorted(e['name'] for e in d['entries']))")"
expect "nor readable" 404 "$(code "${V[@]}" "$FS/raw?path=/Secret/plans.txt")"
expect "nor listable" 404 "$(code "${V[@]}" "$FS/list?path=/Secret")"
expect "nor through a plugin route" 404 "$(code "${V[@]}" "$BASE/p/media/tracks?path=/Secret/plans.txt")"
expect "the owner still sees it" 200 "$(code "${O[@]}" "$FS/raw?path=/Secret/plans.txt")"

expect "a person can be let write one folder" 201 "$(code "${O[@]}" "${J[@]}" -X POST "$BASE/api/access/grants" -d "{\"path\":\"/Drop\",\"subject\":\"user:$VID\",\"access\":\"write\"}")"
expect "and writes there" 201 "$(code "${V[@]}" -X PUT "$FS/raw?path=/Drop/report.txt" --data-binary hello)"
expect "but nowhere else" 403 "$(code "${V[@]}" -X PUT "$FS/raw?path=/Public/report.txt" --data-binary hello)"
expect "grants are for admins" 403 "$(code "${V[@]}" "$BASE/api/access/grants")"

expect "the last admin cannot step down" 400 "$(code "${O[@]}" "${J[@]}" -X PATCH "$BASE/api/workspace/members/$(curl -s -H "authorization: Bearer $OWNER" "$BASE/api/platform/auth/me" | json "d['user_id']")" -d '{"role":"member"}')"
expect "a viewer becomes a member" 200 "$(code "${O[@]}" "${J[@]}" -X PATCH "$BASE/api/workspace/members/$VID" -d '{"role":"member"}')"
expect "and now writes" 201 "$(code "${V[@]}" -X PUT "$FS/raw?path=/Public/by-member.txt" --data-binary hi)"
expect "a member may leave" 200 "$(code "${V[@]}" -X DELETE "$BASE/api/workspace/members/$VID")"
expect "and is out" 403 "$(code "${V[@]}" "$FS/list?path=/")"

NEW=$(curl -s -X POST "$BASE/api/platform/organization" -H "authorization: Bearer $OWNER" "${J[@]}" -d '{"name":"Team Space","slug":"team-space"}')
expect "a new workspace" "team-space" "$(echo "$NEW" | json "d.get('slug')")"
TEAM=$(echo "$NEW" | json "d.get('id')")
expect "its creator administers it" "True" "$(curl -s -H "authorization: Bearer $OWNER" -H "x-organization: $TEAM" "$BASE/api/workspace/members" | json "d['you']['admin']")"
expect "and it has its own files" 201 "$(code -H "authorization: Bearer $OWNER" -H "x-organization: $TEAM" -X PUT "$FS/raw?path=/team.txt" --data-binary t)"

if [ "$fails" -gt 0 ]; then echo "$fails access tests FAILED"; exit 1; fi
echo "access tests passed"
