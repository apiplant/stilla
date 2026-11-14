#!/usr/bin/env bash
# Build an installed plugin and pack it for Admin → Plugins → Install:
#   scripts/package-plugin.sh examples/plugins/podcast-rss [--debug]
# Writes target/plugins/<id>-<version>.tar.gz (plugin.toml + the library).
set -euo pipefail
cd "$(dirname "$0")/.."
dir="${1:?usage: $0 <plugin folder> [--debug]}"
profile=release; flag=--release
[ "${2:-}" = --debug ] && { profile=debug; flag=; }
crate=$(sed -n 's/^name = "\(.*\)"/\1/p' "$dir/Cargo.toml" | head -1)
id=$(sed -n 's/^id = "\(.*\)"/\1/p' "$dir/plugin.toml" | head -1)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$dir/plugin.toml" | head -1)
lib=$(sed -n 's/^library = "\(.*\)"/\1/p' "$dir/plugin.toml" | head -1)
cargo build $flag -q -p "$crate"
stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$id"
cp "$dir/plugin.toml" "$stage/$id/"
cp "target/$profile/$lib" "$stage/$id/"
mkdir -p target/plugins
tar -czf "target/plugins/$id-$version.tar.gz" -C "$stage" "$id"
echo "target/plugins/$id-$version.tar.gz"
