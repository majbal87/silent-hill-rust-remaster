// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The results screen after an ending (the facts of the translation's screens/results.rs, items/menu.rs:385-420,
//! items/screen.rs and items/overlays.rs, Version 2's copies): the play statistics and the rank they add up to, 0 to
//! 100, shown as stars (a big one per ten, a small one per one), best values in gold; the special items turning around
//! them; then "Is it OK to save?" with the next game's difficulty. It runs on the inventory state's sub-steps 21-25.
//! Taking the statistics makes the save over as a Next Fear game (saves/next_fear.rs), kept only if the player saves it.
//!
//! One bug of the original fixed (listed in docs/notes/differences-from-the-original.md): the special items' count
//! took a fourth bit, the low bit of the hyper blaster's beam colour, so a game after a rank of 80 counted 8 more items.
//!
//! Who decided the numbers: the rank's limits and points, every place and colour: the game's own (its screen 320 x 448).

use engine::Services;
use engine::controller::Buttons;
use engine::draw2d::{Blend, Canvas, Corners, Draw, DrawKind, Point, Rgb, Screen, Shape};
use engine::named::Value;

use crate::fade::{self, at};
use crate::items::{self, inventory};
use crate::records::credits::label;
use crate::saves::next_fear;
use crate::screens::inventory::{ItemShown, part, step};
use crate::{GameState, LoadWait, World, map, saves, sound, states, text};

/// The results' draws.
pub(crate) const TITLE_LINE: DrawKind = DrawKind(50);
pub(crate) const PROMPT_LINE: DrawKind = DrawKind(51);
const TOP_LINE: DrawKind = DrawKind(52);

const FRONT: u16 = 0;
const OVERLAY_ENTRY: u16 = 7;

/// The most a kind of kills holds as drawn; the game's easy.
const EASY: i32 = -1;

/// String colours.
const GOLD: i32 = 0;
const WHITE: i32 = 7;

/// The endings, a bit each.
const GOOD_PLUS: i32 = 1;
const GOOD: i32 = 2;
const BAD_PLUS: i32 = 4;
const BAD: i32 = 8;
const UFO: i32 = 16;

/// The items in all, as the screen writes it.
const ALL_ITEMS: i32 = 204;

/// The options' actions: enter, skip.
const ENTER: usize = 0;
const SKIP: usize = 2;

/// The menu sounds.
const SOUND_MOVE: i32 = 1305;
const SOUND_CONFIRM: i32 = 1307;
const LOUDNESS: i32 = 64;

/// The screen: two fields while it shows; one as it is left. The least frames a step; its fade-in's speed.
const SCREEN: Screen = Screen { width: 320, height: 448 };
const LEFT_SCREEN: Screen = Screen { width: 320, height: 224 };
const LEAST_FRAMES: i32 = 1;
const FADE_SPEED: i32 = 3 * 4096;

/// The six items the screen can show, and where they stand: one above, two pairs at the sides, one below.
const ITEMS: [u8; 6] = [226, 133, 130, 134, 88, 163];
const ITEM_PLACES: [[i32; 3]; 6] =
    [[0, -832, 5120], [-776, -384, 5120], [776, -384, 5120], [-776, 512, 5120], [776, 512, 5120], [0, 960, 5120]];
/// Their tilt on x and z; how far they turn a step.
const ITEM_TILT: i16 = 512;
const ITEM_TURN: i16 = 8;
const FULL_SCALE: i32 = 4096;

