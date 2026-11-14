#!/usr/bin/env bash
# The API suite; run through run.sh, which starts the server ($BASE).
set -uo pipefail
fails=0
pass() { echo "ok   $1"; }
fail() { echo "FAIL $1: $2"; fails=$((fails + 1)); }
expect() { # expect <name> <expected> <actual>
  if [ "$2" = "$3" ]; then pass "$1"; else fail "$1" "expected [$2], got [$3]"; fi
}
json() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
J=(-H 'content-type: application/json')

register() {
  curl -s -X POST "$BASE/api/platform/auth/register" "${J[@]}" \
    -d "{\"email\":\"$1\",\"password\":\"correct horse battery\"}" | json "d['token']"
}
TOKEN=$(register ana@example.com)
ORG=$(curl -s "$BASE/api/platform/organization" -H "authorization: Bearer $TOKEN" | json "d[0]['id']")
H=(-H "authorization: Bearer $TOKEN" -H "x-organization: $ORG")
FS="$BASE/api/fs"

# --- access
expect "anonymous is refused" 401 "$(code "$FS/list?path=/")"
expect "no workspace is refused" 400 "$(code -H "authorization: Bearer $TOKEN" "$FS/list?path=/")"
OTHER=$(register bo@example.com)
expect "another user's workspace is refused" 403 \
  "$(code -H "authorization: Bearer $OTHER" -H "x-organization: $ORG" "$FS/list?path=/")"
expect "another user's workspace by ?ws= is refused" 403 \
  "$(code -H "authorization: Bearer $OTHER" "$FS/list?path=/&ws=$ORG")"

# --- files
expect "mkdir" 201 "$(code "${H[@]}" "${J[@]}" -X POST "$FS/mkdir" -d '{"path":"/Work"}')"
seq 1 1000 >"$DATA_DIR/../nums.txt"
expect "put" 201 "$(code "${H[@]}" -X PUT "$FS/raw?path=/Work/nums.txt" --data-binary @"$DATA_DIR/../nums.txt")"
expect "list" "nums.txt" "$(curl -s "${H[@]}" "$FS/list?path=/Work" | json "d['entries'][0]['name']")"
expect "range" "1
2
3" "$(curl -s "${H[@]}" -H 'range: bytes=0-5' "$FS/raw?path=/Work/nums.txt")"
expect "range status" 206 "$(code "${H[@]}" -H 'range: bytes=0-5' "$FS/raw?path=/Work/nums.txt")"
ETAG=$(curl -s "${H[@]}" "$FS/stat?path=/Work/nums.txt" | json "d['etag']")
expect "if-none-match" 304 "$(code "${H[@]}" -H "if-none-match: $ETAG" "$FS/raw?path=/Work/nums.txt")"
expect "stale if-match" 412 "$(code "${H[@]}" -H 'if-match: "x"' -X PUT "$FS/raw?path=/Work/nums.txt" --data-binary x)"
expect "traversal" 400 "$(code "${H[@]}" "$FS/raw?path=/../../etc/passwd")"
expect "internal dir hidden" 404 "$(code "${H[@]}" "$FS/list?path=/.stilla")"
expect "?ws= works for media" 200 "$(code -H "authorization: Bearer $TOKEN" "$FS/raw?path=/Work/nums.txt&ws=$ORG")"
expect "svg is an attachment" "attachment" "$(
  curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/x.svg" --data-binary '<svg/>'
  curl -s -D - -o /dev/null "${H[@]}" "$FS/raw?path=/x.svg" | tr -d '\r' | awk -F'[:;] *' 'tolower($1)=="content-disposition"{print $2}')"
expect "move" 200 "$(code "${H[@]}" "${J[@]}" -X POST "$FS/move" -d '{"from":"/Work/nums.txt","to":"/Work/n.txt"}')"
expect "copy" 201 "$(code "${H[@]}" "${J[@]}" -X POST "$FS/copy" -d '{"from":"/Work","to":"/Work2"}')"
expect "delete" "True" "$(curl -s "${H[@]}" "${J[@]}" -X POST "$FS/delete" -d '{"paths":["/Work2"],"permanent":true}' | json "d['results'][0]['ok']")"
expect "unknown extension sniffed" "text/plain" "$(
  curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/README" --data-binary 'plain words'
  curl -s "${H[@]}" "$FS/stat?path=/README" | json "d['mime']")"

