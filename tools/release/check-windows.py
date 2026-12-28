# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

"""The packed Windows app looked at as it goes to a player, and its zip made; or a plain line and no zip.

    python -I tools/release/check-windows.py <the app's folder> <zip to make> [--no-records] [--no-programs]
    python -I tools/release/check-windows.py <the app's folder> --only [...]       looks alone (an unzipped copy, say)

Every question is asked of the finished files, not of the script that put them there:
- app-files.txt names every file, no more and no less (Uninstall takes away what it names);
- inside/ is the tree's own app/inside with the words of app/windows/inside-words.txt, and no setting's value of it is
  another than the tree's but HDR Off and Widescreen On (the tree has no line for it);
- the guide (app/windows/guide) is beside the program;
- nothing the player must not get: the developer's records.txt or app-dir.txt, a picture, a model, a save, a player's own
  settings, a file of a kind not known here;
- the carried grounding is the pinned one, file by file (tools/release/carried.sha256);
- the program: 64 bit, a windowed one, with the version (app/macos/VERSION), the icon and no more rights than the player's;
- it and what is beside it ask for no Microsoft runtime a PC may lack (every library they name comes with Windows);
- the builder's home folder, the folder of this tree and the builder's account as a folder of users or home stand in no
  file, in any letters' size, as plain or as two-byte text (the bare account name is not looked for: an account may be
  called test, harry or john, words the game and the notices hold);
- no word a player could read speaks of the Mac or of SH Studio, which no player has: in the program's own text and in every
  text file and page, the notices too (MAC, STUDIO; the few places that may: MAY_STAND);
- the licences are there.
The zip holds the one folder; its files carry the commit's day (SOURCE_DATE_EPOCH, else the day of the version file's
last commit), so the same files make the same zip. Read back whole after.
"""
import ctypes, hashlib, os, re, struct, subprocess, sys, time, zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(ROOT, "tools", "release"))
import inside_windows
KINDS = {".exe", ".dll", ".pack", ".txt", ".html", ".bin", ""}
# What Microsoft's runtimes that are installed apart are called, even where the builder's PC has them (the one named
# ucrtbase, or api-ms-win-crt, is Windows 10's and 11's own).
RUNTIME = re.compile(r"^(vcruntime|msvcp|msvcr|concrt|vccorlib|vcomp|mfc)", re.I)
STUDIO = re.compile(rb"SH Studio|SH_FEEL_FILE|SH_NOTE_FILE|SH_MAPS_FINISHED")
# The Mac's words: its names, its places, its keys. (By their capitals: a "machine", Vulkan's "vkCmdDraw" and "MACOS_SURFACE",
# a "Metallic" controller of SDL's list are none.)
MAC = re.compile(rb"Mac(?![a-z])|Mac[Bb]ook|[Mm]ac ?OS|OS X(?![a-z])|macmon|Finder(?![a-z])|System (?:Settings|Preferences)|Cmd ?\+|Cmd [A-Z]\b|Command ?\+|"
                 rb"\xe2\x8c\x98|Trash|Xcode|Apple(?![a-z])|\.dmg|\.app/|Application Support|~/Library|/Applications|green button|Metal(?![a-z])|Homebrew|Game Mode")
# What may stand all the same, and why. A word in the program that is not here stops the pack: it is mended, or it is
# written here with its reason.
MAY_STAND = [
    (b"so every Mac has the same numbers", "a comment inside the paper maps' looks (app/maps), read by the program alone"),
    (b"(Metal's fast math)", "a comment inside a drawing program's text, handed to the graphics card alone"),
    (b"Noop Vulkan Metal Dx12 Gl BrowserWebGpu", "the drawing library's own list of the ways to a graphics card (wgpu), shown nowhere"),
]
wrong = []


def bad(words):
    wrong.append(words)


def read(*path):
    with open(os.path.join(*path), "rb") as f:
        return f.read()


