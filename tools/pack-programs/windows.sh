#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# windows.sh EXE RECORDS APPDIR WORK OUT: Windows' programs file OUT (programs.pack beside the game's .exe), made from the
# very build it ships with, as pack.sh makes the Mac's. Run in Git Bash. EXE, the game's program with dxcompiler.dll and
# dxil.dll beside it (or an installed Windows SDK); RECORDS, a prepared game (only read); APPDIR, an app folder with a
# settings file; WORK, a new folder for the texts.
#   1. Listed: every Direct3D 12 program the build can ask (every mix of settings the menus reach, as an HDR screen and as
#      one with no room above white, and the Brightness screen's small pictures' laying), from a copy of EXE with no
#      programs file beside it.
#   2. Compiled: each text by Microsoft's compiler (EXE --compile-programs, all but one of the processor's threads).
#   3. Packed: EXE --pack-programs, then read back: a program not signed by the compiler stops it and leaves no file.
# Every step that does not end well stops it, with no file made. It uses the graphics card: not while a game is played.
set -u
EXE=${1:?the program}; RECORDS=${2:?the records}; APPDIR=${3:?an app folder}; WORK=${4:?a work folder}; OUT=${5:?the programs file}
fail() { echo "windows.sh: $*: NO programs file made" >&2; exit 1; }
[ -f "$EXE" ] || fail "no program at $EXE"
[ ! -e "$WORK/texts" ] || fail "$WORK/texts is there already (a new work folder each time)"
mkdir -p "$WORK/listing" "$WORK/texts" "$WORK/out" || fail "no work folder"
cp "$EXE" "$WORK/listing/listing.exe" || fail "no copy to list with"
for dll in dxcompiler.dll dxil.dll; do [ -f "$(dirname "$EXE")/$dll" ] && cp "$(dirname "$EXE")/$dll" "$WORK/listing/"; done
for HDR in "--hdr 4" ""; do
  LOG="$WORK/list-sdr.log"; [ -n "$HDR" ] && LOG="$WORK/list-hdr.log"
  # shellcheck disable=SC2086
  SH_CARD=d3d12 SH_PROGRAMS="dump:$WORK/texts" EVERY_MIX=list timeout 1500 "$WORK/listing/listing.exe" --headless --out "$WORK/out" --app-dir "$APPDIR" \
    --records "$RECORDS" --size 2704x1696 --screen-hz 120 $HDR --deadline-secs 1400 --frames 600 --at 590 > "$LOG" 2>&1 || fail "the listing died or was cut ($LOG)"
  grep -q "^\[every-mix\] every program text listed.*the small pictures' laying" "$LOG" || fail "not every program was listed ($LOG)"
done
echo "listed: $(ls "$WORK/texts" | grep -c '[.]hlsl$') texts; keys that stood for two: $(ls "$WORK/texts" | grep -c '[.]clash$')"
"$EXE" --compile-programs "$WORK/texts" || fail "not every text compiled"
"$EXE" --pack-programs "$WORK/texts" --out "$OUT" || fail "the packing failed"
