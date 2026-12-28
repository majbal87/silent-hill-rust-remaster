#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# Microsoft's shader compiler for the Windows app, from Microsoft's own package on nuget.org, at the one version and the
# checksums app/windows/compiler.txt pins (what it is, its licence: there). Run in Git Bash.
# usage: bash tools/fetch-compiler-windows.sh <folder> [package]   puts dxcompiler.dll there (package: one already fetched)
#        bash tools/fetch-compiler-windows.sh --check <folder>     whether the folder holds that very file, and only it
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
pin() { sed -n "s/^$1=\(.*[^[:space:]]\)[[:space:]]*$/\1/p" "$root/app/windows/compiler.txt"; }
stop() { echo "fetch-compiler-windows: $*" >&2; exit 1; }
check() {
  [ "$(ls -A "$1" 2>/dev/null)" = dxcompiler.dll ] || stop "$1 does not hold dxcompiler.dll alone"
  [ "$(sha256sum < "$1/dxcompiler.dll" | cut -c1-64)" = "$(pin sha256)" ] || stop "$1/dxcompiler.dll is not the pinned one (version $(pin version))"
  echo "fetch-compiler-windows: dxcompiler.dll $(pin version), the pinned one" >&2
}
if [ "${1:-}" = --check ]; then check "${2:?the folder}"; exit 0; fi
folder=${1:?usage: bash tools/fetch-compiler-windows.sh <folder> [package]}
mkdir -p "$folder"
[ -z "$(ls -A "$folder")" ] || stop "$folder is not empty"
package=${2:-}
if [ -z "$package" ]; then
  package=$(mktemp); trap 'rm -f "$package"' EXIT
  curl -fsSL --retry 3 -m 1800 -o "$package" "$(pin from)" || stop "no download from $(pin from)"
fi
[ "$(sha256sum < "$package" | cut -c1-64)" = "$(pin package)" ] || stop "the package is not the pinned one: nothing taken from it"
python -I -c 'import sys, zipfile; sys.stdout.buffer.write(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]))' "$(cygpath -m "$package")" "$(pin file)" > "$folder/dxcompiler.dll"
check "$folder"
