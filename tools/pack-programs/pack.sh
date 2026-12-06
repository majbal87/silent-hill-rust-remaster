#!/bin/sh
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only
# Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
# https://github.com/majbal87/silent-hill-rust-remaster

# pack.sh BIN RECORDS APPDIR WORK OUT [JOBS]: the programs file OUT (the app's Contents/Resources/programs.pack) made
# from the very build it ships with (BIN, the app's own program, inside a bundle or not: only read; RECORDS, a prepared
# disc's records; APPDIR, an app folder with a settings file; WORK, a folder for the texts, a few GB while it runs).
#   1. Listed: list.sh, every program text the build can ask (every mix of settings the menus reach, as an HDR screen and
#      as a screen with no room above white, and the Brightness screen's small pictures' laying), from a copy of BIN with
#      no programs file beside it, so a file already in its bundle hides nothing; about 3 to 6 minutes a run on an M5.
#   2. Compiled: compile.sh, each text's first stage by Xcode's metal (about 0.1 s of a core a text; 25,600 texts
#      in about 45 minutes 2 at a time, about 9 minutes 6 at a time, on an M5).
#   3. Packed: the game's own --pack-programs (zstd with one dictionary: about a tenth of the libraries' size),
#      about a minute; then read back: a library not stamped macOS 14.0 stops it and leaves no file.
# A text listed twice under one key (a .clash file) is left out and said: that program is made as before.
# Every step that does not end well stops it, with no file made: a listing run that died or was cut by its clock
# (its texts would be short, and the file with them, silently), a text not compiled, the packing. Each listing run's
# whole output is kept in WORK/list-hdr.log and WORK/list-sdr.log.
# Needs Xcode's Metal toolchain. A game of the owner's open: do not run it (it uses the card for step 1).
# (No apostrophe inside a ${N:?words}: the shell reads it as a quote and takes every line up to the next one as the
# words. The first line below had one, "the app's program": the script then ran its last line alone.)
BIN=${1:?the program of the app}; RECORDS=${2:?the records}; APPDIR=${3:?an app folder}; WORK=${4:?a work folder}; OUT=${5:?the programs file}; JOBS=${6:-4}
HERE=$(cd "$(dirname "$0")" && pwd)
sh "$HERE/list.sh" "$BIN" "$RECORDS" "$APPDIR" "$WORK" || { echo "pack.sh: NO programs file made" >&2; exit 1; }
[ "$(ls "$WORK/texts" | grep -c '[.]clash$')" = 0 ] || echo "keys that stood for two texts: $(ls "$WORK/texts" | grep -c '[.]clash$') (left out)"
sh "$HERE/compile.sh" "$WORK/texts" "$JOBS" || { echo "pack.sh: not every text compiled: NO programs file made" >&2; exit 1; }
"$BIN" --pack-programs "$WORK/texts" --out "$OUT" || { echo "pack.sh: the packing failed: NO programs file made" >&2; exit 1; }
