// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The app's Uninstall (the owner, Dec 2: "when I uninstall the game ... the file stays on the Mac. Why? It should just
//! remove them"; "make sure it acts like a normal Mac application when we uninstall it, install it"): an item in the app
//! menu, "Uninstall <APP_NAME>…", that asks once and then removes the app and everything it left on this Mac, and quits.
//!
//! What goes (`leftovers`, in that order): the app folder (`~/Library/Application Support/<APP_NAME>`, or the one given
//! with --app-dir: the prepared game in `data/`, the saves, `settings.txt`, Harry's designs' copies); the Mac's store of
//! the app's compiled graphics programs (the user's cache folder under the app's bundle id, `prepared.txt` with it);
//! the other places the Mac keeps for an app by its id if they exist (its Caches folder, its saved window state, its web
//! storage, its preferences file); last the app itself (where the player put it). Nothing else: the player's disc image and the saves they brought in from elsewhere were only
//! read, and stay. Records given with --records outside the app folder are not the app's and stay.
//!
//! Every place is this user's (another user of the Mac keeps theirs: they uninstall in their own account first, the
//! question says). The question says the saves' fate plainly and offers to show them in Finder first (to copy them,
//! with the settings.txt beside them: the extras unlocked live there, and Bring Saves takes them from a settings.txt
//! beside a folder named saves, saves_import.rs). The app quits
//! straight after removing, so nothing of it writes its folder again (the game keeps its options in settings.txt). What
//! could not be removed (an app on a read-only disk image, say) is said with its place, for the player to drag to the
//! Trash. Never a folder that holds the home folder (a --app-dir given wrongly), never a bundle that is not an app.

use std::path::{Path, PathBuf};

/// The question's buttons: Cancel on the right (Return and Escape), Uninstall marked red, Show My Saves on the left.
const BUTTONS: [&str; 3] = ["Cancel", "Uninstall", "Show My Saves"];
const UNINSTALL: usize = 1;
const SHOW_SAVES: usize = 2;

/// The item in the app menu, for the app folder `app_dir`. Main thread, once the app has started.
#[cfg(target_os = "macos")]
pub fn add_to_menu(app_dir: PathBuf) {
    let title = format!("Uninstall {}…", crate::APP_NAME);
    if let Err(e) = platform::menu::add_app_item(&title, move || chosen(&app_dir)) {
        eprintln!("[uninstall] no Uninstall item in the app menu: {e}");
    }
}

/// The words of the question.
fn question() -> (String, String) {
    (
        format!("Uninstall {}?", crate::APP_NAME),
        "This removes the app and everything it keeps for you on this Mac: the game it prepared from your disc, your \
         saves, your settings and the graphics it compiled. Another user of this Mac who played chooses Uninstall in \
         their own account first.\n\nYour saves are deleted for good. To keep them, choose Show My Saves and copy that \
         folder somewhere safe first, together with the settings.txt beside it: it holds the extras you unlocked.\n\nYour \
         disc image, and any saves you brought in from elsewhere, are not touched."
            .to_string(),
    )
}

#[cfg(target_os = "macos")]
fn chosen(app_dir: &Path) {
    let (headline, words) = question();
    let answer = platform::menu::ask(&headline, &words, &BUTTONS, Some(UNINSTALL));
    eprintln!("[uninstall] the question answered: {answer:?}");
    match answer {
        Ok(UNINSTALL) => {}
        Ok(SHOW_SAVES) => {
            let saves = app_dir.join("saves");
            let shown = if saves.is_dir() { saves } else { app_dir.to_path_buf() };
            if let Err(e) = platform::menu::show_in_finder(&shown) {
                eprintln!("[uninstall] Finder: {e}");
            }
            return;
        }
        Ok(_) => return,
        Err(e) => {
            eprintln!("[uninstall] the question could not be asked: {e}: nothing removed");
            return;
        }
    }
    if crate::first_open::uninstall_after_preparing() {
        eprintln!("[uninstall] the first open is preparing: removed once the step under way has ended");
        return;
    }
    remove_and_quit(app_dir)
}

