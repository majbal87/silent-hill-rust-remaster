// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Version 1's saves read into the game's own save record (`game::play::Save`), and written back the way Version 1's
//! file holds them, to prove nothing is lost. The comparison with Version 1 starts its runs from them; the player's
//! import of their Version 1 saves uses them later.
//!
//! A Version 1 save file (`save-NNNN.shsave`, 672 bytes, little-endian; a fact of Version 1's files, read only here):
//! the mark `SH1-SAVE`, its format (2 bytes, 1), the card place it came from (2 bytes) and the date it was saved on
//! the Mac (8 bytes), none of them the game's; then the save's list entry (12 bytes at 20: the count of every save
//! made, the newest the highest; the play time; the saves made in that game; where it was saved; the byte of the Next
//! Fear bit, the 290-hour laps and the special items), and the game's own save as the console's card kept it (640
//! bytes at 32): its 636-byte block, then a footer (the XOR of all 640 bytes with the checksum bytes 0, twice, then
//! 0xDCDC).
//!
//! The block's places (from its start) are in `at`. Fixed numbers here, who decided them: the block's size and places,
//! the 52 words of story flags, the 45 words of the enemies' states and the 40 item slots are the block's (the game's
//! save as the console's card held it); they bound only what this reader takes in and gives back, never the record
//! (whose lists have no fixed count). The kill counts' 12 bits, the aim time's 28 and the difficulty's 4 are the
//! game's own number widths.
//!
//! Beside the saves, Version 1's settings file (`settings.shsettings`, 144 bytes; a fact of its files, read only here):
//! the mark `SH1-CONF`, its format (2 bytes, 1), 6 bytes 0, then the game's options as the game writes them beside its
//! saves with every save (128 bytes: the options as a demo's start holds them, zeros, a footer as a save's). The
//! player's import takes the extras unlocked from it.

use std::path::Path;

use game::Options;
use game::play::{ItemSlot, Save, SavedPlace, Statistics};

/// A save file's length, its mark and format, the card place of a save made in Version 1's app (none), the date's, the
/// entry's and the block's places, the container's length (block and footer) and the footer's mark.
pub const FILE_BYTES: usize = 672;
const MARK: &[u8; 8] = b"SH1-SAVE";
const FORMAT: u16 = 1;
const NO_CARD_PLACE: u8 = 255;
const SAVED_AT: usize = 12;
const ENTRY_AT: usize = 20;
pub const ENTRY_BYTES: usize = 12;
const BLOCK_AT: usize = 32;
pub const BLOCK_BYTES: usize = 636;
pub const CONTAINER_BYTES: usize = 640;
const FOOTER_MARK: u16 = 0xDCDC;

/// The block's lists: item slots (4 bytes each), the enemies' states (one word a map), the story flags' words.
const ITEM_SLOTS: usize = 40;
const ENEMY_WORDS: usize = 45;
const FLAG_WORDS: usize = 52;

/// The values' places in the block.
mod at {
    pub const ITEMS: usize = 0;
    pub const UNNAMED: usize = 160;
    pub const MAP: usize = 164;
    pub const ROOM: usize = 165;
    pub const SAVES_MADE: usize = 166;
    pub const LOCATION: usize = 168;
    pub const PAPER_MAP: usize = 169;
    pub const EQUIPPED_WEAPON: usize = 170;
    pub const SLOTS_USED: usize = 171;
    pub const ITEM_TOGGLES: usize = 172;
    pub const ENEMY_STATES: usize = 176;
    pub const PAPER_MAPS: usize = 356;
    pub const STORY_FLAGS: usize = 360;
    pub const HEALTH_SATURATION: usize = 568;
    pub const ITEMS_PICKED_UP: usize = 572;
    pub const INVENTORY_FLAGS: usize = 575;
    pub const HEALTH: usize = 576;
    pub const HARRY_X: usize = 580;
    pub const HARRY_HEADING: usize = 584;
    pub const GAMES_CLEARED: usize = 586;
    pub const ENDINGS_CLEARED: usize = 587;
    pub const HARRY_Z: usize = 588;
    pub const PLAY_TIME: usize = 592;
    pub const RUN_DISTANCE: usize = 596;
    pub const WALK_DISTANCE: usize = 600;
    /// Bit 0 Next Fear, bits 1-2 the play time's 290-hour laps, bits 3-7 the special items.
    pub const SPECIAL: usize = 604;
    /// The kills by fighting and by shooting, 12 bits each: the low 8 bits of each, and one byte with both high 4
    /// bits (fighting's low, shooting's high).
    pub const FIGHT_KILLS_LOW: usize = 605;
    pub const KILLS_HIGH: usize = 606;
    pub const SHOT_KILLS_LOW: usize = 607;
    /// The aim time (bits 0-27) and the difficulty (bits 28-31, signed).
    pub const AIM_AND_DIFFICULTY: usize = 608;
    /// The attack counts, 16 bits each, in this order.
    pub const ATTACKS: usize = 612;
    pub const ENDING_REACHED: usize = 634;
    pub const CONTINUES: usize = 635;
}