# --- versions
for v in one two two; do curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/notes.txt" --data-binary $v; done
expect "identical writes make one version" 2 "$(curl -s "${H[@]}" "$FS/versions?path=/notes.txt" | json "len(d['versions'])")"
V1=$(curl -s "${H[@]}" "$FS/versions?path=/notes.txt" | json "d['versions'][-1]['id']")
expect "version bytes" "one" "$(curl -s "${H[@]}" "$FS/versions/raw?id=$V1")"
curl -s -o /dev/null "${H[@]}" "${J[@]}" -X POST "$FS/move" -d '{"from":"/notes.txt","to":"/renamed.txt"}'
expect "history follows a rename" 2 "$(curl -s "${H[@]}" "$FS/versions?path=/renamed.txt" | json "len(d['versions'])")"
curl -s -o /dev/null "${H[@]}" "${J[@]}" -X POST "$FS/versions/restore" -d "{\"id\":$V1}"
expect "restore goes to the current path" "one" "$(curl -s "${H[@]}" "$FS/raw?path=/renamed.txt")"
expect "another workspace cannot read a version" 404 \
  "$(code -H "authorization: Bearer $OTHER" "$FS/versions/raw?id=$V1&ws=$(curl -s "$BASE/api/platform/organization" -H "authorization: Bearer $OTHER" | json "d[0]['id']")")"

# --- resumable upload
head -c 3000000 /dev/urandom >"$DATA_DIR/../big.bin"
U=$(curl -s "${H[@]}" "${J[@]}" -X POST "$FS/uploads" -d '{"path":"/in/big.bin","size":3000000,"parents":true}' | json "d['id']")
head -c 1000000 "$DATA_DIR/../big.bin" | curl -s -o /dev/null "${H[@]}" -X PATCH -H 'upload-offset: 0' --data-binary @- "$FS/uploads/$U"
expect "wrong offset" 409 "$(code "${H[@]}" -X PATCH -H 'upload-offset: 5' --data-binary x "$FS/uploads/$U")"
expect "offset reported" 1000000 "$(curl -s "${H[@]}" "$FS/uploads/$U" | json "d['offset']")"
tail -c +1000001 "$DATA_DIR/../big.bin" | curl -s -o /dev/null "${H[@]}" -X PATCH -H 'upload-offset: 1000000' --data-binary @- "$FS/uploads/$U"
if curl -s "${H[@]}" "$FS/raw?path=/in/big.bin" | cmp -s - "$DATA_DIR/../big.bin"; then pass "upload intact"; else fail "upload intact" "bytes differ"; fi

# --- plugins
expect "plugin route" "Hello from a plugin!" "$(curl -s "${H[@]}" "$BASE/p/hello/greet" | json "d['message']")"
expect "plugin ui" 200 "$(code "$BASE/plugins/hello/ui/index.js")"
expect "template" 201 "$(code "${H[@]}" "${J[@]}" -X POST "$FS/create" -d '{"path":"/G.hello","template":"hello.greeting"}')"
expect "handler annotated" "hello.viewer" "$(curl -s "${H[@]}" "$FS/stat?path=/G.hello" | json "d['handlers'][0]")"

# --- organisation hooks
A=(-H "authorization: Bearer $TOKEN")
expect "unsafe slug refused" 422 "$(code "${A[@]}" "${J[@]}" -X POST "$BASE/api/platform/organization" -d '{"name":"Bad","slug":"../x"}')"
ACME=$(curl -s "${A[@]}" "${J[@]}" -X POST "$BASE/api/platform/organization" -d '{"name":"Acme","slug":"acme"}' | json "d['id']")
expect "workspace provisioned" yes "$([ -d "$DATA_DIR/workspaces/acme" ] && echo yes)"
AH=(-H "authorization: Bearer $TOKEN" -H "x-organization: $ACME")
curl -s -o /dev/null "${AH[@]}" -X PUT "$FS/raw?path=/plan.md" --data-binary v1
curl -s -o /dev/null "${AH[@]}" "${J[@]}" -X PATCH "$BASE/api/platform/organization/$ACME" -d '{"slug":"acme-corp"}'
expect "workspace follows the slug" yes "$([ -d "$DATA_DIR/workspaces/acme-corp" ] && [ ! -e "$DATA_DIR/workspaces/acme" ] && echo yes)"
expect "files survive the rename" v1 "$(curl -s "${AH[@]}" "$FS/raw?path=/plan.md")"

