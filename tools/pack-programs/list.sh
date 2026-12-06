#!/bin/sh
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only
# Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
# https://github.com/majbal87/silent-hill-rust-remaster

# list.sh BIN RECORDS APPDIR WORK: the pack step's listing (pack.sh step 1, also run alone): every program text the
# build BIN can ask, with its facts, into WORK/texts (<key>.metal and .info). The game run headless twice, as an HDR
# screen and as a screen with no room above white, each asking every mix of settings the menus reach (EVERY_MIX=list)
# and the Brightness screen's small pictures' laying; every program's text goes to WORK/texts (SH_PROGRAMS=dump), only
# the run's own compiled. About 3 to 6 minutes a run on an M5. Each run's whole output: WORK/list-hdr.log, list-sdr.log.
# It runs a copy of BIN that has no programs file beside it (WORK/listing/MacOS): the game names the file in its own
# bundle (../Resources/programs.pack beside its program), and with a file named the listing writes only the programs
# that file lacks, so a build inside a bundle carrying a file (tools/dev-app.sh puts the last one in) listed short,
# silently. BIN itself is only read.
# Stops with an error, the texts not to be packed: a run that died or was cut by its clock (its texts would be short,
# and the file with them, silently), or a build whose listing does not reach the small pictures (before Version 1.3).
# Needs the graphics card: a game of the owner's open, do not run it.
# (No apostrophe inside a ${N:?words}: the shell reads it as a quote.)
BIN=${1:?the program of the app}; RECORDS=${2:?the records}; APPDIR=${3:?an app folder}; WORK=${4:?a work folder}
[ -f "$BIN" ] || { echo "list.sh: no program at $BIN" >&2; exit 2; }
L="$WORK/listing"
rm -rf "$L" && mkdir -p "$L/MacOS" "$WORK/texts" "$WORK/out" || exit 2
cp -p "$BIN" "$L/MacOS/silent-hill-remaster" || exit 2
for HDR in "--hdr 4" ""; do
  LOG="$WORK/list-sdr.log"; [ -n "$HDR" ] && LOG="$WORK/list-hdr.log"
  SH_PROGRAMS="dump:$WORK/texts" EVERY_MIX=list perl -e 'alarm shift; exec @ARGV' 1500 "$L/MacOS/silent-hill-remaster" --headless --out "$WORK/out" --app-dir "$APPDIR" --records "$RECORDS" \
    --size 2704x1696 --screen-hz 120 $HDR --deadline-secs 1400 --frames 600 --at 590 > "$LOG" 2>&1
  e=$?
  grep -E '^\[every-mix\]|^\[programs\]|^\[app\]' "$LOG"
  # The run ends by itself, with exit 0, right after its line "[every-mix] every program text listed ... and the small
  # pictures' laying". Anything else (it died, its clock or the alarm cut it, the game's own deadline came first) left
  # the texts short.
  if [ $e -ne 0 ] || ! grep -q '^\[every-mix\] every program text listed' "$LOG"; then
    echo "list.sh: the listing run as ${HDR:-a screen with no room above white} did not list every program text (exit $e; its output: $LOG)" >&2
    exit 1
  fi
  if ! grep -q "^\[every-mix\] every program text listed.*the small pictures' laying" "$LOG"; then
    echo "list.sh: this build does not list the Brightness screen's small pictures' laying (a build before Version 1.3): its texts are short" >&2
    exit 1
  fi
done
rm -rf "$L"
echo "listed: $(ls "$WORK/texts" | grep -c '[.]metal$') program texts in $WORK/texts; keys that stood for two texts: $(ls "$WORK/texts" | grep -c '[.]clash$')"