/// The save prompt's lines: its box (0-11) and the frame on Yes or No (12-23), from (x, y) to (x, y) from the box's or
/// the frame's corner. In each twelve 0-3 light blue, 4-7 blue, 8-9 near white, 10-11 pale blue.
const PROMPT_LINES: [[i32; 4]; 24] = [
    [0, 0, 0, 64],
    [0, 0, 100, 0],
    [208, 144, 208, 80],
    [208, 144, 108, 144],
    [4, 8, 204, 8],
    [4, 136, 204, 136],
    [4, 8, 4, 136],
    [204, 8, 204, 136],
    [0, 1, 100, 1],
    [208, 143, 108, 143],
    [4, 7, 204, 7],
    [4, 137, 204, 137],
    [0, 0, 0, 20],
    [0, 0, 22, 0],
    [48, 48, 48, 28],
    [48, 48, 26, 48],
    [2, 4, 46, 4],
    [2, 44, 46, 44],
    [2, 4, 2, 44],
    [46, 4, 46, 44],
    [0, 1, 22, 1],
    [48, 47, 26, 47],
    [2, 3, 46, 3],
    [2, 45, 46, 45],
];

/// The results screen from frame to frame: the statistics as taken from the save (it is made over straight after).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub saves: i32,
    pub hours: i32,
    pub walked_km: i32,
    pub walked_m: i32,
    pub run_km: i32,
    pub run_m: i32,
    pub items: i32,
    pub minutes: i32,
    pub seconds: i32,
    pub games_cleared: u8,
    pub endings_cleared: u8,
    pub ending: u8,
    pub end_location: i8,
    pub special_items: i32,
    pub rank: i8,
    pub chainsaw_fuelled: bool,
    pub rock_drill_fuelled: bool,
    pub shot_kills: i32,
    pub fight_kills: i32,
    pub fired: bool,
    /// The shooting style: close, middle, long and unaimed shots, in hundredths of those fired.
    pub shares: [i32; 4],
    pub difficulty: i32,
    pub continues: i32,
    pub colours: Colours,
    /// The difficulty the game was cleared at.
    pub cleared_difficulty: i32,
    /// Which of the six items the screen shows, a bit each; how far they have turned.
    pub items_shown: u8,
    pub turn: i16,
    /// The warm boot that ends the screen goes on to the intro's movie.
    pub to_intro: bool,
}

/// Each line's string colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colours {
    pub ending: i32,
    pub cleared: i32,
    pub saves: i32,
    pub continues: i32,
    pub time: i32,
    pub items: i32,
    pub special: i32,
    pub kills: i32,
    pub style: i32,
}

/// Points for `value` by the first of `limits` it is under (`points` for each), and gold under the first.
fn by_limits(value: i32, limits: [i32; 5], points: [i32; 5]) -> (i32, i32) {
    let colour = if value < limits[0] { GOLD } else { WHITE };
    (limits.iter().position(|&limit| value < limit).map_or(0, |i| points[i]), colour)
}

/// Points for `count`: two each, 10 and gold from five.
fn by_count(count: i32) -> (i32, i32) {
    if count >= 5 { (10, GOLD) } else { (count * 2, WHITE) }
}

