# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

"""app/inside as a Windows player gets it: the tree's own files with the words of app/windows/inside-words.txt laid in.

    python -I tools/release/inside_windows.py <new folder>      writes them there, or a plain line and nothing

tools/pack-app-windows.sh calls it; tools/release/check-windows.py asks it again what every file must be, and beside it
that no line that is not a comment differs from the tree's, HDR's one apart. The tree's files are the Mac's and stay so.
"""
import os, sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
INSIDE = os.path.join(ROOT, "app", "inside")
WORDS = os.path.join(ROOT, "app", "windows", "inside-words.txt")


class Stop(Exception):
    pass


def words():
    """File -> its changes in order: (the tree's lines, the lines in their place)."""
    by, name = {}, None
    with open(WORDS, encoding="utf-8") as f:
        for line in f.read().splitlines():
            if line.startswith("== "):
                name = line[3:].strip()
                by[name] = []
            elif name and line.startswith("-"):
                if not by[name] or by[name][-1][1]:
                    by[name].append(([], []))
                by[name][-1][0].append(line[1:])
            elif name and line.startswith("+"):
                if not by[name]:
                    raise Stop("%s: words that take no line's place: %s" % (name, line))
                by[name][-1][1].append(line[1:])
            elif name and line.strip():
                raise Stop("%s: a line that is neither the tree's (-) nor the player's (+): %s" % (name, line))
    return by


def files():
    """Every file of app/inside as the player gets it: its path inside -> its bytes."""
    by, out = words(), {}
    for at, _, names in os.walk(INSIDE):
        for n in names:
            path = os.path.join(at, n)
            name = os.path.relpath(path, INSIDE).replace(os.sep, "/")
            with open(path, "rb") as f:
                data = f.read()
            changes = by.pop(name, None)
            if changes:
                lines, start = data.decode("utf-8").replace("\r\n", "\n").split("\n"), 0
                for old, new in changes:
                    found = [i for i in range(len(lines) - len(old) + 1) if lines[i:i + len(old)] == old]
                    if len(found) != 1 or found[0] < start:
                        raise Stop("app/windows/inside-words.txt speaks of a line that does not stand once, in its place, in app/inside/%s (the tree's words changed? then the player's are looked at again): %s" % (name, old[0]))
                    lines[found[0]:found[0] + len(old)] = new
                    start = found[0] + len(new)
                data = "\n".join(lines).encode("utf-8")
            out[name] = data
    if by:
        raise Stop("app/windows/inside-words.txt names files that are not in app/inside: %s" % ", ".join(by))
    return out


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    try:
        made = files()
    except Stop as stop:
        sys.exit("inside_windows: %s" % stop)
    for name, data in made.items():
        path = os.path.join(sys.argv[1], name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
