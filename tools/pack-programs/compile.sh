#!/bin/sh
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only
# Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
# https://github.com/majbal87/silent-hill-rust-remaster

# compile.sh DIR [JOBS]: every program text in DIR (<key>.metal, listed by the game with SH_PROGRAMS=dump:DIR) compiled
# ahead into DIR/<key>.metallib, the first compile stage, with Xcode's metal. The options are the game's own compile's
# (Metal 3.1, invariance preserved) and two that make the result serve every Mac as the Mac's own compile would:
# -fno-discard-value-names (the names the Mac's own compile keeps; without them the finished GPU code differs) and a
# macOS 14 minimum (so every macOS the game runs on loads it). Texts already compiled are left; run it again to go on.
# Ends in an error unless every text is compiled: a programs file made of a folder short of some would lack those
# programs, silently (a compile that was stopped, or a text that does not compile: its error is in <key>.err).
# About 0.1 s of one core a text at normal priority (measured, M5), ten times that at background priority.
# compile.sh --one METAL DIR KEY: the one text KEY of DIR, with the compiler METAL.
if [ "$1" = --one ]; then
  cd "$3" || exit 2
  [ -s "$4.metallib" ] && exit 0
  "$2" -std=metal3.1 -fpreserve-invariance -fno-discard-value-names -mmacosx-version-min=14.0 -w -o "$4.tmp.metallib" "$4.metal" 2>"$4.err" && mv "$4.tmp.metallib" "$4.metallib"
  [ -s "$4.err" ] || rm -f "$4.err"
  exit 0
fi
DIR=${1:?the folder of texts}; JOBS=${2:-4}
METAL=$(xcrun -sdk macosx -f metal) || { echo "no metal compiler: install Xcode's Metal toolchain"; exit 2; }
ls "$DIR" | grep '[.]metal$' | sed 's/[.]metal$//' | xargs -P "$JOBS" -n 1 sh "$0" --one "$METAL" "$DIR"
X=$?
# (A compile cut short leaves <key>.tmp.metallib: not a compiled text.)
T=$(ls "$DIR" | grep -c '[.]metal$'); C=$(ls "$DIR" | grep '[.]metallib$' | grep -vc '[.]tmp[.]metallib$')
echo "compiled $C of $T texts; not compiled: $(ls "$DIR" | grep -c '[.]err$'); two texts under one key: $(ls "$DIR" | grep -c '[.]clash$')"
if [ "$X" -ne 0 ] || [ "$C" != "$T" ]; then
  echo "compile.sh: $((T - C)) of $T texts not compiled (the compiling ended with $X): make no programs file of $DIR; run it again to go on" >&2
  exit 1
fi
