// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The save list (the facts of the original's save list update, Version 1 the same:
//! reference/v1/native/src/save/list.rs:348-372, its update_entries;
//! the plan's "Saves": one list of the player's saves from the saves service, no memory card and no card
//! slots). The first state, the two logos and the title look at it every frame, as the original does. When the list
//! changed since the last look (its read finishing is its first change) and no choice is kept, the choice moves to the
//! newest save and the current state's second and third step counters go back to 0: a change while the first state asks its sound banks has it ask them again from the first.
//!
//! Here too: a save read into play (`load_chosen`), the save written (`write`, seen at the next step's start:
//! `written`), Harry kept in the save (`store_harry`), the autosave (`autosave`), and a check run's start from a save
//! by its number (`start_from`).
//!
//! The save record itself, everything the game keeps of a game in progress by name, is `record`; a save's places by
//! name, `places`; the save screens' own state, `screen`.
//!
//! Fixed numbers here, who decided them: the place of Next Fear (24) and the session's demo switch are the game's.
//! No count of saves: the list holds as many as the player made.

pub mod next_fear;
pub mod places;
pub mod record;
pub mod screen;

pub use record::{ItemSlot, Save, SavedPlace, Statistics};

use engine::save_files::{SaveFile, Saves};

use crate::World;

/// The save screen's place of a Next Fear game (Version 1 the same:
/// reference/v1/native/src/screens/save_screen.rs:209).
pub const NEXT_FEAR_PLACE: i8 = 24;

/// The game's own state of the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveList {
    /// The saves service's changes at the last look.
    pub seen: u32,
    /// The save chosen, by its place in the list (the newest after a change).
    pub chosen: usize,
    /// The choice is kept through a change (the save screen's own, while it chooses).
    pub keep_choice: bool,
    /// The autosave: the save as the game last kept it whole (a map's autosave, a save made or loaded). There is one
    /// while its health is above 0 (the title's continue then goes straight back to it).
    pub autosave: Save,
    /// A check run's start: the save, by its number, that the boot loads at once (the app's `--load-save`); none in
    /// play.
    pub start: Option<u32>,
    /// The save and load screens' own state.
    pub screen: screen::SaveScreen,
}

/// The look at the list, once a frame; whether the list is read.
pub(crate) fn update_list(w: &mut World, saves: &Saves) -> bool {
    let changes = saves.changes();
    if changes != w.save_list.seen {
        w.save_list.seen = changes;
        if !w.save_list.keep_choice {
            w.save_list.chosen = first_choice(w.save_list.start, saves.list());
            w.states.steps[1] = 0;
            w.states.steps[2] = 0;
        }
    }
    saves.read_done()
}

/// The save chosen after a change: a check run's start save when the list holds it, else the newest (the first with the
/// highest save number; Version 1 the same: reference/v1/native/src/save/list.rs:356). Every save written takes the
/// next number, a save written over another too (`screens::saves`' save), so the highest is the last one saved.
fn first_choice(start: Option<u32>, list: &[SaveFile]) -> usize {
    if let Some(i) = start.and_then(|n| list.iter().position(|s| s.number == n)) {
        return i;
    }
    let mut newest = (0, 0);
    for (i, save) in list.iter().enumerate() {
        if newest.0 < save.number {
            newest = (save.number, i);
        }
    }
    newest.1
}

/// The saves listed (the title shows load and continue when there are any).
pub fn listed(saves: &Saves) -> i32 {
    saves.list().len() as i32
}

/// The newest save's place in the list (none in an empty list).
pub(crate) fn newest(saves: &Saves) -> Option<usize> {
    let list = saves.list();
    (0..list.len()).max_by_key(|&i| list[i].number)
}

/// The number a save is written under, a new one or one written over another: one past the newest (1 for the first;
/// Version 1 the same: reference/v1/native/src/save/files.rs:97-108, its number_as_newest). A save file the folder's
/// read could not read is not in the list, but its number counts: the new save never takes its file's name.
pub(crate) fn next_number(saves: &Saves) -> u32 {
    saves.highest_number().wrapping_add(1)
}

/// The chosen save in the list.
pub(crate) fn chosen<'a>(w: &World, saves: &'a Saves) -> Option<&'a SaveFile> {
    saves.list().get(w.save_list.chosen)
}

/// How a load ended (the game's own outcomes past the card's: nothing saved there, or the save damaged).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loaded {
    Done,
    NothingSaved,
    Damaged,
}

