#!/bin/sh
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# A new programs file taken into the release, by one command, then a commit:
#   sh tools/release/take-programs.sh <programs.pack> <its log.txt>
# The log is the one its making left (the lead's make-programs.sh): it must end well, name this file and the commit it was
# made from. That commit's drawing source must be this tree's (programs_source.py). Then the two pins are written:
# carried.sha256 (the programs.pack line alone; the grounding's lines stay) and programs-made-from.txt.
# A later change of the drawing code that reaches no program (a number, a test) makes another number: then the file is kept
# only on proof. With PREPARED=<an app folder of its own with a prepared game: ask-programs.sh> this tree's program is built and
# asked for every drawing program it can want; the file must hold them all, and the pin is this tree's number.
# Run in the working project (the commit is looked up in its git). It reads the file and the log, and changes only the two pins.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
pack=${1:?usage: sh tools/release/take-programs.sh <programs.pack> <its log.txt>}
log=${2:?usage: sh tools/release/take-programs.sh <programs.pack> <its log.txt>}
no() { echo "take-programs: $1: nothing changed" >&2; exit 1; }
[ "$(head -c 8 "$pack")" = SHPROGS2 ] || no "$pack is not a programs file"
tail -1 "$log" | grep -q ' end ok$' || no "$log does not end with \"end ok\""
sha=$(shasum -a 256 < "$pack" | cut -d' ' -f1)
line=$(grep ' programs\.pack [0-9a-f]\{16\}, ' "$log" | tail -1)
[ "$(echo "$line" | sed 's/.* programs\.pack \([0-9a-f]\{16\}\), .*/\1/')" = "$(echo "$sha" | cut -c1-16)" ] || no "$log is not this file's log ($sha)"
# The program built again since, with the file kept (RELINK), is said on the file's own line: "made at <commit>".
commit=$(echo "$line" | sed -n 's/.*; made at \([0-9a-f]*\),.*/\1/p')
[ -n "$commit" ] || commit=$(sed -n 's/.*, commit \([0-9a-f]*\), files changed since: 0$/\1/p' "$log" | tail -1)
[ -n "$commit" ] || no "$log names no clean commit"
was=$(mktemp -d); trap 'rm -rf "${was:?}"' EXIT
git -C "$root" archive "$commit" engine/gpu/src vendor Cargo.lock | tar -x -C "$was"
from=$(python3 -I "$root/tools/release/programs_source.py" "$was")
here=$(python3 -I "$root/tools/release/programs_source.py" "$root")
how="made from $commit, the same drawing source"
if [ "$from" != "$here" ]; then
  [ -n "${PREPARED:-}" ] || no "the file was made from $commit, whose drawing source is not this tree's. Make it again, or give PREPARED to have this tree's program asked"
  RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--remap-path-prefix=$HOME=/builder" cargo build --release -p app --manifest-path "$root/Cargo.toml" >&2 || no "this tree does not build"
  sh "$root/tools/release/ask-programs.sh" "$root/target/release/silent-hill-remaster" "$pack" "$PREPARED" "$was/asked.log" || no "the file does not hold every program this tree asks for"
  how="made from $commit; the drawing source changed since, and this tree's program found every one it can ask for in it"
fi
list="$root/tools/release/carried.sha256"
[ "$(grep -c '^[0-9a-f]\{64\}  programs\.pack$' "$list")" = 1 ] || no "$list has not one programs.pack line"
sed "s/^[0-9a-f]\{64\}  programs\.pack\$/$sha  programs.pack/" "$list" > "$was/list"
cat "$was/list" > "$list"
echo "$sha $here" > "$root/tools/release/programs-made-from.txt"
echo "take-programs: $sha, $how; pinned in carried.sha256 and programs-made-from.txt. Commit the two." >&2
