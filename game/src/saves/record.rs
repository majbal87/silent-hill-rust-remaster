// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The save record: everything the game keeps of a game in progress, by name, as our own type (the facts of the
//! original's save, `s_Savegame`: Version 1's state.rs and Version 2's state.rs `Savegame`). The game plays from it,
//! saves it and loads it; the saves service keeps it as our own named bytes (`to_bytes`, `from_bytes`), never as the
//! console's block. Version 1's saves are read into it by the disc reader's `v1_saves`.
//!
//! Fixed numbers here, who decided them:
//! - The inventory's 40 slots, 8 in use in a new game, "no item" 255: the game's own inventory.
//! - One word of enemies' states for each of the game's 45 maps, all alive (every bit set) in a new game: the game's.
//! - The story flags 32 to a word, and the words' index rule (`story_flag`): the game's own code. The record keeps
//!   the flags as a list with no fixed count; the console's save held 52 words, which only the reader of Version 1's
//!   saves knows.
//! - The play time's lap (290 hours), its 3 laps and the last lap's 130 hours: the game's own play time.
//!
//! **The story flags' signed index (kept; a possible bug of the original, listed for the owner).** The game finds a
//! flag's word by the flag's signed shift (reading and clearing) or by its unsigned division cut to 16 bits, signed
//! (setting). A negative flag so lands below the story flags, on the save's values the game keeps before them: flag
//! -1 to -32 on the paper maps' bits, then each map's enemies' states from the 45th down, then the item toggles. The
//! record keeps that by name. Further below (a flag under -1504) the original reached the inventory and memory outside
//! the save; that is never made by the game's own data that we know of, and is logged here and left alone.

use std::io;

use engine::named::{Field, Named, Value, Visitor};

// ---- The placements' listing's answers (map/placements.rs) ----

/// The listings answering flags now, on any thread (read first, so the game's own reads never look further).
static LISTINGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The listing's answer to a clear story flag.
type Answer = Box<dyn FnMut(i32) -> bool>;

thread_local! {
    /// The listing's answer to each clear story flag read on this thread, while it lists.
    static ANSWERS: std::cell::RefCell<Option<Answer>> = const { std::cell::RefCell::new(None) };
}

/// A listing's answer to clear story flag `flag` (false: no listing on this thread).
fn listed_answer(flag: i32) -> bool {
    LISTINGS.load(std::sync::atomic::Ordering::Relaxed) > 0 && ANSWERS.with(|a| a.borrow_mut().as_mut().is_some_and(|answer| answer(flag)))
}

