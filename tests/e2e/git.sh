#!/usr/bin/env bash
# Repository browsing and authenticated Git clone/fetch. Run via run.sh.
set -euo pipefail

json() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
status() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
register() {
  curl -fsS -H 'Content-Type: application/json' -X POST "$BASE/api/platform/auth/register" \
    -d "{\"email\":\"$1\",\"password\":\"correct horse battery\"}" | json "d['token']"
}
owner=$(register git-owner@example.com)
viewer=$(register git-viewer@example.com)
owner_auth=(-H "Authorization: Bearer $owner")
org=$(curl -fsS "${owner_auth[@]}" -H 'Content-Type: application/json' \
  -d '{"name":"Git fixtures","slug":"git-fixtures"}' "$BASE/api/platform/organization" | json "d['id']")
owner_headers=("${owner_auth[@]}" -H "X-Organization: $org")
viewer_headers=(-H "Authorization: Bearer $viewer" -H "X-Organization: $org")
curl -fsS "${owner_headers[@]}" -H 'Content-Type: application/json' \
  -d '{"email":"git-viewer@example.com","role":"viewer"}' "$BASE/api/workspace/members" >/dev/null

repo="$DATA_DIR/workspaces/git-fixtures/Repo % tools"
git init -q -b main "$repo"
git -C "$repo" config user.name "Git Fixture"
git -C "$repo" config user.email "git@example.test"
printf '# Test repository\n' > "$repo/README.md"
printf 'first\nsecond\n' > "$repo/example.txt"
git -C "$repo" add .
git -C "$repo" commit -qm "Initial snapshot"
git -C "$repo" tag -a v1 -m "First release"
git -C "$repo" branch archive
printf 'first\nupdated\n' > "$repo/example.txt"
git -C "$repo" commit -qam "Update second line"

api="$BASE/api/fs/git?path=%2FRepo%20%25%20tools"
file="$api&item=example.txt"
remote="$BASE/git/$org/Repo%20%25%20tools.git"
info="$remote/info/refs?service=git-upload-pack"
test "$(curl -fsS "${viewer_headers[@]}" "$api" | json "d['readme']['name']")" = README.md
test "$(curl -fsS "${owner_headers[@]}" "$file&revision=refs/tags/v1" | json "d['text'].splitlines()[1]")" = second
test "$(curl -fsS "${owner_headers[@]}" "$file&view=blame" | json "len(d['hunks'])")" = 2
test "$(curl -fsS "${owner_headers[@]}" "$file&view=history" | json "len(d['commits'])")" = 2
test "$(curl -fsS "${owner_headers[@]}" "$file&view=compare&base=v1" | json "'+updated' in d['patch']")" = True

viewer_key=$(curl -fsS "${viewer_headers[@]}" -H 'Content-Type: application/json' \
  -d '{"name":"Git viewer fixture"}' "$BASE/api/platform/auth/apikeys" | json "d['api_key']")
test "$(status "$info")" = 401
test "$(status -H "X-Api-Key: $viewer_key" "$info")" = 200
test "$(status -H "X-Api-Key: $viewer_key" "$remote/info/refs?service=git-receive-pack")" = 404
curl -fsS "${owner_headers[@]}" -H 'Content-Type: application/json' \
  -d '{"path":"/Repo % tools/example.txt","subject":"role:viewer","access":"none"}' "$BASE/api/access/grants" >/dev/null
test "$(status "${viewer_headers[@]}" "$api")" = 404
test "$(status -H "X-Api-Key: $viewer_key" "$info")" = 404

owner_key=$(curl -fsS "${owner_headers[@]}" -H 'Content-Type: application/json' \
  -d '{"name":"Git owner fixture"}' "$BASE/api/platform/auth/apikeys" | json "d['api_key']")
export STILLA_GIT_AUTH="X-Api-Key: $owner_key"
checkout="$DATA_DIR/../git-checkout"
git --config-env=http.extraHeader=STILLA_GIT_AUTH clone --quiet "$remote" "$checkout"
cmp "$checkout/example.txt" "$repo/example.txt"
git -C "$checkout" remote add stilla "$remote"
printf 'third line\n' >> "$repo/example.txt"
git -C "$repo" commit -qam "Add third line"
git -C "$checkout" --config-env=http.extraHeader=STILLA_GIT_AUTH fetch --quiet stilla
test "$(git -C "$checkout" rev-parse stilla/main)" = "$(git -C "$repo" rev-parse main)"
echo "ok   Git snapshots, blame, history, compare, ACLs, clone and fetch"

ssh_port=$(curl -fsS "${owner_headers[@]}" "$api" | json "d['ssh']['port']")
credentials="$DATA_DIR/../ssh-credentials"
mkdir -p "$credentials"
ssh-keygen -q -t ed25519 -N '' -f "$credentials/key"
curl -fsS -c "$credentials/cookies" -H 'Content-Type: application/json' \
  -d '{"email":"git-owner@example.com","password":"correct horse battery"}' "$BASE/api/platform/auth/login" >/dev/null
csrf=$(awk '$6 == "apiplant_session_csrf" { print $7 }' "$credentials/cookies")
key_payload=$(python3 -c 'import json, sys; print(json.dumps({"label":"test key","key":sys.stdin.read().strip()}))' < "$credentials/key.pub")
keys="$BASE/api/settings/git-ssh"
ssh_url="ssh://git-fixtures@127.0.0.1:$ssh_port/Repo%20%25%20tools.git"
export GIT_SSH_COMMAND="ssh -o BatchMode=yes -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile=$credentials/known_hosts -i $credentials/key"
if git ls-remote "$ssh_url" >/dev/null 2>&1; then
  echo "Unexpected SSH access before uploading a key" >&2
  exit 1
fi
test "$(status -b "$credentials/cookies" -H 'Content-Type: application/json' -d "$key_payload" "$keys")" = 401
key_id=$(curl -fsS -b "$credentials/cookies" -H "X-CSRF-Token: $csrf" -H 'Content-Type: application/json' \
  -d "$key_payload" "$keys" | json "d['id']")
git clone --quiet "$ssh_url" "$credentials/checkout"
cmp "$credentials/checkout/example.txt" "$repo/example.txt"
git -C "$credentials/checkout" fetch --quiet
curl -fsS -b "$credentials/cookies" -H "X-CSRF-Token: $csrf" -X DELETE "$keys/$key_id"
if git ls-remote "$ssh_url" >/dev/null 2>&1; then
  echo "Unexpected SSH access after revoking the key" >&2
  exit 1
fi
echo "ok   SSH public-key authentication, clone, fetch and revocation"


curl -fsS "${owner_headers[@]}" -H 'Content-Type: application/json' -X PUT \
  -d '{"path":"/Repo % tools","password":"locked-repository"}' "$BASE/api/folder-password" >/dev/null
test "$(status -H "X-Api-Key: $owner_key" "$info")" = 404
echo "ok   Git cannot read a password-protected repository"
