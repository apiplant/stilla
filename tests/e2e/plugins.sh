#!/usr/bin/env bash
# Installed plugins and mounts (doc 03, doc 02); run through run.sh, which
# installs the podcast-rss example into $DATA_DIR/plugins before starting.
set -uo pipefail
fails=0
pass() { echo "ok   $1"; }
fail() { echo "FAIL $1: $2"; fails=$((fails + 1)); }
expect() { if [ "$2" = "$3" ]; then pass "$1"; else fail "$1" "expected [$2], got [$3]"; fi; }
json() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
J=(-H 'content-type: application/json')

TOKEN=$(curl -s -X POST "$BASE/api/platform/auth/register" "${J[@]}" \
  -d '{"email":"pod@example.com","password":"correct horse battery"}' | json "d['token']")
ORG=$(curl -s "$BASE/api/platform/organization" -H "authorization: Bearer $TOKEN" | json "d[0]['id']")
H=(-H "authorization: Bearer $TOKEN" -H "x-organization: $ORG")
FS="$BASE/api/fs"

# A feed and its episodes, served locally (the server allows private
# addresses only because run.sh sets STILLA_DOWNLOADS_ALLOW_PRIVATE=1).
SITE=$(mktemp -d)
head -c 300000 /dev/urandom >"$SITE/ep1.mp3"
PORT=$((20000 + RANDOM % 20000))
cat >"$SITE/feed.xml" <<XML
<?xml version="1.0"?><rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"><channel>
<title>Local Show</title>
<item><title>Pilot</title><pubDate>Mon, 04 Nov 2024 10:00:00 +0000</pubDate>
<enclosure url="http://127.0.0.1:$PORT/ep1.mp3" length="300000" type="audio/mpeg"/><itunes:duration>12:00</itunes:duration></item>
</channel></rss>
XML
(cd "$SITE" && exec python3 -m http.server "$PORT" --bind 127.0.0.1 >/dev/null 2>&1) &
WEB=$!
trap 'kill $WEB 2>/dev/null; rm -rf "$SITE"' EXIT
for _ in $(seq 40); do curl -sf -o /dev/null "http://127.0.0.1:$PORT/feed.xml" && break; sleep 0.25; done

expect "mount providers include the installed plugin's" "True" \
  "$(curl -s "${H[@]}" "$BASE/api/mounts/providers" | json "any(p['id']=='podcast-rss' for p in d['providers'])")"
expect "a member is not an instance admin" 403 "$(code "${H[@]}" "$BASE/api/admin/plugins")"

expect "a mount is a file" 201 "$(code "${H[@]}" -X PUT "$FS/raw?path=/Podcasts.mount" \
  --data-binary "provider = \"podcast-rss\"
feeds = [\"http://127.0.0.1:$PORT/feed.xml\"]")"
expect "it shows a folder next to it" "inode/x-stilla-mount" \
  "$(curl -s "${H[@]}" "$FS/list?path=/" | json "[e['mime'] for e in d['entries'] if e['name']=='Podcasts'][0]")"
expect "the folder lists the feed's episodes" "2024-11-04 Pilot.mp3" \
  "$(curl -s "${H[@]}" "$FS/list?path=/Podcasts" | json "d['entries'][0]['name']")"
EP="$FS/raw?path=/Podcasts/2024-11-04%20Pilot.mp3"
expect "an episode streams with ranges" 206 "$(code "${H[@]}" -H 'range: bytes=100-199' "$EP")"
expect "the right bytes" "$(tail -c +101 "$SITE/ep1.mp3" | head -c 100 | md5sum)" \
  "$(curl -s "${H[@]}" -H 'range: bytes=100-199' "$EP" | md5sum)"
expect "stat inside a mount" 300000 "$(curl -s "${H[@]}" "$FS/stat?path=/Podcasts/2024-11-04%20Pilot.mp3" | json "d['size']")"
expect "mounts are read-only" 403 "$(code "${H[@]}" -X PUT "$FS/raw?path=/Podcasts/new.txt" --data-binary x)"
expect "no folder can be made in one" 403 "$(code "${H[@]}" "${J[@]}" -X POST "$FS/mkdir" -d '{"path":"/Podcasts/x"}')"
expect "an unknown provider is a clear error" 404 "$(
  curl -s -o /dev/null "${H[@]}" -X PUT "$FS/raw?path=/Nope.mount" --data-binary 'provider = "nope"'
  code "${H[@]}" "$FS/list?path=/Nope")"

# The mount table: a workspace admin mounts a folder anywhere, no file needed.
expect "a mount in the table" 201 "$(code "${H[@]}" "${J[@]}" -X POST "$BASE/api/mounts" \
  -d "{\"path\":\"/Shows\",\"provider\":\"podcast-rss\",\"settings\":\"feeds = [\\\"http://127.0.0.1:$PORT/feed.xml\\\"]\"}")"
expect "it shows in its folder" "inode/x-stilla-mount" \
  "$(curl -s "${H[@]}" "$FS/list?path=/" | json "[e['mime'] for e in d['entries'] if e['name']=='Shows'][0]")"
expect "and lists the feed" "2024-11-04 Pilot.mp3" "$(curl -s "${H[@]}" "$FS/list?path=/Shows" | json "d['entries'][0]['name']")"
expect "the table lists it" "/Shows" "$(curl -s "${H[@]}" "$BASE/api/mounts" | json "d['mounts'][0]['path']")"
expect "an existing folder cannot be mounted over" 409 "$(code "${H[@]}" "${J[@]}" -X POST "$BASE/api/mounts" -d '{"path":"/Podcasts.mount","provider":"podcast-rss"}')"
expect "unmounted" 200 "$(code "${H[@]}" -X DELETE "$BASE/api/mounts?path=/Shows")"
expect "and gone" 404 "$(code "${H[@]}" "$FS/list?path=/Shows")"

# The instance admin turns the plugin off: its mounts stop at once.
$STILLA_ADMIN grant pod@example.com || fail "admin grant" "see above"
TOKEN=$(curl -s -X POST "$BASE/api/platform/auth/login" "${J[@]}" \
  -d '{"email":"pod@example.com","password":"correct horse battery"}' | json "d['token']")
H=(-H "authorization: Bearer $TOKEN" -H "x-organization: $ORG")
expect "the admin sees installed plugins" "True" \
  "$(curl -s "${H[@]}" "$BASE/api/admin/plugins" | json "[p['loaded'] for p in d['installed'] if p['id']=='podcast-rss'][0]")"
expect "turned off" 200 "$(code "${H[@]}" "${J[@]}" -X POST "$BASE/api/admin/plugins/podcast-rss/enable" -d '{"on":false}')"
expect "its mount refuses" 403 "$(code "${H[@]}" "$FS/list?path=/Podcasts&fresh=true")"
expect "turned on again" 200 "$(code "${H[@]}" "${J[@]}" -X POST "$BASE/api/admin/plugins/podcast-rss/enable" -d '{"on":true}')"
expect "and it lists again" 200 "$(code "${H[@]}" "$FS/list?path=/Podcasts&fresh=true")"
expect "an archive without plugin.toml is refused" 400 \
  "$(echo nope | gzip | code "${H[@]}" -X POST --data-binary @- "$BASE/api/admin/plugins/install")"

if [ "$fails" -gt 0 ]; then
  echo "$fails plugin tests FAILED"
  exit 1
fi
echo "plugin tests passed"