/// `run` with each clear story flag read on this thread answered by `answer` (map/placements.rs, the grounding's
/// listing of the world objects; never while the game plays). The answers end with `run`, even when it stops.
pub(crate) fn listing_answers<R>(answer: Answer, run: impl FnOnce() -> R) -> R {
    struct Ends(Option<Answer>);
    impl Drop for Ends {
        fn drop(&mut self) {
            let before = self.0.take();
            ANSWERS.with(|a| *a.borrow_mut() = before);
            LISTINGS.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    LISTINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let _ends = Ends(ANSWERS.with(|a| a.borrow_mut().replace(answer)));
    run()
}

/// What a save's bytes may unpack to at the most (ours): a save can come from anyone, and a small file can be made to
/// unpack to more than the computer's memory. A real one is some 4 KB (the owner's 71 saves: 4,018 bytes at the most).
const MOST_BYTES: u64 = 256 * 1024;

/// The game's inventory: its slots, those in use in a new game, the item of an empty slot.
pub const INVENTORY_SLOTS: usize = 40;
pub const NEW_GAME_SLOTS: u8 = 8;
pub const NO_ITEM: u8 = 0xFF;

/// The game's maps, one word of enemies' states each; a new game's (every enemy alive).
pub const MAPS: usize = 45;
pub const ALL_ALIVE: u32 = u32::MAX;

/// The story flags in a word, and the words below the flags a negative flag reaches: the paper maps (1), the enemies'
/// states (2 to 46, the 45th map's first), the item toggles (47).
const FLAG_BITS: i32 = 32;

/// The play time's lap (290 hours in 4.12 seconds, less a little), the laps it counts, and the most of the last
/// (130 hours) (play_states.rs:459-463).
const PLAY_TIME_LAP: u32 = 0xFEE2_0000;
const PLAY_TIME_LAPS: u8 = 3;
const PLAY_TIME_LAST: u32 = 0x7242_0000;
const PLAY_TIME_CARRY: u32 = 0x011E_0000;

/// The save played: where, the story flags, Harry, the inventory, the enemies, the paper maps, the play time and the
/// statistics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Save {
    pub map: i32,
    pub room: i32,
    /// Where it was saved (the save screen's place: 1 the café ... 24 Next Fear).
    pub location: i8,
    /// Each story flag by its number, set or not; as many as the game sets.
    pub story_flags: Vec<bool>,
    pub harry: SavedPlace,
    /// Harry's health (Q12; 100 full).
    pub health: i32,
    /// The inventory's slots (`INVENTORY_SLOTS` in a game; none in an empty record). The ammo loaded is the count of
    /// the equipped gun's slot, the spare ammo the count of its ammo's slot.
    pub items: Vec<ItemSlot>,
    /// The inventory's slots in use, the item in hand, the inventory's item flags.
    pub slots_used: u8,
    pub equipped_weapon: u8,
    pub inventory_flags: u8,
    /// A byte the game keeps after the inventory and clears in a new game; no use of it is known yet.
    pub unnamed: i8,
    /// The save's item toggles (the flashlight off is 2).
    pub item_toggles: u32,
    /// Each map's enemies' states, a bit each (set: alive), one word a map.
    pub enemy_states: Vec<u32>,
    /// The paper map shown when the map screen opens, by its number (0 none; the old town 1), and the paper maps
    /// Harry has, a bit each.
    pub paper_map: u8,
    pub paper_maps: u32,
    /// Harry's health saturation (the ampoules' stored health, Q12).
    pub health_saturation: i32,
    /// How far Harry has walked and run in all (4.12 metres, held to 1..0xF424_0000; the game's statistics).
    pub walk_distance: u32,
    pub run_distance: u32,
    /// The play time (4.12 seconds), and its 290-hour laps (0-3).
    pub play_time: u32,
    pub play_time_laps: u8,
    /// The difficulty: -1 easy, 0 normal, 1 hard.
    pub difficulty: i32,
    /// A Next Fear game, and the special items picked up (the game's 5-bit count).
    pub next_fear: bool,
    pub special_items: u8,
    pub stats: Statistics,
}

/// Harry's place on the ground and heading, as saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SavedPlace {
    pub x: i32,
    pub z: i32,
    pub heading: i32,
}

/// An inventory slot: the item, how many, the command shown for it, its sort key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemSlot {
    pub item: u8,
    pub count: u8,
    pub command: u8,
    pub sort_key: u8,
}

impl Default for ItemSlot {
    /// An empty slot, as a new game has it.
    fn default() -> ItemSlot {
        ItemSlot { item: NO_ITEM, count: 0, command: 0, sort_key: 0 }
    }
}

/// The game's statistics for the results screen: saves made, continues, kills, items picked up, games cleared, the
/// endings, the time spent aiming and the attacks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    /// The saves made of this game.
    pub saves_made: i16,
    pub continues: u8,
    /// Enemies defeated by fighting and by shooting (the game's 12-bit counts).
    pub fight_kills: u16,
    pub shot_kills: u16,
    pub items_picked_up: i16,
    /// The games cleared, the endings reached in them (a bit each), and the ending reached in this game.
    pub games_cleared: u8,
    pub endings_cleared: u8,
    pub ending_reached: i8,
    /// The time spent aiming, all shots added (1/16 of the aim's units each; the game's 28-bit count).
    pub aim_time: u32,
    /// Shots fired, by range, and their hits; blows and their hits; strong attacks.
    pub shots: u16,
    pub close_shots: u16,
    pub middle_shots: u16,
    pub far_shots: u16,
    pub dark_shots: u16,
    pub middle_hits: u16,
    pub far_hits: u16,
    pub dark_hits: u16,
    pub blows: u16,
    pub blow_hits: u16,
    pub strong_attacks: u16,
}

impl Save {
    /// Counts the frame into the play time, up to 290 hours three times over, then held at 130 hours more
    /// (play_states.rs:455-477).
    pub fn count_play_time(&mut self, delta_time_raw: i32) {
        self.play_time = self.play_time.wrapping_add(delta_time_raw as u32);
        if self.play_time >= PLAY_TIME_LAP {
            if self.play_time_laps < PLAY_TIME_LAPS {
                self.play_time_laps += 1;
                self.play_time = self.play_time.wrapping_add(PLAY_TIME_CARRY);
            } else {
                self.play_time = PLAY_TIME_LAP - 1;
            }
        }
        if self.play_time_laps == PLAY_TIME_LAPS {
            self.play_time = self.play_time.clamp(1, PLAY_TIME_LAST);
        }
    }

