// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's saves as the console's memory card keeps them, read from the files players have of their cards: whole
//! card images and single saves taken off a card. Read only; the player's import (the app's `saves_import`) brings them
//! into the Remaster's saves.
//!
//! The files (facts of other programs' formats, read only here), chosen as the ones the common emulators and card tools
//! make and read. The contents decide which, never the name's ending:
//! - A whole card image, bare: 128 KiB starting `MC` (`.mcd`, `.mcr`, `.mc`, `.srm`, `.ps`, `.psm`, `.ddf`, `.vm1`, `.bin`:
//!   DuckStation, ePSXe, RetroArch, OpenEmu, Mednafen, pcsx, the PS3's own cards).
//! - The same behind a header of a known length: DexDrive's `.gme` (3904 bytes, `123-456-STD`), Connectix Virtual
//!   Game Station's `.vgs` and `.mem` (64, `VgsM`), the PSP's and PS Vita's `.vmp` (128, a 0 then `PMV`).
//! - One save taken off a card (one card file and its blocks): `.mcs` and `.ps1` (the file's 128-byte directory frame
//!   first, byte 0 0x51: DuckStation's, MemcardRex's and PSXGameEdit's export), `.psx`, `.mcb`, `.mcx`, `.pda` (Action
//!   Replay, GameShark, Xploder, Smart Link: a 54-byte header, the name in its first 20 bytes), the PS3's `.psv` (a
//!   132-byte header starting a 0 then `VSP`, byte 60 1 for this console's saves, the name at 100), and the bare file (the
//!   blocks alone, named by the file's own name).
//!
//! The card: 16 blocks of 8 KiB, each 64 frames of 128 bytes. Block 0 is the directory: frame 0 starts `MC`; frame n
//! (1-15) is block n's: its first word the block's state (0x51 the first block of a file), the next the file's size, the
//! file's name at 10 (20 characters, a 0 ends it).
//!
//! The game's card files (the game's own layout): named `BASLUS-00707SILENT` and two digits (this disc's release), one
//! block each: the title frames (0x200 bytes), the file's list of saves at 0x200 (a word, 11 entries of 12 bytes, a
//! footer ending its 256 bytes), the game's options at 0x300 (128 bytes with a footer), then 11 slots of 640 bytes from
//! 0x380, each a save as the game keeps it, its list entry at 0x204 + slot * 12. A slot holds a save when its entry's
//! first word (the count of every save made) is above 0; a file whose list fails the game's own check is damaged for the
//! game (none of its saves shown). Each save and the options are read by `v1_saves` (a Version 1 save file holds the
//! same entry and save). The fixed numbers here are these formats' and the game's.

use game::play::Save;

use crate::v1_saves::{self, V1Save};

/// A card image, a frame, a block, the blocks on a card, the most a single save can have.
const CARD_BYTES: usize = 128 * 1024;
const FRAME: usize = 128;
const BLOCK: usize = 8192;
const BLOCKS: usize = 16;
const MOST_BLOCKS: usize = BLOCKS - 1;
/// A directory frame: the state of a file's first block, a free block's, the place of the file's size, of its name and
/// the name's length.
const FIRST_BLOCK: u32 = 0x51;
const FREE_BLOCK: u32 = 0xA0;
const SIZE_AT: usize = 4;
const NEXT_AT: usize = 8;
const NAME_AT: usize = 10;
const NAME_BYTES: usize = 20;

/// The headers before a card image: what the file is, the header's length (DexDrive's, the Virtual Game Station's, the
/// PSP's and PS Vita's).
const CARD_HEADERS: [(&str, usize); 3] =
    [("a DexDrive card image", 3904), ("a Virtual Game Station card image", 64), ("a PSP or PS Vita card image", 128)];