/// Takes the statistics from the save and works out the rank: the ending (up to 10), items (one per 15, 10 from 150),
/// saves, continues, play time, games cleared and special items (2 each, up to 10), the shooting style (up to 10; 10
/// with no shot fired) and enemies defeated (up to 30, fewer for the strong weapons' attacks and more for games
/// cleared); 5 less on easy, 0 to 100. Also which items the screen shows.
pub fn evaluate(w: &World) -> Results {
    let save = &w.save;
    let stats = &save.stats;
    let mut r = Results { difficulty: save.difficulty, continues: stats.continues as i32, ..Results::default() };
    r.saves = (stats.saves_made as i32).clamp(0, 999);
    let seconds = (save.play_time >> 12) as i32;
    r.hours = (save.play_time_laps as i32 * 24).wrapping_add(seconds / 3600) as u16 as i32;
    let km_m = |metres: u32| {
        let metres = (metres >> 12) as i32;
        (metres / 1000, metres - metres / 1000 * 1000)
    };
    (r.walked_km, r.walked_m) = km_m(save.walk_distance);
    (r.run_km, r.run_m) = km_m(save.run_distance);
    r.items = stats.items_picked_up as u16 as i32;
    r.minutes = seconds / 60 % 60;
    r.seconds = seconds - seconds / 60 * 60;
    // The results' own open (the screen's items set up) counts the games cleared as at least 1.
    r.games_cleared = stats.games_cleared.max(1);
    r.endings_cleared = stats.endings_cleared;
    r.ending = stats.ending_reached as u8;
    r.chainsaw_fuelled = save.story_flag(next_fear::CHAINSAW_FUEL);
    r.rock_drill_fuelled = save.story_flag(next_fear::ROCK_DRILL_FUEL);
    r.shot_kills = stats.shot_kills as i32;
    r.fight_kills = stats.fight_kills as i32;
    let shots = stats.shots as i32;
    r.fired = shots != 0;
    if r.fired {
        let share = |n: i32| n * 100 / shots;
        let (close, middle, long) = (share(stats.close_shots as i32), share(stats.middle_shots as i32 + stats.dark_shots as i32), share(stats.far_shots as i32));
        r.shares = [close, middle, long, 100 - close - middle - long];
    }
    let minutes = (r.minutes + r.hours * 60) as i16 as i32;
    r.special_items = save.special_items as i32 & 7;
    r.end_location = save.location;

    let extras = w.options.extras_unlocked;
    r.items_shown = if next_fear::both_kinds_reached(extras) { 0xF } else { 7 };
    if extras & next_fear::BEST_ENDING != 0 {
        r.items_shown |= 0x10;
    }
    if inventory::hyper_blaster_unlocked(save, false) == -1 || r.ending as i32 & UFO != 0 {
        r.items_shown |= 0x20;
    }

    let mut rank = 0;
    let c = &mut r.colours;
    c.ending = WHITE;
    match r.ending as i32 {
        GOOD_PLUS => {
            c.ending = GOLD;
            rank += 10;
        }
        GOOD => rank += 5,
        BAD_PLUS => rank += 3,
        BAD => rank += 1,
        _ => {}
    }
    let per_15 = r.items / 15;
    c.items = if per_15 >= 10 { GOLD } else { WHITE };
    rank += per_15.min(10);
    let (points, colour) = by_limits(r.saves, [3, 6, 11, 21, 31], [5, 4, 3, 2, 1]);
    rank += points;
    c.saves = colour;
    let (points, colour) = by_limits(r.continues, [2, 4, 6, 8, 10], [5, 4, 3, 2, 1]);
    rank += points;
    c.continues = colour;
    let (points, colour) = by_limits(minutes, [90, 180, 240, 360, 720], [10, 5, 3, 2, 1]);
    rank += points;
    c.time = colour;
    let (points, colour) = by_count(r.games_cleared as i32);
    rank += points;
    c.cleared = colour;
    let (points, colour) = by_count(r.special_items);
    rank += points;
    c.special = colour;
    if r.fired {
        let [close, middle, long, unaimed] = r.shares;
        let points = ((close + middle * 2 + long * 3 - unaimed * 4) / 10).clamp(0, 10);
        rank += points;
        c.style = if points == 10 { GOLD } else { WHITE };
    } else {
        c.style = GOLD;
        rank += 10;
    }
    let per = (stats.strong_attacks as i32 - 15 - r.games_cleared as i32 * 5).max(0) + 5;
    let mut by_shooting = (if r.fired { r.shot_kills } else { 100 }) / per;
    let mut by_fighting = r.fight_kills / per;
    if by_fighting < by_shooting {
        by_shooting /= 2;
    } else {
        by_fighting /= 2;
    }
    let points = (by_shooting + by_fighting).clamp(0, 30);
    rank += points;
    c.kills = if points == 30 { GOLD } else { WHITE };
    if r.difficulty == EASY {
        rank -= 5;
    }
    r.rank = rank.clamp(0, 100) as i8;
    r
}

// ---- The screen's steps ----