# --- trash, stars, recent
curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/T/keep.txt&parents=true" --data-binary one
curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/T/keep.txt" --data-binary two
curl -s -o /dev/null "${H[@]}" "${J[@]}" -X POST "$BASE/api/starred" -d '{"path":"/T/keep.txt","on":true}'
expect "to the trash" "True" "$(curl -s "${H[@]}" "${J[@]}" -X POST "$FS/delete" -d '{"paths":["/T"]}' | json "d['results'][0]['ok']")"
expect "gone from its folder" 404 "$(code "${H[@]}" "$FS/stat?path=/T")"
TID=$(curl -s "${H[@]}" "$BASE/api/trash" | json "d['items'][0]['id']")
expect "restored" "True" "$(curl -s "${H[@]}" "${J[@]}" -X POST "$BASE/api/trash/restore" -d "{\"ids\":[\"$TID\"]}" | json "d['results'][0]['ok']")"
expect "history survives the trash" 2 "$(curl -s "${H[@]}" "$FS/versions?path=/T/keep.txt" | json "len(d['versions'])")"
expect "star survives the trash" "/T/keep.txt" "$(curl -s "${H[@]}" "$BASE/api/starred" | json "d['entries'][0]['path']")"
curl -s -o /dev/null "${H[@]}" "${J[@]}" -X POST "$BASE/api/recent" -d '{"path":"/T/keep.txt"}'
expect "recent" "/T/keep.txt" "$(curl -s "${H[@]}" "$BASE/api/recent" | json "d['entries'][0]['path']")"
curl -s -o /dev/null "${H[@]}" "${J[@]}" -X POST "$FS/delete" -d '{"paths":["/T"]}'
expect "purge" 1 "$(curl -s "${H[@]}" "${J[@]}" -X POST "$BASE/api/trash/purge" -d '{"all":true}' | json "d['purged']")"

# --- versions: label, pin, as of
VID=$(curl -s "${H[@]}" "$FS/versions?path=/renamed.txt" | json "d['versions'][0]['id']")
expect "label and pin" "Final True" "$(curl -s "${H[@]}" "${J[@]}" -X PATCH "$FS/versions/$VID" -d '{"label":"Final","pinned":true}' | json "d['label'], d['pinned']" | tr -d '()' | tr -d ",'")"
expect "as of now" "renamed.txt" "$(curl -s "${H[@]}" "$FS/asof?path=/&at=$(date -u -d '+1 minute' +%Y-%m-%dT%H:%M:%SZ)" | json "' '.join(f['name'] for f in d['files'] if f['name']=='renamed.txt')")"

# --- search
curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/search-me.md" --data-binary "the zebracorn manifesto"
found=""
for _ in $(seq 50); do
  found=$(curl -s "${H[@]}" "$FS/../search?q=zebrac" | json "' '.join(h['path'] for h in d['hits'])")
  [ -n "$found" ] && break; sleep 0.1
done
expect "search finds a fresh save" "/search-me.md" "$found"
expect "search filters" "/search-me.md" "$(curl -s "${H[@]}" "$BASE/api/search?q=zebracorn+type:md+in:/" | json "' '.join(h['path'] for h in d['hits'])")"

# --- thumbnails
python3 - "$DATA_DIR/../t.png" <<'PY'
import struct, sys, zlib
w = h = 40
rows = b"".join(b"\x00" + bytes(v for x in range(w) for v in (x * 6, y * 6, 128)) for y in range(h))
ch = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(rows)) + ch(b"IEND", b""))
PY
curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/t.png" --data-binary @"$DATA_DIR/../t.png"
expect "image thumbnail" "200 image/png" "$(curl -s -o /dev/null -w '%{http_code} %{content_type}' "${H[@]}" "$FS/thumb?path=/t.png&size=128")"
expect "no thumbnail for text" 404 "$(code "${H[@]}" "$FS/thumb?path=/search-me.md")"

# --- events (SSE)
curl -sN "${H[@]}" "$BASE/api/events" >"$DATA_DIR/../events.txt" &
EV=$!
sleep 0.5
curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/evt.txt" --data-binary hi
sleep 0.5
kill $EV 2>/dev/null
expect "event stream" yes "$(grep -q '"path":"/evt.txt"' "$DATA_DIR/../events.txt" && echo yes)"

echo
if [ "$fails" = 0 ]; then echo "all API checks passed"; else echo "$fails API check(s) failed"; exit 1; fi
