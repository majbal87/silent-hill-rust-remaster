#!/bin/bash
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

# The Windows files ADDED to a release page (the workflow's last step). On a page that holds the Mac's game too, nothing
# that is there may change: this only ever sends new files. It has no command that replaces or deletes a file, or edits
# the page (its words, its tag, Latest), and GitHub itself refuses a second file of a name that is there.
# usage: bash tools/release/upload-windows.sh <out folder of build-windows.sh> <release page's tag | version>
#        "version": v<app/macos/VERSION>. GITHUB_REF_NAME: the tag built from. GH_TOKEN, GH_REPO: gh's own.
# - The files are three names made here from the version, and no others.
# - One of them there already, the same bytes (its sha256 as GitHub gives it): left, and the others go on. So a run that
#   broke off is run again, and a second run of a finished one changes nothing.
# - One of them there with other bytes, or half sent: it stops before anything is sent; a person looks.
# - A trial tag (windows-v<version>-<anything>) sends only to a page that is a draft; else nothing, and that is no error.
# - Another page's list, words, tag and Latest are read before and after: a difference ends the run red.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
stop() { echo "::error::upload-windows: $*" >&2; exit 1; }
out=${1:?the out folder} page=${2:?the release page}
version=$(tr -d ' \r\n' < "$root/app/macos/VERSION")
[ "$page" != version ] || page=v$version
from=${GITHUB_REF_NAME:?the tag built from}
[ "$page" != "windows-v$version" ] || stop "windows-v$version is the staging draft: its zip is the PC's; name another page"
base=Silent-Hill-Rust-Remaster-$version
files=("$base-Setup.exe" "$base-Windows.zip" "$base-Windows-source.zip")
for f in "${files[@]}"; do [ -s "$out/$f" ] || stop "no $f in $out"; done
nothing() { echo "upload-windows: $from is a trial and $page is $1: nothing sent (the files are the run's artifact)" >&2; exit 0; }
trial=; case "$from" in "windows-v$version") ;; "windows-v$version"-?*) trial=1 ;; *) stop "$from is not this version's tag" ;; esac
# (Found by gh, which knows drafts too; then read by its number, as GitHub's own interface gives it.)
id=$(gh release view "$page" --json databaseId --jq .databaseId | tr -d '\r') && [ -n "$id" ] || { [ -z "$trial" ] || nothing "not there"; stop "no release page $page"; }
see() { gh api "repos/$GH_REPO/releases/$id" --jq "$1" | tr -d '\r'; }
# (Everything of the page but our three files: each other file's name, sha256 and size, then the page's own words.)
rest() {
  see ".assets[] | select(.name | IN(\"${files[0]}\", \"${files[1]}\", \"${files[2]}\") | not) | \"\(.name) \(.digest) \(.size)\"" | LC_ALL=C sort
  see '[.tag_name, .name, .body, .draft, .prerelease, .target_commitish] | tojson' | sha256sum
  gh api "repos/$GH_REPO/releases/latest" --jq .tag_name 2>/dev/null | tr -d '\r' || true
}
draft=$(see .draft)
[ -z "$trial" ] || [ "$draft" = true ] || nothing "no draft"
before=$(rest)
send=()
for f in "${files[@]}"; do
  there=$(see ".assets[] | select(.name == \"$f\") | \"\(.state) \(.digest)\"")
  ours="uploaded sha256:$(sha256sum < "$out/$f" | cut -c1-64)"
  if [ -z "$there" ]; then send+=("$f")
  elif [ "$there" = "$ours" ]; then echo "upload-windows: $f is on $page already, the same bytes: left" >&2
  else stop "$f is on $page already and is not this one ($there; ours $ours): nothing sent"; fi
done
for f in "${send[@]}"; do gh release upload "$page" "$(cygpath -m "$out/$f")"; echo "upload-windows: $f added to $page" >&2; done
for f in "${files[@]}"; do
  [ "$(see ".assets[] | select(.name == \"$f\") | \"\(.state) \(.digest)\"")" = "uploaded sha256:$(sha256sum < "$out/$f" | cut -c1-64)" ] || stop "$f does not stand on $page as it was built"
done
[ "$(rest)" = "$before" ] || stop "something else on $page changed while this ran: look at it"
echo "upload-windows: $page holds the three files; everything else on it as it was" >&2
