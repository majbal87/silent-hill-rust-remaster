// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Silent Hill Remaster: the app. It finds the converted records (or converts the player's disc once), builds the
//! game's world from them and runs it on the engine's loop: the renderer draws, the sound renderer plays. No game
//! rules here.
//!
//! ```text
//! silent-hill-remaster [--disc <.cue>] [--records <folder>] [--app-dir <folder>] [--deadline-secs S]
//!     the window (the owner starts it; nothing else does); with no disc or records given and the app folder's game
//!     not prepared, the first open's window comes first: the player's game chosen, prepared, their saves brought in
//!     (first_open.rs); with the disc given (SH_DISC: the Efficient game) and no records, the same window shows the
//!     preparing while the game is not prepared, the disc given read without asking
//! silent-hill-remaster --headless --frames N --out <folder> [--every K] [--from P] [--deadline-secs S] [--pads <file>]
//!     [--size WxH] [--disc <.cue>] [--records <folder>] [--app-dir <folder>] [--named <file>] [--load-save <number>] [--feel-log <folder>]
//!     [--sound-log <file>]
//!     [--measure-from F] [--at F,F,...] [--screen-hz H] [--watch <file> [--watch-pictures <folder>]]
//!     no window and no sound device: N game frames on a steady fake 60 Hz screen clock (H Hz with --screen-hz: the
//!     window's 120 Hz display, say), every K-th picture as a PNG
//!     (with --at, only the first picture of each game frame listed: a check's moments),
//!     the sound rendered to sound.wav, the counters to counters.txt; with --named, the named-state line each step; with --sound-log, a line for each sound the game keys on directly
//!     (menu sounds among them): its game frame, state, sound, voice, loudness and the game's volume then;
//!     with --feel-log <folder>, the controller feel's record there (feel.txt, controller.wav: feel.rs `record`);
//!     with --load-save, the game starts from the player's save of that number (the app folder's saves, read only:
//!     copied into the run's memory, never written), the boot's autoload loading it; with --measure-from, the card's
//!     pass times counted from game frame F only (one place's own cost); with --watch, a check's watch of what each
//!     picture drew (watch.rs, tools/drawn-check): every picture drawn three times, so its times are not the app's
//!     --x-note: the window's X note on (Continue after a load, hold X to skip), to look at it; a replay leaves it off
//!     --readout simple|full: the window's readout laid over each picture with numbers given, not read (the same every
//!     run; --size taken as a screen of 2 pixels a point), to look at it, with --readout-left in the bar left of the
//!     picture; a replay leaves it off
//! silent-hill-remaster --import-saves <folder or file>... [--app-dir <folder>]
//!     the player's saves into the Remaster's saves, once, on the player's say, from the files and folders given (read
//!     only; a folder's own files): the Remaster's own (save-<number>.save), Version 1's (*.shsave) and the console's
//!     memory card's (card images and single saves taken off a card, as emulators and card tools keep them); one save
//!     for copies of one, each under its own number (the player's order), never replacing a Remaster save, each file
//!     or save not taken named with its reason; and the extras they unlocked (Version 1's settings.shsettings, a card's
//!     options, a Remaster's settings.txt) added to the Remaster's options in settings.txt; a second run changes
//!     nothing (saves_import.rs)
//! silent-hill-remaster --bake-grounding [--records <folder>] [--disc <.cue>]
//!     the rooms' grounding traced once into the records (grounding.rs; also after a fresh conversion)
//! silent-hill-remaster --list-saves [--app-dir <folder>]
//!     the Remaster's saves, one line each: the place and map saved on, the story flags set, the play time, the date
//! ```
//!
//! One picture: the game's own, in full colour, at the window's own pixels (gpu) unless the picture's settings say
//! otherwise: `picture.resolution`, `picture.scale`, `picture.size` (the Options' Graphics page) and `jitter`,
//! `jitter.strength`, `jitter.colour`, `jitter.grain` (SH Studio's Jitter page), engine::picture. The settings the app
//! reads, each at the start:
//! - `window.width`, `window.height`: the window's inside in points (896 and 672 when unset; on a Retina screen each
//!   point is 2x2 pixels).
//! - `fullscreen=on|off` (off unless set on): the Mac's own full screen at the start. The green button and Cmd+Ctrl+F
//!   switch it at any time.
//! - `readout=off|simple|full` (off unless set): the window's performance readout (readout.rs), the Graphics & Music
//!   page's Performance row, and `readout.side=right|left` (right unless set), its Side row: the bar it stands in; read
//!   at the start and whenever a row changes.
//! - `rumble`, `rumble.big`, `rumble.small`, `rumble.thump`: the plain rumble (platform::controllers::RumbleTuning).
//! - `feel`, `feel.<vibration>`, `feel.sound.<sound>`, `feel.trigger.<gun>`: the owner's controller feel as SH Studio's
//!   Controls page tuned it, his values when unset; `feel=off` the plain rumble (feel.rs).
//! - `cybil.depth`, `cybil.torn`, `cybil.up`, `cybil.across`, `cybil.angle`, `cybil.turn`, `cybil.size`: the owner's
//!   design of possessed Cybil's torn back and the parasite in it, as SH Studio's cybil.txt names them (his saved
//!   values when unset; game/src/chars/on_back.rs), a feature he asked for.
//! - `on_harry.flashlight`, `on_harry.radio`: the owner's design of Harry's flashlight and radio as SH Studio's On Harry
//!   page saves them (its on-harry.txt lines: `design | placement | size% | in the pocket | colour .. | case ..`), the
//!   designs' folders copied by it into `on-harry/` in the app folder (on_harry.rs; game/src/chars/on_harry.rs), a
//!   feature he asked for. None set: nothing on him.
//! The `children.` keys (his Abstract Boy and Abstract Girl, set aside Nov 21: the tag with-abstract-children-nov21) are
//! left unread: every Grey Child is drawn as the disc has it. The game keeps its own Options in the same file (`game.` keys: game::keep_options).
//!
//! The disc: `--disc`, else `SH_DISC`, else chosen by the player in the first open's window (first_open.rs); needed
//! only until the records, and Sound: Original's set in them, are made (records.rs). The app folder:
//! `~/Library/Application Support/<APP_NAME>` (records in `data/`, `settings.txt`, `saves/`, the paper maps' finer
//! pictures made from the records in `clear-maps/`: made_maps.rs); `--app-dir`'s, else the
//! one a check's bundle names inside it (`Contents/Resources/app-dir.txt`, tools/dev-app.sh: the player's app names
//! none). What the app carries inside itself (inside.rs: the owner's looks, effects and feel, Harry's designs, the X
//! note's place) is independent of editing tools. A new player's settings.txt starts as the
//! carried one.
//!
//! Fixed numbers, who decided them (ours): the headless run's default deadline (10 minutes) and K (60, a picture a
//! second). The window has no deadline of its own: the player's game never ends on its own, it closes when the player
//! closes it. A test's window run asks for its end with `--deadline-secs` (every test run ends on its own).