/// The inventory state's sub-steps 21-25, once a step, then the screen drawn.
pub fn update(w: &mut World, s: &mut Services<'_>) {
    match w.states.steps[1] {
        step::RESULTS => set_up(w, s),
        step::RESULTS_SHOWN => {
            if pressed(w, ENTER) || pressed(w, SKIP) {
                set_sub_step(w, step::SAVE_PROMPT);
            }
        }
        step::SAVE_PROMPT => save_prompt(w, s),
        step::TO_SAVE_SCREEN => {
            if fade::faded_out(w) || w.clock.load_wait != LoadWait::None {
                if w.clock.load_wait == LoadWait::None {
                    fade::refresh_screen(w, s.canvas, LEFT_SCREEN);
                    saves::screen::load_picture(w, s);
                }
                if !crate::frame::wait_for_loads(w, s) {
                    return;
                }
                states::set_game_state(w, GameState::SaveScreen);
                return;
            }
        }
        step::TO_TITLE => {
            if fade::faded_out(w) && map::chunks_loaded(w, s) {
                to_title(w, s);
                return;
            }
        }
        _ => {}
    }
    draw(w, s);
}

fn set_sub_step(w: &mut World, sub_step: i32) {
    w.states.steps[1] = sub_step;
    w.states.steps[2] = 0;
}

fn pressed(w: &World, action: usize) -> bool {
    let pressed = w.input.pads.first().map_or(Buttons::NONE, |p| p.pressed);
    pressed.any(w.options.controls[action])
}

/// The screen set up: fading in, the items from the start; the statistics taken and the rank worked out; the save made
/// over as a Next Fear game, one difficulty harder up to hard.
fn set_up(w: &mut World, s: &mut Services<'_>) {
    fade::init_screen(w, s.canvas, SCREEN);
    w.clock.min_frames = LEAST_FRAMES;
    fade::start_fade_in(w);
    w.fade.speed = FADE_SPEED;
    w.inventory.selection = part::RING;
    let mut r = evaluate(w);
    r.cleared_difficulty = w.save.difficulty;
    let next = if w.save.difficulty <= 0 { w.save.difficulty + 1 } else { w.save.difficulty };
    map::new_save(w, 0, next + 1);
    next_fear::prepare(w, &r);
    w.results = r;
    set_sub_step(w, step::RESULTS_SHOWN);
}

/// "Is it OK to save?": left or right moves between yes and no; Enter fades out to the save screen or back to the title.
fn save_prompt(w: &mut World, s: &mut Services<'_>) {
    let pressed_now = w.input.pads.first().map_or(Buttons::NONE, |p| p.pressed);
    if pressed_now.any(Buttons(Buttons::MOVE_LEFT.0 | Buttons::MOVE_RIGHT.0)) {
        w.inventory.selection = (w.inventory.selection == 0) as u32;
        sound::requests::play(w, s, SOUND_MOVE, 0, LOUDNESS);
    }
    if pressed(w, ENTER) {
        fade::start_fade_out(w);
        let kept = w.states.steps[2];
        sound::requests::play(w, s, SOUND_CONFIRM, 0, LOUDNESS);
        set_sub_step(w, if w.inventory.selection == 0 { step::TO_SAVE_SCREEN } else { step::TO_TITLE });
        w.states.steps[2] = kept;
    }
}

/// The game cleared and the results seen: the attract count from 0, a warm boot, on to the intro's movie.
pub fn to_title(w: &mut World, s: &mut Services<'_>) {
    w.title.attract_count = 0;
    w.results.to_intro = true;
    states::warm_boot(w, s);
}

/// The items the item view shows this step (the first six places, those the ending shows), turning; the game's own
/// lights fall on each as in the inventory.
pub fn items_shown(w: &World) -> Vec<ItemShown> {
    (0..ITEMS.len())
        .filter(|&i| w.results.items_shown >> i & 1 != 0)
        .map(|i| ItemShown {
            item: ITEMS[i],
            slot: i as i32,
            equipped: false,
            place: ITEM_PLACES[i],
            angles: [ITEM_TILT, w.results.turn, ITEM_TILT],
            scale: FULL_SCALE,
            squash: 0,
            see_through: items::view::see_through(ITEMS[i]),
        })
        .collect()
}

