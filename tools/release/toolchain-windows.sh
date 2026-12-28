#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# The tools the Windows release is built with, put on a GitHub runner (the workflow's step), each the pinned one or
# nothing is built. The twin of tools/release/toolchain.sh. The program's bytes follow from these beside its source:
# - Rust 1.101.0 (4fe83d837) as Rust's own installer gives it (rustup is on the runner; it checks what it downloads);
# - Microsoft's C compiler and linker 14.44.35207 as in Visual Studio 2022 17.14.47 (cl 19.44.35230). The runner's own
#   Visual Studio moves by the week, always under the same folder name, so its files are looked at: used if they are
#   these very files, else Microsoft's Build Tools at that one version are installed beside it (their fixed-version
#   installer: learn.microsoft.com/visualstudio/releases/2022/release-history);
# - the Windows SDK 10.0.22621.0, which the windows-2022 runner has. (Not the newest one there: left to themselves both
#   Rust and tools/pack-app-windows.sh take the newest.)
# Every file of these that reaches the program: tools/release/toolchain-windows.sha256.
# - Inno Setup 7.1.1, from its makers' release on GitHub by its sha256 (the runner carries 6.7.1), into a folder of its own.
# usage: bash tools/release/toolchain-windows.sh <new folder>      installs (a GitHub runner only); makes <folder>/env.sh
#                                                                  and <folder>/inno/ISCC.exe
#        bash tools/release/toolchain-windows.sh --here <folder>   installs nothing: env.sh from what this PC has, or stops
# env.sh is sourced by tools/release/build-windows.sh.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
stop() { echo "toolchain-windows: $*" >&2; exit 1; }
here=; [ "${1:-}" = --here ] && { here=1; shift; }
out=${1:?usage: bash tools/release/toolchain-windows.sh [--here] <folder>}
[ -n "$here" ] || [ "${GITHUB_ACTIONS:-}" = true ] || stop "for a GitHub runner only (it installs programs); on a PC of your own: --here"
mkdir -p "$out"; out=$(cd "$out" && pwd)
list="$root/tools/release/toolchain-windows.sha256"

rust=1.101.0 commit=4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25
tools=14.44.35207 kit=10.0.22621.0
buildtools=https://download.visualstudio.microsoft.com/download/pr/818333a1-5ddd-4c7f-90ab-8c5c9d9fe944/de480153078779146cadda957cf99c535a54faf6ec23bd7bd8b419de8c55b929/vs_BuildTools.exe
inno=https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe
inno_sha=8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0

# Whether the files of one part of the list (rust, vc, sdk) are the pinned ones in a folder.
same() { ( cd "$2" 2>/dev/null && sed -n "s#  $1/#  #p" "$list" | tr -d '\r' | sha256sum -c --quiet - ) > "$out/same.txt" 2>&1; }

# Rust, kept in the account's own folder: tools/pack-app-windows.sh takes that folder's name out of the program.
if [ -z "$here" ]; then
  export RUSTUP_HOME="$USERPROFILE\\.rustup" CARGO_HOME="$USERPROFILE\\.cargo" RUSTUP_TOOLCHAIN=$rust-x86_64-pc-windows-msvc
  RUSTUP_TOOLCHAIN='' rustup toolchain install "$rust-x86_64-pc-windows-msvc" --profile minimal --no-self-update >&2
fi
rustc -vV >&2
rustc -vV | tr -d '\r' | grep -qx "commit-hash: $commit" || stop "not the pinned rustc ($rust, $commit)"
same rust "$(cygpath -u "$(rustc --print sysroot)")" || { cat "$out/same.txt" >&2; stop "Rust's own files are not the pinned ones"; }