    /// Whether story flag `flag` is set. A flag that does not exist (a negative number) reads clear. (While the world
    /// objects' placements are listed, on the listing's thread alone, a clear flag is answered by its walk:
    /// `listing_answers`; never while the game plays.)
    pub fn story_flag(&self, flag: i32) -> bool {
        story_flag_place(flag).and_then(|n| self.story_flags.get(n)).copied().unwrap_or(false) || listed_answer(flag)
    }

    /// Sets story flag `flag`; the list grows to hold it. A flag that does not exist (a negative number) is left alone.
    pub fn set_story_flag(&mut self, flag: i32) {
        let Some(n) = story_flag_place(flag) else { return };
        if self.story_flags.len() <= n {
            self.story_flags.resize(n + 1, false);
        }
        self.story_flags[n] = true;
    }

    /// Clears story flag `flag`. A flag that does not exist (a negative number) is left alone.
    pub fn clear_story_flag(&mut self, flag: i32) {
        if let Some(f) = story_flag_place(flag).and_then(|n| self.story_flags.get_mut(n)) {
            *f = false;
        }
    }

    /// The record as our own named bytes (what the saves service keeps).
    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        engine::named::encode(&mut self.clone())
    }

    /// The record from our own named bytes. A field the bytes lack keeps its default, so an older save still reads.
    pub fn from_bytes(bytes: &[u8]) -> io::Result<Save> {
        engine::named::decode_within(bytes, MOST_BYTES)
    }
}

impl Named for Save {
    /// The fields by name. The first twelve keep the names the demos' records were written with.
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.map.visit_field("map", v);
        self.room.visit_field("room", v);
        self.story_flags.visit_field("story_flags", v);
        self.harry.visit_field("harry", v);
        self.item_toggles.visit_field("item_toggles", v);
        self.walk_distance.visit_field("walk_distance", v);
        self.run_distance.visit_field("run_distance", v);
        self.play_time.visit_field("play_time", v);
        self.play_time_laps.visit_field("play_time_laps", v);
        self.health_saturation.visit_field("health_saturation", v);
        self.difficulty.visit_field("difficulty", v);
        self.paper_map.visit_field("paper_map", v);
        self.location.visit_field("location", v);
        self.health.visit_field("health", v);
        self.items.visit_field("items", v);
        self.slots_used.visit_field("slots_used", v);
        self.equipped_weapon.visit_field("equipped_weapon", v);
        self.inventory_flags.visit_field("inventory_flags", v);
        self.unnamed.visit_field("unnamed", v);
        self.enemy_states.visit_field("enemy_states", v);
        self.paper_maps.visit_field("paper_maps", v);
        self.next_fear.visit_field("next_fear", v);
        self.special_items.visit_field("special_items", v);
        self.stats.visit_field("stats", v);
    }
}

impl Named for SavedPlace {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.z.visit_field("z", v);
        self.heading.visit_field("heading", v);
    }
}

impl Named for ItemSlot {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.item.visit_field("item", v);
        self.count.visit_field("count", v);
        self.command.visit_field("command", v);
        self.sort_key.visit_field("sort_key", v);
    }
}

impl Named for Statistics {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.saves_made.visit_field("saves_made", v);
        self.continues.visit_field("continues", v);
        self.fight_kills.visit_field("fight_kills", v);
        self.shot_kills.visit_field("shot_kills", v);
        self.items_picked_up.visit_field("items_picked_up", v);
        self.games_cleared.visit_field("games_cleared", v);
        self.endings_cleared.visit_field("endings_cleared", v);
        self.ending_reached.visit_field("ending_reached", v);
        self.aim_time.visit_field("aim_time", v);
        self.shots.visit_field("shots", v);
        self.close_shots.visit_field("close_shots", v);
        self.middle_shots.visit_field("middle_shots", v);
        self.far_shots.visit_field("far_shots", v);
        self.dark_shots.visit_field("dark_shots", v);
        self.middle_hits.visit_field("middle_hits", v);
        self.far_hits.visit_field("far_hits", v);
        self.dark_hits.visit_field("dark_hits", v);
        self.blows.visit_field("blows", v);
        self.blow_hits.visit_field("blow_hits", v);
        self.strong_attacks.visit_field("strong_attacks", v);
    }
}