/// The chosen save read into play: the save played becomes it. Nothing chosen, or bytes that are not a save, leave
/// the save played as it was.
pub(crate) fn load_chosen(w: &mut World, saves: &Saves) -> Loaded {
    let Some(file) = chosen(w, saves) else {
        return Loaded::NothingSaved;
    };
    match Save::from_bytes(&file.bytes) {
        Ok(save) => {
            w.save = save;
            w.chars.on_harry.switched_off_in_item_screen = false;
            Loaded::Done
        }
        Err(e) => {
            eprintln!("[saves] save {}: {e}: not loaded", file.number);
            Loaded::Damaged
        }
    }
}

/// The save played written as save `number` on the saves thread, over save `over` when one is given (that save gone
/// once this one is in place): its bytes, kept to see it written at the next step's start (`written`). None when it
/// could not be made into bytes.
pub(crate) fn write(w: &World, saves: &mut Saves, number: u32, over: Option<u32>) -> Option<Vec<u8>> {
    match w.save.to_bytes() {
        Ok(bytes) => {
            match over {
                Some(over) => saves.write_over(over, number, bytes.clone()),
                None => saves.write(number, bytes.clone()),
            }
            Some(bytes)
        }
        Err(e) => {
            eprintln!("[saves] the save to its bytes: {e}: not written");
            None
        }
    }
}

/// Save `number` is in the list as `bytes`: its write, asked before this step, worked.
pub(crate) fn written(saves: &Saves, number: u32, bytes: &[u8]) -> bool {
    saves.list().iter().any(|s| s.number == number && s.bytes == bytes)
}

/// Harry kept in the save played: where he was saved (the running event's parameter, the save screen's place), his
/// place on the ground, his heading and his health (Version 1 the same:
/// reference/v1/native/src/save/mod.rs:554-561).
pub(crate) fn store_harry(w: &mut World) {
    w.save.location = w.play.event_parameter as i8;
    w.save.harry.x = w.harry.position[0];
    w.save.harry.z = w.harry.position[2];
    w.save.harry.heading = w.harry.rotation[1] as i32;
    w.save.health = w.harry.health;
}

/// The autosave (the map scripts' `autosave`, Version 1's core/play_states.rs `autosave`): Harry kept in the save, then the
/// whole save kept as the autosave; never in a demo.
pub fn autosave(w: &mut World) {
    if w.play.session_flags & crate::play::SESSION_DEMO == 0 {
        store_harry(w);
        w.save_list.autosave = w.save.clone();
    }
}

/// The autosave is there (the title's continue goes back to it).
pub fn has_autosave(w: &World) -> bool {
    w.save_list.autosave.health > 0
}