/// Everything the app keeps removed (`leftovers`), what could not be said, and the app quits. Main thread, nothing of
/// the app writing its folder any more (the first open's preparing stopped first: first_open.rs).
#[cfg(target_os = "macos")]
pub fn remove_and_quit(app_dir: &Path) -> ! {
    let bundle = platform::menu::bundle();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut left: Vec<String> = Vec::new();
    let cache = platform::menu::user_cache_folder();
    for p in leftovers(app_dir, bundle.as_ref().map(|(p, id)| (p.as_path(), id.as_str())), cache.as_deref(), home.as_deref()) {
        match remove(&p, home.as_deref()) {
            Ok(true) => eprintln!("[uninstall] removed {}", p.display()),
            Ok(false) => {}
            Err(e) => {
                eprintln!("[uninstall] not removed {}: {e}", p.display());
                left.push(format!("{}: {}", p.display(), plain(&e)));
            }
        }
    }
    if !left.is_empty() {
        let words = format!(
            "Everything else is removed. These could not be:\n\n{}",
            left.join("\n")
        );
        let _ = platform::menu::ask(&format!("{} is almost uninstalled", crate::APP_NAME), &words, &["Quit"], None);
    }
    eprintln!("[uninstall] done: the app quits");
    std::process::exit(0);
}

/// Why a place could not be removed, in the player's words: an app opened straight from the downloaded disk image sits
/// on that image, which nothing can change.
fn plain(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::ReadOnlyFilesystem => "it is on a disk image or a disk that cannot be changed (eject the disk image, then move its downloaded file to the Trash)".into(),
        std::io::ErrorKind::PermissionDenied => "this Mac's user may not remove it (drag it to the Trash and give your password)".into(),
        _ => e.to_string(),
    }
}

/// What the app leaves on the Mac, in the order removed (each only where it exists): the app folder; for the bundle id,
/// the Mac's store of compiled programs in the user's cache folder `cache`, then in the home folder the app's Caches
/// folder, its saved window state, its web storage and its preferences file (only the file: the system's store of
/// preferences sees it go and forgets the app; asked through the system instead, it writes an empty file back after the
/// app has quit); last the bundle itself.
pub fn leftovers(app_dir: &Path, bundle: Option<(&Path, &str)>, cache: Option<&Path>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut list = vec![app_dir.to_path_buf()];
    if let Some((_, id)) = bundle
        && !id.is_empty()
        && !id.contains('/')
    {
        if let Some(cache) = cache {
            list.push(cache.join(id));
        }
        if let Some(home) = home {
            let library = home.join("Library");
            list.push(library.join("Caches").join(id));
            list.push(library.join("Saved Application State").join(format!("{id}.savedState")));
            list.push(library.join("HTTPStorages").join(id));
            list.push(library.join("Preferences").join(format!("{id}.plist")));
        }
    }
    if let Some((path, _)) = bundle {
        list.push(path.to_path_buf());
    }
    list
}

/// `p` gone, a folder with all inside it (done again a few times while something still writes in it: the first open's
/// preparing, say). Whether it was there. Refused: the root, a folder holding the home folder, a top folder.
pub(crate) fn remove(p: &Path, home: Option<&Path>) -> std::io::Result<bool> {
    let refuse = |why: &str| Err(std::io::Error::other(why.to_string()));
    if p.components().count() < 3 || home.is_some_and(|h| h.starts_with(p)) {
        return refuse("not removed: it holds the home folder or is a top folder");
    }
    let meta = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if !meta.is_dir() {
        return std::fs::remove_file(p).map(|()| true);
    }
    // A folder this user may not take out of its parent (an app copied into /Applications with an administrator's
    // password, say, or on a disk image) is left whole: emptied, it would stay behind as an app that does not open (S77).
    if let Some(parent) = p.parent() {
        writable(parent)?;
    }
    let mut tries = 0;
    loop {
        match std::fs::remove_dir_all(p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(true),
            Err(_) if tries < 3 => tries += 1,
            done => return done.map(|()| true),
        }
    }
}