/// The widths of the packed values: the kill counts, the aim time, the difficulty, the laps, the special items.
const KILL_BITS: u32 = 12;
const AIM_BITS: u32 = 28;
const DIFFICULTY_BITS: u32 = 4;
const LAPS_MOST: u8 = 3;
const SPECIAL_ITEMS_MOST: u8 = 31;

/// A Version 1 save read: its number (the count of every save made when it was made: the newest is the highest), the
/// date it was saved on the Mac (seconds since 1970-01-01 UTC) and the game's save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct V1Save {
    pub number: i32,
    pub saved_at: i64,
    pub save: Save,
}

/// A Version 1 save file read: its mark, format and length, the game's own check of its save (the footer), the block
/// into our record, and its list entry, which must agree with the save it lists (anything it says the save does not is
/// refused, so nothing is lost).
pub fn read(file: &[u8]) -> Result<V1Save, String> {
    if file.len() != FILE_BYTES || &file[..8] != MARK {
        return Err(format!("not a Version 1 save file ({} bytes)", file.len()));
    }
    let format = u16::from_le_bytes([file[8], file[9]]);
    if format != FORMAT {
        return Err(format!("a Version 1 save file of format {format}, not {FORMAT}"));
    }
    let (number, save) = read_kept(&file[ENTRY_AT..ENTRY_AT + ENTRY_BYTES], &file[BLOCK_AT..])?;
    let saved_at = i64::from_le_bytes(file[SAVED_AT..SAVED_AT + 8].try_into().unwrap());
    Ok(V1Save { number, saved_at, save })
}

/// One save as the console's card keeps it (and a Version 1 save file holds it): its list entry (`ENTRY_BYTES`) and its
/// container (`CONTAINER_BYTES`: the block and its footer). Read: the game's own check of the container (the footer),
/// the block into our record, and the entry, which must agree with the save it lists (anything it says the save does
/// not is refused, so nothing is lost). Its number (the entry's first word: the count of every save made when it was
/// made) and the save.
pub fn read_kept(entry: &[u8], container: &[u8]) -> Result<(i32, Save), String> {
    if entry.len() != ENTRY_BYTES || container.len() != CONTAINER_BYTES {
        return Err(format!("a list entry of {} bytes and a save of {}, not {ENTRY_BYTES} and {CONTAINER_BYTES}", entry.len(), container.len()));
    }
    if !footer_ok(container) {
        return Err("the save fails the game's own check (its footer)".into());
    }
    let save = read_block(container)?;
    let number = i32::from_le_bytes(entry[0..4].try_into().unwrap());
    if entry != entry_of(number, container) {
        return Err(format!("the list entry {entry:02X?} does not agree with the save it lists"));
    }
    Ok((number, save))
}

/// Version 1's settings file's name, length, mark and the place of the game's options in it (their container to the end).
pub const SETTINGS_FILE: &str = "settings.shsettings";
const SETTINGS_FILE_BYTES: usize = 144;
const SETTINGS_MARK: &[u8; 8] = b"SH1-CONF";
const OPTIONS_AT: usize = 16;
/// The game's options as the console's card keeps them beside its saves (and the settings file holds them): 128 bytes
/// with a footer.
pub const OPTIONS_KEPT_BYTES: usize = SETTINGS_FILE_BYTES - OPTIONS_AT;

/// Version 1's settings file read: its mark, format and length, the game's own check of its options (the footer), the
/// options into the game's own.
pub fn read_options(file: &[u8]) -> Result<Options, String> {
    if file.len() != SETTINGS_FILE_BYTES || &file[..8] != SETTINGS_MARK {
        return Err(format!("not a Version 1 settings file ({} bytes)", file.len()));
    }
    let format = u16::from_le_bytes([file[8], file[9]]);
    if format != FORMAT {
        return Err(format!("a Version 1 settings file of format {format}, not {FORMAT}"));
    }
    read_kept_options(&file[OPTIONS_AT..])
}