/// The save's values for the named line that the line does not name already (it names the map, the room, the story
/// flags and Harry's place itself): `save.<field>`, the statistics as `save.stats.<field>`, the inventory as
/// `save.items` (each slot `item_count`, the empty ones too). For the lead to list where the line takes each system's
/// names, from the run's first main_load_screen frame as the map and room.
pub fn named(save: &Save, put: &mut dyn FnMut(&str, Value)) {
    let int = |n: i64| Value::Int(n);
    let slots = save.items.iter().map(|s| Value::Text(format!("{}_{}", s.item, s.count))).collect();
    put("save.location", int(save.location as i64));
    put("save.health", int(save.health as i64));
    put("save.items", Value::List(slots));
    put("save.slots_used", int(save.slots_used as i64));
    put("save.equipped_weapon", int(save.equipped_weapon as i64));
    put("save.inventory_flags", int(save.inventory_flags as i64));
    put("save.item_toggles", int(save.item_toggles as i64));
    put("save.enemy_states", Value::List(save.enemy_states.iter().map(|&w| int(w as i64)).collect()));
    put("save.paper_map", int(save.paper_map as i64));
    put("save.paper_maps", int(save.paper_maps as i64));
    put("save.health_saturation", int(save.health_saturation as i64));
    put("save.walk_distance", int(save.walk_distance as i64));
    put("save.run_distance", int(save.run_distance as i64));
    put("save.play_time", int(save.play_time as i64));
    put("save.play_time_laps", int(save.play_time_laps as i64));
    put("save.difficulty", int(save.difficulty as i64));
    put("save.next_fear", int(save.next_fear as i64));
    put("save.special_items", int(save.special_items as i64));
    let s = &save.stats;
    for (name, n) in [
        ("save.stats.saves_made", s.saves_made as i64),
        ("save.stats.continues", s.continues as i64),
        ("save.stats.fight_kills", s.fight_kills as i64),
        ("save.stats.shot_kills", s.shot_kills as i64),
        ("save.stats.items_picked_up", s.items_picked_up as i64),
        ("save.stats.games_cleared", s.games_cleared as i64),
        ("save.stats.endings_cleared", s.endings_cleared as i64),
        ("save.stats.ending_reached", s.ending_reached as i64),
        ("save.stats.aim_time", s.aim_time as i64),
        ("save.stats.shots", s.shots as i64),
        ("save.stats.close_shots", s.close_shots as i64),
        ("save.stats.middle_shots", s.middle_shots as i64),
        ("save.stats.far_shots", s.far_shots as i64),
        ("save.stats.dark_shots", s.dark_shots as i64),
        ("save.stats.middle_hits", s.middle_hits as i64),
        ("save.stats.far_hits", s.far_hits as i64),
        ("save.stats.dark_hits", s.dark_hits as i64),
        ("save.stats.blows", s.blows as i64),
        ("save.stats.blow_hits", s.blow_hits as i64),
        ("save.stats.strong_attacks", s.strong_attacks as i64),
    ] {
        put(name, int(n));
    }
}