/// Whether this user may change the folder `folder` (add to it, take out of it); the system's reason when not.
fn writable(folder: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
    // SAFETY: access reads the NUL-ended path given and nothing else.
    if unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sh-uninstall-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Every place the Mac keeps for the app, by its folder and id, the bundle last; with no bundle, the folder alone.
    #[test]
    fn the_leftovers() {
        let app = Path::new("/Users/p/Library/Application Support/Game");
        let list = leftovers(app, Some((Path::new("/Applications/Game.app"), "local.game")), Some(Path::new("/var/f/C")), Some(Path::new("/Users/p")));
        let want: Vec<PathBuf> = [
            "/Users/p/Library/Application Support/Game",
            "/var/f/C/local.game",
            "/Users/p/Library/Caches/local.game",
            "/Users/p/Library/Saved Application State/local.game.savedState",
            "/Users/p/Library/HTTPStorages/local.game",
            "/Users/p/Library/Preferences/local.game.plist",
            "/Applications/Game.app",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(list, want);
        assert_eq!(leftovers(app, None, Some(Path::new("/var/f/C")), Some(Path::new("/Users/p"))), vec![app.to_path_buf()]);
        assert_eq!(leftovers(app, Some((Path::new("/A/G.app"), "")), Some(Path::new("/var/f/C")), None), vec![app.to_path_buf(), PathBuf::from("/A/G.app")], "no id: no place by id");
    }

    /// A folder with everything in it goes, a file goes, what is not there is done; nothing beside them is touched.
    #[test]
    fn removes_only_what_is_named() {
        let dir = temp("remove");
        let folder = dir.join("app folder");
        std::fs::create_dir_all(folder.join("saves")).unwrap();
        std::fs::write(folder.join("saves/save-1.save"), b"x").unwrap();
        std::fs::write(folder.join("settings.txt"), b"y").unwrap();
        // (The saves question's answer and the menu's Bring Saves…, first_open.rs: in the app folder, gone with it.)
        std::fs::write(folder.join("saves-skipped.txt"), b"s").unwrap();
        std::fs::write(folder.join("saves-asked.txt"), b"a").unwrap();
        let file = dir.join("prefs.plist");
        std::fs::write(&file, b"z").unwrap();
        let beside = dir.join("beside.txt");
        std::fs::write(&beside, b"kept").unwrap();
        assert!(remove(&folder, None).unwrap());
        assert!(remove(&file, None).unwrap());
        assert!(!remove(&dir.join("never there"), None).unwrap());
        assert!(!folder.exists() && !file.exists());
        assert_eq!(std::fs::read(&beside).unwrap(), b"kept");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Never the home folder, a folder above it, or a top folder.
    #[test]
    fn never_the_home_folder() {
        let dir = temp("home");
        let home = dir.join("home");
        std::fs::create_dir_all(home.join("Library")).unwrap();
        assert!(remove(&home, Some(&home)).is_err());
        assert!(remove(&dir, Some(&home)).is_err());
        assert!(remove(Path::new("/Users"), None).is_err());
        assert!(home.join("Library").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The question names the saves' fate and the way to keep them.
    #[test]
    fn the_question_says_the_saves_go() {
        let (headline, words) = question();
        assert!(headline.starts_with("Uninstall "));
        assert!(words.contains("Your saves are deleted for good"));
        assert!(words.contains(BUTTONS[SHOW_SAVES]));
    }

    /// The way to keep the saves keeps the extras too: settings.txt beside the saves folder holds them, and Bring Saves
    /// takes them from there (saves_import.rs) (O64, F80).
    #[test]
    fn the_way_to_keep_the_saves_keeps_the_extras() {
        let (_, words) = question();
        assert!(words.contains("settings.txt") && words.contains("extras"), "{words}");
    }

    /// The question says it removes what the app keeps for this user, and what another user of the Mac does (O78).
    #[test]
    fn the_question_speaks_of_this_user_alone() {
        let (_, words) = question();
        assert!(words.contains("another user") || words.contains("Another user"), "{words}");
    }

    /// An app whose folder this user may not remove (its parent not writable for them) is left whole, never emptied
    /// into a shell that does not open (S77).
    #[test]
    fn an_app_that_cannot_go_is_left_whole() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp("shell");
        let parent = dir.join("Applications");
        let app = parent.join("Game.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(app.join("Contents/MacOS/game"), b"x").unwrap();
        std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o555)).unwrap();
        let removed = remove(&app, None);
        let whole = app.join("Contents/MacOS/game").exists();
        std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(removed.is_err(), "{removed:?}");
        assert!(whole, "the app left whole");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
