#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# Does the packed app's programs file hold every drawing program the app can ask for? tools/release/ask-programs.sh for
# Windows, in Git Bash: the packed program itself (a copy of it, with no programs file beside, so that it writes every
# program down) asked for every mix of settings the menus reach, as an HDR screen and as
# a normal one, with no window; each program's key then looked up in the file's index. One missing is an error. It uses
# the graphics card (6 minutes a run on a quiet PC, more on a busy one): not while someone plays.
# usage: bash tools/release/ask-programs-windows.sh <the packed app folder> <records> <app folder> <new work folder>
#   records: a prepared game (only read); app folder: one of its own with a settings.txt (a copy, never a player's).
set -euo pipefail
app=$(cygpath -m "${1:?the packed app folder}") records=$(cygpath -m "${2:?the records}") own=$(cygpath -m "${3:?an app folder}") work=${4:?a new work folder}
[ ! -e "$work" ] || { echo "ask-programs-windows: $work is there already" >&2; exit 1; }
mkdir -p "$work/out"; work=$(cygpath -ma "$work")
mkdir "$work/asking"; cp "$app"/*.exe "$work/asking/asking.exe"; cp "$app/dxcompiler.dll" "$work/asking/"
program="$work/asking/asking.exe"
for hdr in "--hdr 4" ""; do
  log="$work/asked${hdr:+-hdr}.log"
  SH_SILENT=1 SH_CARD=d3d12 SH_PROGRAMS="dump:$work/keys" EVERY_MIX=list timeout 3000 "$program" --headless --out "$work/out" \
    --app-dir "$own" --records "$records" --size 2704x1696 --screen-hz 120 $hdr --deadline-secs 2900 --frames 600 --at 590 > "$log" 2>&1 \
    || { echo "ask-programs-windows: the asking run did not end well ($log)" >&2; exit 1; }
  grep -q '^\[every-mix\] every program text listed' "$log" || { echo "ask-programs-windows: not every mix was asked ($log)" >&2; exit 1; }
done
python -I - "$work/keys" "$app/programs.pack" >&2 <<'END'
import os, struct, sys
asked = {n[:-5] for n in os.listdir(sys.argv[1]) if n.endswith(".hlsl")}
with open(sys.argv[2], "rb") as f:
    count, dictionary = struct.unpack("<II", f.read(16)[8:])
    f.seek(16 + dictionary)
    held = {"%032x" % int.from_bytes(f.read(40)[:16], "little") for _ in range(count)}
lacks = asked - held
print("ask-programs-windows: the app can ask for %d drawing programs; the file holds %d, and lacks %d of them" % (len(asked), len(held), len(lacks)))
sys.exit(1 if lacks or not asked else 0)
END