// ---- Drawing ----

/// A results screen's label `i` at (`x`, `y`), up to `length` glyphs.
fn write(w: &mut World, canvas: &mut Canvas, x: i32, y: i32, i: usize, length: i32) {
    text::set_string_position(w, x, y);
    let data = w.data.clone();
    text::draw_text_up_to(w, canvas, &data.credits.results.labels[i], length);
}

/// More of label `i` where the last string ended.
fn more(w: &mut World, canvas: &mut Canvas, i: usize, length: i32) {
    let data = w.data.clone();
    text::draw_text_up_to(w, canvas, &data.credits.results.labels[i], length);
}

/// How many decimal digits `n` has.
fn digits(mut n: i32) -> i32 {
    let mut count = 1;
    while n >= 10 {
        n /= 10;
        count += 1;
    }
    count
}

/// A count right-aligned (its last digit's place `right`) on line `y`, after its label, in its colour.
fn count_line(w: &mut World, canvas: &mut Canvas, y: i32, name: usize, value: i32, right: i32, colour: i32) {
    write(w, canvas, 24, y, name, 20);
    text::set_string_position(w, right - (digits(value) - 1) * 10, y);
    text::set_string_colour(w, colour);
    text::draw_number(w, canvas, value);
    text::set_string_colour(w, WHITE);
}

/// A distance on line `y`: km, then the metres with leading zeros.
fn distance_line(w: &mut World, canvas: &mut Canvas, y: i32, name: usize, km: i32, m: i32) {
    write(w, canvas, 24, y, name, 20);
    text::set_string_position(w, 229 - (digits(km) - 1) * 10, y);
    text::draw_number(w, canvas, km);
    more(w, canvas, label::POINT, 5);
    if m < 100 {
        text::draw_number(w, canvas, 0);
    }
    if m < 10 {
        text::draw_number(w, canvas, 0);
    }
    text::draw_number(w, canvas, m);
    more(w, canvas, label::KM, 5);
}

/// The screen: the items turned on; while its sub-step is under the save prompt's, the mode, the statistics, the
/// ending, the enemies defeated, the shooting style (if any shot was fired), the rank as stars and the two lines
/// under the title; the black line at the top; from the save prompt on, the prompt.
fn draw(w: &mut World, s: &mut Services<'_>) {
    w.results.turn = w.results.turn.wrapping_add(ITEM_TURN);
    text::set_string_colour(w, WHITE);
    let canvas = &mut *s.canvas;
    if w.states.steps[1] < step::SAVE_PROMPT {
        statistics(w, canvas);
    }
    let top = at(canvas, -160, -224);
    let line = [top, Point { x: top.x + 320, y: top.y }, Point { x: top.x, y: top.y + 2 }, Point { x: top.x + 320, y: top.y + 2 }];
    canvas.add(Draw { layer: FRONT, blend: Blend::Opaque, dither: false, kind: TOP_LINE, shape: Shape::Flat { corners: Corners::Four(line), rgb: Rgb::default() } });
    if w.states.steps[1] >= step::SAVE_PROMPT {
        prompt(w, canvas);
    }
}