// Windows opens a console beside a program that does not say it has windows of its own.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod clear_maps;
mod feel;
mod first_open;
mod headless;
mod inside;
mod live;
mod made_maps;
mod map_looks;
mod on_harry;
mod on_harry_made;
mod play;
mod previews;
mod grounding;
mod readout;
mod records;
mod saves_import;
mod uninstall;
#[cfg(windows)]
mod uninstall_program;
mod watch;
mod x_note;
mod x_note_art;
mod window;

use std::path::PathBuf;
use std::time::Duration;

/// The app's name (the owner, Dec 1): its folder in Application Support, its window's title and its bundle (tools/pack-app.sh reads it here).
const APP_NAME: &str = "Silent Hill Rust Remaster";
const HEADLESS_DEADLINE: Duration = Duration::from_secs(10 * 60);
/// The window's inside in points when the settings name none (ours: the game's 4:3, at a size that fits a laptop).
const DEFAULT_WINDOW: [f64; 2] = [896.0, 672.0];

fn main() {
    // (The game's second process, which gives the controller back should the game die: controllers/win/let_go.rs.)
    #[cfg(windows)]
    if platform::controllers::win::let_go::served() {
        return;
    }
    if let Err(e) = run(std::env::args().skip(1).collect()) {
        eprintln!("[app] {e}");
        #[cfg(windows)]
        end(1);
        std::process::exit(1);
    }
    #[cfg(windows)]
    end(0);
}

/// The program's end once all of its own is saved and let go: the app folder let go first (`hold`), so the game started
/// again meanwhile is not refused by one that is over.
#[cfg(windows)]
fn end(code: i32) {
    HELD.lock().unwrap_or_else(|e| e.into_inner()).clear();
    platform::controllers::win::leave(code);
}

