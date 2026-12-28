#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# One installer (<App-Name>-<version>-Setup.exe) from the folder tools/pack-app-windows.sh made, by Inno Setup
# (jrsoftware.org; its ISCC.exe given; tried with 7.1.1). For the player alone, no administrator; what it does:
# app/windows/installer.iss. Not signed. It holds the carried grounding, as the folder does: never into git.
# usage: bash tools/pack-installer-windows.sh <the packed app folder> <out folder> <ISCC.exe>
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
app=${1:?the packed app folder} out=${2:?the out folder} iscc=${3:?Inno Setup\'s ISCC.exe}
python -I "$root/tools/release/check-windows.py" "$(cygpath -m "$app")" --only $([ -d "$app/inside/records" ] || echo --no-records) $([ -f "$app/programs.pack" ] || echo --no-programs) >&2
name=$(basename "$app")
version=$(tr -d ' \r\n' < "$root/app/macos/VERSION")
file="$(echo "$name" | tr ' ' '-')-$version-Setup"
mkdir -p "$out"
# The files' day is the commit's, as the zip's (tools/release/check-windows.py): SOURCE_DATE_EPOCH, else the last commit.
day=${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct)}
MSYS_NO_PATHCONV=1 "$iscc" -Qp "-DApp=$(cygpath -wa "$app")" "-DName=$name" "-DVersion=$version" "-DOut=$(cygpath -wa "$out")" "-DOutName=$file" \
  "-DDay=$(date -u -d "@$day" +%Y-%m-%d)" "-DTime=$(date -u -d "@$day" +%H:%M:%S)" \
  "$(cygpath -w "$root/app/windows/installer.iss")" >&2
echo "$(cygpath -ma "$out")/$file.exe"