/// The game's options as the console's card keeps them (`OPTIONS_KEPT_BYTES`): the game's own check (the footer), then
/// the options into the game's own.
pub fn read_kept_options(container: &[u8]) -> Result<Options, String> {
    if container.len() != OPTIONS_KEPT_BYTES {
        return Err(format!("options of {} bytes, not {OPTIONS_KEPT_BYTES}", container.len()));
    }
    if !footer_ok(container) {
        return Err("the options fail the game's own check (their footer)".into());
    }
    Ok(crate::demos::options_block(&container[..crate::demos::OPTIONS_BYTES]))
}

/// A save's block (its first 636 bytes) into our record.
pub fn read_block(block: &[u8]) -> Result<Save, String> {
    if block.len() < BLOCK_BYTES {
        return Err(format!("a save block of {} bytes, not {BLOCK_BYTES}", block.len()));
    }
    let b = Bytes(block);
    let items = (0..ITEM_SLOTS)
        .map(|i| {
            let s = at::ITEMS + i * 4;
            ItemSlot { item: b.u8(s), count: b.u8(s + 1), command: b.u8(s + 2), sort_key: b.u8(s + 3) }
        })
        .collect();
    let enemy_states = (0..ENEMY_WORDS).map(|i| b.u32(at::ENEMY_STATES + i * 4)).collect();
    let story_flags = (0..FLAG_WORDS * 32).map(|n| b.u32(at::STORY_FLAGS + n / 32 * 4) >> (n % 32) & 1 != 0).collect();
    let special = b.u8(at::SPECIAL);
    let kills_high = b.u8(at::KILLS_HIGH) as u16;
    let aim_and_difficulty = b.u32(at::AIM_AND_DIFFICULTY);
    let attack = |i: usize| b.u16(at::ATTACKS + i * 2);
    Ok(Save {
        map: b.u8(at::MAP) as i8 as i32,
        room: b.u8(at::ROOM) as i8 as i32,
        location: b.u8(at::LOCATION) as i8,
        story_flags,
        harry: SavedPlace {
            x: b.u32(at::HARRY_X) as i32,
            z: b.u32(at::HARRY_Z) as i32,
            heading: b.u16(at::HARRY_HEADING) as i16 as i32,
        },
        health: b.u32(at::HEALTH) as i32,
        items,
        slots_used: b.u8(at::SLOTS_USED),
        equipped_weapon: b.u8(at::EQUIPPED_WEAPON),
        inventory_flags: b.u8(at::INVENTORY_FLAGS),
        unnamed: b.u8(at::UNNAMED) as i8,
        item_toggles: b.u32(at::ITEM_TOGGLES),
        enemy_states,
        paper_map: b.u8(at::PAPER_MAP),
        paper_maps: b.u32(at::PAPER_MAPS),
        health_saturation: b.u32(at::HEALTH_SATURATION) as i32,
        walk_distance: b.u32(at::WALK_DISTANCE),
        run_distance: b.u32(at::RUN_DISTANCE),
        play_time: b.u32(at::PLAY_TIME),
        play_time_laps: special >> 1 & 3,
        difficulty: aim_and_difficulty as i32 >> (32 - DIFFICULTY_BITS),
        next_fear: special & 1 != 0,
        special_items: special >> 3,
        stats: Statistics {
            saves_made: b.u16(at::SAVES_MADE) as i16,
            continues: b.u8(at::CONTINUES),
            fight_kills: b.u8(at::FIGHT_KILLS_LOW) as u16 | (kills_high & 0xF) << 8,
            shot_kills: b.u8(at::SHOT_KILLS_LOW) as u16 | (kills_high >> 4) << 8,
            items_picked_up: b.u16(at::ITEMS_PICKED_UP) as i16,
            games_cleared: b.u8(at::GAMES_CLEARED),
            endings_cleared: b.u8(at::ENDINGS_CLEARED),
            ending_reached: b.u8(at::ENDING_REACHED) as i8,
            aim_time: aim_and_difficulty & ((1 << AIM_BITS) - 1),
            shots: attack(0),
            close_shots: attack(1),
            middle_shots: attack(2),
            far_shots: attack(3),
            dark_shots: attack(4),
            middle_hits: attack(5),
            far_hits: attack(6),
            dark_hits: attack(7),
            blows: attack(8),
            blow_hits: attack(9),
            strong_attacks: attack(10),
        },
    })
}

