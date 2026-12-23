#!/bin/sh
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# The two files the release app carries that are not made from the source, taken from this version's image as built on a
# Mac (tools/release/build.sh, the same commit) and checked file by file (tools/release/check-carried.sh):
# - programs.pack: every drawing program of the game (our own shaders) compiled ahead to its first stage, so a player's
#   Mac makes only the second (tools/pack-programs). Made from a build that is run with a prepared disc, on the
#   graphics card: a GitHub runner has neither.
# - inside/records: the finished grounding of every room and still object (grounding/, grounding-objects/, their
#   version stamps) and converted.txt (the converter's version and the disc's size and checksum: no path, no name),
#   traced once from the player's own disc by the app on the graphics card. A runner has no disc, and the game's data is
#   never put on one.
# Which version made which: the grounding and converted.txt are Version 1.4's byte for byte (1.5 carried them too, and
# 1.5.1 does); the programs file is made anew whenever the drawing changed (1.5.1's own).
# Where the image is: this version's own release (app/macos/VERSION names it). Before GitHub's first build of a version
# the Mac's image is put on that release while it is still a draft (a draft is read with the run's token, by gh; a
# published release by its address); once GitHub's own image has replaced it there (it holds the same two files), a later
# build takes them from that. The image itself is not pinned, since either serves: every file taken from it is.
# usage: sh tools/release/fetch-carried.sh <folder>    makes <folder>/programs.pack and <folder>/records/
#        CARRIED_IMAGE=<a copy of the image> takes that copy instead of downloading it (checked the same way).
set -e
root=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:?usage: sh tools/release/fetch-carried.sh <folder>}
version=$(tr -d ' \n' < "$root/app/macos/VERSION")
tag=v$version
name=Silent-Hill-Rust-Remaster-$version.dmg
repo=${GH_REPO:-majbal87/silent-hill-rust-remaster}
url=https://github.com/$repo/releases/download/$tag/$name
mkdir -p "$out"
image=${CARRIED_IMAGE:-$out/$name}
if [ -z "$CARRIED_IMAGE" ]; then
  if [ -n "$GH_TOKEN" ] && command -v gh >/dev/null 2>&1; then
    echo "fetch-carried: $name from the release $tag (a draft too), by gh" >&2
    gh release download "$tag" -R "$repo" -p "$name" -O "$image" --clobber
  else
    echo "fetch-carried: downloading $url" >&2
    curl -fsSL --retry 3 -o "$image" "$url"
  fi
fi
echo "fetch-carried: Version $version's image, sha256 $(shasum -a 256 "$image" | cut -d' ' -f1) (not pinned: each file taken from it is)" >&2
mount=$(mktemp -d)
ended() { hdiutil detach "$mount" -quiet 2>/dev/null || true; rmdir "$mount" 2>/dev/null || true; }
trap ended EXIT
hdiutil attach -quiet -nobrowse -readonly -noverify -mountpoint "$mount" "$image"
from="$mount/Silent Hill Rust Remaster.app/Contents/Resources"
rm -rf "$out/records" "$out/programs.pack"
cp "$from/programs.pack" "$out/programs.pack"
cp -R "$from/inside/records" "$out/records"
ended; trap - EXIT
[ -z "$CARRIED_IMAGE" ] && rm -f "$image"
sh "$root/tools/release/check-carried.sh" "$out"
echo "fetch-carried: NOT BUILT HERE, CARRIED: the precompiled drawing programs (programs.pack, $(shasum -a 256 "$out/programs.pack" | cut -c1-16)...) and the grounding traced from the disc (records/, $(du -sh "$out/records" | cut -f1)), from Version $version's image built on a Mac" >&2