/// A single save's headers: the directory frame's (`.mcs`), Action Replay's, the PS3's (`.psv`: its mark, the place of its
/// console type and this console's, the place of the name).
const MCS_HEADER: usize = FRAME;
const AR_HEADER: usize = 54;
const PSV_HEADER: usize = 132;
const PSV_MARK: &[u8] = b"\0VSP";
const PSV_TYPE_AT: usize = 60;
const PSV_THIS_CONSOLE: u8 = 1;
const PSV_NAME_AT: usize = 100;
/// A file's blocks start with the title frame's mark.
const TITLE_MARK: &[u8] = b"SC";
/// What a single save of the blocks alone is, in words (its card file named by the file's own name).
const BARE: &str = "a bare single save";

/// The game's card files: their names' start (this release's code, then the game's word after it), the most there are;
/// the list, the first entry, the options and the slots in one.
const GAME_FILE: &str = "BASLUS-00707SILENT";
const RELEASE_BYTES: usize = 12;
const GAME_FILES: usize = 15;
const LIST_AT: usize = 0x200;
const LIST_BYTES: usize = 0x100;
const ENTRIES_AT: usize = 0x204;
const OPTIONS_AT: usize = 0x300;
const SLOTS_AT: usize = 0x380;
const SLOTS: usize = 11;

/// One save read off a card: its number (the count of every save made when it was made: the newest the highest), the
/// game's save, and where it was (the card file's name and the slot).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardSave {
    pub number: i32,
    pub save: Save,
    pub at: String,
}

/// What one file held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardRead {
    /// What the file is, in words ("a card image", "a single save (.mcs)", ...).
    pub kind: &'static str,
    pub saves: Vec<CardSave>,
    /// The extras unlocked in the game's options kept beside the saves, every game file's bits added; none read: none.
    pub extras_unlocked: Option<u8>,
    /// What is not taken, each with its reason.
    pub refused: Vec<String>,
    /// Nothing in the file is the game's: another game's card or save, or a card with no file on it (one found in a
    /// folder is left without a word, as a folder's other files are; one given is named).
    pub none_of_the_game: bool,
}

/// Whether a file of `len` bytes may be a card image or a single save (only those are read from a folder).
pub fn could_be(len: u64) -> bool {
    let Ok(len) = usize::try_from(len) else { return false };
    len == CARD_BYTES
        || CARD_HEADERS.iter().any(|&(_, header)| len == header + CARD_BYTES)
        || [0, MCS_HEADER, AR_HEADER, PSV_HEADER].into_iter().any(|header| blocks_after(len, header))
}

/// `len` bytes are a header of `header` bytes and one block or more, as many as a card holds at most.
fn blocks_after(len: usize, header: usize) -> bool {
    len > header && (len - header) % BLOCK == 0 && (len - header) / BLOCK <= MOST_BLOCKS
}

/// The game's saves in `file` (`name`: the file's own name, which names a bare single save): none when the file is
/// none of these formats.
pub fn read(name: &str, file: &[u8]) -> Option<CardRead> {
    if let Some((kind, card)) = card_image(file) {
        return Some(read_card(kind, card));
    }
    let (kind, file_name, blocks) = single_save(name, file)?;
    let mut out = CardRead { kind, ..Default::default() };
    if !take_file(&file_name, blocks, &mut out) {
        out.none_of_the_game = true;
        out.refused.push(if kind == BARE {
            // (A bare save's card name is its file's name: the name is all that tells.)
            format!("{file_name}: not named as the game's save ({GAME_FILE} and two digits): another game's save, or one renamed")
        } else {
            format!("{file_name}: a save of another game")
        });
    }
    Some(out)
}

/// The card in a card image file, bare or behind a header, and what the file is.
fn card_image(file: &[u8]) -> Option<(&'static str, &[u8])> {
    let (kind, card) = if file.len() == CARD_BYTES {
        ("a card image", file)
    } else {
        let &(kind, header) = CARD_HEADERS.iter().find(|&&(_, header)| file.len() == header + CARD_BYTES)?;
        (kind, &file[header..])
    };
    card.starts_with(b"MC").then_some((kind, card))
}