class Program:
    """A Windows program or library file: what it says of itself."""

    def __init__(self, data):
        self.data = data
        pe = struct.unpack_from("<I", data, 0x3C)[0]
        assert data[pe:pe + 4] == b"PE\0\0"
        self.machine, sections = struct.unpack_from("<HH", data, pe + 4)
        size = struct.unpack_from("<H", data, pe + 20)[0]
        top = pe + 24
        assert struct.unpack_from("<H", data, top)[0] == 0x20B, "not 64 bit"
        self.windowed = struct.unpack_from("<H", data, top + 68)[0] == 2
        self.folders = [struct.unpack_from("<II", data, top + 112 + 8 * i) for i in range(struct.unpack_from("<I", data, top + 108)[0])]
        self.sections = [struct.unpack_from("<IIII", data, top + size + 40 * i + 8) for i in range(sections)]

    def at(self, address):
        for size, start, raw_size, raw in self.sections:
            if start <= address < start + max(size, raw_size):
                return address - start + raw
        raise ValueError(address)

    def text(self, address):
        at = self.at(address)
        return self.data[at:self.data.index(b"\0", at)].decode("ascii")

    def libraries(self):
        """The libraries it names, at the start (folder 1) and on their first use (folder 13)."""
        names = []
        for folder, step, name in ((1, 20, 12), (13, 32, 4)):
            if folder < len(self.folders) and self.folders[folder][0]:
                at = self.at(self.folders[folder][0])
                while (where := struct.unpack_from("<I", self.data, at + name)[0]):
                    names.append(self.text(where))
                    at += step
        return names

    def resources(self):
        """The kinds of things put into it (3 a picture of the icon, 14 the icon, 16 the version, 24 the manifest)."""
        if not self.folders[2][0]:
            return []
        at = self.at(self.folders[2][0])
        named, numbered = struct.unpack_from("<HH", self.data, at + 12)
        return [struct.unpack_from("<I", self.data, at + 16 + 8 * i)[0] for i in range(named + numbered)]


def said(path, word):
    """What Windows reads as `word` in the program's version."""
    ask = ctypes.WinDLL("version")
    size = ask.GetFileVersionInfoSizeW(path, None)
    if not size:
        return None
    block, value, length = ctypes.create_string_buffer(size), ctypes.c_wchar_p(), ctypes.c_uint()
    ask.GetFileVersionInfoW(path, 0, size, block)
    found = ask.VerQueryValueW(block, "\\StringFileInfo\\040904B0\\" + word, ctypes.byref(value), ctypes.byref(length))
    return value.value if found else None


def names():
    """What would name the builder: their home folder, this tree's folder, their account as a folder of users or home;
    every way a path is written."""
    home = os.path.expanduser("~")
    accounts = {os.path.basename(home), os.environ.get("USERNAME", "")} - {""}
    out = {home, ROOT} | {place + slash + a for place in ("users", "home") for slash in ("\\", "/", "\\\\") for a in accounts}
    for path in (home, ROOT):
        drive, rest = path[0], path[2:].replace("\\", "/")
        out |= {path.replace("\\", "/"), path.replace("\\", "\\\\"), "/%s%s" % (drive, rest)}
    return sorted(n.lower() for n in out if len(n) > 2)


def foreign(data, program):
    """The first of the Mac's or SH Studio's words a player could read in a file, with the words around it, or none. In a
    program: its runs of plain letters, one byte or two a letter (its code can look like a word)."""
    for phrase, _ in MAY_STAND:
        data = data.replace(phrase, b"")
    # (A page's picture, written in letters, says nothing.)
    data = re.sub(rb"data:image/[a-z+]+;base64,[A-Za-z0-9+/=]+", b"", data)
    texts = [data]
    if program:
        texts = [m.group() for m in re.finditer(rb"(?:[\t\n\x20-\x7e]|\xe2[\x80-\xbf]{2}){6,}", data)]
        texts += [m.group()[::2] for m in re.finditer(rb"(?:[\x20-\x7e]\0){6,}", data)]
    for text in texts:
        found = MAC.search(text) or STUDIO.search(text)
        if found:
            return " ".join(text[max(0, found.start() - 50):found.end() + 50].decode("utf-8", "replace").split())
    return None


