#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# The files the Windows release carries that are not made from the source, taken from this version's zip as built on a PC
# (tools/release/build-windows.sh, the same commit) and checked file by file, as the Mac's tools/release/fetch-carried.sh does.
# What they are, and why a runner, with no game disc and no graphics card, cannot make them:
# - programs.pack: Direct3D's drawing programs compiled ahead, made on a real graphics card (tools/pack-programs/windows.sh);
# - inside/records: the finished grounding and converted.txt, the very files the Mac's app carries.
# Where the zip is: on a draft release named windows-v<version>, put there by hand before the tag is pushed and never
# published: a staging place only (whole, or cut into parts named <the zip's name>.part-01, -02 and on). Without that draft (cleared away later): the published page v<version>, whose zip,
# GitHub's own, holds the same files.
# usage: bash tools/release/fetch-carried-windows.sh <folder>    makes <folder>/programs.pack and <folder>/records/
#        CARRIED_TAG=<tag>: takes it from that release alone. CARRIED_ZIP=<a copy of the zip>: takes that instead.
#        GH_TOKEN and GH_REPO: gh's own, the repository the run is in (a draft, and anything of a private repository, is
#        read with a token that may write).
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
stop() { echo "fetch-carried-windows: $*" >&2; exit 1; }
out=${1:?usage: bash tools/release/fetch-carried-windows.sh <folder>}
version=$(tr -d ' \r\n' < "$root/app/macos/VERSION")
name=Silent-Hill-Rust-Remaster-$version-Windows.zip
mkdir -p "$out"; out=$(cd "$out" && pwd)
zip=${CARRIED_ZIP:-$out/$name}
if [ -z "${CARRIED_ZIP:-}" ]; then
  : "${GH_REPO:?the repository whose release holds the zip}"
  from=
  for tag in ${CARRIED_TAG:-"windows-v$version" "v$version"}; do
    if gh release download "$tag" -R "$GH_REPO" -p "$name" -O "$(cygpath -m "$zip")" --clobber; then from=$tag; break; fi
    # (A slow line cannot send the zip whole: it may stand there cut into parts, <the zip's name>.part-01, -02 and on,
    # joined here in their names' order. Each file taken from the zip is checked below, so a part that is missing or
    # wrong stops the build.)
    rm -rf "$out/parts"; mkdir "$out/parts"
    if gh release download "$tag" -R "$GH_REPO" -p "$name.part-*" -D "$(cygpath -m "$out/parts")" --clobber && [ -n "$(ls "$out/parts")" ]; then
      cat "$out/parts/$name".part-* > "$zip"; rm -rf "$out/parts"; from="$tag, in parts"; break
    fi
    rm -rf "$out/parts"
  done
  [ -n "$from" ] || stop "no $name on ${CARRIED_TAG:-the draft windows-v$version, nor on v$version}"
  echo "fetch-carried-windows: $name from the release $from" >&2
fi
echo "fetch-carried-windows: the zip's sha256 $(sha256sum < "$zip" | cut -c1-64) (not pinned: each file taken from it is)" >&2
rm -rf "${out:?}/records" "${out:?}/programs.pack"
python -I - "$(cygpath -m "$zip")" "$(cygpath -m "$out")" "$(cygpath -m "$root")" <<'END' || stop "nothing carried"
import hashlib, os, sys, zipfile
zip, out, root = sys.argv[1:]
def text(name):
    with open(os.path.join(root, "tools", "release", name), encoding="utf-8") as f:
        return f.read()
# The pinned set: the grounding's lines of carried.sha256 (its programs.pack is the Mac's) and Windows' own programs file.
want = dict(reversed(l.split("  ", 1)) for l in text("carried.sha256").splitlines())
want = {f: s for f, s in want.items() if f.startswith("inside/records/")}
want["programs.pack"] = text("programs-made-from-windows.txt").split()[0]
top, bytes_ = "Silent Hill Rust Remaster/", 0
with zipfile.ZipFile(zip) as z:
    there = {n[len(top):] for n in z.namelist() if n.startswith(top + "inside/records/") or n == top + "programs.pack"}
    if there != set(want):
        sys.exit("fetch-carried-windows: the zip's carried files are not the pinned set: %s" % sorted(there ^ set(want))[:5])
    for name, sha in sorted(want.items()):
        data = z.read(top + name)
        if hashlib.sha256(data).hexdigest() != sha:
            sys.exit("fetch-carried-windows: %s is not the pinned one" % name)
        # (The name is one of the pinned list's, never the zip's own word.)
        path = os.path.join(out, name.removeprefix("inside/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
        bytes_ += len(data)
print("fetch-carried-windows: NOT BUILT HERE, CARRIED: %d files, %d bytes, each its pinned sha256 (programs.pack %s...)" % (len(want), bytes_, want["programs.pack"][:16]), file=sys.stderr)
END
[ -n "${CARRIED_ZIP:-}" ] || rm -f "$zip"
# (Whether that programs file is this source's own: tools/pack-app-windows.sh asks before it builds.)
