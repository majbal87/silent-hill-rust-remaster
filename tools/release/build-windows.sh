#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# The Windows release made from this commit: the folder and its zip (tools/pack-app-windows.sh) and the setup file
# (tools/pack-installer-windows.sh). The same script on a GitHub runner (.github/workflows/release-windows.yml) and on a PC.
# usage: bash tools/release/build-windows.sh <out folder> <carried folder> <compiler folder> <env.sh> <ISCC.exe>
#   carried: tools/release/fetch-carried-windows.sh; compiler: tools/fetch-compiler-windows.sh; env.sh:
#   tools/release/toolchain-windows.sh. CARGO_TARGET_DIR, PACK_FULL_SPEED, PREPARED: as tools/pack-app-windows.sh.
# Makes in <out>: the zip, the setup file, the source (…-Windows-source.zip: the commit's own files, git archive) and
# contents.sha256 (every file of the folder, then those three), for comparing two builds file by file.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
[ $# = 5 ] || { sed -n 4p "$0" >&2; exit 1; }
mkdir -p "$1"; out=$(cd "$1" && pwd) carried=$2 compiler=$3 iscc=$5
. "$4"
unset RUSTFLAGS CFLAGS CL _CL_ LINK _LINK_
export CARGO_INCREMENTAL=0
[ -z "$(git -C "$root" status --porcelain --untracked-files=no)" ] || echo "build-windows: NOTE: the tree has changes not committed" >&2
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct)}
echo "build-windows: commit $(git -C "$root" rev-parse HEAD), its day $(date -u -d "@$SOURCE_DATE_EPOCH" '+%Y-%m-%d %H:%M:%S UTC')" >&2
echo "build-windows: $(rustc --version); $(cl.exe 2>&1 | head -1 | tr -d '\r'); $(python --version); zlib $(python -c 'import zlib; print(zlib.ZLIB_RUNTIME_VERSION)' | tr -d '\r')" >&2
zip=$(bash "$root/tools/pack-app-windows.sh" "$out" "$carried/records" "$carried/programs.pack" "$compiler" | tail -1)
name=$(sed -n 's/^const APP_NAME: &str = "\(.*\)";\r\{0,1\}$/\1/p' "$root/app/src/main.rs")
setup=$(bash "$root/tools/pack-installer-windows.sh" "$out/$name" "$out" "$iscc" | tail -1)
source="$out/$(basename "$zip" .zip)-source.zip"
# (UTC, and the files as they are in the commit: else the PC's clock zone and Git for Windows' line ends would be in it.)
TZ=UTC git -C "$root" -c core.autocrlf=false archive --format=zip -9 --prefix="$(basename "$source" .zip)/" -o "$(cygpath -m "$source")" HEAD
( cd "$out" && find "$name" -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum -b
  sha256sum -b "$(basename "$zip")" "$(basename "$setup")" "$(basename "$source")" ) | sed 's/ \*/  /' > "$out/contents.sha256"
grep -E "  ($name/$name\.exe|[^/]*\.(zip|exe))\$" "$out/contents.sha256" >&2