/// Our record as the game's 636-byte block. A value the block cannot hold (a list of another length, a story flag set
/// past its 52 words, a number wider than its place) is refused by name: it is never cut to fit.
pub fn block(save: &Save) -> Result<[u8; BLOCK_BYTES], String> {
    let mut b = Out([0; BLOCK_BYTES]);
    if save.items.len() != ITEM_SLOTS {
        return Err(format!("items: {} slots, the block holds {ITEM_SLOTS}", save.items.len()));
    }
    for (i, slot) in save.items.iter().enumerate() {
        b.0[at::ITEMS + i * 4..at::ITEMS + i * 4 + 4].copy_from_slice(&[slot.item, slot.count, slot.command, slot.sort_key]);
    }
    if save.enemy_states.len() != ENEMY_WORDS {
        return Err(format!("enemy_states: {} words, the block holds {ENEMY_WORDS}", save.enemy_states.len()));
    }
    for (i, &word) in save.enemy_states.iter().enumerate() {
        b.u32(at::ENEMY_STATES + i * 4, word);
    }
    if let Some(n) = save.story_flags.iter().skip(FLAG_WORDS * 32).position(|&set| set) {
        return Err(format!("story flag {} is set; the block holds {}", n + FLAG_WORDS * 32, FLAG_WORDS * 32));
    }
    for (n, &set) in save.story_flags.iter().enumerate().filter(|(_, set)| **set) {
        let place = at::STORY_FLAGS + n / 32 * 4;
        let word = u32::from_le_bytes(b.0[place..place + 4].try_into().unwrap());
        b.u32(place, word | 1 << (n % 32));
        let _ = set;
    }
    b.0[at::UNNAMED] = save.unnamed as u8;
    b.0[at::MAP] = fits::<i8>("map", save.map)? as u8;
    b.0[at::ROOM] = fits::<i8>("room", save.room)? as u8;
    b.u16(at::SAVES_MADE, save.stats.saves_made as u16);
    b.0[at::LOCATION] = save.location as u8;
    b.0[at::PAPER_MAP] = save.paper_map;
    b.0[at::EQUIPPED_WEAPON] = save.equipped_weapon;
    b.0[at::SLOTS_USED] = save.slots_used;
    b.u32(at::ITEM_TOGGLES, save.item_toggles);
    b.u32(at::PAPER_MAPS, save.paper_maps);
    b.u32(at::HEALTH_SATURATION, save.health_saturation as u32);
    b.u16(at::ITEMS_PICKED_UP, save.stats.items_picked_up as u16);
    b.0[at::INVENTORY_FLAGS] = save.inventory_flags;
    b.u32(at::HEALTH, save.health as u32);
    b.u32(at::HARRY_X, save.harry.x as u32);
    b.u16(at::HARRY_HEADING, fits::<i16>("harry.heading", save.harry.heading)? as u16);
    b.0[at::GAMES_CLEARED] = save.stats.games_cleared;
    b.0[at::ENDINGS_CLEARED] = save.stats.endings_cleared;
    b.u32(at::HARRY_Z, save.harry.z as u32);
    b.u32(at::PLAY_TIME, save.play_time);
    b.u32(at::RUN_DISTANCE, save.run_distance);
    b.u32(at::WALK_DISTANCE, save.walk_distance);
    if save.play_time_laps > LAPS_MOST {
        return Err(format!("play_time_laps: {}, the block holds 0-{LAPS_MOST}", save.play_time_laps));
    }
    if save.special_items > SPECIAL_ITEMS_MOST {
        return Err(format!("special_items: {}, the block holds 0-{SPECIAL_ITEMS_MOST}", save.special_items));
    }
    b.0[at::SPECIAL] = save.next_fear as u8 | save.play_time_laps << 1 | save.special_items << 3;
    let kills = |name: &str, n: u16| {
        if n >> KILL_BITS != 0 { Err(format!("{name}: {n}, the block holds {KILL_BITS} bits")) } else { Ok(n) }
    };
    let fight = kills("stats.fight_kills", save.stats.fight_kills)?;
    let shot = kills("stats.shot_kills", save.stats.shot_kills)?;
    b.0[at::FIGHT_KILLS_LOW] = fight as u8;
    b.0[at::KILLS_HIGH] = (fight >> 8) as u8 | ((shot >> 8) as u8) << 4;
    b.0[at::SHOT_KILLS_LOW] = shot as u8;
    if save.stats.aim_time >> AIM_BITS != 0 {
        return Err(format!("stats.aim_time: {}, the block holds {AIM_BITS} bits", save.stats.aim_time));
    }
    let lowest = -(1 << (DIFFICULTY_BITS - 1));
    if !(lowest..-lowest).contains(&save.difficulty) {
        return Err(format!("difficulty: {}, the block holds {lowest}..{}", save.difficulty, -lowest - 1));
    }
    b.u32(at::AIM_AND_DIFFICULTY, save.stats.aim_time | (save.difficulty as u32) << (32 - DIFFICULTY_BITS));
    let s = &save.stats;
    let attacks = [
        s.shots,
        s.close_shots,
        s.middle_shots,
        s.far_shots,
        s.dark_shots,
        s.middle_hits,
        s.far_hits,
        s.dark_hits,
        s.blows,
        s.blow_hits,
        s.strong_attacks,
    ];
    for (i, &n) in attacks.iter().enumerate() {
        b.u16(at::ATTACKS + i * 2, n);
    }
    b.0[at::ENDING_REACHED] = s.ending_reached as u8;
    b.0[at::CONTINUES] = s.continues;
    Ok(b.0)
}