#[derive(Default)]
struct Args {
    headless: bool,
    disc: Option<PathBuf>,
    records: Option<PathBuf>,
    app_dir: Option<PathBuf>,
    frames: Option<u64>,
    out: Option<PathBuf>,
    every: Option<u64>,
    from: Option<u64>,
    measure_from: Option<u64>,
    at: Vec<u64>,
    deadline: Option<Duration>,
    pads: Option<PathBuf>,
    size: Option<[u32; 2]>,
    screen_hz: Option<u32>,
    named: Option<PathBuf>,
    feel_log: Option<PathBuf>,
    sound_log: Option<PathBuf>,
    sound_trace: Option<PathBuf>,
    import_saves: Option<Vec<PathBuf>>,
    list_saves: bool,
    load_save: Option<u32>,
    watch: Option<PathBuf>,
    watch_pictures: Option<PathBuf>,
    hdr: Option<(f32, f32)>,
    x_note: bool,
    readout: Option<engine::window::Readout>,
    readout_left: bool,
    check_again: bool,
    bake_grounding: bool,
    pack_programs: Option<PathBuf>,
    check_programs: Option<PathBuf>,
    compile_programs: Option<PathBuf>,
    #[cfg(windows)]
    uninstall: bool,
    #[cfg(windows)]
    finish_uninstall: Option<PathBuf>,
    #[cfg(windows)]
    after: u32,
}

