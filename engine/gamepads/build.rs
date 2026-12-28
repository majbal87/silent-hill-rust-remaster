// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Builds the part of SDL 3 the game takes, from the crate that carries SDL's own source, with the compiler the other C
//! parts use. `config/` says which part (SDL_build_config.h), and stands for the rest (left_out). Nothing on any system
//! but Windows.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=config");
    println!("cargo:rerun-if-changed=src");
    #[cfg(windows)]
    sdl();
}

/// SDL's folders the gamepads stand on; every C file of each (`joystick/hidapi/steam` is only a header's).
#[cfg(windows)]
const FOLDERS: [&str; 30] = [
    "",
    "atomic",
    "core",
    "core/windows",
    "cpuinfo",
    "dynapi",
    "events",
    "filesystem",
    "filesystem/windows",
    "hidapi",
    "io",
    "io/generic",
    "io/windows",
    "joystick",
    "joystick/hidapi",
    "joystick/virtual",
    "joystick/windows",
    "libm",
    "loadso/windows",
    "locale",
    "locale/windows",
    "main",
    "main/windows",
    "misc",
    "misc/windows",
    "stdlib",
    "thread",
    "thread/windows",
    "time",
    "timer",
];

#[cfg(windows)]
fn sdl() {
    let source = std::path::Path::new(sdl3_src::SOURCE_DIR);
    let src = source.join("src");
    let mut build = cc::Build::new();
    build
        .include("config")
        .include(source.join("include"))
        .include(&src)
        .define("SDL_STATIC_LIB", None)
        .define("SDL_BUILD_MAJOR_VERSION", "3")
        .define("SDL_BUILD_MINOR_VERSION", "4")
        .define("SDL_BUILD_MICRO_VERSION", "22")
        .warnings(false);
    if std::env::var_os("CARGO_FEATURE_STAND_IN").is_some() {
        build.define("STAND_IN", None);
    }
    for ours in ["config/left_out", "src/pads"] {
        build.file(std::path::Path::new(ours).with_extension("c"));
    }
    let more = ["thread/generic/SDL_syscond", "thread/generic/SDL_sysrwlock", "time/windows/SDL_systime", "timer/windows/SDL_systimer"];
    for f in more {
        build.file(src.join(f).with_extension("c"));
    }
    for folder in FOLDERS {
        let mut files: Vec<_> = std::fs::read_dir(src.join(folder))
            .unwrap_or_else(|e| panic!("SDL's {folder}: {e}"))
            .filter_map(|f| f.ok().map(|f| f.path()))
            .filter(|f| f.extension().is_some_and(|e| e == "c") && f.file_stem().is_some_and(|n| n != "pch"))
            .collect();
        files.sort();
        build.files(files);
    }
    build.compile("sdl3_gamepads");
    for lib in ["advapi32", "cfgmgr32", "gdi32", "imm32", "ole32", "oleaut32", "setupapi", "shell32", "user32", "version", "winmm"] {
        println!("cargo:rustc-link-lib={lib}");
    }
}