fn statistics(w: &mut World, canvas: &mut Canvas) {
    let r = w.results.clone();
    write(w, canvas, 100, -84, label::TITLE, 20);
    write(w, canvas, 24, -56, label::MODE, 20);
    match r.difficulty {
        -1 => write(w, canvas, 252, -56, label::EASY, 20),
        0 => write(w, canvas, 222, -56, label::NORMAL, 20),
        1 => write(w, canvas, 247, -56, label::HARD, 20),
        _ => {}
    }
    count_line(w, canvas, 7, label::SAVES, r.saves, 286, r.colours.saves);
    count_line(w, canvas, 28, label::CONTINUES, r.continues, 286, r.colours.continues);

    write(w, canvas, 24, 49, label::TOTAL_TIME, 20);
    text::set_string_position(w, 220 - digits(r.hours) * 10, 49);
    text::set_string_colour(w, r.colours.time);
    text::draw_number(w, canvas, r.hours);
    write(w, canvas, 220, 49, label::HOURS, 5);
    text::set_string_position(w, 254 - digits(r.minutes) * 10, 49);
    text::draw_number(w, canvas, r.minutes);
    write(w, canvas, 254, 49, label::MINUTES, 5);
    text::set_string_position(w, 288 - digits(r.seconds) * 10, 49);
    text::draw_number(w, canvas, r.seconds);
    write(w, canvas, 288, 49, label::SECONDS, 5);
    text::set_string_colour(w, WHITE);

    distance_line(w, canvas, 70, label::WALKED, r.walked_km, r.walked_m);
    distance_line(w, canvas, 91, label::RUN, r.run_km, r.run_m);

    write(w, canvas, 24, 112, label::ITEMS, 20);
    text::set_string_position(w, 218 - (digits(r.items) - 1) * 10, 112);
    text::set_string_colour(w, r.colours.items);
    text::draw_number(w, canvas, r.items);
    more(w, canvas, label::OF, 5);
    text::draw_number(w, canvas, ALL_ITEMS);
    text::set_string_colour(w, r.colours.special);
    let data = w.data.clone();
    text::draw_text_up_to(w, canvas, &data.credits.results.open, 1);
    if r.special_items != 0 {
        more(w, canvas, label::PLUS, 5);
        text::draw_number(w, canvas, r.special_items);
    }
    text::set_string_position(w, 292, 112);
    text::draw_text_up_to(w, canvas, &data.credits.results.close, 1);
    text::set_string_colour(w, WHITE);

    count_line(w, canvas, -35, label::GAME_CLEAR, r.games_cleared as i32, 286, r.colours.cleared);
    write(w, canvas, 24, -14, label::ENDING, 20);
    text::set_string_colour(w, r.colours.ending);
    let ending = match r.ending as i32 & 0x1F {
        GOOD_PLUS => Some((234, label::GOOD_PLUS)),
        GOOD => Some((244, label::GOOD)),
        BAD_PLUS => Some((249, label::BAD_PLUS)),
        BAD => Some((258, label::BAD)),
        UFO => Some((256, label::UFO)),
        _ => None,
    };
    if let Some((x, name)) = ending {
        write(w, canvas, x, -14, name, 10);
    }

    for (y, name, kills) in [(154, label::SHOT_KILLS, r.shot_kills), (133, label::FIGHT_KILLS, r.fight_kills)] {
        text::set_string_colour(w, WHITE);
        write(w, canvas, 24, y, name, 32);
        text::set_string_position(w, 296 - digits(kills) * 10, y);
        text::set_string_colour(w, r.colours.kills);
        text::draw_number(w, canvas, kills);
    }
    if r.fired {
        text::set_string_colour(w, WHITE);
        write(w, canvas, 24, 175, label::STYLE, 32);
        for k in 0..4 {
            let y = 196 + 21 * k as i32;
            if k > 0 {
                text::set_string_colour(w, WHITE);
            }
            write(w, canvas, 72, y, label::SHARES + k, 32);
            text::set_string_position(w, 262, y);
            text::set_string_colour(w, r.colours.style);
            let text = share_text(r.shares[k]);
            text::draw_text_up_to(w, canvas, &text, 5);
        }
    }

    text::set_string_colour(w, WHITE);
    write(w, canvas, 24, 292, label::YOUR_RANK, 20);
    text::set_string_colour(w, if r.rank >= 100 { GOLD } else { WHITE });
    stars(w, canvas, r.rank as i32);
    text::set_string_colour(w, WHITE);
    for i in 0..2 {
        title_line(canvas, r.difficulty, i);
    }
}