/// A check run starts from save `number`: the boot chooses it as the list is read and loads it at once (the KCET logo
/// leads to the autoload), as the original's autoload does with the newest save.
pub fn start_from(w: &mut World, number: u32) {
    w.save_list.start = Some(number);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A change seen once: the choice to the newest and the steps 1 and 2 to 0; no change, nothing moves; a kept
    /// choice keeps the steps too.
    #[test]
    fn a_change_moves_the_choice_and_restarts_the_steps() {
        let saves = Saves::none();
        let mut w = World::default();
        w.states.steps = [1, 2, 3];
        assert!(update_list(&mut w, &saves));
        assert_eq!(w.states.steps, [1, 0, 0], "the read's finish is the first change");
        assert_eq!((w.save_list.seen, w.save_list.chosen), (1, 0));
        w.states.steps = [1, 2, 3];
        assert!(update_list(&mut w, &saves));
        assert_eq!(w.states.steps, [1, 2, 3], "no change since the last look");
        let mut kept = World::default();
        kept.save_list.keep_choice = true;
        kept.states.steps = [1, 2, 3];
        update_list(&mut kept, &saves);
        assert_eq!((kept.states.steps, kept.save_list.seen), ([1, 2, 3], 1), "a kept choice: seen, nothing moved");
    }

    /// Saves 3, 9 and 5 (in number order 3, 5, 9): the newest is 9; a check run's start chooses its own save, or the
    /// newest when the list has no save of that number.
    #[test]
    fn the_first_choice() {
        let list: Vec<SaveFile> = [3, 5, 9].iter().map(|&number| SaveFile { number, ..SaveFile::default() }).collect();
        assert_eq!(first_choice(None, &list), 2);
        assert_eq!(first_choice(Some(5), &list), 1);
        assert_eq!(first_choice(Some(4), &list), 2);
        assert_eq!(first_choice(None, &[]), 0);
    }

    fn save_of(location: i8, map: i32, health: i32) -> Save {
        Save { location, map, health, items: vec![ItemSlot::default(); 40], ..Save::default() }
    }

    /// A list of two saves: the chosen one read into play; a choice past the list is nothing saved, bytes that are no
    /// save are damaged, and neither changes the save played.
    #[test]
    fn a_save_loaded() {
        let mut saves = Saves::none();
        saves.write(2, save_of(1, 1, 50 << 12).to_bytes().unwrap());
        saves.write(8, save_of(5, 10, 80 << 12).to_bytes().unwrap());
        saves.write(9, vec![1, 2, 3]);
        saves.settle();
        let mut w = World::default();
        update_list(&mut w, &saves);
        assert_eq!(w.save_list.chosen, 2, "the newest");
        w.save.map = 33;
        assert_eq!(load_chosen(&mut w, &saves), Loaded::Damaged);
        assert_eq!(w.save.map, 33);
        w.save_list.chosen = 1;
        assert_eq!(load_chosen(&mut w, &saves), Loaded::Done);
        assert_eq!((w.save.location, w.save.map, w.save.health), (5, 10, 80 << 12));
        w.save_list.chosen = 3;
        assert_eq!(load_chosen(&mut w, &saves), Loaded::NothingSaved);
        assert_eq!(w.save.map, 10);
        assert_eq!((listed(&saves), newest(&saves), next_number(&saves)), (3, Some(2), 10));
    }

    /// A check run's start: the save of that number chosen as the list is read, not the newest.
    #[test]
    fn a_start_save_chosen() {
        let mut saves = Saves::none();
        for n in [2, 8, 12] {
            saves.write(n, save_of(1, 1, 1).to_bytes().unwrap());
        }
        saves.settle();
        let mut w = World::default();
        start_from(&mut w, 8);
        update_list(&mut w, &saves);
        assert_eq!(chosen(&w, &saves).map(|s| s.number), Some(8));
    }

    /// The save written is in the list from the next step's start as the same bytes; a number past the list is the
    /// next one.
    #[test]
    fn a_save_written_is_seen_at_the_next_step() {
        let mut saves = Saves::none();
        let mut w = World::default();
        w.save = save_of(1, 1, 100 << 12);
        w.chars.on_harry.switched_off_in_item_screen = false;
        assert_eq!(next_number(&saves), 1);
        let bytes = write(&w, &mut saves, 1, None).unwrap();
        assert!(!written(&saves, 1, &bytes), "not before the step's start");
        saves.settle();
        assert!(written(&saves, 1, &bytes));
        assert!(!written(&saves, 1, &[0]));
        assert_eq!(next_number(&saves), 2);
    }

    /// A save file the folder's read cannot read is left out of the list, but its number stays taken (O16): the next
    /// save is numbered past it, so it never replaces that file.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_saves_number_stays_taken() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("sh-saves-unreadable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let unreadable = engine::save_files::path(&dir, 12);
        std::fs::write(engine::save_files::path(&dir, 11), [11]).unwrap();
        std::fs::write(&unreadable, [12]).unwrap();
        std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0)).unwrap();
        let readable = std::fs::read(&unreadable).is_ok();
        let mut saves = Saves::open(&dir);
        saves.settle();
        let number = next_number(&saves);
        saves.write(number, vec![13]);
        saves.settle();
        std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o644)).unwrap();
        if !readable {
            assert_eq!(number, 13, "past the save it could not read");
            assert_eq!(std::fs::read(&unreadable).unwrap(), [12], "that save's file as it was");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Harry kept in the save: the event's parameter as the place, his place, heading and health; the autosave a copy
    /// of it, but never in a demo.
    #[test]
    fn harry_kept_and_the_autosave() {
        let mut w = World::default();
        w.play.event_parameter = 1;
        w.harry.position = [100, -5, 200];
        w.harry.rotation[1] = -1024;
        w.harry.health = 70 << 12;
        assert!(!has_autosave(&w));
        w.play.session_flags = crate::play::SESSION_DEMO;
        autosave(&mut w);
        assert!(!has_autosave(&w) && w.save.health == 0, "nothing in a demo");
        w.play.session_flags = 0;
        autosave(&mut w);
        assert_eq!((w.save.location, w.save.harry, w.save.health), (1, SavedPlace { x: 100, z: 200, heading: -1024 }, 70 << 12));
        assert!(has_autosave(&w));
        assert_eq!(w.save_list.autosave, w.save);
    }

    /// The comparison build's held read: no change while it is held (the list not read), the change when it finishes.
    #[cfg(feature = "compare")]
    #[test]
    fn a_held_read_changes_the_list_when_it_finishes() {
        let mut saves = Saves::none();
        saves.hold_read();
        let mut w = World::default();
        w.states.steps = [1, 1, 0];
        assert!(!update_list(&mut w, &saves));
        assert_eq!(w.states.steps, [1, 1, 0]);
        saves.release_read();
        assert!(update_list(&mut w, &saves));
        assert_eq!(w.states.steps, [1, 0, 0]);
    }
}