# Microsoft's compiler and linker: the first Visual Studio here whose files are the pinned ones.
where=$(cygpath -u "$(printenv 'ProgramFiles(x86)')")
vswhere="$where/Microsoft Visual Studio/Installer/vswhere.exe"
vc=
look() {
  local at
  while IFS= read -r at; do
    at="$(cygpath -u "${at%$'\r'}")/VC/Tools/MSVC/$tools"
    if same vc "$at"; then vc=$at; return 0; fi
  done < <("$vswhere" -all -products '*' -property installationPath)
  return 1
}
if ! look; then
  [ -z "$here" ] || stop "no Visual Studio here holds the pinned $tools (17.14.47's)"
  echo "toolchain-windows: the runner's Visual Studio is not 17.14.47's compiler: Microsoft's Build Tools at that version" >&2
  curl -fsSL --retry 3 -m 600 -o "$out/vs_BuildTools.exe" "$buildtools"
  # (No checksum of Microsoft's is published for it; it must carry Microsoft's own signature, and what it installs is
  # looked at file by file below.)
  signed=$(FILE=$(cygpath -w "$out/vs_BuildTools.exe") powershell -NoProfile -Command '$s = Get-AuthenticodeSignature -LiteralPath $env:FILE; "$($s.Status) $($s.SignerCertificate.Subject)"' | tr -d '\r')
  case "$signed" in "Valid CN=Microsoft Corporation, O=Microsoft Corporation,"*) ;; *) stop "the Build Tools' installer is not signed by Microsoft: $signed" ;; esac
  said=0
  MSYS_NO_PATHCONV=1 "$out/vs_BuildTools.exe" --quiet --wait --norestart --nocache --installPath 'C:\BuildTools-17.14.47' \
    --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 >&2 || said=$?
  [ "$said" = 0 ] || [ "$said" = 194 ] || stop "the Build Tools did not install (exit $said; 194 is 3010, a restart asked for, as Git Bash says it)"
  look || { cat "$out/same.txt" >&2; stop "the installed Build Tools do not hold the pinned files"; }
fi
sdk="$where/Windows Kits/10"
same sdk "$sdk" || { cat "$out/same.txt" >&2; stop "the Windows SDK $kit here is not the pinned one"; }
rm -f "$out/same.txt"

if [ -z "$here" ]; then
  curl -fsSL --retry 3 -m 600 -o "$out/innosetup-installer.exe" "$inno"
  [ "$(sha256sum < "$out/innosetup-installer.exe" | cut -c1-64)" = "$inno_sha" ] || stop "Inno Setup is not the pinned 7.1.1"
  # (The installer's own file must not be named as its folder is: Git Bash takes "inno" for "inno.exe" when that is there,
  # and Setup was then told to install into its own file.)
  mkdir "$out/inno"
  # (For this account alone first, then for all: a runner's account is an administrator's, and the installer may want
  # the one or the other. What it says for itself is shown when it fails.)
  ok=
  for whom in CURRENTUSER ALLUSERS; do
    code=0 log="$out/inno-$whom.log"
    MSYS_NO_PATHCONV=1 "$out/innosetup-installer.exe" /PORTABLE=1 /$whom /VERYSILENT /SUPPRESSMSGBOXES /NORESTART "/DIR=$(cygpath -w "$out/inno")" "/LOG=$(cygpath -w "$log")" || code=$?
    if [ "$code" = 0 ] && [ -f "$out/inno/ISCC.exe" ]; then ok=1; break; fi
    echo "toolchain-windows: Inno Setup's installer with /$whom ended with $code; its own log's end:" >&2
    tail -n 40 "$log" >&2 || ls -la "$out" >&2
  done
  [ -n "$ok" ] || stop "Inno Setup did not install"
  [ -f "$out/inno/ISCC.exe" ] || stop "no ISCC.exe after Inno Setup's install"
fi

# What Microsoft's own vcvars would set, for these folders and no other: with it Rust and the C parts' builder take the
# tools from PATH and look for no newer ones.
w() { cygpath -w "$1"; }
{
  echo "# Made by tools/release/toolchain-windows.sh."
  [ -n "$here" ] || printf 'export RUSTUP_HOME=%q CARGO_HOME=%q RUSTUP_TOOLCHAIN=%q\n' "$RUSTUP_HOME" "$CARGO_HOME" "$RUSTUP_TOOLCHAIN"
  printf 'export VCINSTALLDIR=%q VCToolsVersion=%q VSCMD_ARG_TGT_ARCH=x64\n' "$(w "${vc%/Tools/MSVC/*}")\\" "$tools"
  printf 'export WindowsSdkDir=%q WindowsSDKVersion=%q\n' "$(w "$sdk")\\" "$kit\\"
  printf 'export LIB=%q\n' "$(w "$vc/lib/x64");$(w "$sdk/Lib/$kit/ucrt/x64");$(w "$sdk/Lib/$kit/um/x64")"
  printf 'export INCLUDE=%q\n' "$(w "$vc/include");$(w "$sdk/Include/$kit/ucrt");$(w "$sdk/Include/$kit/um");$(w "$sdk/Include/$kit/shared");$(w "$sdk/Include/$kit/winrt");$(w "$sdk/Include/$kit/cppwinrt")"
  # (First in PATH: Git Bash has a "link" of its own.)
  printf 'export PATH=%q:%q:"$PATH"\n' "$vc/bin/Hostx64/x64" "$sdk/bin/$kit/x64"
} > "$out/env.sh"
echo "toolchain-windows: $(rustc --version); $vc; SDK $kit; every pinned file as listed ($(grep -c '^[0-9a-f]' "$list"))" >&2
