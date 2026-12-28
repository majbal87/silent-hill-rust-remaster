#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# Windows' programs file taken for this tree, by one command, then a commit (tools/release/take-programs.sh is the Mac's):
#   bash tools/release/take-programs-windows.sh <programs.pack> <compiler> <records> <new work folder>
# This tree's own program is built and asked for every drawing program it can want (ask-programs-windows.sh; compiler and
# records: as tools/pack-app-windows.sh). The file holds them all, or nothing is written and a new one is due
# (tools/pack-programs/windows.sh). Then the pin tools/release/programs-made-from-windows.txt says: the file's sha256, and
# the number programs_source.py gives this tree. tools/pack-app-windows.sh packs that file with that source and no other.
# The walk over the menus' mixes begins at the settings in force, and what it names follows from them: begun with HDR Off
# it leaves out a thousand programs of HDR's that a player who turns it on wants. So it begins at app/inside/settings.txt
# (HDR on), as the file's making does. Begun at Look: Original with Smooth Off it names 8 more, which no file made so has.
# It uses the graphics card, 12 minutes and more: not while someone plays. CARGO_TARGET_DIR is kept to if given.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
no() { echo "take-programs-windows: $*: nothing changed" >&2; exit 1; }
[ $# = 4 ] || no "usage: bash tools/release/take-programs-windows.sh <programs.pack> <compiler> <records> <new work folder>"
pack=$1 compiler=$2 records=$3 work=$4
[ "$(head -c 8 "$pack")" = SHPROGS2 ] || no "$pack is not a programs file"
bash "$root/tools/fetch-compiler-windows.sh" --check "$compiler" || no "no compiler"
[ ! -e "$work" ] || no "$work is there already"
source=$(python -I "$root/tools/release/programs_source.py" "$root")
target=${CARGO_TARGET_DIR:-$root/target}
CARGO_TARGET_DIR=$(cygpath -m "$target") nice -n 5 cargo build --locked --release -p app --bin silent-hill-remaster --manifest-path "$root/Cargo.toml" >&2 || no "this tree does not build"
mkdir -p "$work/app"
cp "$(cygpath -u "$target")/release/silent-hill-remaster.exe" "$compiler/dxcompiler.dll" "$work/app/"
cp "$pack" "$work/app/programs.pack"
mkdir "$work/start" && cp "$root/app/inside/settings.txt" "$work/start/"
sha=$(sha256sum < "$work/app/programs.pack" | cut -d' ' -f1)
bash "$root/tools/release/ask-programs-windows.sh" "$work/app" "$records" "$work/start" "$work/asked" || no "the file does not hold every program this tree asks for"
[ "$source" = "$(python -I "$root/tools/release/programs_source.py" "$root")" ] || no "the drawing source changed while it was asked"
echo "$sha $source" > "$root/tools/release/programs-made-from-windows.txt"
echo "take-programs-windows: $sha, holding every program this tree asks for; pinned in tools/release/programs-made-from-windows.txt. Commit it." >&2
