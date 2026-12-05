# Silent Hill Rust Remaster

<p align="center"><img src="app/macos/AppIcon.png" width="360" alt="Silent Hill Rust Remaster"></p>

The original Silent Hill (PlayStation, 1999) as a native Mac app, rewritten in Rust. Not an emulator.

## Download and play

### [Download the app: Silent Hill Rust Remaster 1.4 (.dmg)](https://github.com/majbal87/silent-hill-rust-remaster/releases/download/v1.4/Silent-Hill-Rust-Remaster-1.4.dmg)

Or open the [Version 1.4 release page](https://github.com/majbal87/silent-hill-rust-remaster/releases/tag/v1.4), which has the app and the two guides together.

1. Download the app above and open it. Drag Silent Hill Rust Remaster onto Applications.
2. Open it. The first time, the Mac stops it;
   [guide 1: how to install and play](https://github.com/majbal87/silent-hill-rust-remaster/releases/download/v1.4/1-How-to-install-and-play.html) shows what to do.
3. Point it once at your own copy of the game. It builds everything it needs from that, and you play.

What you need: a Mac with Apple Silicon and macOS 14 or later, and your own copy of the game (the US release,
SLUS-00707, version 1.1, as a Redump image: the `.bin` and the `.cue`). The app does not carry the game.

[Guide 2: what is new in the Remaster](https://github.com/majbal87/silent-hill-rust-remaster/releases/download/v1.4/2-What-is-new-in-the-Remaster.html) shows every addition with pictures. The
guides are pages: download them, then open them in your browser. From 1.4 on, each version's download stays on the
[Releases page](https://github.com/majbal87/silent-hill-rust-remaster/releases).

## Watch it

[![Silent Hill Rust Remaster on video](https://img.youtube.com/vi/WkL1p0RmMbk/maxresdefault.jpg)](https://www.youtube.com/watch?v=WkL1p0RmMbk)

[Watch the Remaster on YouTube](https://www.youtube.com/watch?v=WkL1p0RmMbk) before you download it.

## What you get

The game as you remember it. It still runs at its original 30 steps a second, so enemies, puzzles and cutscenes behave
as on the PlayStation; only the picture is drawn at your screen's own rate (60, 120, up to 240).

- Native resolution up to 4K: the 3D no longer wobbles, and the textures are the original ones, not filtered.
- HDR that fits your screen by itself.
- The flashlight lit per pixel, and baked contact shadows where things meet the floor and the walls.
- Full colour with no banding, with a fine grain of the original dither kept on top.
- Paper maps redrawn so the street and room names can be read.
- PS5 controller: vibration, trigger resistance on the guns, sounds from the controller's own speaker (on its cable).
- Instant loading, and about twenty of the original's bugs fixed.
- Every addition to the look and the controller can be switched off. One setting puts the whole look back to the
  original.

## The story

It started in October, with me just wanting to play Silent Hill again, as good as I remembered it. The first
versions turned the decompilation's C into Rust and added a few features on top, but the game still ran on a modelled PlayStation underneath: in the end, a fancy
emulation. I was not satisfied.

So it grew, from playing a game into remastering one and fine-tuning it. The heavy work was in November: I started
over to make it truly native, trying different ways to port it until one really worked. That
gave it a real 3D engine with a true depth buffer, one that features can be added to. Once the game ran, the features
went in. Then came two weeks of optimizing it and fixing bugs, until it reached this stage.

The result is highly polished. I will not say it has no bugs, but I know when something feels like a company released
it, and any issue that turns up will be fixed. The goal has not changed: the game as good as people remember it.

## Credit

Built on [silent-hill-decomp](https://github.com/shdecompilations/silent-hill-decomp), the community decompilation:
the game's rules here are its C code translated into Rust (2026) and joined to a new engine (drawing, sound, window and
controller) written for this app. Its authors are not involved in this project and do not endorse it.

# The source

Everything below is for whoever wants to read the code, build it or change it. This is the source of Version 1.4.

It is not an emulator: no PlayStation processor, BIOS or program runs in it, and none ships with it. Where the game's
look and sound depend on how the console's chips behaved (the sound chip's reverb and envelopes, the graphics chip's
blends and colour steps, its fixed-point maths, its frame rate), that behaviour is written out again natively.

## The work

silent-hill-decomp has its own aim, and meets it: to recover the original program exactly as it ran on the PlayStation,
written for that console's own libraries and chips. A native app is a different job. Building one on top of it meant:

- translating the game's rules into Rust (about 173,000 lines with their tests and notes), and keeping them faithful
  on purpose, so enemies, puzzles
  and cutscenes behave as they do on the console;
- replacing everything underneath them with a new engine (about 46,000 lines): drawing on Metal, the sound, the window,
  the clock and the controller;
- a disc reader (about 18,000 lines) that turns the player's own disc into the app's files: models, animations,
  pictures, sounds, voices, music and movies;
- drawing the picture at the screen's own resolution and refresh rate (up to 4K, 60 to 240 a second) while the game
  still runs its original 30 steps a second, which is what normally breaks this game;
- two weeks of optimizing and fixing bugs at the end, about 1,800 automated tests in this tree, and the whole game
  replayed and compared before each release.

Other ports of the game exist. [SH1PC](https://github.com/SlickAmogus/sh1pc), made for Windows first with Linux and macOS builds in progress, runs the
decompilation's C code on a layer that re-creates the PlayStation's libraries. This one takes another road: no
PlayStation layer underneath, the rules in Rust, on an engine written for the Mac.

The aim was never only a port that plays. It was a polished one: the look, the sound and the feel of the controller
tuned scene by scene, and every addition checked against the original so the game itself stays the game.

## What is in here

| Folder | What it is |
| --- | --- |
| `game/` | The game's rules: Harry, the enemies, the rooms' events, the menus and screens. |
| `engine/core/` | The engine's plain faces: what the game asks to be drawn and played, the settings, the saves. |
| `engine/gpu/` | The renderer: the real 3D scene and the 2D screens on the graphics card (wgpu on Metal), HDR, the flashlight per pixel, the baked grounding. |
| `engine/sound/` | The sound: the game's voices and music rendered in floating point at any output rate. |
| `engine/platform/` | The loop, the window, the screen's clock and the controllers. |
| `convert/` | The disc reader: reads the player's own disc image once into the app's files. |
| `app/` | The Mac app: the first open, the window, and `app/inside/`, what the app carries (its start settings, the redrawn paper maps, the flashlight and the radio Harry wears). |
| `vendor/wgpu-hal-25.0.2/` | wgpu-hal 25.0.2 as published, with three changes, listed in `vendor/wgpu-hal-25.0.2.md`. |
| `tools/` | The scripts that make the app from a build. |

The comments are the build's working notes as they stood. They speak of "the owner" (who the app was made for), of
"the translation", "Version 1" and "Version 2" (this project's earlier builds, from which the rules were checked), of
"SH Studio" (the tool the looks were tuned in; not part of this tree, it will be shared at a later date), of "the lead"
(who ran the work) and "the Efficient game" (the build this app was made from), and they
point at notes and reference folders (`docs/`, `reference/`,
`work/`) that are not part of this tree.

## Building

You need:

- a Mac with Apple Silicon, macOS 14 or later;
- Apple's Command Line Tools (`xcode-select --install`): the C compiler, the linker and `python3`;
- Rust 1.88 or later (built with 1.98.1);
- a network connection for the first build, which downloads the libraries from crates.io.

```sh
sh tools/pack-app.sh out              # builds, then makes out/app.noindex/Silent Hill Rust Remaster.app (about 7 minutes)
cargo build --release -p app          # or only the program: target/release/silent-hill-remaster (about 3 minutes)
```

The app is for the Mac only: it draws with Metal.

The released app also carries two things made from the build, which are not source and not in this tree: the drawing
programs compiled ahead (`tools/pack-programs/pack.sh`; it needs the full Xcode's Metal toolchain and a game already
prepared by the app from your disc) and the grounding baked from that prepared game. Without them the app works the same; its first start and its preparation take longer. The top of
`tools/pack-app.sh` says how to give them.

## Versions

From 1.4 on, each version is a Release with its `.dmg`, and a tag on the source it was built from. Versions 1.0 to 1.3
were not published here.

- **1.4** (Dec 5, 2026): at the Twinfeeler's pit the fallen grating no longer flickers with the sand.
- **1.3** (Dec 5, 2026): the fixes of a complete review of the game; the Brightness screen shows HDR with two real
  pictures side by side; a Square press made while the gun comes down is kept.
- **1.2** (Dec 4, 2026): HDR fits every screen by itself; HDR PEAK reads in per cent, with AUTO ADJUST under it.
- **1.1** (Dec 4, 2026): Apple's performance overlay starts hidden; Shift F9 shows it.
- **1.0** (Dec 3, 2026): the first shared version: graphics settings switch at once, the performance readout, the
  reload by hand on Square, the version on the title screen.

## Licence

GNU General Public License, version 3 (the file `LICENSE`), the licence of silent-hill-decomp, whose notice is kept:

    Copyright (C) 2026 shdecompilations
    This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public
    License as published by the Free Software Foundation, version 3.

The translation into Rust and everything else here: Copyright (C) 2026 Majbal87, under the
same licence, with no warranty.

The libraries the app is built from keep their own licences; the app carries every one's notice
(`tools/licences/`, `app/macos/licences/`). `vendor/wgpu-hal-25.0.2/` is under its own (MIT or Apache 2.0).

Silent Hill is a trademark of Konami Digital Entertainment. This project is not made, supported or endorsed by Konami.
The game is Konami's. This tree holds none of the disc's files (pictures, models, sounds, movies) except: the paper maps in `app/inside/`, redrawn from the
game's own so their names can be read; the flashlight and the radio from the game's item screen, also there; and the
app's icon, made from the game's title picture.