/// A single save: what it is, its card file's name and its blocks.
fn single_save<'a>(name: &str, file: &'a [u8]) -> Option<(&'static str, String, &'a [u8])> {
    let len = file.len();
    if blocks_after(len, MCS_HEADER) && word(file, 0) == FIRST_BLOCK {
        return Some(("a single save (.mcs)", name_in(&file[NAME_AT..NAME_AT + NAME_BYTES]), &file[MCS_HEADER..]));
    }
    if blocks_after(len, PSV_HEADER) && file.starts_with(PSV_MARK) && file[PSV_TYPE_AT] == PSV_THIS_CONSOLE {
        return Some(("a PS3 single save (.psv)", name_in(&file[PSV_NAME_AT..PSV_NAME_AT + NAME_BYTES]), &file[PSV_HEADER..]));
    }
    if blocks_after(len, AR_HEADER) && file[AR_HEADER..].starts_with(TITLE_MARK) {
        return Some(("an Action Replay single save", name_in(&file[..NAME_BYTES]), &file[AR_HEADER..]));
    }
    if blocks_after(len, 0) && file[..2].eq_ignore_ascii_case(TITLE_MARK) {
        return Some((BARE, name.chars().take(NAME_BYTES).collect(), file));
    }
    None
}

/// Every game file on a card read; another game's files left. A card with none of the game's is named.
fn read_card(kind: &'static str, card: &[u8]) -> CardRead {
    let mut out = CardRead { kind, ..Default::default() };
    let mut any = false;
    for block in 1..BLOCKS {
        let frame = &card[block * FRAME..(block + 1) * FRAME];
        if word(frame, 0) != FIRST_BLOCK {
            continue;
        }
        let name = name_in(&frame[NAME_AT..NAME_AT + NAME_BYTES]);
        let size = word(frame, SIZE_AT) as usize;
        let blocks = &card[block * BLOCK..(block * BLOCK + size).min(CARD_BYTES)];
        any |= take_file(&name, blocks, &mut out);
    }
    if !any {
        out.none_of_the_game = true;
        out.refused.push("no Silent Hill save on it".into());
    }
    out
}

/// A card file, its name and its blocks: the game's read into `out` (true), another release's named (true),
/// another game's left (false).
fn take_file(name: &str, blocks: &[u8], out: &mut CardRead) -> bool {
    if !name.starts_with(GAME_FILE) {
        let game_word = &GAME_FILE[RELEASE_BYTES..];
        if name.get(RELEASE_BYTES..).is_some_and(|rest| rest.starts_with(game_word)) {
            out.refused.push(format!(
                "{name}: named as the game's save of another release (this app plays {}): not read",
                &GAME_FILE[..RELEASE_BYTES]
            ));
            return true;
        }
        return false;
    }
    if blocks.len() != BLOCK {
        out.refused.push(format!("{name}: {} bytes, the game's card files are {BLOCK}", blocks.len()));
        return true;
    }
    game_file(name, blocks, out);
    true
}

/// One of the game's card files: its list checked as the game does, each slot holding a save read, the options' extras
/// unlocked.
fn game_file(name: &str, block: &[u8], out: &mut CardRead) {
    if !v1_saves::footer_ok(&block[LIST_AT..LIST_AT + LIST_BYTES]) {
        out.refused.push(format!("{name}: its list of saves fails the game's own check (the game shows none of them)"));
        return;
    }
    for slot in 0..SLOTS {
        let entry = &block[ENTRIES_AT + slot * v1_saves::ENTRY_BYTES..][..v1_saves::ENTRY_BYTES];
        if word(entry, 0) as i32 <= 0 {
            continue;
        }
        let container = &block[SLOTS_AT + slot * v1_saves::CONTAINER_BYTES..][..v1_saves::CONTAINER_BYTES];
        let at = format!("{name}, slot {}", slot + 1);
        match v1_saves::read_kept(entry, container) {
            Ok((number, save)) => out.saves.push(CardSave { number, save, at }),
            Err(e) => out.refused.push(format!("{at}: {e}")),
        }
    }
    match v1_saves::read_kept_options(&block[OPTIONS_AT..OPTIONS_AT + v1_saves::OPTIONS_KEPT_BYTES]) {
        Ok(o) => *out.extras_unlocked.get_or_insert(0) |= o.extras_unlocked,
        Err(e) => out.refused.push(format!("{name}: the game's options: {e}")),
    }
}

