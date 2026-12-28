#!/usr/bin/env python3
# Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
# SPDX-License-Identifier: GPL-3.0-only

"""The notices of the open-source libraries an app of this tree is built from, made from the build's own list.

    python3 tools/licences/notices.py <folder>           writes <folder>/libraries.txt (and the page named below)
    python3 tools/licences/notices.py --check <folder>   stops unless what <folder> holds of them is what this tree makes now

Why: most of these libraries' licences (MIT, Apache-2.0, BSD and the like) ask that their notice goes with every copy of
a program built from them. Every way an app is put together here calls this at that moment (tools/pack-app.sh,
tools/dev-app.sh; an installer outside the tree calls it from the tree its program was built from), so the notices are
always this build's: nothing is kept in git that could go stale.

The list: 'cargo tree --locked' for this computer's kind, a Mac or a Windows PC (the same Cargo.lock the build reads):
every package the app's own package is built from there, the ones that only run while it is built too; the tree's own
packages are not libraries. ('cargo metadata' alone says too much: it asks each library for what every system wants of
it, so a Mac's list would name the libraries of Windows' way to the graphics card.) A package outside the registry (vendor/) is one like any other. With them the Rust standard library, built into every program:
the toolchain's own COPYRIGHT and two licences, and beside libraries.txt its makers' own page of the notices of what the
standard library itself is built from (rust-standard-library.html, where the toolchain carries one).

Each library's notice: the notice files its own package carries (LICENSE*, COPYING*, NOTICE*, COPYRIGHT*, UNLICENSE*,
PATENTS*), at its top and beside code of others it carries inside. A package that carries none takes the files kept for
it here, tools/licences/kept/<its makers' repository>/ (from.txt there: the libraries it serves, the licence each
states, where the files come from). The GNU GPL's text is left out where it is offered as a choice beside another
licence (the other one is taken). Every notice is carried as its makers wrote it, their names and mail addresses
included (a licence asks for its notice as written): only line ends and spaces at a line's end are made even.

It stops, with a plain line, and writes nothing, when:
- a library states a licence that asks for more than its notice, or one not known here (NOTICE_ONLY): a person decides;
- a library has no notice file, neither its own nor a kept one, or its kept one is for another licence;
- a hand-written note (app/macos/licences/<library>.txt) names another version than the build carries;
- the Rust toolchain's own notices are not found;
- the builder's home folder, or their account as a folder of users or home, stands anywhere in the result (a shared app
  names nobody). The bare account name is not looked for: it may be a word or a name the notices hold (test, john).
"""
import json, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
KEPT = os.path.join(HERE, "kept")
NOTES = os.path.join(ROOT, "app", "macos", "licences")
OUT = "libraries.txt"
# The Rust standard library's own page of notices, as the toolchain names it and as it is carried.
RUST_PAGE = ("COPYRIGHT-library.html", "rust-standard-library.html")
# The package whose program the app is.
APP = "app"
# Licences that ask only that their notice (or nothing at all) goes with a copy.
NOTICE_ONLY = {"MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "Unlicense",
               "CC0-1.0", "Unicode-3.0", "Unicode-DFS-2016", "BSL-1.0"}
NOTICE_FILE = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicen[cs]e|patents)", re.I)
# Names that begin like a notice but are code or data.
NOT_A_NOTICE = re.compile(r"\.(rs|c|h|cc|cpp|m|py|js|sh|toml|json|ya?ml|html|png|svg)$", re.I)


class Stop(Exception):
    pass


def run(*cmd):
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")
    if done.returncode != 0:
        raise Stop("%s failed: %s" % (" ".join(cmd[:2]), done.stderr.strip()[-400:]))
    return done.stdout


def text_of(path):
    with open(path, "rb") as f:
        raw = f.read()
    text = raw.decode("utf-8", "replace").replace("\r\n", "\n").replace("\r", "\n")
    return "\n".join(line.rstrip() for line in text.split("\n")).strip("\n")


