# Building the Windows version

This branch is the Windows source. It draws with Direct3D 12; the Mac app is built from `main`.

## What you need

- 64-bit Windows 10 or 11;
- Git for Windows (the scripts run in its Git Bash);
- Rust 1.101.0 (`rustup default 1.101.0`; the release is built with it);
- Visual Studio 2022 Build Tools with the C++ tools and the Windows SDK 10.0.22621;
- Python 3 (3.13 was used), as `python`;
- Inno Setup 7.1.1, only for the setup file;
- a network connection for the first build: the libraries come from crates.io, the shader compiler from nuget.org.

## The commands

In Git Bash. Git for Windows changes the files' line ends unless told not to; the release is built from them as they are:

```sh
git clone -c core.autocrlf=false -b windows https://github.com/majbal87/silent-hill-rust-remaster.git
cd silent-hill-rust-remaster
cargo build --release -p app                                # only the program, to try the code (10 minutes; the lines below don't need it, and packing replaces it)
bash tools/fetch-compiler-windows.sh out/compiler           # Microsoft's shader compiler (dxcompiler.dll)
bash tools/pack-app-windows.sh out none none out/compiler   # the app's folder and its zip, in out/ (7 minutes)
bash tools/pack-installer-windows.sh "out/Silent Hill Rust Remaster" out "<Inno Setup's folder>/ISCC.exe"   # the setup file, in out/
```

The compiler's warnings are expected.

The release files are made by `tools/release/build-windows.sh`, the same script GitHub Actions runs
(`.github/workflows/release-windows.yml`).

## The carried files

The released app carries two things that are made from the build, not source, so they aren't in this tree: the
drawing programs, compiled ahead of time (`tools/pack-programs/windows.sh`; it needs a graphics card and a game the app
has already prepared from your disc), and the grounding, baked from that prepared game. The two `none` words above build
the app without them. It works the same; its first start and its preparation just take longer.

The release build on GitHub can make neither, so it takes them from a zip of the same version made on a PC, each file
checked against its sha256 (`tools/release/fetch-carried-windows.sh`).
