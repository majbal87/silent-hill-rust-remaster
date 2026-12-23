#!/bin/sh
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# The carried folder (programs.pack and records/) is this version's own, or the build stops. Two questions:
# 1. Is every file the pinned one, and none more? (tools/release/carried.sha256)
# 2. Was the pinned programs file made for this source? (tools/release/programs-made-from.txt: the file's sha256 and the
#    number programs_source.py gives for the source it was made from, or was proved whole for.) A file of an earlier version reads back whole
#    (--check-programs) and is only slower: nearly every program is then made on the player's Mac at the first start, and
#    nothing says so. That is how Version 1.4's file nearly went into 1.5.1.
# usage: sh tools/release/check-carried.sh <carried folder>
# Both are written by one command when a new programs file is made: tools/release/take-programs.sh.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
carried=${1:?usage: sh tools/release/check-carried.sh <carried folder>}
list="$root/tools/release/carried.sha256"
( cd "$carried" && sed 's#  inside/records/#  records/#' "$list" | shasum -a 256 -c --quiet - >&2 ) \
  || { echo "check-carried: a file in $carried is not the pinned one (tools/release/carried.sha256)" >&2; exit 1; }
listed=$(wc -l < "$list" | tr -d ' ')
found=$(( $(find "${carried:?}/records" -type f | wc -l) + 1 ))
[ "$found" = "$listed" ] || { echo "check-carried: $found files carried, $listed listed" >&2; exit 1; }
pinned=$(sed -n 's/^\([0-9a-f]\{64\}\)  programs\.pack$/\1/p' "$list")
read -r file source < "$root/tools/release/programs-made-from.txt"
here=$(python3 -I "$root/tools/release/programs_source.py" "$root")
[ "$file" = "$pinned" ] || { echo "check-carried: programs-made-from.txt speaks of another programs file ($file) than the pinned one ($pinned): tools/release/take-programs.sh" >&2; exit 1; }
[ "$source" = "$here" ] || { echo "check-carried: the programs file is not known to be this source's own: it was taken for $source, this tree is $here. tools/release/take-programs.sh takes it, or a new one (tools/pack-programs/pack.sh)" >&2; exit 1; }
echo "check-carried: $listed files, each its pinned sha256; the programs file $(echo "$pinned" | cut -c1-16)... this very drawing source's own ($(echo "$here" | cut -c1-16)...)" >&2