def takable(stated):
    """Whether the licence a library states offers a choice made only of notice-only licences."""
    choices = re.split(r"\s+OR\s+|/", stated.replace("(", " ").replace(")", " ").strip())
    return any(c.strip() and all(part.strip() in NOTICE_ONLY for part in re.split(r"\s+AND\s+", c.strip())) for c in choices)


def is_gpl(text):
    """Whether a notice file is the GNU GPL's own text (it opens with its title)."""
    return text.lstrip().startswith("GNU GENERAL PUBLIC LICENSE")


def notice_files(folder):
    """The notice files under a package's folder: (path inside it, text), its top's first."""
    found = []
    for at, folders, files in os.walk(folder):
        folders.sort()
        named = sorted(f for f in files if NOTICE_FILE.match(f) and not NOT_A_NOTICE.search(f))
        texts = [(f, text_of(os.path.join(at, f))) for f in named]
        others = [t for _, t in texts if not is_gpl(t)]
        for f, t in texts:
            if not t.strip():
                continue
            if is_gpl(t):
                if others:
                    continue  # offered as a choice beside another licence: the other one is taken
                raise Stop("%s holds only the GNU GPL's text: a person decides" % os.path.join(os.path.basename(folder), os.path.relpath(at, folder)))
            found.append((os.path.relpath(os.path.join(at, f), folder), t))
    return found


def kept():
    """The kept notices: library name -> (the licences it may state, the folder's name, its files)."""
    by = {}
    if not os.path.isdir(KEPT):
        return by
    for name in sorted(os.listdir(KEPT)):
        folder = os.path.join(KEPT, name)
        if not os.path.isdir(folder):
            continue
        try:
            head = text_of(os.path.join(folder, "from.txt"))
        except OSError:
            raise Stop("tools/licences/kept/%s has no from.txt (library:, licence: and from: lines)" % name)
        libraries = re.findall(r"^library:\s*(.+)$", head, re.M)
        licences = set(re.findall(r"^licence:\s*(.+)$", head, re.M))
        files = [(f, text_of(os.path.join(folder, f))) for f in sorted(os.listdir(folder)) if f != "from.txt"]
        if not libraries or not licences or not files:
            raise Stop("tools/licences/kept/%s: from.txt names no library or no licence, or no notice file is beside it" % name)
        for library in libraries:
            by[library.strip()] = (licences, name, files)
    return by