/// A name of up to 20 characters, a 0 ending it.
fn name_in(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// One of the game's card files holding `saves` (11 at most, in slots from the first) and options with
/// `extras_unlocked`, as the game leaves it (the title frames' mark, the list and the options sealed, the rest 0): for checks.
pub fn game_file_bytes(saves: &[V1Save], extras_unlocked: u8) -> Result<Vec<u8>, String> {
    if saves.len() > SLOTS {
        return Err(format!("{} saves, a card file holds {SLOTS}", saves.len()));
    }
    let mut b = vec![0u8; BLOCK];
    b[..2].copy_from_slice(TITLE_MARK);
    for (slot, v) in saves.iter().enumerate() {
        let part = v1_saves::game_part(v)?;
        let (entry, container) = part.split_at(v1_saves::ENTRY_BYTES);
        b[ENTRIES_AT + slot * v1_saves::ENTRY_BYTES..][..v1_saves::ENTRY_BYTES].copy_from_slice(entry);
        b[SLOTS_AT + slot * v1_saves::CONTAINER_BYTES..][..v1_saves::CONTAINER_BYTES].copy_from_slice(container);
    }
    v1_saves::seal(&mut b[LIST_AT..LIST_AT + LIST_BYTES]);
    let options = &mut b[OPTIONS_AT..OPTIONS_AT + v1_saves::OPTIONS_KEPT_BYTES];
    options[crate::demos::options_at::EXTRAS_UNLOCKED] = extras_unlocked;
    v1_saves::seal(options);
    Ok(b)
}

/// A bare card image holding these files (a name and its blocks each; 15 blocks in all at most) from block 1, the
/// other blocks free: for checks.
pub fn card_image_bytes(files: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut card = vec![0u8; CARD_BYTES];
    card[..2].copy_from_slice(b"MC");
    let mut block = 1;
    for (name, blocks) in files {
        let count = blocks.len().div_ceil(BLOCK);
        if count == 0 || block + count > BLOCKS || name.len() > NAME_BYTES {
            return Err(format!("{name}: {} bytes do not fit the card", blocks.len()));
        }
        for n in 0..count {
            let frame = &mut card[(block + n) * FRAME..(block + n + 1) * FRAME];
            let state: u32 = if n == 0 { FIRST_BLOCK } else if n + 1 == count { 0x53 } else { 0x52 };
            frame[..4].copy_from_slice(&state.to_le_bytes());
            let next = if n + 1 == count { 0xFFFF } else { (block + n) as u16 };
            frame[NEXT_AT..NEXT_AT + 2].copy_from_slice(&next.to_le_bytes());
            if n == 0 {
                frame[SIZE_AT..SIZE_AT + 4].copy_from_slice(&(blocks.len() as u32).to_le_bytes());
                frame[NAME_AT..NAME_AT + name.len()].copy_from_slice(name.as_bytes());
            }
        }
        card[block * BLOCK..block * BLOCK + blocks.len()].copy_from_slice(blocks);
        block += count;
    }
    for free in block..BLOCKS {
        let frame = &mut card[free * FRAME..(free + 1) * FRAME];
        frame[..4].copy_from_slice(&FREE_BLOCK.to_le_bytes());
        frame[NEXT_AT..NEXT_AT + 2].copy_from_slice(&0xFFFFu16.to_le_bytes());
    }
    for n in 0..BLOCKS {
        let frame = &mut card[n * FRAME..(n + 1) * FRAME];
        frame[FRAME - 1] = frame[..FRAME - 1].iter().fold(0, |x, b| x ^ b);
    }
    Ok(card)
}

/// The name of the game's card file `index` (0 to 14).
pub fn game_file_name(index: usize) -> String {
    assert!(index < GAME_FILES, "the game names {GAME_FILES} card files");
    format!("{GAME_FILE}{index:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save at place `location` with `flags` story flags set, as a Version 1 save holds it, numbered `number`.
    fn v1(number: i32, location: i8, flags: usize) -> V1Save {
        let mut save = Save {
            map: 3,
            room: 2,
            location,
            items: vec![Default::default(); 40],
            enemy_states: vec![u32::MAX; 45],
            play_time: (number as u32 * 600) << 12,
            story_flags: vec![false; 52 * 32],
            ..Default::default()
        };
        for f in 0..flags {
            save.set_story_flag(f as i32 * 5);
        }
        save.stats.saves_made = number as i16;
        V1Save { number, saved_at: 0, save }
    }

    /// A card as a player's: two of the game's files (three saves and one, extras 0b0100 and 0b1000) beside another
    /// game's two-block file.
    fn card() -> (Vec<u8>, Vec<V1Save>) {
        let saves = vec![v1(1, 1, 2), v1(2, 4, 30), v1(3, 5, 60), v1(7, 20, 300)];
        let first = game_file_bytes(&saves[..3], 0b0100).unwrap();
        let second = game_file_bytes(&saves[3..], 0b1000).unwrap();
        let other = vec![7u8; 2 * BLOCK];
        let image = card_image_bytes(&[(&game_file_name(0), &first), ("BASLUS-00594FF7", &other), (&game_file_name(1), &second)]).unwrap();
        (image, saves)
    }

    fn numbers(r: &CardRead) -> Vec<i32> {
        r.saves.iter().map(|s| s.number).collect()
    }

    /// A bare card image and the same behind each header: every save of the game's files read (by number, the same
    /// record), the extras of both files, another game's file left, nothing refused.
    #[test]
    fn card_images_bare_and_behind_a_header() {
        let (image, saves) = card();
        let mut files = vec![("a card image", image.clone())];
        for (kind, header) in CARD_HEADERS {
            let mut f = vec![0x11u8; header];
            f.extend_from_slice(&image);
            files.push((kind, f));
        }
        for (kind, f) in files {
            assert!(could_be(f.len() as u64), "{kind}");
            let r = read("whatever.name", &f).unwrap_or_else(|| panic!("{kind}: not read"));
            assert_eq!(r.kind, kind);
            assert_eq!(numbers(&r), vec![1, 2, 3, 7], "{kind}");
            for (s, v) in r.saves.iter().zip(&saves) {
                assert!(s.save == v.save, "{kind}: save {} the same record", v.number);
            }
            assert_eq!(r.saves[3].at, "BASLUS-00707SILENT01, slot 1");
            assert_eq!(r.extras_unlocked, Some(0b1100));
            assert!(r.refused.is_empty(), "{kind}: {:?}", r.refused);
        }
    }

    /// One card file taken off a card, in each single save's format: its saves read; the bare file by its own name.
    #[test]
    fn single_saves() {
        let saves = vec![v1(4, 7, 9), v1(5, 8, 10)];
        let blocks = game_file_bytes(&saves, 0b0010).unwrap();
        let name = game_file_name(3);
        let mut mcs = vec![0u8; FRAME];
        mcs[..4].copy_from_slice(&FIRST_BLOCK.to_le_bytes());
        mcs[SIZE_AT..SIZE_AT + 4].copy_from_slice(&(BLOCK as u32).to_le_bytes());
        mcs[NAME_AT..NAME_AT + name.len()].copy_from_slice(name.as_bytes());
        mcs.extend_from_slice(&blocks);
        let mut psv = vec![0u8; PSV_HEADER];
        psv[..4].copy_from_slice(PSV_MARK);
        psv[PSV_TYPE_AT] = PSV_THIS_CONSOLE;
        psv[PSV_NAME_AT..PSV_NAME_AT + name.len()].copy_from_slice(name.as_bytes());
        psv.extend_from_slice(&blocks);
        let mut ar = vec![0u8; AR_HEADER];
        ar[..name.len()].copy_from_slice(name.as_bytes());
        ar[21..30].copy_from_slice(b"FILE 04  ");
        ar.extend_from_slice(&blocks);
        for (kind, file_name, f) in [
            ("a single save (.mcs)", "x.mcs", mcs),
            ("a PS3 single save (.psv)", "x.psv", psv),
            ("an Action Replay single save", "x.psx", ar),
            ("a bare single save", "BASLUS-00707SILENT03", blocks.clone()),
            ("a bare single save", "BASLUS-00707SILENT03.mcb", blocks.clone()),
        ] {
            assert!(could_be(f.len() as u64), "{kind}");
            let r = read(file_name, &f).unwrap_or_else(|| panic!("{kind}: not read"));
            assert_eq!((r.kind, numbers(&r)), (kind, vec![4, 5]));
            assert!(r.saves[1].save == saves[1].save);
            assert_eq!(r.extras_unlocked, Some(0b0010));
            assert!(r.refused.is_empty(), "{kind}: {:?}", r.refused);
        }
        let r = read("my save.bin", &blocks).unwrap();
        assert!(r.saves.is_empty() && r.refused[0].contains("another game"), "{:?}", r.refused);
    }

    /// A bare save is known by its file's name alone: one under another name is said to be another game's save or one
    /// renamed, its name being all that tells (F62); a single save that carries its own name keeps its words.
    #[test]
    fn a_bare_save_under_another_name_is_said_so() {
        let blocks = game_file_bytes(&[v1(4, 7, 9)], 0).unwrap();
        let r = read("silent hill end.mcb", &blocks).unwrap();
        assert!(r.saves.is_empty() && r.refused.len() == 1, "{:?}", r.refused);
        assert!(r.refused[0].contains("renamed") && r.refused[0].contains("BASLUS-00707SILENT"), "{}", r.refused[0]);
        let mut mcs = vec![0u8; FRAME];
        mcs[..4].copy_from_slice(&FIRST_BLOCK.to_le_bytes());
        mcs[NAME_AT..NAME_AT + 9].copy_from_slice(b"BASCUS-94");
        mcs.extend_from_slice(&blocks);
        assert_eq!(read("x.mcs", &mcs).unwrap().refused, vec!["BASCUS-94: a save of another game".to_string()]);
    }

    /// What is not taken is named with its reason: a damaged save (the others taken), a damaged list (the file's saves
    /// none), damaged options, another release's file, a card with none of the game's saves, a card file of more
    /// than one block.
    #[test]
    fn what_is_refused() {
        let (image, _) = card();
        let mut damaged = image.clone();
        damaged[BLOCK + SLOTS_AT + v1_saves::CONTAINER_BYTES + 9] ^= 1;
        let r = read("c.mcd", &damaged).unwrap();
        assert_eq!(numbers(&r), vec![1, 3, 7]);
        assert_eq!(r.refused.len(), 1);
        assert!(r.refused[0].starts_with("BASLUS-00707SILENT00, slot 2: ") && r.refused[0].contains("footer"), "{:?}", r.refused);

        let mut list = image.clone();
        list[BLOCK + ENTRIES_AT + 4] ^= 1;
        let r = read("c.mcd", &list).unwrap();
        assert_eq!(numbers(&r), vec![7]);
        assert!(r.refused[0].contains("list of saves"), "{:?}", r.refused);

        let mut options = image.clone();
        options[BLOCK + OPTIONS_AT + 3] ^= 1;
        let r = read("c.mcd", &options).unwrap();
        assert_eq!((numbers(&r).len(), r.extras_unlocked), (4, Some(0b1000)));
        assert!(r.refused[0].contains("options"), "{:?}", r.refused);

        let blocks = game_file_bytes(&[v1(9, 1, 1)], 0).unwrap();
        let other_release = card_image_bytes(&[("BESLES-01514SILENT00", &blocks)]).unwrap();
        let r = read("c.mcd", &other_release).unwrap();
        assert!(r.saves.is_empty() && r.refused.len() == 1 && r.refused[0].contains("another release"), "{:?}", r.refused);

        let none = card_image_bytes(&[("BASLUS-00594FF7", &[1u8; BLOCK])]).unwrap();
        assert_eq!(read("c.mcd", &none).unwrap().refused, vec!["no Silent Hill save on it".to_string()]);
        let blank = card_image_bytes(&[]).unwrap();
        assert_eq!(read("c.mcd", &blank).unwrap().refused.len(), 1);

        let mut two = blocks.clone();
        two.extend_from_slice(&[0u8; BLOCK]);
        let r = read("c.mcd", &card_image_bytes(&[(&game_file_name(2), &two)]).unwrap()).unwrap();
        assert!(r.refused[0].contains("16384 bytes"), "{:?}", r.refused);
    }

    /// Files that are none of these: not read.
    #[test]
    fn other_files_are_none() {
        assert!(read("notes.txt", b"hello").is_none());
        assert!(read("x.mcd", &vec![0u8; CARD_BYTES]).is_none(), "no MC: not a card");
        assert!(read("x.bin", &vec![0u8; BLOCK]).is_none(), "no title mark: not a bare save");
        assert!(!could_be(672) && !could_be(144) && !could_be(1000) && !could_be(BLOCK as u64 * 16 + 1));
        assert!(could_be(BLOCK as u64) && could_be(CARD_BYTES as u64) && could_be(3904 + CARD_BYTES as u64));
    }

    /// Card images (read only): `CARD_IMAGES` lists them. Each is read, and every save in it is the save its
    /// Version 1 save file in `V1_SAVES` (a folder, when given) holds under the same number.
    #[test]
    #[ignore = "reads card images: CARD_IMAGES=<file>[:<file>...] [V1_SAVES=<folder>]"]
    fn card_images() {
        let files = std::env::var_os("CARD_IMAGES").expect("CARD_IMAGES names the card images");
        let v1: Vec<V1Save> = std::env::var_os("V1_SAVES")
            .map(|dir| {
                let mut all = Vec::new();
                for e in std::fs::read_dir(dir).unwrap() {
                    let path = e.unwrap().path();
                    if path.extension().is_some_and(|x| x == "shsave") {
                        all.push(v1_saves::read(&std::fs::read(path).unwrap()).unwrap());
                    }
                }
                all
            })
            .unwrap_or_default();
        for path in std::env::split_paths(&files) {
            let r = read("", &std::fs::read(&path).unwrap()).expect("a card image");
            let mut same = 0;
            for s in &r.saves {
                if let Some(v) = v1.iter().find(|v| v.number == s.number) {
                    assert!(v.save == s.save, "{}: save {} differs from its Version 1 file", path.display(), s.number);
                    same += 1;
                }
            }
            eprintln!(
                "{}: {}, saves {:?}, {same} the same as their Version 1 files, extras {:?}, refused {:?}",
                path.display(),
                r.kind,
                numbers(&r),
                r.extras_unlocked,
                r.refused
            );
            assert!(r.refused.is_empty() && !r.saves.is_empty());
        }
    }
}