def look(app, no_records, no_programs):
    name = re.search(r'^const APP_NAME: &str = "(.*)";', read(ROOT, "app", "src", "main.rs").decode(), re.M).group(1)
    version = read(ROOT, "app", "macos", "VERSION").decode().strip()
    files = sorted(os.path.relpath(os.path.join(d, f), app).replace("\\", "/") for d, _, fs in os.walk(app) for f in fs)
    exe = name + ".exe"

    listed = [l for l in read(app, "app-files.txt").decode().splitlines() if l and not l.startswith("#")]
    if sorted(listed + ["app-files.txt"]) != files:
        bad("app-files.txt and the folder differ: %s" % sorted(set(listed + ["app-files.txt"]) ^ set(files))[:5])

    guide = os.listdir(os.path.join(ROOT, "app", "windows", "guide"))
    top = {exe, "dxcompiler.dll", "app-files.txt", *guide} | (set() if no_programs else {"programs.pack"})
    if {f for f in files if "/" not in f} != top:
        bad("the folder's own files are not %s: %s" % (sorted(top), [f for f in files if "/" not in f]))
    for f in guide:
        if f in files and read(app, f) != read(ROOT, "app", "windows", "guide", f):
            bad("the guide is not this tree's: %s" % f)
    # (inside/ is the tree's own app/inside with a Windows player's words, the grounding, and nothing else.)
    try:
        ours = {"inside/" + f: data for f, data in inside_windows.files().items()}
    except inside_windows.Stop as stop:
        bad(str(stop))
        ours = {}
    there = {f for f in files if f.startswith("inside/") and not f.startswith("inside/records/")}
    changed = sorted(f for f in there & set(ours) if read(app, f) != ours[f])
    if set(ours) != there or changed:
        bad("inside/ is not this tree's app/inside with a Windows player's words: %s" % (sorted(set(ours) ^ there)[:5] or changed[:5]))
    # (Asked of the tree itself too, not of the words' file: nothing but comments may differ, HDR is Off, and Widescreen's
    # line, which the tree does not have, comes after HDR's and says On.)
    said_by = lambda data: [l for l in data.splitlines() if l.strip() and not l.lstrip().startswith(b"#")]
    for f in sorted(there & set(ours)):
        want = said_by(read(ROOT, "app", f))
        if f == "inside/settings.txt":
            want = [w for l in want for w in ([b"hdr=off", b"picture.widescreen=on"] if l.startswith(b"hdr=") else [l])]
        if said_by(read(app, f)) != want:
            bad("a value in %s is not the tree's" % f)
    if [l for l in read(app, "inside", "settings.txt").splitlines() if l.startswith(b"hdr=")] != [b"hdr=off"]:
        bad("a new player's settings do not start with HDR Off")
    if [l for l in read(app, "inside", "settings.txt").splitlines() if l.startswith(b"picture.widescreen=")] != [b"picture.widescreen=on"]:
        bad("a new player's settings do not start with Widescreen On")
    for f in files:
        kind = os.path.splitext(f)[1].lower()
        if kind not in KINDS or (kind in ("", ".bin") and not f.startswith("inside/records/grounding")):
            bad("a file of a kind that is not given out: %s" % f)
        if f.split("/")[-1].lower() in ("records.txt", "app-dir.txt", "log.txt"):
            bad("the developer's own: %s" % f)

    pinned = dict(reversed(l.split("  ", 1)) for l in read(ROOT, "tools", "release", "carried.sha256").decode().splitlines())
    pinned = {f: s for f, s in pinned.items() if f.startswith("inside/records/")}
    carried = {f for f in files if f.startswith("inside/records/")}
    if carried != (set() if no_records else set(pinned)):
        bad("the carried grounding is not the pinned set: %d files, %d pinned" % (len(carried), len(pinned)))
    elif any(hashlib.sha256(read(app, f)).hexdigest() != pinned[f] for f in carried):
        bad("a file of the carried grounding is not the pinned one")

    for f in [exe] + [f for f in files if f.endswith(".dll")]:
        p = Program(read(app, f))
        needs = [l for l in p.libraries() if RUNTIME.match(l)]
        strange = [l for l in p.libraries() if not l.lower().startswith("api-ms-win-") and not os.path.isfile(os.path.join(os.environ["SystemRoot"], "System32", l))]
        if needs or strange:
            bad("%s needs what a player's PC may not have: %s" % (f, ", ".join(needs + strange)))
        if p.machine != 0x8664:
            bad("%s is not for a 64 bit PC" % f)
        if f == exe:
            if not p.windowed:
                bad("the program opens a console window")
            if not {3, 14, 16, 24} <= set(p.resources()):
                bad("the program has not its icon, version and manifest: %s" % p.resources())
            for word, want in (("ProductVersion", version), ("FileVersion", version), ("ProductName", name)):
                if said(os.path.join(app, f), word) != want:
                    bad("the program's %s is %s, not %s" % (word, said(os.path.join(app, f), word), want))

    for f in files:
        if f == exe or f.lower().endswith((".txt", ".html")):
            words = foreign(read(app, f), f == exe)
            if words:
                bad("a player could read a word of the Mac's or of SH Studio in %s: \"%s\"" % (f, words))
        if foreign(f.encode(), False):
            bad("a file is named with a word of the Mac's or of SH Studio: %s" % f)

    builder = names()
    for f in files:
        low = read(app, f).lower()
        for n in builder:
            if n.encode() in low or n.encode("utf-16-le") in low:
                at = low.find(n.encode())
                bad("the builder's name or folder stands in %s: %r" % (f, low[max(0, at - 60):at + 60] if at >= 0 else n))
                break

    for f in ["LICENSE.txt", "libraries.txt", "rust-standard-library.html", "DirectX Shader Compiler/LICENSE.txt", "DirectX Shader Compiler/ThirdPartyNotices.txt",
              "SPIRV-Tools/LICENSE.txt", "Sun maths files/NOTICE.txt"]:
        if "licences/" + f not in files:
            bad("no licences/%s" % f)
    return files