def libraries():
    """The build's libraries: (name, version, the licence it states, where it comes from, its notice files)."""
    host = re.search(r"^host: (.+)$", run("rustc", "-vV"), re.M).group(1)
    data = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", host,
                          "--manifest-path", os.path.join(ROOT, "Cargo.toml")))
    packages = {(p["name"], p["version"]): p for p in data["packages"]}
    if len(packages) != len(data["packages"]):
        raise Stop("two packages of one name and version from two places: which of them the app is built from is not known")
    own = {(p["name"], p["version"]) for p in data["packages"] if p["id"] in set(data["workspace_members"])}
    # (Each line: the name, the version with a v before it, and where from when it is not the registry.)
    built = run("cargo", "tree", "--locked", "--package", APP, "--target", host, "--edges", "normal,build", "--prefix", "none",
                "--no-dedupe", "--format", "{p}", "--manifest-path", os.path.join(ROOT, "Cargo.toml"))
    reached = {(name, version[1:]) for name, version in (line.split()[:2] for line in built.splitlines() if line.strip())}
    if not reached & own or not reached <= set(packages):
        raise Stop("cargo's two lists of the build do not fit each other: %s" % sorted(reached - set(packages))[:5])
    keep = kept()
    out, used = [], set()
    for i in sorted(reached - own, key=lambda i: (i[0].lower(), i[1])):
        p = packages[i]
        name, version, stated = p["name"], p["version"], (p.get("license") or "").strip()
        if not stated or not takable(stated):
            raise Stop("%s %s states the licence '%s': not one known here to ask only for its notice (NOTICE_ONLY in tools/licences/notices.py): a person decides" % (name, version, stated or "none"))
        folder = os.path.dirname(p["manifest_path"])
        files = notice_files(folder)
        if p.get("license_file"):
            extra = os.path.normpath(os.path.join(folder, p["license_file"]))
            if os.path.isfile(extra) and os.path.relpath(extra, folder) not in [f for f, _ in files]:
                files.insert(0, (os.path.basename(extra), text_of(extra)))
        if not any(os.sep not in f for f, _ in files):
            # None of its own at its top: the kept ones.
            if name not in keep:
                raise Stop("%s %s (%s) carries no notice file and none is kept for it: put its makers' own licence file in tools/licences/kept/<their repository>/ with a from.txt (library: %s, licence: %s, from: where); its repository: %s" % (name, version, stated, name, stated, p.get("repository") or "not named"))
            licences, kept_in, kept_files = keep[name]
            if stated not in licences:
                raise Stop("%s %s states the licence '%s', the notice kept for it (tools/licences/kept/%s) is for %s: look at its makers' repository again" % (name, version, stated, kept_in, " / ".join(sorted(licences))))
            files = kept_files + files
            used.add(name)
        where = p.get("repository") or p.get("homepage") or ""
        if p.get("source") is None:
            where = (where + ", " if where else "") + "carried in this app's source with changes (vendor/)"
        out.append((name, version, stated, where, files))
    idle = sorted(set(keep) - used)
    if idle:
        print("notices: kept for libraries the build no longer needs them for (tools/licences/kept): %s" % ", ".join(idle), file=sys.stderr)
    return out


def rust():
    """The Rust standard library, built into every program: the toolchain's own notices, and its page of the notices
    of what the standard library is built from (none where the toolchain carries none)."""
    root = run("rustc", "--print", "sysroot").strip()
    version = run("rustc", "--version").split()[1]
    docs = [os.path.join(root, "share", "doc", d) for d in ("rustc", "rust", os.path.join("rust", "html"))]
    page = next((text_of(os.path.join(d, RUST_PAGE[0])) for d in docs if os.path.isfile(os.path.join(d, RUST_PAGE[0]))), None)
    for folder in [root] + docs:
        files = [(f, text_of(os.path.join(folder, f))) for f in ("COPYRIGHT", "LICENSE-MIT", "LICENSE-APACHE") if os.path.isfile(os.path.join(folder, f))]
        if len(files) == 3:
            where = "https://www.rust-lang.org" + (", its own page of notices beside this file: " + RUST_PAGE[1] if page else "")
            return ("The Rust standard library", version, "MIT OR Apache-2.0", where, files), page
    # Rust's own installer (rustup, as on Windows) lays the same out another way: the licences' texts in a folder, and the
    # copyrights, the standard library's own among them, in its page.
    texts = os.path.join(root, "share", "doc", "rust", "licenses")
    files = [(f, text_of(os.path.join(texts, f))) for f in ("MIT.txt", "Apache-2.0.txt") if os.path.isfile(os.path.join(texts, f))]
    if page and len(files) == 2:
        return ("The Rust standard library", version, "MIT OR Apache-2.0", "https://www.rust-lang.org, its own page of notices beside this file: " + RUST_PAGE[1], files), page
    raise Stop("the Rust toolchain's own notices (COPYRIGHT, LICENSE-MIT, LICENSE-APACHE) are not under %s nor its share/doc" % root)


def notes(all_libraries):
    """The hand-written notes: one named for a library and naming a version names the build's."""
    versions = {}
    for name, version, _, _, _ in all_libraries:
        versions.setdefault(name, set()).add(version)
    if not os.path.isdir(NOTES):
        return
    for f in sorted(os.listdir(NOTES)):
        name = os.path.splitext(f)[0]
        said = re.search(r"version ([0-9][0-9A-Za-z.+-]*[0-9A-Za-z])", text_of(os.path.join(NOTES, f)))
        if name in versions and said and said.group(1) not in versions[name]:
            raise Stop("app/macos/licences/%s names version %s, the build carries %s: correct the note" % (f, said.group(1), ", ".join(sorted(versions[name]))))