/// A share as "H.TO" (the first of the hundreds' digit, "." a space, then the tens and the ones).
fn share_text(share: i32) -> [u8; 4] {
    [(share / 100 % 10) as u8 + b'0', b'.', (share / 10 - share / 100 * 10) as u8 + b'0', (share % 10) as u8 + b'0']
}

/// The rank as stars: a big star per ten (half-height glyphs), a small one per one.
fn stars(w: &mut World, canvas: &mut Canvas, rank: i32) {
    let (tens, ones) = (rank / 10, rank % 10);
    let data = w.data.clone();
    let star = &data.credits.results.labels[label::STAR];
    if tens != 0 && ones == 0 {
        text::set_string_position(w, 160, 198);
        w.text.half_height = true;
        for _ in 0..tens {
            text::draw_text_up_to(w, canvas, star, 1);
        }
        w.text.half_height = false;
    } else if tens == 0 && ones != 0 {
        text::set_string_position(w, 160, 292);
        w.text.half_height = false;
        for _ in 0..ones {
            text::draw_text_up_to(w, canvas, star, 1);
        }
    } else {
        w.text.half_height = true;
        text::set_string_position(w, 160, 194);
        for _ in 0..tens {
            text::draw_text_up_to(w, canvas, star, 20);
        }
        w.text.half_height = false;
        text::set_string_position(w, 160, 300);
        for _ in 0..ones {
            text::draw_text_up_to(w, canvas, star, 20);
        }
    }
}

/// Line `i` of the two under the title (6 high, 130 wide), shaded from the top to the bottom, in the difficulty's
/// colours: easy orange, normal cyan, hard purple.
fn title_line(canvas: &mut Canvas, difficulty: i32, i: i32) {
    let (bright, dim) = ((-128 - (i << 7)) as u8, (-64 - i * 192) as u8);
    let (top_bright, top_dim) = ((i << 7) as u8, (i * 192) as u8);
    let (bottom, top) = match difficulty {
        -1 => ([bright, dim, 0], [top_bright, top_dim, 0]),
        0 => ([0, bright, dim], [0, top_bright, top_dim]),
        1 => ([bright, 0, dim], [top_bright, 0, top_dim]),
        _ => return,
    };
    let rgb = |c: [u8; 3]| Rgb { r: c[0], g: c[1], b: c[2] };
    let (y0, y1) = (i * 6 - 196, (i + 1) * 6 - 196);
    let corners = [at(canvas, -64, y0), at(canvas, 66, y0), at(canvas, -64, y1), at(canvas, 66, y1)];
    let colours = [rgb(top), rgb(top), rgb(bottom), rgb(bottom)];
    canvas.add(Draw { layer: OVERLAY_ENTRY, blend: Blend::Opaque, dither: true, kind: TITLE_LINE, shape: Shape::Shaded { corners: Corners::Four(corners), rgb: colours } });
}

/// The save prompt: its box and the frame on Yes or No, in two shades of blue, the question and "Yes No" in
/// half-height glyphs, and the next game's difficulty.
fn prompt(w: &mut World, canvas: &mut Canvas) {
    for (i, line) in PROMPT_LINES.iter().enumerate() {
        let i = i as i32;
        let shade = if i % 12 < 8 { (i % 12) >> 2 } else { (i % 12 - 4) / 2 };
        let red_green = (96 - (shade << 6)) as u8;
        let (dx, dy) = if i < 12 { (-104, -72) } else { (w.inventory.selection as i32 * 102 - 76, 6) };
        let [x0, y0, x1, y1] = *line;
        let shape = Shape::Line { from: at(canvas, x0 + dx, y0 + dy), to: at(canvas, x1 + dx, y1 + dy), rgb: Rgb { r: red_green, g: red_green, b: 255 } };
        canvas.add(Draw { layer: OVERLAY_ENTRY, blend: Blend::Opaque, dither: true, kind: PROMPT_LINE, shape });
    }
    let data = w.data.clone();
    let texts = &data.credits.results;
    w.text.half_height = true;
    text::set_string_position(w, 90, 92);
    text::draw_text(w, canvas, &texts.save_question);
    text::set_string_position(w, 94, 122);
    text::draw_text(w, canvas, &texts.yes_no);
    w.text.half_height = false;
    text::set_string_position(w, 82, 200);
    text::draw_text_up_to(w, canvas, &texts.next_game_mode, 15);
    match w.results.cleared_difficulty {
        -1 => write(w, canvas, 123, 240, label::NORMAL, 10),
        0 | 1 => write(w, canvas, 136, 240, label::HARD, 10),
        _ => {}
    }
}

