# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

"""What the drawing programs are made from, as one number: two trees with the same number ask for the same programs.

usage: python3 -I tools/release/programs_source.py [<tree>]      prints a sha256
A program's key in the programs file is made from its text, and that text comes from the shaders and the code that asks
for them (engine/gpu/src), our copy of the Metal layer (vendor/wgpu-hal-*/src) and the libraries between them (naga and
wgpu, by their entries in Cargo.lock). Lines that are only a comment, and empty ones, are left out: they reach no
program, and the public source tree's notice on top of a file then changes nothing here.
Not in it: which mixes of settings the menus reach (app/, game/). tools/release/build.sh's PREPARED asks them all.
"""
import glob
import hashlib
import os
import re
import sys

root = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
whole = hashlib.sha256()


def inside(path):
    """A path in the tree, written as on the Mac on every system: the number is of the source, not of the system."""
    return os.path.relpath(path, root).replace(os.sep, "/")


count = 0
for top in ["engine/gpu/src"] + sorted(inside(p) for p in glob.glob(os.path.join(root, "vendor/wgpu-hal-*/src"))):
    files = sorted(inside(os.path.join(d, n)) for d, _, names in os.walk(os.path.join(root, top)) for n in names if n.endswith((".rs", ".wgsl")))
    for name in files:
        with open(os.path.join(root, name), encoding="utf-8") as f:
            lines = [l.rstrip() for l in f if l.strip() and not l.lstrip().startswith("//")]
        whole.update((name + "\0" + "\n".join(lines) + "\0").encode())
        count += 1
with open(os.path.join(root, "Cargo.lock"), encoding="utf-8") as f:
    packages = [p for p in f.read().split("\n\n") if re.search(r'^name = "(naga|wgpu(-[a-z]+)*)"$', p, re.M)]
if not count or not packages:
    sys.exit("programs_source: no drawing source in " + root)
for p in sorted(packages):
    whole.update((p.strip() + "\0").encode())
print(whole.hexdigest())