/// The game's part of a Version 1 save file as Version 1 writes it for `v` (its bytes 20 to 672): the list entry, then
/// the block and its footer.
pub fn game_part(v: &V1Save) -> Result<Vec<u8>, String> {
    let mut container = [0u8; CONTAINER_BYTES];
    container[..BLOCK_BYTES].copy_from_slice(&block(&v.save)?);
    seal(&mut container);
    let mut out = entry_of(v.number, &container).to_vec();
    out.extend_from_slice(&container);
    Ok(out)
}

/// A whole Version 1 save file for `v`, as Version 1 writes a save made in its app (on no card place: 255 twice).
pub fn file_bytes(v: &V1Save) -> Result<Vec<u8>, String> {
    let mut out = MARK.to_vec();
    out.extend_from_slice(&FORMAT.to_le_bytes());
    out.extend_from_slice(&[NO_CARD_PLACE, NO_CARD_PLACE]);
    out.extend_from_slice(&v.saved_at.to_le_bytes());
    out.extend_from_slice(&game_part(v)?);
    Ok(out)
}

/// Every Version 1 save file (`*.shsave`) in `dir`, read into our record, our record to its own bytes and back, and
/// written back as Version 1's: each must give the same values both ways, and the same bytes as the game's part of the
/// file. The count of saves checked; the first that fails, by name.
pub fn check_folder(dir: &Path) -> Result<usize, String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.ends_with(".shsave") && !n.starts_with('.'))
        .collect();
    names.sort();
    for name in &names {
        let file = std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        let v = read(&file).map_err(|e| format!("{name}: {e}"))?;
        let bytes = v.save.to_bytes().map_err(|e| format!("{name}: our record to its bytes: {e}"))?;
        let back = Save::from_bytes(&bytes).map_err(|e| format!("{name}: our record from its bytes: {e}"))?;
        if back != v.save {
            return Err(format!("{name}: our record changed going to its bytes and back"));
        }
        if game_part(&v).map_err(|e| format!("{name}: {e}"))? != file[ENTRY_AT..] {
            return Err(format!("{name}: written back as Version 1's, the bytes differ"));
        }
    }
    Ok(names.len())
}

/// The list entry Version 1 keeps for a save: its number, then the save's play time, saves made, place and the byte of
/// the Next Fear bit, laps and special items, as the save holds them.
fn entry_of(number: i32, block: &[u8]) -> [u8; ENTRY_BYTES] {
    let mut e = [0u8; ENTRY_BYTES];
    e[0..4].copy_from_slice(&number.to_le_bytes());
    e[4..8].copy_from_slice(&block[at::PLAY_TIME..at::PLAY_TIME + 4]);
    e[8..10].copy_from_slice(&block[at::SAVES_MADE..at::SAVES_MADE + 2]);
    e[10] = block[at::LOCATION];
    e[11] = block[at::SPECIAL];
    e
}