fn parse(list: Vec<String>) -> Result<Args, String> {
    let mut a = Args::default();
    // (`-psn_` and a number: what an old macOS habit adds at a first open from Finder; that one alone is left, O36.)
    let list: Vec<String> = list.into_iter().filter(|flag| !flag.starts_with("-psn_")).collect();
    let mut it = list.into_iter();
    while let Some(flag) = it.next() {
        if flag == "--headless" {
            a.headless = true;
            continue;
        }
        if flag == "--readout-left" {
            a.readout_left = true;
            continue;
        }
        if flag == "--x-note" {
            a.x_note = true;
            continue;
        }
        if flag == "--check-again" {
            a.check_again = true;
            continue;
        }
        if flag == "--bake-grounding" {
            a.bake_grounding = true;
            continue;
        }
        if flag == "--list-saves" {
            a.list_saves = true;
            continue;
        }
        // Windows' Settings > Apps: the app's own question, with no game (uninstall.rs).
        #[cfg(windows)]
        if flag == "--uninstall" {
            a.uninstall = true;
            continue;
        }
        if flag == "--import-saves" {
            let mut folders = Vec::new();
            while let Some(folder) = it.as_slice().first().filter(|v| !v.starts_with("--")) {
                folders.push(PathBuf::from(folder));
                it.next();
            }
            if folders.is_empty() {
                return Err("--import-saves wants one folder or file or more".into());
            }
            a.import_saves = Some(folders);
            continue;
        }
        let value = it.next().ok_or_else(|| format!("{flag} wants a value"))?;
        let number = |v: &str| v.parse::<u64>().map_err(|_| format!("{flag}: not a whole number: {v}"));
        match flag.as_str() {
            "--disc" => a.disc = Some(value.into()),
            "--records" => a.records = Some(value.into()),
            "--app-dir" => a.app_dir = Some(value.into()),
            "--frames" => a.frames = Some(number(&value)?),
            "--out" => a.out = Some(value.into()),
            "--every" => a.every = Some(number(&value)?),
            "--from" => a.from = Some(number(&value)?),
            "--measure-from" => a.measure_from = Some(number(&value)?),
            "--at" => a.at = value.split(',').map(number).collect::<Result<_, _>>()?,
            "--deadline-secs" => a.deadline = Some(Duration::from_secs(number(&value)?)),
            "--pads" => a.pads = Some(value.into()),
            "--named" => a.named = Some(value.into()),
            "--feel-log" => a.feel_log = Some(value.into()),
            "--sound-log" => a.sound_log = Some(value.into()),
            "--sound-trace" => a.sound_trace = Some(value.into()),
            "--watch" => a.watch = Some(value.into()),
            "--watch-pictures" => a.watch_pictures = Some(value.into()),
            "--load-save" => a.load_save = Some(u32::try_from(number(&value)?).map_err(|_| format!("--load-save: too large: {value}"))?),
            "--hdr" => a.hdr = Some(hdr_rooms(&value)?),
            // The programs file made of a folder of listed and compiled programs (gpu::programs::pack), written to --out.
            "--pack-programs" => a.pack_programs = Some(value.into()),
            // A programs file read back: every library stamped macOS 14.0, or what is not (gpu::programs::check).
            "--check-programs" => a.check_programs = Some(value.into()),
            // Windows: a folder of listed programs compiled ahead (gpu::programs::compile); the Mac's are compiled by
            // Xcode's metal (tools/pack-programs/compile.sh).
            "--compile-programs" => a.compile_programs = Some(value.into()),
            // The copy of the program that takes the app's own files away once process --after has ended
            // (uninstall_program.rs; nothing else starts it).
            #[cfg(windows)]
            "--finish-uninstall" => a.finish_uninstall = Some(value.into()),
            #[cfg(windows)]
            "--after" => a.after = u32::try_from(number(&value)?).map_err(|_| format!("--after: too large: {value}"))?,
            "--readout" => {
                let level = engine::window::Readout::ALL.into_iter().find(|r| r.key() == value);
                a.readout = Some(level.ok_or_else(|| format!("--readout: off, simple or full: {value}"))?);
            }
            "--screen-hz" => a.screen_hz = Some(u32::try_from(number(&value)?).map_err(|_| format!("--screen-hz: too large: {value}"))?),
            "--size" => {
                let (w, h) = value.split_once('x').ok_or_else(|| format!("--size: not WxH: {value}"))?;
                a.size = Some([number(w)? as u32, number(h)? as u32]);
            }
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(a)
}

/// `--hdr NOW[/MOST]`: a screen's room above white now and at the most (MOST not given: 16, the owner's MacBook Pro's).
fn hdr_rooms(value: &str) -> Result<(f32, f32), String> {
    let bad = || format!("--hdr: a screen's room above white now, and at the most (4 or 4/16: the owner's): {value}");
    let (now, most) = value.split_once('/').unwrap_or((value, "16"));
    Ok((now.parse().map_err(|_| bad())?, most.parse().map_err(|_| bad())?))
}

/// The window's inside in points: `window.width` and `window.height` (`DEFAULT_WINDOW` when unset or not a size).
fn window_size(settings: &engine::settings::Settings) -> [f64; 2] {
    let side = |key: &str, default: f64| match settings.get(key) {
        None => default,
        Some(text) => match text.parse::<f64>() {
            Ok(v) if v.is_finite() && v >= 1.0 => v,
            _ => {
                eprintln!("[settings] {key}={text}: not a size in points: {default} kept");
                default
            }
        },
    };
    [side("window.width", DEFAULT_WINDOW[0]), side("window.height", DEFAULT_WINDOW[1])]
}

/// `fullscreen=on` (off unless set on).
fn fullscreen(settings: &engine::settings::Settings) -> bool {
    match settings.get("fullscreen") {
        Some("on") => true,
        None | Some("off") => false,
        Some(text) => {
            eprintln!("[settings] fullscreen={text}: on or off: off kept");
            false
        }
    }
}

/// The app's own folder.
fn app_folder() -> Result<PathBuf, String> {
    platform::system::player_folder(APP_NAME)
}

fn run(list: Vec<String>) -> Result<(), String> {
    let mut a = parse(list)?;
    #[cfg(windows)]
    if let Some(folder) = &a.finish_uninstall {
        return uninstall_program::finish(folder, a.after);
    }
    // The programs file inside the app (gpu::programs): each drawing program's first compile stage, carried.
    if let Some(programs) = platform::system::carried("programs.pack") {
        gpu::programs::carried(programs);
    }
    // A check's bundle names a folder of its own inside it (tools/dev-app.sh), taken as --app-dir's (which still
    // wins) however its program is started. The player's app names none.
    if a.app_dir.is_none()
        && let Some(named) = platform::system::carried("app-dir.txt").and_then(|f| std::fs::read_to_string(f).ok())
        && !named.trim().is_empty()
    {
        a.app_dir = Some(PathBuf::from(named.trim()));
    }
    if let Some(folder) = &a.pack_programs {
        println!("{}", gpu::programs::pack(folder, a.out.as_deref().ok_or("--pack-programs wants --out <file>")?)?);
        return Ok(());
    }
    if let Some(folder) = &a.compile_programs {
        #[cfg(windows)]
        println!("{}", gpu::programs::compile(folder)?);
        #[cfg(not(windows))]
        return Err(format!("{}: compiled by Xcode's metal on the Mac (tools/pack-programs/compile.sh)", folder.display()));
        #[cfg(windows)]
        return Ok(());
    }
    if let Some(file) = &a.check_programs {
        println!("{}", gpu::programs::check(file)?);
        return Ok(());
    }
    // A new player's settings start as the app's own before anything of the app writes them (inside.rs): the window,
    // the import of saves. A run without a window only reads. Those that write the app folder run one at a time: another
    // copy running on it is brought to the front, and this one quits (F74, F145).
    if !a.headless && !a.list_saves && !a.bake_grounding {
        // Before anything is written: a new player's settings would start without the app's own.
        #[cfg(windows)]
        if !a.uninstall
            && let Some(gone) = inside::not_whole()
        {
            platform::menu::name_app(APP_NAME);
            eprintln!("[app] {gone} is not beside the program");
            return not_whole(a.deadline);
        }
        let app_dir = a.app_dir.clone().map_or_else(app_folder, Ok)?;
        let held = hold(&app_dir);
        #[cfg(windows)]
        let held = once_it_shows(held, &app_dir);
        if let Err(other) = held {
            if a.import_saves.is_some() {
                return Err(format!("{APP_NAME} is open (process {other}) on {}: quit it, then bring the saves in", app_dir.display()));
            }
            #[cfg(windows)]
            platform::menu::name_app(APP_NAME);
            open_already(other, &app_dir, a.deadline.is_some());
            return Ok(());
        }
        platform::system::keep_log(&app_dir);
        #[cfg(windows)]
        {
            platform::menu::name_app(APP_NAME);
            platform::keys::put_back_left(&app_dir);
            if a.uninstall {
                uninstall::chosen(&app_dir);
                return Ok(());
            }
            name_records(&mut a);
        }
        inside::seed_settings(&app_dir);
    }
    if a.import_saves.is_some() || a.list_saves {
        return saves(&a);
    }
    let disc = a.disc.clone().or_else(|| std::env::var_os("SH_DISC").map(PathBuf::from));
    let records = match &a.records {
        Some(r) => r.clone(),
        None => a.app_dir.clone().map_or_else(app_folder, Ok)?.join("data"),
    };
    // A start of the app's own on its own folder (a window, no --records), the disc given or not.
    let own = own_start(&a);
    if own {
        // What earlier opens cut hard left (records.rs `sweep`), removed aside: a large folder takes a while to go. Every
        // start of the app's own on its own folder, the disc given or not (the Efficient game's SH_DISC).
        let (app_dir, data) = (a.app_dir.clone().map_or_else(app_folder, Ok)?, records.clone());
        let swept = std::thread::Builder::new().name("leftovers".into()).spawn(move || {
            for said in records::sweep(&app_dir, &data, &platform::system::running) {
                eprintln!("[app] {said}");
            }
        });
        if let Err(e) = swept {
            eprintln!("[app] what earlier opens left not looked for: {e}");
        }
        // The first open's window (first_open.rs) before the game, when it is wanted (`first_window`).
        let prepared = records::prepared(&records);
        if first_window(disc.is_some(), prepared, &a.app_dir.clone().map_or_else(app_folder, Ok)?) {
            if prepared {
                grounding::step_beside(&records);
            }
            return told(first_open(records, a.app_dir, a.deadline, disc), a.deadline);
        }
    }
    records::ready(disc.as_deref(), &records, a.records.is_none())?;
    if a.bake_grounding {
        return grounding::ready(&records);
    }

    if a.headless {
        let load_save = match a.load_save {
            Some(number) => Some((number, a.app_dir.clone().map_or_else(app_folder, Ok)?.join("saves"))),
            None => None,
        };
        let o = headless::Options {
            data: records,
            out: a.out.ok_or("--headless wants --out <folder>")?,
            frames: a.frames.ok_or("--headless wants --frames N")?,
            every: a.every.unwrap_or(60),
            from: a.from.unwrap_or(0),
            measure_from: a.measure_from.unwrap_or(0),
            at: a.at,
            deadline: a.deadline.unwrap_or(HEADLESS_DEADLINE),
            pads: a.pads,
            size: a.size.unwrap_or([960, 720]),
            screen_hz: a.screen_hz.unwrap_or(60),
            app_dir: a.app_dir,
            named: a.named,
            feel_log: a.feel_log,
            sound_log: a.sound_log,
            sound_trace: a.sound_trace,
            load_save,
            watch: a.watch,
            watch_pictures: a.watch_pictures,
            hdr: a.hdr,
            x_note: a.x_note,
            readout: a.readout,
            readout_side: if a.readout_left { engine::window::Side::Left } else { engine::window::Side::Right },
            check_again: a.check_again,
        };
        return headless::run(&o);
    }
    grounding::step_beside(&records);
    told(window(records, a.app_dir, a.deadline, own, disc), a.deadline)
}

/// Why the game could not open or go on, told to the player where nobody reads the app's words (Windows; the Mac's
/// first open says its own), unless a test's run asks for its end (`deadline`).
fn told(ended: Result<(), String>, deadline: Option<Duration>) -> Result<(), String> {
    if cfg!(windows)
        && let Err(e) = &ended
        && deadline.is_none()
        && let Err(not) = platform::system::ask(&format!("{APP_NAME} could not go on"), e, &["OK"], None)
    {
        eprintln!("[app] the player not told: {not}");
    }
    ended
}

/// The program started without the files it came with (inside.rs `not_whole`), most likely from inside the zip: the
/// player told what to do, unless a test's run asks for its end (`deadline`), and nothing started.
#[cfg(windows)]
fn not_whole(deadline: Option<Duration>) -> Result<(), String> {
    let (headline, words) = (
        "The game's folder is not whole",
        "Some of the files that belong beside the game are missing. If you opened it from inside the zip, close the zip, right-click it and choose Extract All. Then open the new folder and start the game from there.\n\nIf you moved the game out of its folder, put it back, or unzip the download again.",
    );
    if deadline.is_none()
        && let Err(not) = platform::system::ask(headline, words, &["OK"], None)
    {
        eprintln!("[app] the player not told: {not}");
    }
    Err(headline.into())
}

/// A DEVELOPER'S way to a prepared game while Windows has no first open's window: `records.txt` beside the program holds
/// the folder of one, taken as --records (which still wins), read only, its saves and settings still the app folder's.
/// No player's app carries it.
#[cfg(windows)]
fn name_records(a: &mut Args) {
    if a.records.is_none()
        && let Some(named) = platform::system::carried("records.txt").and_then(|f| std::fs::read_to_string(f).ok())
        && !named.trim().is_empty()
    {
        eprintln!("[app] A DEVELOPER'S BUILD: the prepared game named by records.txt beside the program: {}", named.trim());
        a.records = Some(PathBuf::from(named.trim()));
    }
}

/// Whether the first open's window (first_open.rs) comes before the game at a start of the app's own (`own_start`):
/// with no disc given (the Rust Remaster's double-click), while the game is not prepared or its saves question is still
/// to be answered (`first_open::wanted`); with the disc given (the Efficient game's SH_DISC, or --disc), only to show
/// the preparing while the game is not prepared, the disc given read without asking and no saves question.
fn first_window(disc_given: bool, prepared: bool, app_dir: &std::path::Path) -> bool {
    if disc_given { !prepared } else { first_open::wanted(prepared, app_dir) }
}

/// Whether this start is the app's own on its own folder: a window (not a run without one, not a bake) on the app
/// folder's own records (no --records), the disc given or not. What earlier opens cut hard left in that folder is
/// removed at such a start (records.rs `sweep`): in the Rust Remaster (no disc given) and in the Efficient game, whose
/// Info.plist gives SH_DISC, alike. A check's run on records of its own (--records) or without a window sweeps nothing.
fn own_start(a: &Args) -> bool {
    !a.headless && !a.bake_grounding && a.records.is_none()
}

/// The file in the app folder that the one running copy holds (`hold`).
const RUNNING: &str = "running.lock";
/// Where its process number is written on Windows, whose lock lets nobody read the locked file (the Mac's: in it).
#[cfg(windows)]
const RUNNING_NUMBER: &str = "running.txt";

/// The files held for as long as this copy runs (`hold`).
static HELD: std::sync::Mutex<Vec<std::fs::File>> = std::sync::Mutex::new(Vec::new());

/// The app folder `app_dir` held by this copy for as long as it runs, so no second copy writes it meanwhile: two would
/// each number their next save by their own list, the later replacing the other's, and a second first open would move
/// the prepared game from under the first (F74, F145). The system's lock on the file `RUNNING`, this copy's process
/// number written in it; the system lets it go when the copy ends, also by a crash or a Force Quit, so it is never left
/// behind. Another copy holding it: its process number (0: not told). A disk that keeps no locks: run as before.
fn hold(app_dir: &std::path::Path) -> Result<(), u32> {
    #[cfg(not(windows))]
    use std::io::{Read, Seek, Write};
    let path = app_dir.join(RUNNING);
    let opened = std::fs::create_dir_all(app_dir)
        .and_then(|_| std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path));
    #[cfg_attr(windows, allow(unused_mut))]
    let mut file = match opened {
        Ok(file) => file,
        Err(e) => {
            eprintln!("[app] {}: {e}: one running copy not held", path.display());
            return Ok(());
        }
    };
    match file.try_lock() {
        Ok(()) => {
            #[cfg(not(windows))]
            let told = file.set_len(0).and_then(|_| file.rewind()).and_then(|_| write!(file, "{}", std::process::id()));
            #[cfg(windows)]
            let told = std::fs::write(app_dir.join(RUNNING_NUMBER), std::process::id().to_string());
            if let Err(e) = told {
                eprintln!("[app] {}: {e}: this copy's number not written", path.display());
            }
            HELD.lock().unwrap_or_else(|e| e.into_inner()).push(file);
            Ok(())
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            #[cfg(not(windows))]
            let text = {
                let mut text = String::new();
                let _ = file.read_to_string(&mut text);
                text
            };
            #[cfg(windows)]
            let text = std::fs::read_to_string(app_dir.join(RUNNING_NUMBER)).unwrap_or_default();
            Err(text.trim().parse().unwrap_or(0))
        }
        Err(std::fs::TryLockError::Error(e)) => {
            eprintln!("[app] {}: {e}: one running copy not held", path.display());
            Ok(())
        }
    }
}

/// `held`, or while the copy that holds the app folder has no window (it is ending, or only starting) what comes of it:
/// it ends and this one goes on, or its window opens and is the one to bring to the front. Waited for `NO_WINDOW` at
/// most.
#[cfg(windows)]
fn once_it_shows(mut held: Result<(), u32>, app_dir: &std::path::Path) -> Result<(), u32> {
    const NO_WINDOW: Duration = Duration::from_secs(10);
    let from = std::time::Instant::now();
    while let Err(other) = held
        && !platform::system::has_window(other)
        && from.elapsed() < NO_WINDOW
    {
        std::thread::sleep(Duration::from_millis(50));
        held = hold(app_dir);
    }
    held
}

/// Another copy (process `other`) runs on the app folder: brought to the front; if it cannot be, the player is told,
/// unless a test's run asks for its end (`deadline`), which never waits for an answer.
fn open_already(other: u32, app_dir: &std::path::Path, deadline: bool) {
    let shown = platform::system::bring_to_front(other);
    eprintln!("[app] {APP_NAME} is open already (process {other}) on {}: {}; this copy quits", app_dir.display(), if shown { "brought to the front" } else { "not found to bring to the front" });
    if !shown && !deadline {
        let _ = platform::system::ask(
            &format!("{APP_NAME} is open already"),
            "Only one copy of it runs at a time, so your saves are never written twice. Find its window, or quit it and open the app again.",
            &["OK"],
            None,
        );
    }
}

/// The import of the player's saves (and the extras they unlocked) and the list of the Remaster's saves: no disc,
/// records or window needed.
fn saves(a: &Args) -> Result<(), String> {
    let app_dir = a.app_dir.clone().map_or_else(app_folder, Ok)?;
    let folder = app_dir.join("saves");
    if let Some(from) = &a.import_saves {
        let report = saves_import::import(from, &folder, &app_dir.join("settings.txt"))?;
        for line in saves_import::report_lines(&report, &folder) {
            println!("{line}");
        }
    }
    if a.list_saves {
        for line in saves_import::list(&folder)? {
            println!("{line}");
        }
    }
    Ok(())
}

fn first_open(data: PathBuf, app_dir: Option<PathBuf>, deadline: Option<Duration>, disc: Option<PathBuf>) -> Result<(), String> {
    let app_dir = app_dir.map_or_else(app_folder, Ok)?;
    first_open::run(window::Options { data, app_dir, deadline }, None, disc)
}

fn window(data: PathBuf, app_dir: Option<PathBuf>, deadline: Option<Duration>, own: bool, disc: Option<PathBuf>) -> Result<(), String> {
    let app_dir = app_dir.map_or_else(app_folder, Ok)?;
    window::run(window::Options { data, app_dir, deadline }, own, disc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::settings::Settings;

    fn settings(pairs: &[(&str, &str)]) -> Settings {
        let mut s = Settings::default();
        for (k, v) in pairs {
            s.set(k, v);
        }
        s
    }

    #[test]
    fn the_windows_size_and_full_screen_are_read() {
        let s = settings(&[]);
        assert_eq!((window_size(&s), fullscreen(&s)), ([896.0, 672.0], false));
        let s = settings(&[("window.width", "1600"), ("window.height", "1200"), ("fullscreen", "on")]);
        assert_eq!((window_size(&s), fullscreen(&s)), ([1600.0, 1200.0], true));
        // Anything else keeps the default.
        let s = settings(&[("window.width", "wide"), ("window.height", "0"), ("fullscreen", "yes")]);
        assert_eq!((window_size(&s), fullscreen(&s)), ([896.0, 672.0], false));
    }

    /// The flags a check's run gives are taken (tools/dark-check's among them); a flag the app does not know is
    /// refused.
    #[test]
    fn a_check_runs_flags_are_taken() {
        let list = "--headless --frames 10 --every 1 --from 3 --out o --records r --pads p --named n --deadline-secs 5 --app-dir a";
        let a = parse(list.split(' ').map(String::from).collect()).unwrap();
        assert!(a.headless && a.frames == Some(10) && a.every == Some(1) && a.from == Some(3) && a.deadline == Some(Duration::from_secs(5)));
        assert!(parse(vec!["--look".into(), "original".into()]).is_err(), "a flag the app does not know");
        let a = parse(vec!["--at".into(), "12,7,300".into()]).unwrap();
        assert_eq!(a.at, [12, 7, 300]);
        assert!(parse(vec!["--at".into(), "12,x".into()]).is_err());
    }

    /// The argument an old macOS habit adds at a first open from Finder (`-psn_` and the process's serial number) is
    /// ignored, that one alone (O36): every other flag the app does not know is still refused.
    #[test]
    fn the_first_open_from_finders_argument_is_ignored() {
        assert!(parse(vec!["-psn_0_1234567".into()]).is_ok());
        let a = parse(vec!["-psn_0_99".into(), "--app-dir".into(), "a".into()]).unwrap();
        assert_eq!(a.app_dir, Some(PathBuf::from("a")));
        assert!(parse(vec!["-psn".into()]).is_err() && parse(vec!["--psn_0_1".into()]).is_err());
    }

    /// The shared app names macOS 14 as its lowest: the programs it carries are made for macOS 14 (O82, S76, S116,
    /// F106).
    #[test]
    fn the_app_names_macos_14_as_its_lowest() {
        let plist = include_str!("../macos/Info.plist");
        assert!(plist.contains("<key>LSMinimumSystemVersion</key><string>14.0</string>"), "{plist}");
    }

    /// One running copy for an app folder (F74, F145): while one copy holds it, another that would write it (the window,
    /// the import) does not run; once it is let go (the copy quit, or was ended), the next runs.
    #[test]
    fn a_second_copy_on_one_app_folder_does_not_run() {
        let dir = std::env::temp_dir().join(format!("app-one-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let import = || run(vec!["--import-saves".into(), dir.join("none").display().to_string(), "--app-dir".into(), dir.display().to_string()]);
        let held = std::fs::File::create(dir.join(RUNNING)).unwrap();
        held.try_lock().unwrap();
        let second = import();
        drop(held);
        let after = import();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(second.is_err(), "the second copy ran: {second:?}");
        assert!(after.is_ok(), "{after:?}");
    }

    /// A start of the app's own on its own folder sweeps what earlier opens left there, the disc given (the Efficient
    /// game's SH_DISC, or --disc) or not; a run on records of its own, without a window, or a bake, does not.
    #[test]
    fn the_apps_own_start_sweeps_with_the_disc_given_or_not() {
        let own = |flags: &[&str]| own_start(&parse(flags.iter().map(|f| f.to_string()).collect()).unwrap());
        assert!(own(&[]), "the installed app gives no flags");
        assert!(own(&["--disc", "x.cue"]) && own(&["--app-dir", "a", "--deadline-secs", "5"]));
        assert!(!own(&["--records", "r"]) && !own(&["--headless", "--frames", "1", "--out", "o"]) && !own(&["--bake-grounding"]));
    }

    /// The sweep at such a start, in a folder laid out as an app folder with a prepared game: a part folder (the old
    /// converter's banks, songs and streams in it) of a process that has ended goes; one of a process still running
    /// (still writing it), this process's own, the prepared game, the saves, the settings and the lock stay.
    #[test]
    fn the_sweep_leaves_what_a_running_process_writes() {
        let dir = std::env::temp_dir().join(format!("app-own-sweep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut ended = std::process::Command::new(if cfg!(windows) { "whoami" } else { "/usr/bin/true" }).stdout(std::process::Stdio::null()).spawn().unwrap();
        ended.wait().unwrap();
        let mut live = if cfg!(windows) {
            std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap()
        } else {
            std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap()
        };
        let (gone, writing, mine) = (format!("data.part-{}", ended.id()), format!("data.part-{}", live.id()), format!("data.part-{}", std::process::id()));
        for folder in ["data/maps", "saves", "on-harry", &format!("{gone}/banks"), &format!("{gone}/songs"), &format!("{gone}/streams"), &format!("{writing}/maps"), &format!("{mine}/maps")] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(dir.join(folder).join("x"), "x").unwrap();
        }
        for f in ["data/converted.txt", "settings.txt", RUNNING] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let said = records::sweep(&dir, &dir.join("data"), &platform::system::running);
        let _ = live.kill();
        let _ = live.wait();
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(said.len(), 1, "{said:?}");
        let mut kept = vec!["data".to_string(), writing, mine, "on-harry".into(), RUNNING.into(), "saves".into(), "settings.txt".into()];
        kept.sort();
        assert_eq!(left, kept);
    }

    /// The first open's window at a start of the app's own: with the disc given (the Efficient game's SH_DISC), only
    /// while the game is not prepared (its preparing shown, no saves question); with none, also for the saves question.
    #[test]
    fn the_preparing_is_shown_with_the_disc_given() {
        let dir = std::env::temp_dir().join(format!("app-first-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shown = [first_window(true, false, &dir), first_window(true, true, &dir), first_window(false, false, &dir), first_window(false, true, &dir)];
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(shown, [true, false, true, true], "no saves and no Skip yet: the Rust Remaster asks its question");
    }

    /// The player's own start (the installed app gives no flags) asks for no end: only a run that gives
    /// `--deadline-secs` (a test's) ends on its own.
    #[test]
    fn the_players_start_asks_for_no_end() {
        assert_eq!(parse(Vec::new()).unwrap().deadline, None);
        assert_eq!(parse(vec!["--app-dir".into(), "a".into()]).unwrap().deadline, None);
        assert_eq!(parse(vec!["--deadline-secs".into(), "60".into()]).unwrap().deadline, Some(Duration::from_secs(60)));
    }
}
