#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# Builds the Windows app a stranger can use: one folder and its zip. The Windows twin of tools/pack-app.sh; run in Git
# Bash on Windows. The player unzips, starts "<APP_NAME>.exe" and gives their own disc image: nothing to install, no
# administrator, no Microsoft runtime. Nothing is signed and nothing is sent anywhere.
#
# usage: bash tools/pack-app-windows.sh <out folder> <records> <programs> <compiler>
#   records   a prepared records folder (only read) whose finished grounding is carried, as tools/pack-app.sh says: every
#             file the pinned one (tools/release/carried.sha256). It is made from the game: the folder and the zip never go
#             into git.
#   programs  Direct3D's programs file made from this very build (tools/pack-programs/windows.sh), carried as programs.pack.
#             It is the one taken for this very drawing source (tools/release/take-programs-windows.sh), or nothing is
#             built: one made from other shaders reads back whole too, and only makes a player's first start minutes long.
#   compiler  the folder tools/fetch-compiler-windows.sh made: Microsoft's shader compiler at the version pinned in
#             app/windows/compiler.txt.
#   A word "none" for records or programs: made without (a trial build: the player's PC then makes them, minutes).
# Makes <out>/<APP_NAME>/ and <out>/<App-Name>-<version>-Windows.zip, checked by tools/release/check-windows.py, or stops.
# PREPARED=<an app folder of its own holding a copy of app/inside/settings.txt: take-programs-windows.sh says why>: the finished app is asked itself for every drawing program
# it can want, from the records given; this also sees a mix the menus reach that was not there when the file was taken. It
# uses the graphics card, 12 minutes and more. CARGO_TARGET_DIR is kept to if given. PACK_FULL_SPEED=1: the build at normal priority.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
stop() { echo "pack-app-windows: $*" >&2; exit 1; }
[ $# = 4 ] || stop "usage: bash tools/pack-app-windows.sh <out folder> <records|none> <programs|none> <compiler>"
out=$1 records=$2 programs=$3 compiler=$4
name=$(sed -n 's/^const APP_NAME: &str = "\(.*\)";\r\{0,1\}$/\1/p' "$root/app/src/main.rs")
[ -n "$name" ] || stop "no APP_NAME in app/src/main.rs"
version=$(tr -d ' \r\n' < "$root/app/macos/VERSION")
[[ $version =~ ^(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){1,2}$ ]] || stop "app/macos/VERSION holds no version: \"$version\""
mkdir -p "$out"
out=$(cd "$out" && pwd)

# What is carried, looked at before the long build.
bash "$root/tools/fetch-compiler-windows.sh" --check "$compiler" || stop "no compiler to carry"
if [ "$programs" != none ]; then
  [ "$(head -c 8 "$programs" 2>/dev/null)" = SHPROGS2 ] || stop "$programs is not a programs file (tools/pack-programs/windows.sh makes one)"
  # As the Mac's tools/release/check-carried.sh asks.
  read -r file source < <(tr -d '\r' < "$root/tools/release/programs-made-from-windows.txt")
  given=$(sha256sum < "$programs" | cut -d' ' -f1) here=$(python -I "$root/tools/release/programs_source.py" "$root")
  [ "$given" = "$file" ] || stop "$programs ($given) is not the programs file taken for Windows ($file): tools/release/take-programs-windows.sh takes it if it holds every program this tree asks for"
  [ "$source" = "$here" ] || stop "the programs file is not known to be this source's own: it was taken for $source, this tree is $here. tools/release/take-programs-windows.sh takes it if it still holds every program, else a new one is due (tools/pack-programs/windows.sh)"
  [ -z "${PREPARED:-}" ] || [ "$records" != none ] || stop "PREPARED asks the app with the records given, and none are"
fi
if [ "$records" != none ]; then
  # This build's stamps, from its own source, as in tools/pack-app.sh: the converter's, the bake's two, the bus's roof's.
  stamp() { sed -n "s/^\(pub(crate) \)\{0,1\}const $2: &str = \"\(.*\)\";\r\{0,1\}$/\2/p" "$root/$1"; }
  converter=$(stamp convert/src/disc.rs CONVERTER_VERSION)
  rooms=$(stamp app/src/grounding.rs VERSION)
  objects=$(stamp app/src/grounding.rs OBJECTS_VERSION)
  fades=$(stamp app/src/grounding.rs FADES_VERSION)
  [ -n "$converter" ] && [ -n "$rooms" ] && [ -n "$objects" ] && [ -n "$fades" ] || stop "this build's stamps not found in its source"
  is() { [ "$(cat "$records/$1" 2>/dev/null)" = "$2" ] || stop "$records is not prepared by this build ($1)"; }
  grep -qx "converter=$converter" "$records/converted.txt" 2>/dev/null && grep -q '^disc=' "$records/converted.txt" || stop "$records is not this converter's ($converter)"
  is grounding/baked "$rooms"; is grounding-objects/baked "$objects"; is grounding/bus-roof "$fades"; is grounding-objects/bus-roof "$fades"
fi

work="$out/making"
app="$out/$name"
zip="$out/$(echo "$name" | tr ' ' '-')-$version-Windows.zip"
rm -rf "${work:?}" "${app:?}" "${zip:?}"
mkdir -p "$work" "$app"

# The program's icon, version (the one number, app/macos/VERSION) and manifest, put in by the linker for this program
# alone: the source tree's own builds, and the Mac's, are not touched.
IFS=. read -r major minor patch <<< "$version"
cp "$root/app/windows/AppIcon.ico" "$root/app/windows/app.manifest" "$work/"
cat > "$work/app.rc" <<RC
1 ICON "AppIcon.ico"
1 24 "app.manifest"
1 VERSIONINFO
FILEVERSION $major,$minor,${patch:-0},0
PRODUCTVERSION $major,$minor,${patch:-0},0
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "$name"
      VALUE "FileVersion", "$version"
      VALUE "InternalName", "$name"
      VALUE "OriginalFilename", "$name.exe"
      VALUE "ProductName", "$name"
      VALUE "ProductVersion", "$version"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
RC
# (The SDK named by WindowsSDKVersion, as Rust's linking obeys it too: tools/release/toolchain-windows.sh; else the newest.)
kits="$(cygpath -u "$(printenv 'ProgramFiles(x86)')")/Windows Kits/10/bin"
kit=${WindowsSDKVersion:-}; kit=${kit%\\}
if [ -n "$kit" ]; then rc="$kits/$kit/x64/rc.exe"; [ -f "$rc" ] || rc=; else rc=$(ls -d "$kits/"10.*/x64/rc.exe 2>/dev/null | sort -V | tail -1); fi
[ -n "$rc" ] || stop "no rc.exe: the Windows SDK, which the Rust compiler links with too"
(cd "$work" && "$rc" -nologo -fo app.res app.rc >&2) || stop "the program's icon and version did not compile"

# Rust's flags, as one list its parts may hold spaces in:
# - the builder's home folder and this tree renamed in the paths the compiler writes into the program (in Windows' own
#   form: Git Bash's \$HOME is written another way and would hide nothing);
# - Microsoft's runtime inside the program, so the player's PC needs none;
# - no clock in the file: two builds of one tree are the same bytes.
# SH_PACKED marks the program as a player's: without the files of app-files.txt beside it, it says so and stops
# (app/src/inside.rs `not_whole`).
S=$'\x1f'
flags="--remap-path-prefix=$(cygpath -w "$USERPROFILE")=builder${S}--remap-path-prefix=$(cygpath -w "$root")=source"
flags+="${S}-Ctarget-feature=+crt-static${S}-Clink-arg=/Brepro"
# (The same for the parts in C, by the name each file is given.)
trim="/d1trimfile:$(cygpath -w "$USERPROFILE")\\"
low="nice -n 5"; [ "${PACK_FULL_SPEED:-}" = 1 ] && low=
echo "pack-app-windows: $name $version, $(rustc --version), tree $(git -C "$root" rev-parse --short HEAD 2>/dev/null || echo 'without git')" >&2
[ -z "$(git -C "$root" status --porcelain --untracked-files=no 2>/dev/null)" ] || echo "pack-app-windows: NOTE: the tree has changes not committed" >&2
target=${CARGO_TARGET_DIR:-$root/target}
(cd "$root" && unset RUSTFLAGS && SH_PACKED=1 CARGO_ENCODED_RUSTFLAGS=$flags CFLAGS="${CFLAGS:-} $trim" CARGO_TARGET_DIR=$(cygpath -m "$target") \
  $low cargo rustc --locked --release -p app --bin silent-hill-remaster -- "-Clink-arg=$(cygpath -w "$work/app.res")" >&2) || stop "the program did not build"
built="$(cygpath -u "$target")/release/silent-hill-remaster.exe"

cp "$built" "$app/$name.exe"
cp "$compiler/dxcompiler.dll" "$app/"
# The tree's app/inside is the Mac's; a Windows player's differs in the lines of app/windows/inside-words.txt: words, and
# HDR Off for a new player and for the Brightness screen's Default (the owner, Dec 27), Widescreen On for a new player
# (the owner, Dec 28).
python -I "$root/tools/release/inside_windows.py" "$(cygpath -m "$app/inside")" || stop "the carried files were not made"
if [ "$records" != none ]; then
  mkdir "$app/inside/records"
  cp "$records/converted.txt" "$app/inside/records/"
  cp -R "$records/grounding" "$records/grounding-objects" "$app/inside/records/"
else
  echo "pack-app-windows: NO grounding carried: a new player's PC traces it (minutes)" >&2
fi
if [ "$programs" != none ]; then
  cp "$programs" "$app/programs.pack"
  # Read back whole by this very program, as the Mac's is.
  "$app/$name.exe" --check-programs "$(cygpath -m "$programs")" >&2 || stop "$programs is not a whole programs file this build can carry"
  if [ -n "${PREPARED:-}" ]; then
    bash "$root/tools/release/ask-programs-windows.sh" "$app" "$records" "$PREPARED" "$work/asked" || stop "$programs does not hold every program this app can want"
  else
    echo "pack-app-windows: the programs file is this drawing source's own; the finished app was not asked itself (PREPARED)" >&2
  fi
else
  echo "pack-app-windows: NO programs file carried: the player's PC makes every program (a first start of minutes)" >&2
fi
# The guide, a page to read before the first start. (The program starts without it: app/src/inside.rs `missing`.)
cp "$root/app/windows/guide/"*.html "$app/"
# The notices: every library's of this very build, the compiler's, and the app's own licence.
mkdir "$app/licences"
python -I "$root/tools/licences/notices.py" "$(cygpath -m "$app/licences")" >&2 || stop "the notices were not made"
cp -R "$root/app/windows/licences/." "$app/licences/"
[ -f "$root/LICENSE" ] && cp "$root/LICENSE" "$app/licences/LICENSE.txt"

# Every file of the app: Uninstall takes away these and nothing else (app/src/uninstall_program.rs).
(cd "$app" && { echo "# The app's own files: its Uninstall takes away these and nothing else."; find . -type f ! -name app-files.txt | sed 's#^\./##' | LC_ALL=C sort; }) > "$work/app-files.txt"
mv "$work/app-files.txt" "$app/app-files.txt"
# Alone, as Windows starts it from inside a zip, it stops at once and writes nothing.
mkdir "$work/alone"; cp "$app/$name.exe" "$work/alone/"
if "$work/alone/$name.exe" --app-dir "$(cygpath -m "$work/alone/player")" --deadline-secs 5 2> "$work/alone/said.txt" || ! grep -q 'folder is not whole' "$work/alone/said.txt" || [ -e "$work/alone/player" ]; then
  stop "the program started alone does not stop with its words"
fi
rm -rf "${work:?}"

python -I "$root/tools/release/check-windows.py" "$(cygpath -m "$app")" "$(cygpath -m "$zip")" $([ "$records" = none ] && echo --no-records) $([ "$programs" = none ] && echo --no-programs) >&2 || stop "the folder is not fit to give out"
echo "$(cygpath -m "$zip")"