/// The XOR of every byte.
fn xor(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |x, b| x ^ b)
}

/// The game's own check of a container: the footer's two checksum bytes are the XOR of the whole (the footer
/// included), and its mark.
pub(crate) fn footer_ok(c: &[u8]) -> bool {
    let n = c.len();
    n >= 4 && c[n - 4] == xor(c) && u16::from_le_bytes([c[n - 2], c[n - 1]]) == FOOTER_MARK
}

/// Writes a container's footer as the game does: the checksum bytes 0, the mark, then the XOR of the whole in both.
pub(crate) fn seal(c: &mut [u8]) {
    let n = c.len();
    c[n - 4] = 0;
    c[n - 3] = 0;
    c[n - 2..].copy_from_slice(&FOOTER_MARK.to_le_bytes());
    let x = xor(c);
    c[n - 4] = x;
    c[n - 3] = x;
}

/// `value` as a `T`, or refused by name when it does not fit.
fn fits<T: TryFrom<i32>>(name: &str, value: i32) -> Result<T, String> {
    T::try_from(value).map_err(|_| format!("{name}: {value} does not fit its place in the block"))
}

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u8(&self, at: usize) -> u8 {
        self.0[at]
    }
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.0[at], self.0[at + 1]])
    }
    fn u32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }
}

struct Out([u8; BLOCK_BYTES]);