def builder():
    """The builder's home folder, and their account as a folder of users or home, as this system names them."""
    home = os.path.expanduser("~")
    if os.name == "nt":
        return home, home.replace(os.sep, "/"), *accounts(os.path.basename(home), os.environ.get("USERNAME", ""))
    import pwd
    me = pwd.getpwuid(os.getuid())
    return home, me.pw_dir, *accounts(me.pw_name)


def accounts(*names):
    return [place + slash + n for n in names if n for place in ("Users", "home") for slash in ("\\", "/", "\\\\")]


def made():
    """What the folder is given: file name -> text; and the counts said after."""
    standard, page = rust()
    all_libraries = libraries() + [standard]
    notes(all_libraries)
    by_text, order = {}, []
    for name, version, _, _, files in all_libraries:
        for f, t in files:
            if t not in by_text:
                by_text[t] = []
                order.append(t)
            by_text[t].append("%s %s (%s)" % (name, version, f))
    rule = "=" * 100
    lines = [
        "Open-source libraries",
        "",
        "This app is built from the open-source libraries listed here (the ones that only work while it is built too).",
        "Their licences ask that their notices go with every copy: the notices follow the list, each text once, under the",
        "libraries and files it stands for. Where a library offers a choice of licences, one that asks only for its notice",
        "is taken. Every notice stands as its makers wrote it. Thank you to everyone who made them.",
        "",
        "The libraries (%d)" % len(all_libraries),
        "",
    ]
    for name, version, stated, where, _ in all_libraries:
        lines.append("  %s %s | %s%s" % (name, version, stated, " | " + where if where else ""))
    lines += ["", "The notices (%d texts)" % len(order), ""]
    for t in order:
        lines += [rule, "\n".join(wrap(by_text[t])), rule, "", t, ""]
    files = {OUT: "\n".join(lines) + "\n"}
    if page:
        files[RUST_PAGE[1]] = page + "\n"
    for word in builder():
        for name, text in files.items():
            if word and len(word) > 2 and re.search(r"(?<![A-Za-z0-9])" + re.escape(word) + r"(?![A-Za-z0-9])", text, re.I):
                raise Stop("the builder's home folder or account name stands in the notices (%s): find where before any copy is shared" % name)
    return files, len(all_libraries), len(order)


def wrap(names, width=100):
    """Names joined with commas into lines of at most 'width'."""
    out, line = [], ""
    for n in names:
        piece = n + ", "
        if line and len(line) + len(piece) > width:
            out.append(line.rstrip())
            line = ""
        line += piece
    out.append(line.rstrip().rstrip(","))
    return out


def main(args):
    check = args[:1] == ["--check"]
    if check:
        args = args[1:]
    if len(args) != 1:
        raise Stop("usage: notices.py [--check] <folder>")
    files, count, texts = made()
    if check:
        for name, text in files.items():
            path = os.path.join(args[0], name)
            try:
                with open(path, encoding="utf-8") as f:
                    there = f.read()
            except OSError:
                raise Stop("%s is missing" % path)
            if there != text:
                raise Stop("%s is not what this tree's build makes now (another build's, or changed)" % path)
        print("notices: %s holds this build's (%d libraries, %d texts: %s)" % (args[0], count, texts, ", ".join(files)))
        return
    os.makedirs(args[0], exist_ok=True)
    for name, text in files.items():
        with open(os.path.join(args[0], name), "w", encoding="utf-8") as f:
            f.write(text)
    print("notices: %d libraries, %d texts, %d KB, into %s: %s" % (count, texts, sum(len(t.encode()) for t in files.values()) // 1024, args[0], ", ".join(files)))


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except Stop as stop:
        print("notices: %s" % stop, file=sys.stderr)
        sys.exit(1)