/// Story flag `flag`'s place in the list. A bug of the original fixed (docs/notes/differences-from-the-original.md):
/// the original found a flag's word with a signed number, so a negative flag reached below the flags and changed the
/// paper map's marks, an enemy's state or the item toggles; here a negative flag is none, and the log says so.
fn story_flag_place(flag: i32) -> Option<usize> {
    let place = usize::try_from(flag).ok();
    if place.is_none() {
        eprintln!("[save] story flag {flag} does not exist; left alone");
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record with every field set, each to its own value.
    fn full() -> Save {
        let mut s = Save {
            map: 3,
            room: -2,
            location: 7,
            story_flags: vec![false, true, false, true, true],
            harry: SavedPlace { x: -638_949, z: 529_306, heading: -1154 },
            health: 81 << 12,
            items: (0..INVENTORY_SLOTS as u8).map(|i| ItemSlot { item: i, count: i + 1, command: i % 3, sort_key: 40 - i }).collect(),
            slots_used: 12,
            equipped_weapon: 160,
            inventory_flags: 5,
            unnamed: -3,
            item_toggles: 2,
            enemy_states: (0..MAPS as u32).map(|m| ALL_ALIVE - m).collect(),
            paper_map: 1,
            paper_maps: 0b1011,
            health_saturation: 4096,
            walk_distance: 77,
            run_distance: 88,
            play_time: 1813 << 12,
            play_time_laps: 2,
            difficulty: -1,
            next_fear: true,
            special_items: 9,
            stats: Statistics::default(),
        };
        let st = &mut s.stats;
        (st.saves_made, st.continues, st.fight_kills, st.shot_kills, st.items_picked_up) = (14, 3, 4095, 300, 61);
        (st.games_cleared, st.endings_cleared, st.ending_reached, st.aim_time) = (2, 0b101, 4, (1 << 28) - 1);
        (st.shots, st.close_shots, st.middle_shots, st.far_shots, st.dark_shots) = (100, 1, 2, 3, 4);
        (st.middle_hits, st.far_hits, st.dark_hits, st.blows, st.blow_hits, st.strong_attacks) = (5, 6, 7, 8, 9, 10);
        s
    }

    /// Our record to its own bytes and back, every field the same; an empty one too.
    #[test]
    fn to_bytes_and_back() {
        let s = full();
        assert_eq!(Save::from_bytes(&s.to_bytes().unwrap()).unwrap(), s);
        assert_eq!(Save::from_bytes(&Save::default().to_bytes().unwrap()).unwrap(), Save::default());
    }

    /// A record written before the save held its later fields (only the first twelve) still reads; the rest keep
    /// their defaults.
    #[test]
    fn an_older_record_reads() {
        struct Older(Save);
        impl Named for Older {
            fn visit(&mut self, v: &mut dyn Visitor) {
                let s = &mut self.0;
                s.map.visit_field("map", v);
                s.story_flags.visit_field("story_flags", v);
                s.harry.visit_field("harry", v);
                s.difficulty.visit_field("difficulty", v);
            }
        }
        let mut older = Older(full());
        let back = Save::from_bytes(&engine::named::encode(&mut older).unwrap()).unwrap();
        let want = Save { map: 3, story_flags: full().story_flags, harry: full().harry, difficulty: -1, ..Save::default() };
        assert_eq!(back, want);
    }

    /// A listing's answers (the grounding's listing of the world objects) hold only while it runs, and only on its
    /// thread: after it, even one stopped by a panic, a clear flag reads clear again.
    #[test]
    fn a_listings_answers_end_with_it() {
        let s = Save::default();
        assert!(listing_answers(Box::new(|_| true), || s.story_flag(70)));
        let other = std::thread::scope(|t| t.spawn(|| listing_answers(Box::new(|_| true), || std::thread::spawn(|| Save::default().story_flag(70)).join().unwrap())).join().unwrap());
        assert!(!other, "another thread's flags are its own");
        let stopped = std::panic::catch_unwind(|| listing_answers(Box::new(|_| true), || panic!("a way stops")));
        assert!(stopped.is_err());
        assert!(!s.story_flag(70), "after a listing, the save's own flags alone");
    }

    /// Story flags by number: set grows the list, clear and read by the same number; one past the list reads clear.
    #[test]
    fn story_flags_by_number() {
        let mut s = Save::default();
        s.set_story_flag(70);
        assert_eq!(s.story_flags.len(), 71);
        assert!(s.story_flag(70) && !s.story_flag(69) && !s.story_flag(500));
        s.clear_story_flag(70);
        s.clear_story_flag(900);
        assert!(!s.story_flag(70));
        assert_eq!(s.story_flags.len(), 71);
    }

    /// A flag that does not exist (a negative number) is none: read clear, set and cleared nowhere; nothing else in
    /// the save changes (the original changed the paper map's marks, an enemy's state or the item toggles).
    #[test]
    fn a_negative_story_flag_changes_nothing() {
        let mut s = Save::default();
        s.enemy_states = vec![ALL_ALIVE; MAPS];
        let before = s.clone();
        for flag in [-1, -32, -33, -1472, -1473, -1505, i32::MIN] {
            s.set_story_flag(flag);
            assert!(!s.story_flag(flag));
            s.clear_story_flag(flag);
        }
        assert_eq!(s, before);
    }

    /// A large flag keeps its own place (the original cut its word to 16 bits when setting).
    #[test]
    fn a_large_story_flag_keeps_its_place() {
        let mut s = Save::default();
        s.set_story_flag(1 << 20);
        assert!(s.story_flag(1 << 20) && !s.story_flag((1 << 20) - 1));
    }

    /// The named values: one per field the line does not name already, the inventory slot by slot.
    #[test]
    fn named_values() {
        let mut names = Vec::new();
        named(&full(), &mut |name, value| names.push((name.to_string(), value)));
        assert_eq!(names.len(), 38);
        assert!(names.iter().any(|(n, v)| n == "save.health" && *v == Value::Int(81 << 12)));
        let items = names.iter().find(|(n, _)| n == "save.items").unwrap();
        assert_eq!(items.1.moment_text().split('_').count(), 80);
    }

    /// The largest save the game makes is far within what a save may unpack to.
    #[test]
    fn a_save_is_within_its_limit() {
        let s = Save { story_flags: (0..4 * 1664).map(|f| f % 3 == 0).collect(), ..full() };
        assert_eq!(Save::from_bytes(&s.to_bytes().unwrap()).unwrap(), s);
        let too_much = Save { story_flags: vec![true; MOST_BYTES as usize], ..full() };
        assert!(Save::from_bytes(&too_much.to_bytes().unwrap()).is_err());
    }
}
