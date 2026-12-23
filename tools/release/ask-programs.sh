#!/bin/sh
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# Does a programs file hold every drawing program an app can ask for? Asked of the app itself: run without a window for
# every mix of settings the menus reach, as an HDR screen and as a normal one, each program written down by its key
# (EVERY_MIX=list, SH_PROGRAMS=dump) and looked up in the file's index. One missing is an error. Uses the graphics card,
# 3 to 6 minutes a run on a quiet M5: not while someone plays.
# usage: sh tools/release/ask-programs.sh <the app's program> <programs.pack> <prepared> <log>
#   prepared: an app folder of its own: settings.txt, saves/ and data/ (a copy, never a player's).
set -eu
program=${1:?the program}; pack=${2:?programs.pack}; prepared=${3:?a prepared app folder}; log=${4:?a log file}
asks=$(mktemp -d); trap 'rm -rf "${asks:?}"' EXIT
for hdr in "--hdr 4" ""; do
  SH_SILENT=1 SH_PROGRAMS="dump:$asks/keys" EVERY_MIX=list perl -e 'alarm shift; exec @ARGV' 3000 "$program" --headless --out "$asks/out" \
    --app-dir "$prepared" --records "$prepared/data" --size 2704x1696 --screen-hz 120 $hdr --deadline-secs 2900 --frames 600 --at 590 > "$log" 2>&1 \
    || { echo "ask-programs: the asking run did not end well ($log)" >&2; exit 1; }
  grep -q '^\[every-mix\] every program text listed' "$log" || { echo "ask-programs: not every mix was asked ($log)" >&2; exit 1; }
done
python3 -I - "$asks/keys" "$pack" >&2 <<'END'
import os, struct, sys
asked = {n[:-6] for n in os.listdir(sys.argv[1]) if n.endswith(".metal")}
with open(sys.argv[2], "rb") as f:
    count, dictionary = struct.unpack("<II", f.read(16)[8:])
    f.seek(16 + dictionary)
    held = {"%032x" % int.from_bytes(f.read(40)[:16], "little") for _ in range(count)}
lacks = asked - held
print("ask-programs: the app can ask for %d drawing programs; the file holds %d, and lacks %d of them" % (len(asked), len(held), len(lacks)))
sys.exit(1 if lacks or not asked else 0)
END
