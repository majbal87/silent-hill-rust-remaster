// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the player's disc once into a data folder: `convert_once <disc .cue or .bin> <data folder>`. Prints the
//! time it took and whether the folder is then current by its stamp alone.

use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, disc, data] = args.as_slice() else {
        eprintln!("usage: convert_once <disc .cue or .bin> <data folder>");
        std::process::exit(2);
    };
    let (disc, data) = (PathBuf::from(disc), PathBuf::from(data));
    println!("current before: {}", convert::is_current(&data));
    let start = Instant::now();
    if let Err(e) = convert::convert(&disc, &data) {
        eprintln!("refused: {e}");
        std::process::exit(1);
    }
    println!("converted in {:.1} s", start.elapsed().as_secs_f64());
    println!("current after: {}", convert::is_current(&data));
}