impl Out {
    fn u16(&mut self, at: usize, v: u16) {
        self.0[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, at: usize, v: u32) {
        self.0[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block with a value in every place (each a different one), as a Version 1 file with its entry and footer.
    fn file() -> Vec<u8> {
        let mut c = [0u8; CONTAINER_BYTES];
        for (i, b) in c.iter_mut().enumerate().take(BLOCK_BYTES) {
            *b = (i * 7 + 3) as u8;
        }
        // The padding the game leaves 0, and a difficulty and aim time the game can make (hard, 1234).
        c[161..164].fill(0);
        c[574] = 0;
        c[at::AIM_AND_DIFFICULTY..at::AIM_AND_DIFFICULTY + 4].copy_from_slice(&(1234u32 | 1 << 28).to_le_bytes());
        seal(&mut c);
        let mut f = MARK.to_vec();
        f.extend_from_slice(&FORMAT.to_le_bytes());
        f.extend_from_slice(&[0, 3]);
        f.extend_from_slice(&1_761_000_000i64.to_le_bytes());
        f.extend_from_slice(&entry_of(42, &c));
        f.extend_from_slice(&c);
        f
    }

    /// Every value read by name from its place, and written back to the same bytes.
    #[test]
    fn a_file_reads_by_name_and_writes_back_the_same() {
        let f = file();
        let v = read(&f).unwrap();
        let s = &v.save;
        assert_eq!((v.number, v.saved_at), (42, 1_761_000_000));
        let mut own = f.clone();
        own[10..12].fill(NO_CARD_PLACE);
        assert_eq!(file_bytes(&v).unwrap(), own, "the whole file again, on no card place");
        assert_eq!(s.items.len(), 40);
        assert_eq!(s.items[1], ItemSlot { item: 31, count: 38, command: 45, sort_key: 52 });
        assert_eq!((s.map, s.room, s.location), ((164 * 7 + 3) as u8 as i8 as i32, (165 * 7 + 3) as u8 as i8 as i32, (168 * 7 + 3) as u8 as i8));
        assert_eq!(s.enemy_states.len(), 45);
        assert_eq!(s.story_flags.len(), 52 * 32);
        let word = u32::from_le_bytes(f[BLOCK_AT + 360..BLOCK_AT + 364].try_into().unwrap());
        assert_eq!(s.story_flags[5], word >> 5 & 1 != 0);
        assert_eq!((s.difficulty, s.stats.aim_time), (1, 1234));
        let special = f[BLOCK_AT + at::SPECIAL];
        assert_eq!((s.next_fear, s.play_time_laps, s.special_items), (special & 1 != 0, special >> 1 & 3, special >> 3));
        let high = f[BLOCK_AT + at::KILLS_HIGH] as u16;
        assert_eq!(s.stats.fight_kills, f[BLOCK_AT + at::FIGHT_KILLS_LOW] as u16 | (high & 15) << 8);
        assert_eq!(s.stats.shot_kills, f[BLOCK_AT + at::SHOT_KILLS_LOW] as u16 | (high >> 4) << 8);
        assert_eq!(s.stats.strong_attacks, u16::from_le_bytes([f[BLOCK_AT + 632], f[BLOCK_AT + 633]]));
        assert_eq!(game_part(&v).unwrap(), f[ENTRY_AT..]);
        assert_eq!(Save::from_bytes(&s.to_bytes().unwrap()).unwrap(), *s);
    }

    /// A damaged save, another format, a wrong length or an entry that disagrees with its save is refused.
    #[test]
    fn what_is_refused() {
        let f = file();
        let mut damaged = f.clone();
        damaged[BLOCK_AT + 5] ^= 1;
        assert!(read(&damaged).unwrap_err().contains("footer"));
        let mut format = f.clone();
        format[8] = 2;
        assert!(read(&format).unwrap_err().contains("format 2"));
        assert!(read(&f[..100]).is_err());
        let mut entry = f.clone();
        entry[ENTRY_AT + 10] ^= 1;
        assert!(read(&entry).unwrap_err().contains("entry"));
    }

    /// Version 1's settings file: the options read by name from their places (the extras unlocked at 0x27, the
    /// brightness at 0x22); a damaged one, another format or length refused.
    #[test]
    fn the_settings_file() {
        let mut f = SETTINGS_MARK.to_vec();
        f.extend_from_slice(&FORMAT.to_le_bytes());
        f.extend_from_slice(&[0; 6]);
        let mut c = [0u8; SETTINGS_FILE_BYTES - OPTIONS_AT];
        c[0x22] = 3;
        c[0x27] = 0b0100;
        seal(&mut c);
        f.extend_from_slice(&c);
        let o = read_options(&f).unwrap();
        assert_eq!((o.extras_unlocked, o.brightness), (0b0100, 3));
        let mut damaged = f.clone();
        damaged[OPTIONS_AT + 0x27] = 0b0101;
        assert!(read_options(&damaged).unwrap_err().contains("footer"));
        let mut format = f.clone();
        format[8] = 2;
        assert!(read_options(&format).unwrap_err().contains("format 2"));
        assert!(read_options(&f[..100]).is_err());
    }

    /// A value the block cannot hold is refused by name, never cut to fit.
    #[test]
    fn what_the_block_cannot_hold() {
        let s = read(&file()).unwrap().save;
        let refused = |change: fn(&mut Save), name: &str| {
            let mut t = s.clone();
            change(&mut t);
            let e = block(&t).unwrap_err();
            assert!(e.contains(name), "{e}");
        };
        refused(|t| t.items.push(ItemSlot::default()), "items");
        refused(|t| t.enemy_states.pop().map(drop).unwrap(), "enemy_states");
        refused(|t| t.story_flags.extend([false, true]), "story flag 1665");
        refused(|t| t.map = 200, "map");
        refused(|t| t.stats.fight_kills = 4096, "fight_kills");
        refused(|t| t.difficulty = 8, "difficulty");
        refused(|t| t.play_time_laps = 4, "play_time_laps");
        let mut longer = s.clone();
        longer.story_flags.extend([false; 40]);
        assert_eq!(block(&longer).unwrap(), block(&s).unwrap(), "flags past the block, none set: the same block");
    }

    /// The owner's Version 1 saves (read only, from copies): `V1_SAVES` lists their folders. Each reads into our record
    /// and writes back the same, both ways.
    #[test]
    #[ignore = "reads copies of the owner's Version 1 saves: V1_SAVES=<folder>[:<folder>...]"]
    fn the_owners_saves() {
        let dirs = std::env::var_os("V1_SAVES").expect("V1_SAVES names the folders");
        let mut total = 0;
        for dir in std::env::split_paths(&dirs) {
            let n = check_folder(&dir).unwrap();
            eprintln!("{}: {n} saves read and written back the same", dir.display());
            total += n;
        }
        eprintln!("{total} saves in all");
        assert!(total > 0);
        for dir in std::env::split_paths(&dirs) {
            if let Ok(file) = std::fs::read(dir.join(SETTINGS_FILE)) {
                let o = read_options(&file).unwrap();
                eprintln!("{}: the options read, extras unlocked {:#06b}", dir.display(), o.extras_unlocked);
            }
        }
    }
}