def pack(app, files, out):
    day = os.environ.get("SOURCE_DATE_EPOCH") or subprocess.run(["git", "-C", ROOT, "log", "-1", "--format=%ct"], capture_output=True, text=True).stdout.strip()
    stamp = time.gmtime(int(day or time.time()))[:6]
    part = out + ".part"
    with zipfile.ZipFile(part, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for f in files:
            entry = zipfile.ZipInfo(os.path.basename(app) + "/" + f, stamp)
            entry.external_attr = 0x20
            entry.compress_type = zipfile.ZIP_STORED if f.endswith(".pack") else zipfile.ZIP_DEFLATED
            z.writestr(entry, read(app, f), compresslevel=9)
    with zipfile.ZipFile(part) as z:
        if z.testzip() or len(z.namelist()) != len(files) or any(z.read(os.path.basename(app) + "/" + f) != read(app, f) for f in files):
            os.remove(part)
            sys.exit("check-windows: the zip does not read back as the folder: none made")
    os.replace(part, out)
    data = read(out)
    print("check-windows: %s, %.1f MB, sha256 %s" % (out, len(data) / 1e6, hashlib.sha256(data).hexdigest()))


def main(args):
    options = {a for a in args if a.startswith("--")}
    rest = [a for a in args if not a.startswith("--")]
    if not rest or options - {"--only", "--no-records", "--no-programs"} or len(rest) != (1 if "--only" in options else 2):
        sys.exit(__doc__)
    app = os.path.abspath(rest[0])
    files = look(app, "--no-records" in options, "--no-programs" in options)
    for words in wrong:
        print("check-windows: " + words, file=sys.stderr)
    if wrong:
        sys.exit(1)
    print("check-windows: %d files, %.1f MB, nothing amiss (looked for in every file: %d ways the builder could be named)"
          % (len(files), sum(os.path.getsize(os.path.join(app, f)) for f in files) / 1e6, len(names())))
    if "--only" not in options:
        pack(app, files, os.path.abspath(rest[1]))


main(sys.argv[1:])
