#!/bin/bash
# F7 setup: builds the two blog apps (loco-orm "c2" and old Loco + SeaORM "sea") from the sources
# committed under apps/, next to the scripts that time them. No Loco generator is needed: the apps are the
# `loco new` blog starter (posts, comments, tags, users, auth) with its generated migrations.
#   usage: setup.sh [dir]     dir defaults to ${TMPDIR:-/tmp}/f7-work (created)
#   then:  <dir>/f7.sh        warms both apps, then 5 interleaved add-column pairs, prints both medians
# Needs rustc 1.98 (rustup toolchain `1.98`; F7_TOOLCHAIN=<name> overrides), network for crates.io, 4 cores
# for the numbers in F7-addcol.md. c2 builds against this checkout's loco-rs; sea against crates.io's loco-rs 1.4 + sea-orm 2.0.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
S=$(realpath -m "${1:-${S:-${TMPDIR:-/tmp}/f7-work}}")
mkdir -p "$S"
for app in c2 sea; do
  rm -rf "${S:?}/$app"
  cp -a "$here/apps/$app" "$S/$app"
done
sed -i "s#@LOCO@#$repo#" "$S/c2/Cargo.toml"
cp "$here/f7.sh" "$here/edit.sh" "$here/cargo.sh" "$S/"
chmod +x "$S"/*.sh
echo "F7 apps ready in $S (loco checkout $repo, $(git -C "$repo" rev-parse --short HEAD))"
echo "run: $S/f7.sh"