/// The results' value for the named line: `results.rank`, while the screen shows.
pub fn named(w: &World, put: &mut dyn FnMut(&str, Value)) {
    if w.states.steps[1] >= step::RESULTS {
        put("results.rank", Value::Int(w.results.rank as i64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut w = World::default();
        w.options.extras_unlocked = 0;
        w.save.items = vec![Default::default(); 40];
        w
    }

    /// The rank adds up in the game's integers: a good+ ending, 150 items, no saves, no continues, an hour, one clear,
    /// no shots, no fights.
    #[test]
    fn the_rank() {
        let mut w = world();
        w.save.stats.ending_reached = GOOD_PLUS as i8;
        w.save.stats.items_picked_up = 150;
        w.save.stats.games_cleared = 1;
        w.save.play_time = 3600 << 12;
        let r = evaluate(&w);
        assert_eq!(r.hours, 1);
        assert_eq!(r.colours.time, GOLD);
        // The ending 10, items 10, saves 5, continues 5, time 10, one clear 2, style 10 (no shot fired), kills 10 (no
        // shot fired counts 100: 100 / 5 = 20 by shooting, halved as fighting is under it).
        assert_eq!(r.rank, 10 + 10 + 5 + 5 + 10 + 2 + 10 + 10);
        assert_eq!((r.colours.ending, r.colours.items, r.colours.style), (GOLD, GOLD, GOLD));
        assert_eq!(r.items_shown, 7);
    }

    /// Easy takes 5 off and the rank stays 0 to 100; the shares of a shooter; the items shown by what was unlocked.
    #[test]
    fn shares_and_items_shown() {
        let mut w = world();
        w.save.difficulty = EASY;
        w.save.stats.shots = 4;
        w.save.stats.close_shots = 1;
        w.save.stats.middle_shots = 1;
        w.save.stats.dark_shots = 1;
        w.save.stats.far_shots = 1;
        w.options.extras_unlocked = 0b0101;
        let r = evaluate(&w);
        assert_eq!(r.shares, [25, 50, 25, 0]);
        assert_eq!(r.items_shown, 0xF | 0x10);
        assert_eq!(share_text(25), *b"0.25");
    }

    /// A finished game becomes a Next Fear save: the café, the statistics carried, the flags, the beam colours.
    #[test]
    fn next_fear_save() {
        let mut w = world();
        w.options.extras_unlocked = 0b0101;
        let r = Results { games_cleared: 2, endings_cleared: 5, ending: UFO as u8, end_location: 24, rank: 100, chainsaw_fuelled: true, ..Results::default() };
        map::new_save(&mut w, 0, 2);
        next_fear::prepare(&mut w, &r);
        assert!(w.save.next_fear);
        assert_eq!((w.save.map, w.save.location, w.save.difficulty), (1, 24, 1));
        assert_eq!((w.save.stats.games_cleared, w.save.stats.endings_cleared), (2, 5));
        assert_eq!(w.save.stats.ending_reached as u8, ((UFO as u8) << 3) | 64 | 32);
        assert_eq!(w.save.special_items, 16);
        for flag in [61, 62, 57, 58] {
            assert!(w.save.story_flag(flag), "{flag}");
        }
        assert!(!w.save.story_flag(183));
    }
}
