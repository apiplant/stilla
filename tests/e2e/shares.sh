#!/usr/bin/env bash
# Share links (doc 12); run through run.sh.
set -uo pipefail
fails=0
pass() { echo "ok   $1"; }
fail() { echo "FAIL $1: $2"; fails=$((fails + 1)); }
expect() { if [ "$2" = "$3" ]; then pass "$1"; else fail "$1" "expected [$2], got [$3]"; fi; }
json() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
J=(-H 'content-type: application/json')
TOKEN=$(curl -s -X POST "$BASE/api/platform/auth/register" "${J[@]}" -d '{"email":"sharer@example.com","password":"correct horse battery"}' | json "d['token']")
ORG=$(curl -s "$BASE/api/platform/organization" -H "authorization: Bearer $TOKEN" | json "d[0]['id']")
H=(-H "authorization: Bearer $TOKEN" -H "x-organization: $ORG")
seq 1 2000 >"$DATA_DIR/../share-nums.txt"
curl -s -o /dev/null "${H[@]}" -X PUT "$BASE/api/fs/raw?path=/Trip/photos/notes.txt&parents=true" --data-binary @"$DATA_DIR/../share-nums.txt"
curl -s -o /dev/null "${H[@]}" -X PUT "$BASE/api/fs/raw?path=/Private/diary.txt&parents=true" --data-binary secret

T=$(curl -s "${H[@]}" "${J[@]}" -X POST "$BASE/api/shares" -d '{"path":"/Trip"}' | json "d['token']")
expect "anyone sees what a link shares" "Trip dir" "$(curl -s "$BASE/api/s/$T" | json "d['name']+' '+d['kind']")"
expect "and browses it" "photos" "$(curl -s "$BASE/api/s/$T/list" | json "d['entries'][0]['name']")"
expect "and reads a file with ranges" "1
2
3" "$(curl -s -H 'range: bytes=0-5' "$BASE/api/s/$T/raw?path=photos/notes.txt")"
expect "but nothing outside it" 404 "$(code "$BASE/api/s/$T/raw?path=../Private/diary.txt")"
expect "nor an unknown link" 404 "$(code "$BASE/api/s/0123456789abcdef0123456789abcdef")"
expect "nor writes through a view link" 403 "$(code -X PUT "$BASE/api/s/$T/raw?path=photos/x.txt" --data-binary x)"
expect "the page opens without signing in" 200 "$(code "$BASE/s/$T")"

P=$(curl -s "${H[@]}" "${J[@]}" -X POST "$BASE/api/shares" -d '{"path":"/Private/diary.txt","password":"open sesame","days":7}' | json "d['token']")
expect "a password link says it is locked" "True" "$(curl -s "$BASE/api/s/$P" | json "d['locked']")"
expect "and refuses the file" 401 "$(code "$BASE/api/s/$P/raw")"
expect "a wrong password is refused" 403 "$(code "${J[@]}" -X POST "$BASE/api/s/$P/unlock" -d '{"password":"nope"}')"
K=$(curl -s "${J[@]}" -X POST "$BASE/api/s/$P/unlock" -d '{"password":"open sesame"}' | json "d['key']")
expect "the right one opens it" "secret" "$(curl -s "$BASE/api/s/$P/raw?k=$K")"
expect "a forged key is refused" 401 "$(code "$BASE/api/s/$P/raw?k=9999999999.0123456789abcdef0123456789abcdef")"
expect "links are listed with their settings" "True" "$(curl -s "${H[@]}" "$BASE/api/shares?path=/Private/diary.txt" | json "d['links'][0]['password'] and d['links'][0]['expires_at'] is not None")"
expect "a removed link stops working" 404 "$(curl -s -o /dev/null "${H[@]}" -X DELETE "$BASE/api/shares/$T"; code "$BASE/api/s/$T")"

E=$(curl -s "${H[@]}" "${J[@]}" -X POST "$BASE/api/shares" -d '{"path":"/Trip","mode":"edit"}' | json "d['token']")
expect "an edit link adds a file to the folder" 200 "$(code -X PUT "$BASE/api/s/$E/raw?path=photos/from-guest.txt" --data-binary 'hi there')"
expect "the owner sees it, as written by the link" "hi there" "$(curl -s "${H[@]}" "$BASE/api/fs/raw?path=/Trip/photos/from-guest.txt")"
expect "still nowhere outside it" 404 "$(code -X PUT "$BASE/api/s/$E/raw?path=../Private/diary.txt" --data-binary x)"
expect "a document's id, for its live session" 200 "$(code "$BASE/api/s/$E/id?path=photos/notes.txt")"
expect "an unknown mode is refused" 400 "$(code "${H[@]}" "${J[@]}" -X POST "$BASE/api/shares" -d '{"path":"/Trip","mode":"admin"}')"

if [ "$fails" -gt 0 ]; then echo "$fails share tests FAILED"; exit 1; fi
echo "share tests passed"
