// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The endings' effect (map7_s03): the sparks thrown out over a glowing grid of the screen, the flash's stars and rays, and
//! the sprites the endings' cutscenes spawn (tilted streaks falling, the sparkles they become, their pieces and splashes);
//! and, in the scene before the fight, the glows on a character's bones (a sparkle on each bone but the root).
//!
//! Its rules run in the game's step, once a frame from the place's hook (`update`), the cutscenes starting and stopping it.
//! What the step makes (the grid's squares, the flash's quads, the sprites) is kept as scene items for the hand-over.
//!
//! The grid is the game's 2D heat map (41 x 25 cells of 8 pixels from the screen's centre; with Widescreen as many more
//! columns each side as span the picture, `super::side_cells`), kept as a rule: the sparks,
//! projected, heat the cell they fall in; the heat spreads and cools each frame. It and the flash are drawn additively on
//! the screen, each quad at its fixed place of the game's drawing order whatever its depth, so the 3D nearer than that is
//! seen over it: the grid's first row 250 entries of the game's table past half the sparks' depth (the centre's depth as
//! the game's projection gives it, a quarter of its view depth, 320 farther; at most entry 2036), each row after it 10
//! entries nearer; the flash at entry 300. An entry is 8 256ths of a metre of view depth (Version 1's gfx/mesh.rs `entry`,
//! the world's order shifted by 1). The quads are kept on the screen as the step draws them and laid on the camera's rays
//! at the hand-over, a grid's all at one depth (its first row's): its rows stand at their own places of the order, not in
//! the world, so that two rows that meet on the screen meet there exactly, no line between them.
//!
//! Facts: Version 1's and Version 2's maps/map7_s03.rs ("The ending effect's sparks", "The flash", "The ending effect's
//! sprites").
//!
//! Who decided what: every number and order here is the game's. The console's, removed: the sparks' and sprites' file buffers
//! and their fill, the packets and tables they were drawn through, the textures' pages and palettes (each sprite names its
//! picture), the pool of 80 sprites stays a pool (the game's own number: it decides the random draws).

use engine::Services;
use engine::scene::{self, Blend, Id, Item, Shape as SceneShape, tint_from_bytes};

// The game's division: by zero -1 (1 for a number below 0), the remainder the number itself (a random number between
// equal bounds is one below them, Version 1's map7_s03 `random_between`).
use crate::effects::map_fx::{div, rem, untextured};
use crate::environment::returned_depth;
use crate::maths;
use crate::maths::Vector;
use crate::sound::requests;
use crate::World;
use crate::chars;
use crate::maps::places::map7_s03::beams::Beams;
use crate::maps::places::map6_s02_ufo::Ufo;

mod tables;

pub use tables::{CYBIL_ESCAPE_EVENTS, CYBIL_PART_EVENTS, ESCAPE_EVENTS, GOODBYE_EVENTS, GOOD_ENDING_EVENTS};

const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// The sprites' pool.
pub const SPRITE_POOL: usize = 80;
/// The sparks' count, the grid's size.
const SPARK_COUNT: usize = 200;
const COLUMNS: i32 = 41;
const ROWS: i32 = 25;
const CELL: i32 = 8;
const COLD: u32 = 0;
/// The spark and sparkle sounds; everywhere (`requests::play_at` flags).
const SPARK_SOUND: i32 = 1694;
const SPARKLE_SOUND: i32 = 1692;
const FULL_LOUDNESS: i32 = 255;
/// The sprites' pictures: ELAST's first colour row and ELAST2's.
pub const PICTURES: [&str; 2] = [crate::records::pictures3d::ENDING_SPRITES, crate::records::pictures3d::ENDING_STREAKS];
/// The effects' kinds of ids in the scene.
const ID_SPRITE: u16 = 70;
const ID_BONE_GLOW: u16 = 0x152;
const ID_GRID: u16 = 0x153;
const ID_FLASH: u16 = 0x154;
/// The ids' room for one grid's squares (25 rows of 41) and one flash's quads (32 for the stars, 256 for the rays): a
/// second drawn in the same step takes the next.
const GRID_IDS: u64 = 2048;
const FLASH_IDS: u64 = 512;
/// The most flashes drawn at one place in a step (the scene's own and the frame hook's).
const FLASHES_AT_A_PLACE: u64 = 2;
const FLASH_QUADS: usize = 288;
/// A table entry of the game's drawing order: 8 256ths of a metre of view depth.
const ENTRY: i32 = 8;
/// The grid's first row: 250 entries past half the sparks' depth, at most the table's 2036 (from half a depth of 0x706);
/// each row after it 10 entries nearer. The flash: entry 300.
const GRID_PAST: i32 = 250;
const GRID_DEEPEST_HALF: i32 = 0x706;
const GRID_DEEPEST: i32 = 2036;
const ROW_STEP: i32 = 10;
const FLASH_ENTRY: i32 = 300;
/// The bones a character's glows sit on: all 18 but the root.
const GLOW_BONES: usize = 18;

/// A cutscene step's effect event: its place, the area around it sprites spawn in (`inner` and `outer`: radii or a size,
/// by `shape`), the range of a sprite's offset and its size, its kind (0 a tilted sprite, 1 a sparkle, 2 only the tilt, 99
/// clears every sprite), drift, fading and rate of spawning; whether it runs only on the step's first update.
#[derive(Clone, Copy, Debug)]
pub struct EffectEvent {
    pub place: Vector,
    pub inner: i32,
    pub outer: i32,
    pub offset: [i32; 2],
    pub scale: [i32; 2],
    pub shape: Shape,
    pub kind: i32,
    pub drift: i32,
    pub fade: i32,
    pub rate: i32,
    pub first_only: bool,
}

/// The shape of the area an event spawns in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Ring,
    Rectangle,
    None,
}

/// A sprite's place in its picture.
#[derive(Clone, Copy, Debug)]
pub struct SpriteRect {
    pub picture: usize,
    pub u: i32,
    pub v: i32,
    pub width: i32,
    pub height: i32,
    pub pivot: [i32; 2],
}

/// An animation frame: how many steps it shows (0: the next step moves on), its sprite or, a jump, the frame shown
/// instead; a last frame stays.
#[derive(Clone, Copy, Debug)]
pub struct SpriteFrame {
    pub steps: i32,
    pub sprite: usize,
    pub jump: bool,
    pub last: bool,
}

/// How a sprite updates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Update {
    #[default]
    None,
    Tilted,
    Sparkle,
    MoveAndAnimate,
    MoveSlowing,
}

/// How a sprite is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Draw {
    #[default]
    None,
    Plain,
    Tilted,
}

/// One of the pool's sprites.
#[derive(Clone, Copy, Debug, Default)]
struct Sprite {
    frame: usize,
    frame_left: i32,
    on: bool,
    spawned: bool,
    drift: i32,
    stage: i16,
    timer: i32,
    scale: i32,
    place: Vector,
    velocity: Vector,
    angle: i32,
    brightness: i32,
    fade: i32,
    update: Update,
    draw: Draw,
    /// Its id in the drawing: a number of its own from its spawn (ours, the drawing's: the game never reads it), so a sprite
    /// spawned into a slot another left that step is never drawn as that one.
    drawn_as: u32,
}

/// A quad the grid or the flash draws on the screen: its id, its corners (from the screen's middle), their colours (the
/// game's colour words), the entry of the game's table it is linked at, and the entry whose depth it is laid at (its
/// grid's one: see `screen_item`).
#[derive(Clone, Copy, Debug)]
struct ScreenQuad {
    id: Id,
    corners: [(i32, i32); 4],
    colours: [u32; 4],
    entry: i32,
    laid: i32,
}

/// The quads drawn on the screen in a step (`step`, the step's tick), how many grids they are, and how many flashes at
/// each of the flash's places.
#[derive(Clone, Debug, Default)]
struct ScreenDraws {
    step: Option<u32>,
    quads: Vec<ScreenQuad>,
    grids: u64,
    flashes: [u64; 3],
}

/// A spark: its place (4096ths, from the sparks' centre), velocity, on, heat, life and wait.
#[derive(Clone, Copy, Debug, Default)]
struct Spark {
    place: Vector,
    velocity: Vector,
    on: bool,
    heat: i32,
    life: i32,
    wait: i32,
}

/// The endings' effect from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Ending {
    /// The scenes' own values (the place's script keeps them here, with the effect it drives).
    pub scene: crate::maps::places::map7_s03::endings::Scene,
    /// The effect is on; its first updates held (the sparks do not move); its stage, in the scene's use.
    pub on: bool,
    pub held: bool,
    pub stage: i32,
    /// No new sparks while the scene holds them (its own switch, apart from `frozen`).
    pub sparks_held: bool,
    /// The flash drawn, one more than its place, 0 none.
    pub flash: i32,
    /// The flash's second place drawn once more this frame (the good ending's scene, from its step 33).
    pub flash_again: bool,
    star_turn: i32,
    /// The sparks.
    sparks: Vec<Spark>,
    centre: Vector,
    frozen: bool,
    heat: Vec<u8>,
    /// The grid's columns added each side (Widescreen, drawing alone: `super::side_cells`), set as its heat is cleared.
    side: i32,
    loudness: i32,
    voices: [i32; 6],
    voice_recent: i32,
    voice_fairly_recent: i32,
    /// The sparks' centre's depth as the game's projection gives it (a quarter of its view depth), 320 farther.
    depth: i32,
    /// The grid's and the flash's quads this step.
    screen: ScreenDraws,
    /// The sprites.
    pool: Vec<Sprite>,
    /// The sprites spawned so far, each one's id in the drawing (`Sprite::drawn_as`).
    spawns: u32,
    origin: Vector,
    particles_held: bool,
    /// The step's draws, for the hand-over.
    items: Vec<Item>,
    /// The glows on a character's bones (each a sprite and its bone), their draws and the step they were drawn in.
    glows: Vec<(Sprite, usize)>,
    glow_items: Vec<Item>,
    glows_shown: Option<u32>,
    /// The beams and the UFO ending's values.
    pub beams: Beams,
    pub ufo: Ufo,
}

// ---- Starting and stopping -----------------------------------------------------------------------------------------

/// The effect off, the sparks free to move (the game's switch is part of the place's file, read again with the room) and
/// its sounds' voices free, as the room is entered.
pub fn reset(w: &mut World) {
    let e = &mut w.effects.ending;
    e.on = false;
    e.held = false;
    e.frozen = false;
    e.flash = 0;
    e.voices = [0; 6];
    e.voice_recent = tables::VOICE_RECENT;
    e.voice_fairly_recent = tables::VOICE_FAIRLY_RECENT;
}

/// The sparks started around `at` (4096ths of a metre): their heat and sparks cleared, the sound at full loudness.
pub fn start_sparks(w: &mut World, at: Vector) {
    clear_sparks(w);
    w.effects.ending.centre = at.map(|c| c >> 4);
}

/// The sparks cleared: no heat, none on, the sound at full loudness.
pub fn clear_sparks(w: &mut World) {
    let side = super::side_cells(w);
    let e = &mut w.effects.ending;
    e.side = side;
    e.heat = vec![0; (columns(e) * (ROWS + 2)) as usize];
    e.sparks = vec![Spark::default(); SPARK_COUNT];
    e.loudness = FULL_LOUDNESS;
}

/// The sparks' sound's loudness (0-255).
pub fn set_spark_loudness(w: &mut World, loudness: i32) {
    w.effects.ending.loudness = loudness;
}

/// The sparks move again.
pub fn unfreeze_sparks(w: &mut World) {
    w.effects.ending.frozen = false;
}

/// The sparks hold still, and no more are thrown.
pub fn freeze_sparks(w: &mut World) {
    w.effects.ending.frozen = true;
}

/// The sprites started: the pool of 80 all off, not held, the origin at (64, 0, -64).
pub fn start_particles(w: &mut World) {
    let e = &mut w.effects.ending;
    e.pool = vec![Sprite::default(); SPRITE_POOL];
    e.particles_held = false;
    e.origin = [q12(64.0), 0, q12(-64.0)];
}

/// The sprites held: drawn as they are, not updated.
pub fn hold_particles(w: &mut World) {
    w.effects.ending.particles_held = true;
}

/// The sprites update again.
pub fn release_particles(w: &mut World) {
    w.effects.ending.particles_held = false;
}

// ---- Each frame ----------------------------------------------------------------------------------------------------

/// The effect's frame, while it is on: the sparks' voices and the sparks (unless held), then the sprites; the flash when
/// set.
pub fn update(w: &mut World, s: &mut Services<'_>) {
    w.effects.ending.items.clear();
    if w.effects.ending.on {
        if !w.effects.ending.held {
            count_down_voices(w);
            update_sparks(w);
        }
        update_particles(w, s);
    }
    let flash = w.effects.ending.flash;
    if w.effects.ending.flash_again && w.effects.ending.on {
        draw_flash(w, 1);
    }
    if flash > 0 {
        draw_flash(w, flash - 1);
    }
}

/// HDR's kind of light of an item of the last fight's: its untextured glows (the grid, the flash's rays) are the halo's
/// light, its sprites (ELAST's and ELAST2's pictures: the flames) a fire's (Version 1's light.rs: the final boss's
/// fires, kind 20, which take Fire's Glow).
pub(crate) fn boss_light(item: &Item) -> &'static str {
    if item.picture.0.is_empty() { "boss-halo" } else { "fire" }
}

/// The step's draws handed over.
pub fn hand_over(w: &World, scene: &mut scene::Frame) {
    for item in &w.effects.ending.items {
        scene.hand_item(Item { light: Some(boss_light(item)), ..item.clone() });
    }
    if w.effects.ending.glows_shown == Some(w.clock.ticks) {
        for item in &w.effects.ending.glow_items {
            scene.hand_item(Item { light: Some(boss_light(item)), ..item.clone() });
        }
    }
    let screen = &w.effects.ending.screen;
    if screen.step == Some(w.clock.ticks) {
        for quad in &screen.quads {
            let item = screen_item(w, quad);
            scene.hand_item_in_order(Item { light: Some(boss_light(&item)), ..item });
        }
    }
}

// ---- The glows on a character's bones ------------------------------------------------------------------------------

/// Every glow off; the sprites' origin at (64, 0, -64).
pub fn clear_bone_glows(w: &mut World) {
    let e = &mut w.effects.ending;
    e.glows.clear();
    e.origin = [q12(64.0), 0, q12(-64.0)];
}

/// A glow on each bone but the root: one of the eight sparkles at random, a random size from 0.5 to 2.5, brightness 96.
pub fn start_bone_glows(w: &mut World) {
    for bone in 1..GLOW_BONES {
        let frame = tables::SPARKLE_FRAMES[(w.random.next_15_bits() / 4096) as usize];
        let scale = (w.random.next_15_bits() / 16).wrapping_add(q12(0.5));
        let glow = Sprite { frame, frame_left: 0, on: true, scale, brightness: 0x60, draw: Draw::Plain, ..Sprite::default() };
        w.effects.ending.glows.push((glow, bone));
    }
}

/// The glows drawn on the bones of kind `kind`'s model: each moves to its bone's place and shows its animation's sprite.
pub fn draw_bone_glows(w: &mut World, kind: i32) {
    let origin = w.effects.ending.origin;
    let Some(mut bones) = w.chars.models.kind(kind).map(|m| m.bones.clone()) else { return };
    let dt = w.clock.delta_time;
    let mut glows = std::mem::take(&mut w.effects.ending.glows);
    let mut items = Vec::with_capacity(glows.len());
    for (i, (glow, bone)) in glows.iter_mut().enumerate() {
        if *bone >= bones.list.len() {
            continue;
        }
        let at = bones.world(*bone).translation;
        glow.place = std::array::from_fn(|c| at[c].wrapping_shl(4).wrapping_sub(origin[c]));
        let shown = next_sprite(glow, dt);
        if let Some(item) = sprite_item(w, glow, Id::of(ID_BONE_GLOW, i as u64), shown) {
            items.push(item);
        }
    }
    let e = &mut w.effects.ending;
    e.glows = glows;
    e.glow_items = items;
    e.glows_shown = Some(w.clock.ticks);
}

/// The sparks' voices count down.
fn count_down_voices(w: &mut World) {
    let t = w.clock.delta_time;
    for v in &mut w.effects.ending.voices {
        if *v > 0 {
            *v -= t;
        }
    }
}

/// Whether a spark's sound may play now: the voices still sounding are counted, two for one with more time left than
/// the first threshold (then drawn again, 0.8 to 1.2 s), one for one past the second (0.4 to 0.6 s). Under two counted
/// and a voice free, the last free voice is taken for 2 s.
fn voice_free(w: &mut World) -> bool {
    let mut free = None;
    let mut counted = 0;
    for i in 0..6 {
        let voice = w.effects.ending.voices[i];
        if voice <= 0 {
            free = Some(i);
        } else if w.effects.ending.voice_recent < voice {
            counted += 2;
            w.effects.ending.voice_recent = w.random.next_15_bits() / 21 + q12(0.8);
        } else if w.effects.ending.voice_fairly_recent < voice {
            counted += 1;
            w.effects.ending.voice_fairly_recent = w.random.next_15_bits() / 41 + q12(0.4);
        }
    }
    match free {
        Some(i) if counted < 2 => {
            w.effects.ending.voices[i] = q12(2.0);
            true
        }
        _ => false,
    }
}

/// A burst of 30 sparks at a random point around the sparks' centre (x and z within 4 and 8, 4.5 to 6.5 below it), with
/// the spark sound when a voice is free. Nothing while frozen.
pub fn spark_burst(w: &mut World, s: &mut Services<'_>) {
    if w.effects.ending.frozen {
        return;
    }
    let at = [
        w.random.next_15_bits() - 0x3FFF,
        (w.random.next_15_bits() >> 2) + 0x4801,
        w.random.next_15_bits() * 2 - 0x7FFF,
    ];
    if voice_free(w) {
        let centre = w.effects.ending.centre;
        let heard = std::array::from_fn(|i| at[i].wrapping_add(centre[i].wrapping_mul(16)));
        let loudness = w.effects.ending.loudness;
        requests::play_at(w, s, SPARK_SOUND, heard, loudness, 0);
    }
    spawn_sparks(w, at, 30);
}

/// A random unit vector as (sideways x, up, sideways z) by the game's two angles.
#[cfg_attr(feature = "compare", track_caller)]
fn random_dir(w: &mut World) -> Vector {
    let a = w.random.next_15_bits();
    let (up, flat) = (maths::sin(&w.data, a), maths::cos(&w.data, a));
    let a = w.random.next_15_bits();
    [maths::mul_fixed(maths::sin(&w.data, a), flat), up, maths::mul_fixed(maths::cos(&w.data, a), flat)]
}

/// Up to `count` sparks not on, on, at a random point at the sparks' radius around `at`, hot, flying out from it at 4
/// times that offset plus 0.6 in a random direction, for a second.
fn spawn_sparks(w: &mut World, at: Vector, count: i32) {
    let mut spawned = 0;
    for i in 0..SPARK_COUNT {
        if w.effects.ending.sparks[i].on {
            continue;
        }
        if spawned >= count {
            break;
        }
        spawned += 1;
        let d = random_dir(w);
        // The original's order of components: x, up, z from the first angle pair.
        let place: Vector = std::array::from_fn(|c| at[c].wrapping_add(maths::mul_fixed(d[c], tables::SPARK_RADIUS)));
        let d = random_dir(w);
        let velocity = std::array::from_fn(|c| place[c].wrapping_sub(at[c]).wrapping_mul(4).wrapping_add(maths::mul_fixed(d[c], q12(0.6))));
        let (_, _) = (w.random.next_15_bits(), w.random.next_15_bits());
        w.effects.ending.sparks[i] = Spark { place, velocity, on: true, heat: 0xFFF, life: q12(1.0), wait: 0 };
    }
}

/// The view of a world point (256ths): view-space point.
fn view_of(w: &World, at: Vector) -> Vector {
    let relative = std::array::from_fn(|i| at[i].wrapping_sub(w.view.camera_world.translation[i]));
    w.view.world_to_view.apply(relative)
}

/// The sparks' update on their own, as the goodbye scene runs it.
pub fn update_sparks_alone(w: &mut World) {
    update_sparks(w);
}

/// The sparks each update: their centre's depth (as the game's projection gives it, a quarter of the view depth; 320
/// farther), the sparks moved unless frozen, the heat spread, the grid drawn.
fn update_sparks(w: &mut World) {
    let e = &w.effects.ending;
    if e.sparks.is_empty() {
        return;
    }
    let centre = e.centre;
    let depth = (maths::depth(view_of(w, centre)[2]) >> 2).wrapping_add(0x140);
    w.effects.ending.depth = depth;
    if !w.effects.ending.frozen {
        move_sparks(w);
    }
    spread(w);
    draw_grid(w);
}

/// Each spark on, once its wait is over: heats the cell it is over, moves by its velocity, cools and ends when its life
/// runs out.
fn move_sparks(w: &mut World) {
    let t = w.clock.delta_time;
    let centre = w.effects.ending.centre;
    for i in 0..SPARK_COUNT {
        let spark = w.effects.ending.sparks[i];
        if !spark.on {
            continue;
        }
        if spark.wait < 0 {
            let at = [centre[0].wrapping_add(spark.place[0] >> 4), centre[1].wrapping_add(spark.place[1] >> 4), centre[2].wrapping_add(spark.place[2] >> 4)];
            let view = view_of(w, at);
            let seen = w.view.see_view(view);
            heat_cell(w, seen.x, seen.y, spark.heat);
            let sp = &mut w.effects.ending.sparks[i];
            for c in 0..3 {
                sp.place[c] = sp.place[c].wrapping_add(maths::mul_fixed(sp.velocity[c], t));
            }
            sp.heat = (sp.heat - maths::mul_fixed(t, 0x1000)).max(0);
            sp.life -= t;
            if sp.life < 0 {
                sp.on = false;
            }
        } else {
            w.effects.ending.sparks[i].wait -= t;
        }
    }
}

/// The grid's columns: the game's 41 and those added each side.
fn columns(e: &Ending) -> i32 {
    COLUMNS + 2 * e.side
}

/// The grid's left edge on the screen (from its middle): the game's -164, the added columns before it.
fn left_edge(e: &Ending) -> i32 {
    -164 - e.side * CELL
}

/// Heats the cell under screen point (`x`, `y`) to `heat` / 16 (at most 255), the grid's corner at (-164, -100).
fn heat_cell(w: &mut World, x: i32, y: i32, heat: i32) {
    let e = &mut w.effects.ending;
    let (columns, left) = (columns(e), left_edge(e));
    let cell_of = |v: i32| -> i32 {
        let v = v as i16;
        let half = (CELL / 2) as i16;
        let v = v.wrapping_add(if v > 0 { half } else { -half });
        (v / CELL as i16) as i32
    };
    let (column, row) = (cell_of(x - left), cell_of(y + 100));
    if column > 0 && column < columns && row > 0 && row < ROWS {
        let h = heat >> 4;
        e.heat[((row + 1) * columns + column) as usize] = if h < 0x100 { h as u8 } else { 0xFF };
    }
}

/// The heat spreads and cools, row by row in place: each cell a quarter of the four around it, less 1, at least 0 (the
/// game's order of resets: on the first column the cell above is dropped too, on the last column all but the cell below).
fn spread(w: &mut World) {
    let e = &mut w.effects.ending;
    let c = columns(e) as usize;
    let heat = &mut e.heat;
    for i in 0..ROWS as usize {
        let line = c * (i + 1);
        for j in 0..c {
            let mut sum = heat[line + j - c] as i32;
            if j == 0 {
                sum = 0;
            } else {
                sum += heat[line + j - 1] as i32;
            }
            if j == c - 1 {
                sum = 0;
            } else {
                sum += heat[line + j + 1] as i32;
            }
            sum += heat[line + j + c] as i32;
            let value = (sum >> 2) - 1;
            heat[line + j] = if value <= 0 { 0 } else { value as u8 };
        }
    }
}

/// A 3 x 3 matrix's inverse.
fn inverse(m: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let c = |r1: usize, c1: usize, r2: usize, c2: usize| m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1];
    let det = m[0][0] * c(1, 1, 2, 2) - m[0][1] * c(1, 0, 2, 2) + m[0][2] * c(1, 0, 2, 1);
    let n = 1.0 / det;
    [
        [n * c(1, 1, 2, 2), -n * c(0, 1, 2, 2), n * c(0, 1, 1, 2)],
        [-n * c(1, 0, 2, 2), n * c(0, 0, 2, 2), -n * c(0, 0, 1, 2)],
        [n * c(1, 0, 2, 1), -n * c(0, 0, 2, 1), n * c(0, 0, 1, 1)],
    ]
}

/// Bytes of a colour word (blue high, red low) as a corner's colour.
fn bytes(word: u32) -> [u8; 3] {
    [word as u8, (word >> 8) as u8, (word >> 16) as u8]
}

/// The screen's draws of this step, none yet in a new step.
fn screen_draws(w: &mut World) -> &mut ScreenDraws {
    let ticks = w.clock.ticks;
    let screen = &mut w.effects.ending.screen;
    if screen.step != Some(ticks) {
        screen.step = Some(ticks);
        screen.quads.clear();
        screen.grids = 0;
        screen.flashes = [0; 3];
    }
    screen
}

/// An added shaded quad on the screen at its corners (from the screen's middle), linked at `entry` of the game's table and
/// laid at the depth of its entry `laid`.
fn shaded(screen: &mut ScreenDraws, id: Id, corners: [(i32, i32); 4], colours: [u32; 4], entry: i32, laid: i32) {
    screen.quads.push(ScreenQuad { id, corners, colours, entry, laid });
}

/// Where screen point (`x`, `y`) (from the screen's middle) lies at view depth `depth` (256ths of a metre), in the world:
/// on the camera's ray through it (y in the view is the world's height at the picture's aspect, `maths::PICTURE_ASPECT`).
fn on_screen(w: &World, (x, y): (i32, i32), depth: i32) -> [f32; 3] {
    let camera = &w.view.camera_world;
    let distance = w.view.distance.max(1) as i64;
    let across = (x as i64 * depth as i64 / distance) as i32;
    let down = (y as i64 * depth as i64 * 4096 / maths::PICTURE_ASPECT as i64 / distance) as i32;
    let turned = maths::rotate(&camera.rotation, [across, down, depth]);
    scene::place_from_256ths(std::array::from_fn(|k| camera.translation[k].wrapping_add(turned[k])))
}

/// A quad of the screen as a scene item: on the camera's rays through its corners, at its place of the game's order
/// whatever its depth (everything nearer than that is seen over it), its corners' colours the game's bytes as they are.
/// Its corners are laid at the depth of `ScreenQuad::laid`, the same for a whole grid: they are whole 256ths of a metre
/// there, so two rows laid each at its own depth put the edge they share up to a pixel apart on the screen, a dark line
/// where nothing was drawn or a bright one where both were.
fn screen_item(w: &World, quad: &ScreenQuad) -> Item {
    let corners = quad.corners.map(|c| on_screen(w, c, quad.laid * ENTRY));
    Item { ordered_at: Some(scene::metres_from_256ths(quad.entry * ENTRY)), ..untextured(quad.id, corners, quad.colours.map(bytes), Blend::Add) }
}

/// The table entry the grid's first row is linked at: 250 past half the sparks' depth, the table's 2036 from half a depth
/// of 0x706 on.
fn first_row_entry(depth: i32) -> i32 {
    let half = depth >> 1;
    if half < GRID_DEEPEST_HALF { half + GRID_PAST } else { GRID_DEEPEST }
}

/// The grid: for each cell past the first row and column an added square, its corners coloured by the cells above-left,
/// above, left and its own, none where all four are cold, the squares' diagonals alternating (the game's order); the
/// first row at `first_row_entry` of the game's table, each row after it 10 entries nearer.
fn draw_grid(w: &mut World) {
    let heat = std::mem::take(&mut w.effects.ending.heat);
    let (columns, left, side) = (columns(&w.effects.ending), left_edge(&w.effects.ending), w.effects.ending.side);
    let colour = |column: i32, row: i32| tables::HEAT_COLOURS[heat[((row + 1) * columns + column) as usize] as usize];
    let first = first_row_entry(w.effects.ending.depth);
    let mut entry = first;
    let screen = screen_draws(w);
    let pass = screen.grids * GRID_IDS.max((ROWS * columns) as u64);
    screen.grids += 1;
    let (x, y) = (left, -100);
    for row in 1..ROWS {
        let mut above = colour(0, row - 1);
        let mut here = colour(0, row);
        for column in 1..columns {
            let (above_left, left) = (above, here);
            above = colour(column, row - 1);
            here = colour(column, row);
            if above_left == COLD && above == COLD && left == COLD && here == COLD {
                continue;
            }
            let (x0, y0) = (x + column * CELL, y + row * CELL);
            let (x1, y1) = (x0 + CELL, y0 + CELL);
            // (Each square split as the game splits it, whatever columns lie before it.)
            let (corners, colours) = if (column - side + row) & 1 != 0 {
                ([(x0, y0), (x1, y0), (x0, y1), (x1, y1)], [above_left, above, left, here])
            } else {
                ([(x1, y0), (x0, y0), (x1, y1), (x0, y1)], [above, above_left, here, left])
            };
            let id = Id::of(ID_GRID, pass + (row * columns + column) as u64);
            shaded(screen, id, corners, colours, entry, first);
        }
        entry -= ROW_STEP;
    }
    w.effects.ending.heat = heat;
}

// ---- The flash -----------------------------------------------------------------------------------------------------

/// The flash at its place `which` (0-2): a star of 16 points turning (4 more each update), one of 12, grey, a wide one of 4,
/// teal, and 32 rays; all at the table's entry 300.
fn draw_flash(w: &mut World, which: i32) {
    if which >= 3 {
        return;
    }
    let at = tables::FLASH_PLACES[which as usize];
    let seen = w.view.see_view(view_of(w, at));
    let scale = flash_scale(w.view.distance, seen.view[2]);
    if scale > 100 {
        return;
    }
    let side = maths::mul_fixed(scale, 3000);
    let tip = maths::mul_fixed(scale, 5000);
    let turn = w.effects.ending.star_turn;
    w.effects.ending.star_turn = turn.wrapping_add(4);
    let (sin, cos) = (|a: i32| maths::sin(&w.data, a), |a: i32| maths::cos(&w.data, a));
    let mut quads = Vec::with_capacity(FLASH_QUADS);
    star(&mut quads, (sin, cos), 16, turn, tip, side, seen.x, seen.y, 0x14_1414);
    star(&mut quads, (sin, cos), 12, 0, tip, side, seen.x, seen.y, 0x14_1414);
    star(&mut quads, (sin, cos), 4, -512, maths::mul_fixed(scale, 15000), maths::mul_fixed(scale, 1500), seen.x, seen.y, 0x10_2020);
    rays(&mut quads, (sin, cos), seen.x, seen.y, scale);
    let screen = screen_draws(w);
    // (Named by its place, then by which of that place's flashes of the step it is, the second one drawn over the
    // first: counted over all places alike, the one flash of a step at one place and the first of the next step's two at
    // another were one name, and the picture between the two steps slid the star across.)
    let nth = &mut screen.flashes[which as usize];
    let pass = (which as u64 * FLASHES_AT_A_PLACE + *nth) * FLASH_IDS;
    *nth += 1;
    for (k, (corners, colours)) in quads.into_iter().enumerate() {
        shaded(screen, Id::of(ID_FLASH, pass + k as u64), corners, colours, FLASH_ENTRY, FLASH_ENTRY);
    }
}

/// How big the flash is drawn on the screen at view depth `vz` (256ths of a metre): 200 times the distance over the
/// depth the game's projection gives back, a quarter of the view depth, and one (Version 1's map7_s03.rs
/// `screen_scale`). Over 100, nearer than 7 m, the game draws none.
fn flash_scale(distance: i32, vz: i32) -> i32 {
    div(distance.wrapping_mul(200), returned_depth(vz).wrapping_add(1))
}

/// A quad of the flash: its corners on the screen and their colours.
type FlashQuad = ([(i32, i32); 4], [u32; 4]);

/// A star of `points` points around (`x`, `y`), its first at `angle`: each a shaded quad from the centre (coloured
/// `colour`) to two corners at radius `side` and the tip between them at radius `tip`, black there.
#[allow(clippy::too_many_arguments)]
fn star(quads: &mut Vec<FlashQuad>, (sin, cos): (impl Fn(i32) -> i32, impl Fn(i32) -> i32), points: i32, angle: i32, tip: i32, side: i32, x: i32, y: i32, colour: u32) {
    let half_step = div(q12(1.0), points) / 2;
    let mut a = angle;
    for i in 0..points {
        let x0 = x + maths::mul_fixed(sin(a), side);
        let y0 = y + maths::mul_fixed(cos(a), side);
        a = a.wrapping_add(half_step);
        let x2 = x + maths::mul_fixed(sin(a), tip);
        let y2 = y + maths::mul_fixed(cos(a), tip);
        a = a.wrapping_add(half_step);
        if i == points - 1 {
            a = angle;
        }
        let x3 = x + maths::mul_fixed(sin(a), side);
        let y3 = y + maths::mul_fixed(cos(a), side);
        quads.push(([(x0, y0), (x, y), (x2, y2), (x3, y3)], [0, colour, 0, 0]));
    }
}

/// The flash's rays: 32 wedges of 8 shaded quads outward, 1.5 times `scale` / 8 long each, coloured by their distance from
/// 200 down in steps of 25.
fn rays(quads: &mut Vec<FlashQuad>, (sin, cos): (impl Fn(i32) -> i32, impl Fn(i32) -> i32), x: i32, y: i32, scale: i32) {
    let step = q12(25.0);
    let parts = 8;
    let (x_q, y_q) = (x.wrapping_mul(4096), y.wrapping_mul(4096));
    let scale = maths::mul_fixed(scale, q12(1.5));
    let mut angle = 0i32;
    for _ in 0..32 {
        let w0 = sin(angle);
        let h0 = cos(angle);
        angle = angle.wrapping_add(128);
        let w1 = sin(angle);
        let h1 = cos(angle);
        let d = |v: i32| div(v.wrapping_mul(scale), parts);
        let (w0, h0, w1, h1) = (d(w0), d(h0), d(w1), d(h1));
        let mut distance = q12(200.0);
        let (mut x0, mut y0, mut x1, mut y1) = (x_q, y_q, x_q, y_q);
        for _ in 0..parts {
            let near = tables::RAY_COLOURS[(distance >> 12) as usize];
            let far = tables::RAY_COLOURS[((distance - step).max(0) >> 12) as usize];
            quads.push(([(x0 >> 12, y0 >> 12), ((x0 + w0) >> 12, (y0 + h0) >> 12), (x1 >> 12, y1 >> 12), ((x1 + w1) >> 12, (y1 + h1) >> 12)], [near, far, near, far]));
            x0 += w0;
            y0 += h0;
            x1 += w1;
            y1 += h1;
            distance -= step;
        }
    }
}

// ---- The sprites ---------------------------------------------------------------------------------------------------

/// The sprite `p` shows now, its animation moved on (a jump frame shows the frame it jumps to; when the frame's steps are
/// used up and time runs, the next one starts, a last frame staying).
fn next_sprite(p: &mut Sprite, dt: i32) -> usize {
    let mut frame = p.frame;
    let last = tables::FRAMES[frame].last;
    if tables::FRAMES[frame].jump {
        frame = tables::FRAMES[frame].sprite;
    }
    let sprite = tables::FRAMES[frame].sprite;
    if p.frame_left <= 0 {
        if !last && dt != 0 {
            p.frame = frame + 1;
            p.frame_left = tables::FRAMES[frame + 1].steps;
        }
    } else {
        p.frame_left -= 1;
    }
    sprite
}

/// The first sprite neither on nor spawned, made spawned (and given the next id in the drawing).
fn free_particle(e: &mut Ending) -> Option<usize> {
    let i = e.pool.iter().position(|p| !p.on && !p.spawned)?;
    let p = &mut e.pool[i];
    p.spawned = true;
    p.stage = 0;
    p.drift = 0;
    p.fade = 0;
    p.frame_left = 0;
    p.drawn_as = e.spawns;
    e.spawns = e.spawns.wrapping_add(1);
    Some(i)
}

/// The sprites' update: each on with an update function runs it, then drifts and fades; then each spawned one turns on and
/// runs it.
fn update_particles(w: &mut World, s: &mut Services<'_>) {
    let n = w.effects.ending.pool.len();
    for i in 0..n {
        if w.effects.ending.pool[i].on && w.effects.ending.pool[i].update != Update::None {
            run_particle(w, s, i);
            let dt = w.clock.delta_time;
            let p = &mut w.effects.ending.pool[i];
            p.place[2] = p.place[2].wrapping_add(maths::mul_fixed(p.drift, dt));
            if dt != 0 {
                p.brightness = (p.brightness - p.fade).max(0);
            }
        }
    }
    for i in 0..n {
        if w.effects.ending.pool[i].spawned {
            let p = &mut w.effects.ending.pool[i];
            p.on = true;
            p.spawned = false;
            if p.update != Update::None {
                run_particle(w, s, i);
            }
        }
    }
}

/// Sprite `i`'s update function, then its draw function with the sprite it gives; while the sprites are held, only the
/// draw function with its animation's sprite.
fn run_particle(w: &mut World, s: &mut Services<'_>, i: usize) {
    let shown = if !w.effects.ending.particles_held {
        update_particle(w, s, i)
    } else {
        let dt = w.clock.delta_time;
        Some(next_sprite(&mut w.effects.ending.pool[i], dt))
    };
    if let Some(sprite) = shown {
        draw_particle(w, i, sprite);
    }
}

/// Sprite `i`'s update by its kind; the sprite it shows, none while it shows nothing.
fn update_particle(w: &mut World, s: &mut Services<'_>, i: usize) -> Option<usize> {
    match w.effects.ending.pool[i].update {
        Update::Tilted => tilted_update(w, i),
        Update::Sparkle => sparkle_update(w, s, i),
        Update::MoveAndAnimate => Some(move_and_animate(w, i)),
        Update::MoveSlowing => {
            let sprite = move_and_animate(w, i);
            let p = &mut w.effects.ending.pool[i];
            p.velocity = p.velocity.map(|v| maths::mul_fixed(v, 3276));
            Some(sprite)
        }
        Update::None => None,
    }
}

/// Sprite `i` moves by its velocity and shows its animation; off at its last frame.
fn move_and_animate(w: &mut World, i: usize) -> usize {
    let dt = w.clock.delta_time;
    let p = &mut w.effects.ending.pool[i];
    for c in 0..3 {
        p.place[c] = p.place[c].wrapping_add(maths::mul_fixed(p.velocity[c], dt));
    }
    let sprite = next_sprite(p, dt);
    if tables::FRAMES[p.frame].last {
        p.on = false;
        p.spawned = false;
    }
    sprite
}

/// A piece of tilted sprite `from` breaking off: tilted as it is, flying on at 0.3 to 0.5 of its velocity.
fn break_off(w: &mut World, from: usize) {
    let f = w.effects.ending.pool[from];
    let speed = w.random.next_15_bits() / 41 + 0x4CC;
    let e = &mut w.effects.ending;
    let Some(i) = free_particle(e) else { return };
    let p = &mut e.pool[i];
    p.place = f.place;
    p.velocity = f.velocity.map(|v| maths::mul_fixed(v, speed));
    p.scale = f.scale;
    p.frame = tables::BREAKING_FRAMES;
    p.update = Update::MoveAndAnimate;
    p.draw = Draw::Tilted;
    p.brightness = f.brightness;
    p.angle = f.angle;
}

/// A splash where sprite `from` lands: on the ground under it, twice its size, sliding out at 1.0 in a random direction
/// and slowing.
fn splash(w: &mut World, from: usize) {
    let f = w.effects.ending.pool[from];
    let e = &mut w.effects.ending;
    let Some(i) = free_particle(e) else { return };
    e.pool[i].brightness = f.brightness;
    e.pool[i].place = [f.place[0], 0, f.place[2]];
    let angle = w.random.next_15_bits();
    let velocity = [maths::sin(&w.data, angle), 0, maths::cos(&w.data, angle)];
    let p = &mut w.effects.ending.pool[i];
    p.velocity = velocity;
    p.scale = maths::mul_fixed(f.scale, q12(2.0));
    p.frame = tables::SPLASH_FRAMES;
    p.update = Update::MoveSlowing;
    p.draw = Draw::Plain;
}

/// A piece rising from sparkle `from`, its size and brightness, rising at its size a second.
fn rise_from(w: &mut World, from: usize) {
    let f = w.effects.ending.pool[from];
    let e = &mut w.effects.ending;
    let Some(i) = free_particle(e) else { return };
    let p = &mut e.pool[i];
    p.place = [f.place[0], f.place[1].wrapping_add(maths::mul_fixed(f.scale, q12(-0.25))), f.place[2]];
    p.brightness = f.brightness;
    p.scale = f.scale;
    p.frame = tables::RISING_FRAMES;
    p.velocity = [0, maths::mul_fixed(f.scale, q12(-1.0)), 0];
    p.update = Update::MoveAndAnimate;
    p.draw = Draw::Plain;
}

/// A drop falling from sparkle `from`.
fn drop_from(w: &mut World, from: usize) {
    let f = w.effects.ending.pool[from];
    let e = &mut w.effects.ending;
    let Some(i) = free_particle(e) else { return };
    let p = &mut e.pool[i];
    p.place = f.place;
    p.velocity = [0, q12(1.0), 0];
    p.frame = tables::SPLASH_FRAMES;
    p.update = Update::MoveAndAnimate;
    p.draw = Draw::Plain;
    p.brightness = f.brightness;
    p.scale = f.scale;
}

/// A sparkle's update: at first one of the eight animations at random, drawn plainly, with its sound when a voice is
/// free; then it shows its animation, sends a piece up at one frame of it and by chance lets a drop fall, until its timer
/// runs out; then for 0.7 s more it fades to 0.9 an update, and goes off.
fn sparkle_update(w: &mut World, s: &mut Services<'_>, i: usize) -> Option<usize> {
    let dt = w.clock.delta_time;
    let stage = w.effects.ending.pool[i].stage;
    if stage == 0 {
        let frame = tables::SPARKLE_FRAMES[(w.random.next_15_bits() / 4096) as usize];
        let p = &mut w.effects.ending.pool[i];
        p.frame = frame;
        p.draw = Draw::Plain;
        if voice_free(w) {
            let origin = w.effects.ending.origin;
            let place = w.effects.ending.pool[i].place;
            let heard = std::array::from_fn(|c| place[c].wrapping_add(origin[c]));
            requests::play_at(w, s, SPARKLE_SOUND, heard, FULL_LOUDNESS, 0);
        }
        w.effects.ending.pool[i].stage = 1;
    }
    let mut shown = None;
    match stage {
        0 | 1 => {
            let sprite = next_sprite(&mut w.effects.ending.pool[i], dt);
            shown = Some(sprite);
            if sprite == tables::SPARKLE_RISES {
                rise_from(w, i);
            }
            if w.random.next_15_bits() == 0 {
                drop_from(w, i);
            }
            let p = &mut w.effects.ending.pool[i];
            if p.timer < 0 {
                p.timer = q12(0.7);
                p.stage += 1;
            }
        }
        2 => {
            let p = &mut w.effects.ending.pool[i];
            shown = Some(next_sprite(p, dt));
            p.brightness = maths::mul_fixed(p.brightness, q12(0.9));
            if p.timer < 0 {
                p.on = false;
                p.spawned = false;
            }
        }
        _ => {}
    }
    w.effects.ending.pool[i].timer -= dt;
    shown
}

/// A tilted sprite's update. Falling: it moves by its velocity, gone past 5.0 below the origin; where it reaches the
/// ground it lands there, undrawn, with five splashes, and waits; a piece breaks off at one frame of its animation. Landed:
/// it becomes a sparkle twice its size, for 5 s.
fn tilted_update(w: &mut World, i: usize) -> Option<usize> {
    let dt = w.clock.delta_time;
    let origin = w.effects.ending.origin;
    let mut shown = None;
    match w.effects.ending.pool[i].stage {
        0 => {
            let p = &mut w.effects.ending.pool[i];
            for c in 0..3 {
                p.place[c] = p.place[c].wrapping_add(maths::mul_fixed(p.velocity[c], dt));
            }
            let place = p.place;
            if place[1] > q12(5.0) {
                p.on = false;
                p.spawned = false;
            } else {
                let height = place[1].wrapping_add(origin[1]);
                let ground = chars::ground_height_at_place(w, place[0].wrapping_add(origin[0]), place[2].wrapping_add(origin[2]));
                if ground < height {
                    let p = &mut w.effects.ending.pool[i];
                    p.place[1] = ground;
                    p.draw = Draw::None;
                    p.timer = q12(5.0);
                    p.stage += 1;
                    for _ in 0..5 {
                        splash(w, i);
                    }
                }
            }
            let sprite = next_sprite(&mut w.effects.ending.pool[i], dt);
            shown = Some(sprite);
            if sprite == tables::TILTED_BREAKS {
                break_off(w, i);
            }
        }
        1 => {
            let p = &mut w.effects.ending.pool[i];
            p.stage = 0;
            p.timer = q12(5.0);
            p.update = Update::Sparkle;
            p.scale = maths::mul_fixed(p.scale, q12(2.0));
        }
        _ => {}
    }
    w.effects.ending.pool[i].timer -= dt;
    shown
}

/// A random number from `low` up to `high` (either order).
#[cfg_attr(feature = "compare", track_caller)]
fn random_between(w: &mut World, low: i32, high: i32) -> i32 {
    let (low, high) = if high < low { (high, low) } else { (low, high) };
    let range = high - low;
    low + div(w.random.next_15_bits(), div(0x7FFF, range) + 1)
}

/// A random place of `event` from the origin; its brightness (on a ring, (10.0 - how far past `inner`) / 320; else 128).
fn random_place(w: &mut World, event: &EffectEvent) -> (Vector, i32) {
    let origin = w.effects.ending.origin;
    let centre = event.place;
    let mut brightness = 0x80;
    let mut out = [0; 3];
    match event.shape {
        Shape::Ring => {
            let steps = (event.outer - event.inner) >> 3;
            let past = div(w.random.next_15_bits(), div(0x7FFF, steps) + 1) * 8;
            let distance = event.inner + past;
            brightness = div(q12(10.0) - past, 320);
            let angle = w.random.next_15_bits();
            let x = maths::mul_fixed(maths::sin(&w.data, angle), distance);
            let z = maths::mul_fixed(maths::cos(&w.data, angle), distance);
            out = [x + centre[0] - origin[0], centre[1] - origin[1], z + centre[2] - origin[2]];
        }
        Shape::Rectangle => {
            let x = div(w.random.next_15_bits(), div(0x7FFF, event.inner) + 1) - event.inner / 2;
            let z = div(w.random.next_15_bits(), div(0x7FFF, event.outer) + 1) - event.outer / 2;
            out = [x + centre[0] - origin[0], centre[1] - origin[1], z + centre[2] - origin[2]];
        }
        Shape::None => {}
    }
    (out, brightness)
}

/// One sprite of `event`, when the pool has a free one.
fn spawn_from_event(w: &mut World, event: &EffectEvent) {
    let Some(i) = free_particle(&mut w.effects.ending) else { return };
    let (place, brightness) = random_place(w, event);
    let scale = random_between(w, event.scale[0], event.scale[1]);
    let offset = random_between(w, event.offset[0], event.offset[1]);
    let (sin15, cos15) = (maths::sin(&w.data, 170), maths::cos(&w.data, 170));
    let velocity = [maths::mul_fixed(sin15, q12(5.0)), maths::mul_fixed(cos15, q12(5.0)), 0];
    let along = div(velocity[0].wrapping_mul(place[1]), velocity[1]);
    let pick = if event.kind == 1 { (w.random.next_15_bits() / 4096) as usize } else { 0 };
    let p = &mut w.effects.ending.pool[i];
    p.place = place;
    p.brightness = brightness;
    p.scale = scale;
    match event.kind {
        0 => {
            p.drift = event.drift;
            p.fade = event.fade;
            p.angle = 170;
            p.velocity = velocity;
            p.place[0] = p.place[0].wrapping_add(along);
            p.frame = tables::TILTED_FRAMES;
            p.update = Update::Tilted;
            p.draw = Draw::Tilted;
            p.place[0] = p.place[0].wrapping_add(maths::mul_fixed(velocity[0], offset));
            p.place[1] = p.place[1].wrapping_add(maths::mul_fixed(velocity[1], offset));
        }
        1 => {
            p.scale = p.scale.wrapping_mul(2);
            p.drift = event.drift;
            p.fade = event.fade;
            p.frame = tables::SPARKLE_FRAMES[pick];
            p.update = Update::Sparkle;
            p.timer = offset;
            p.draw = Draw::Plain;
        }
        _ => {
            p.angle = 170;
            p.velocity = velocity;
            p.place[0] = p.place[0].wrapping_add(along);
        }
    }
}

/// An event's run: kind 99 clears every sprite; else it spawns its count of sprites (over 50, the random sequence restarts
/// first).
fn run_event(w: &mut World, event: &EffectEvent) {
    if event.kind == 99 {
        w.random.seed = 0;
        for p in &mut w.effects.ending.pool {
            p.on = false;
            p.spawned = false;
        }
        return;
    }
    let area = match event.shape {
        Shape::Ring => {
            let (inner, outer) = if event.outer < event.inner { (event.outer, event.inner) } else { (event.inner, event.outer) };
            let inner = maths::mul_fixed(maths::mul_fixed(inner, inner), 0x6486);
            let outer = maths::mul_fixed(maths::mul_fixed(outer, outer), 0x6486);
            outer - inner
        }
        Shape::Rectangle => maths::mul_fixed(event.inner, event.outer),
        Shape::None => 0,
    };
    let (low, high) = if event.offset[1] < event.offset[0] { (event.offset[1], event.offset[0]) } else { (event.offset[0], event.offset[1]) };
    let range = high - low;
    let mut count = maths::mul_fixed(area, event.rate);
    count = if event.first_only && range != 0 { maths::mul_fixed(count, range) } else { maths::mul_fixed(count, w.clock.delta_time) };
    let mut whole = count >> 12;
    if rem(count, q12(1.0)) > rem(w.random.next_15_bits(), q12(1.0)) {
        whole += 1;
    }
    if whole > 50 {
        w.random.seed = 0;
    }
    for _ in 0..whole {
        spawn_from_event(w, event);
    }
}

/// A cutscene step's events: those for a step's first update only when the step changed since `last_step`.
pub fn run_step_events(w: &mut World, table: &[&[EffectEvent]], last_step: &mut i32) {
    let step = w.states.play_steps[0];
    if let Some(list) = usize::try_from(step).ok().and_then(|i| table.get(i)) {
        for event in *list {
            if !event.first_only || step != *last_step {
                run_event(w, event);
            }
        }
    }
    *last_step = step;
}

/// Draws sprite `i` showing `sprite`: as a plain sprite or a tilted one, under its own id from its spawn.
fn draw_particle(w: &mut World, i: usize, sprite: usize) {
    let p = w.effects.ending.pool[i];
    if let Some(item) = sprite_item(w, &p, Id::of(ID_SPRITE, p.drawn_as as u64), sprite) {
        w.effects.ending.items.push(item);
    }
}

/// The scene item of `p` showing `sprite` (none for one not drawn), under `id`.
fn sprite_item(w: &World, p: &Sprite, id: Id, sprite: usize) -> Option<Item> {
    if p.draw == Draw::None {
        return None;
    }
    let r = tables::SPRITES[sprite];
    let origin = w.effects.ending.origin;
    let world: [f32; 3] = std::array::from_fn(|c| p.place[c].wrapping_add(origin[c]) as f32 / 4096.0);
    let scale = p.scale as f32 / 4096.0;
    let (u0, v0, u1, v1) = (r.u as f32, r.v as f32, (r.u + r.width) as f32, (r.v + r.height) as f32);
    let places = [[u0, v0], [u1, v0], [u0, v1], [u1, v1]];
    // Its right and down directions: facing the camera; the tilted one rolled in the camera's heading.
    let m = w.view.world_to_view.rotation.map(|r| r.map(|v| v as f32 / 4096.0));
    let inv = inverse(m);
    let right = [inv[0][0], inv[1][0], inv[2][0]];
    let down = [inv[0][1], inv[1][1], inv[2][1]];
    let corners: [[f32; 3]; 4] = if p.draw == Draw::Tilted {
        let flat = normalise([right[0], 0.0, right[2]]);
        let t = p.angle as f32 * std::f32::consts::TAU / 4096.0;
        let (c, s) = (t.cos(), t.sin());
        let (w_half, h_half) = (r.width as f32 / 256.0 * scale, r.height as f32 / 256.0 * scale);
        let x_axis = add3(mul3(flat, c), mul3([0.0, 1.0, 0.0], -s));
        let y_axis = add3(mul3(flat, s), mul3([0.0, 1.0, 0.0], c));
        let at = |x: f32, y: f32| add3(world, add3(mul3(x_axis, x), mul3(y_axis, y)));
        [at(-w_half, -h_half), at(w_half, -h_half), at(-w_half, h_half), at(w_half, h_half)]
    } else {
        // Its size on the screen is its picture's size times the distance over the depth (the game divides both by 4: the
        // size, and the depth it reads there as a quarter), so in the world a pixel of it is a 256th of a metre; its pivot
        // counted in whole fours.
        let (w_size, h_size) = (r.width as f32 / 256.0 * scale, r.height as f32 / 256.0 * scale);
        let (px, py) = ((r.pivot[0] / 4) as f32 / 64.0 * scale, (r.pivot[1] / 4) as f32 / 64.0 * scale);
        let at = |x: f32, y: f32| add3(world, add3(mul3(right, x - px), mul3(down, y - py)));
        [at(0.0, 0.0), at(w_size, 0.0), at(0.0, h_size), at(w_size, h_size)]
    };
    let grey = p.brightness.clamp(0, 255) as u8;
    Some(Item {
        id,
        shape: SceneShape::Decal { corners, places },
        picture: crate::map::meshes::picture(PICTURES[r.picture]),
        colour: tint_from_bytes([grey; 3]),
        blend: Blend::Add,
        dither: true,
        mark: None,
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    })
}

fn normalise(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    v.map(|c| c / l)
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + b[i])
}

fn mul3(a: [f32; 3], k: f32) -> [f32; 3] {
    a.map(|c| c * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HDR's kinds of the last fight's items: a sprite (ELAST's and ELAST2's flames) is a fire's light, as Version 1
    /// takes the final boss's fires; an untextured glow the halo's.
    #[test]
    fn the_sprites_are_a_fires_light() {
        let sprite = crate::effects::map_fx::item(Id::of(0, 0), SceneShape::Decal { corners: [[0.0; 3]; 4], places: [[0.0; 2]; 4] }, PICTURES[0], [128; 3], Blend::Add);
        assert_eq!(boss_light(&sprite), "fire");
        let glow = Item { picture: scene::PictureName::new(""), ..sprite };
        assert_eq!(boss_light(&glow), "boss-halo");
    }

    /// The grid's squares are linked row by row from 250 entries past half the sparks' depth (at most the table's entry
    /// 2036), each row 10 nearer, and handed over at those places of the game's order, the halo's light; the flash's at
    /// entry 300.
    #[test]
    fn the_grid_and_the_flash_at_their_places_of_the_order() {
        assert_eq!(first_row_entry(0x140), 0xA0 + 250);
        assert_eq!(first_row_entry(0x705 * 2), 0x705 + 250);
        assert_eq!(first_row_entry(0x706 * 2), 2036);
        let mut w = World::default();
        clear_sparks(&mut w);
        w.effects.ending.depth = 1000;
        // Cells (5, 1) and (5, 3) hot: the squares of rows 1 and 2, 3 and 4 they are corners of.
        w.effects.ending.heat[(2 * COLUMNS + 5) as usize] = 255;
        w.effects.ending.heat[(4 * COLUMNS + 5) as usize] = 255;
        draw_grid(&mut w);
        let quads = &w.effects.ending.screen.quads;
        assert_eq!(quads.len(), 8);
        for q in quads {
            let row = (q.corners.iter().map(|c| c.1).min().unwrap() + 100) / CELL;
            assert_eq!(q.entry, 750 - 10 * (row - 1), "row {row}");
        }
        let mut frame = scene::Frame::default();
        hand_over(&w, &mut frame);
        assert_eq!(frame.items.len(), 8);
        for (item, q) in frame.items.iter().zip(quads) {
            assert_eq!(item.ordered_at, Some(q.entry as f32 / 32.0));
            assert_eq!(item.light, Some("boss-halo"));
            assert_eq!(item.blend, Blend::Add);
        }
        // A step later, none handed over until the step draws them again.
        w.clock.ticks += 1;
        let mut frame = scene::Frame::default();
        hand_over(&w, &mut frame);
        assert!(frame.items.is_empty());
        let flash = ScreenQuad { id: Id::of(ID_FLASH, 0), corners: [(0, 0); 4], colours: [0x14_1414; 4], entry: FLASH_ENTRY, laid: FLASH_ENTRY };
        assert_eq!(screen_item(&w, &flash).ordered_at, Some(300.0 / 32.0));
    }

    /// Two squares of the grid that meet on the screen meet in the world too, corner for corner, however the camera looks:
    /// the rows, each at its own place of the order, leave no line between them.
    #[test]
    fn the_grids_rows_meet_without_a_line() {
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        for (n, angles) in [[0, 0, 0], [100, 700, 0], [-333, 1500, 37], [517, 3011, -90]].into_iter().enumerate() {
            let rotation = maths::rotation(&w.data, angles, maths::Order::ZxyInverse);
            w.view.set_camera(maths::Transform { rotation, translation: [572_217 >> 4, -1234, -410_009 >> 4] });
            w.clock.ticks += 1;
            w.effects.ending.heat = vec![200; (COLUMNS * (ROWS + 2)) as usize];
            w.effects.ending.depth = 700 + 413 * n as i32;
            draw_grid(&mut w);
            let mut frame = scene::Frame::default();
            hand_over(&w, &mut frame);
            let mut laid: std::collections::HashMap<(i32, i32), [f32; 3]> = Default::default();
            let mut met = 0;
            for (item, quad) in frame.items.iter().zip(&w.effects.ending.screen.quads) {
                let scene::Shape::Shaded { corners, .. } = item.shape else { panic!("a shaded quad") };
                for (at, place) in quad.corners.into_iter().zip(corners) {
                    let first = *laid.entry(at).or_insert(place);
                    assert_eq!(first, place, "camera {n}, the screen's {at:?}");
                    met += 1;
                }
            }
            assert_eq!((met, laid.len() as i32), (4 * (COLUMNS - 1) * (ROWS - 1), COLUMNS * ROWS));
        }
    }

    /// The flash's size on the screen by the depth the game's projection gives back, a quarter of the view depth
    /// (Version 1's map7_s03.rs `screen_scale`): at 8 m 224 x 200 / (512 + 1) = 87, its rays 1.5 times as long, its
    /// widest tip 15000 / 4096 of it; none nearer than 7 m, and none behind the camera.
    #[test]
    fn the_flash_is_as_big_as_the_game_draws_it() {
        assert_eq!(flash_scale(224, 2048), 87);
        assert_eq!((flash_scale(224, 1788), flash_scale(224, 1784)), (100, 100));
        assert_eq!((flash_scale(224, 1768), flash_scale(224, 0), flash_scale(224, -500)), (101, 44800, 44800));
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        // The first place 8 m straight ahead of a level camera.
        let [x, y, z] = tables::FLASH_PLACES[0];
        let at = |w: &mut World, ahead: i32| {
            w.view.set_camera(maths::Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [x, y, z - ahead] });
            w.clock.ticks += 1;
            draw_flash(w, 0);
            w.effects.ending.screen.quads.iter().filter(|_| w.effects.ending.screen.step == Some(w.clock.ticks)).flat_map(|q| q.corners.map(|c| c.0)).max()
        };
        assert_eq!(at(&mut w, 2048), Some(maths::mul_fixed(87, 15000)));
        assert_eq!(at(&mut w, 1700), None, "nearer than 7 m the game draws none");
    }

    /// The good ending's scene goes from one flash a step at its first place to two at its second: neither has the
    /// first one's name (the picture between the two steps would slide the star across), nor each other's; the two keep
    /// theirs from step to step.
    #[test]
    fn a_flash_at_another_place_is_another() {
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        let [x, y, z] = tables::FLASH_PLACES[0];
        w.view.set_camera(maths::Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [x, y, z - 9000] });
        let mut step = |places: &[i32]| -> Vec<Id> {
            w.clock.ticks += 1;
            places.iter().for_each(|&p| draw_flash(&mut w, p));
            w.effects.ending.screen.quads.iter().map(|q| q.id).collect()
        };
        let (one, two, next) = (step(&[0]), step(&[1, 1]), step(&[1, 1]));
        assert!(!one.is_empty() && two.len() > one.len());
        let names: std::collections::HashSet<Id> = one.iter().chain(&two).copied().collect();
        assert_eq!(names.len(), one.len() + two.len());
        assert_eq!(two, next);
    }

    /// With Widescreen the grid goes on past the picture's sides at every width a screen gives (its outermost, dimmer column
    /// outside), its cells where the game's are; off, or on a 4:3 screen, it is the game's 41 columns.
    #[test]
    fn the_grid_spans_the_wide_picture() {
        let mut w = World::default();
        clear_sparks(&mut w);
        assert_eq!((columns(&w.effects.ending), left_edge(&w.effects.ending)), (COLUMNS, -164), "off: the game's grid");
        w.picture.widescreen = engine::picture::Widescreen::On;
        for (size, side) in [([1600, 1200], 0), ([1366, 1000], 3), ([2704, 1696], 6), ([2880, 1620], 9), ([3440, 1440], 18), ([5120, 1440], 36)] {
            w.screen_size = size;
            clear_sparks(&mut w);
            let e = &w.effects.ending;
            assert_eq!((e.side, columns(e), e.heat.len()), (side, COLUMNS + 2 * side, (columns(e) * (ROWS + 2)) as usize), "{size:?}");
            // (The grid's second and last but one points, from the middle: a cell inside its ends.)
            let (left, right) = (left_edge(e) + 2 * CELL, left_edge(e) + (columns(e) - 1) * CELL);
            let half = (w.drawn_columns() + 1) / 2;
            assert!(side == 0 || (left <= -half && right >= half), "{size:?}: {left} {right}, half {half}");
        }
    }

    /// The light in a wide picture: over the middle as in the game's own, to the last cell, while it stays clear of the old
    /// edge; at the old edge no step down to nothing, where the game's grid ends.
    #[test]
    fn a_wide_picture_shows_the_sparks_past_the_grid() {
        let run = |widescreen: engine::picture::Widescreen, places: &[(i32, i32)]| {
            let mut w = World::default();
            w.picture.widescreen = widescreen;
            w.screen_size = [2880, 1620];
            clear_sparks(&mut w);
            for step in 0..40 {
                for &(x, y) in places {
                    heat_cell(&mut w, x + step % 9, y, 0xFFF);
                }
                spread(&mut w);
            }
            w
        };
        let (off, on) = (engine::picture::Widescreen::Off, engine::picture::Widescreen::On);
        let row = |w: &World, y: i32| -> Vec<i32> {
            let e = &w.effects.ending;
            (0..columns(e)).map(|c| i32::from(e.heat[((y + 1) * columns(e) + c) as usize])).collect()
        };
        let (mut game, mut wide) = (run(off, &[(-40, 0), (60, 30)]), run(on, &[(-40, 0), (60, 30)]));
        draw_grid(&mut game);
        draw_grid(&mut wide);
        let quads = |w: &World| w.effects.ending.screen.quads.iter().map(|q| (q.corners, q.colours, q.entry)).collect::<Vec<_>>();
        assert!(!quads(&game).is_empty() && quads(&game) == quads(&wide), "the same squares, split the same way");
        let side = wide.effects.ending.side as usize;
        for y in 0..ROWS {
            assert_eq!(row(&wide, y)[side..side + COLUMNS as usize], row(&game, y)[..], "the middle, row {y}");
            assert!(row(&wide, y)[..side].iter().all(|h| *h == 0));
        }
        // (A light standing on the game's left edge: the game's first column a half of what it is with the light going on.)
        let (game, wide) = (run(off, &[(-160, 0), (-150, 0)]), run(on, &[(-160, 0), (-150, 0)]));
        let y = 12;
        assert!(row(&wide, y)[side - 2] > 0 && row(&wide, y)[side] > row(&game, y)[0], "{:?} {:?}", row(&wide, y), row(&game, y));
    }

    /// A random number between equal bounds divides by zero as the game does (a draw over 0 is -1): one below them,
    /// whatever the draw (Version 1's map7_s03 `random_between` on the game's division).
    #[test]
    fn a_random_number_between_equal_bounds_is_one_below() {
        let mut w = World::default();
        for seed in [0, 1, 777, 0x1234_5678] {
            w.random.seed = seed;
            assert_eq!(random_between(&mut w, 0, 0), -1, "seed {seed}");
            assert_eq!(random_between(&mut w, 300, 300), 299, "seed {seed}");
        }
    }

    /// A streak of the good ending's steady fall (offset 0 to 0) starts at the top of its fall, the event's height 10 m up,
    /// moved back by its velocity for -1/4096 of a second as Version 1 moves it, whatever the draws.
    #[test]
    fn a_streak_starts_at_the_top_of_its_fall() {
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        let event = GOOD_ENDING_EVENTS[12][0];
        assert_eq!((event.kind, event.offset), (0, [0, 0]));
        for seed in [0, 1, 777, 0x1234_5678] {
            w.random.seed = seed;
            start_particles(&mut w);
            spawn_from_event(&mut w, &event);
            let p = w.effects.ending.pool[0];
            let top = event.place[1] - w.effects.ending.origin[1];
            assert_eq!(p.place[1], top + maths::mul_fixed(p.velocity[1], -1), "seed {seed}");
        }
    }

    /// The sparks held still by the good+ escape are free again when the room is entered again (Version 1's switch is
    /// part of the place's file, read again with the room).
    #[test]
    fn entering_the_room_again_frees_the_sparks() {
        let mut w = World::default();
        freeze_sparks(&mut w);
        reset(&mut w);
        assert!(!w.effects.ending.frozen);
    }

    /// A sprite spawned into a slot another sprite left in the same step is drawn as a new thing, not under the id the
    /// left one was drawn with that step (the drawing would blend it from there), and keeps its id the next step.
    #[test]
    fn a_sprite_in_a_slot_just_left_is_drawn_as_a_new_one() {
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        start_particles(&mut w);
        // Slots 0 and 1 spawned as the game spawns them, then on.
        for k in 0..2 {
            assert_eq!(free_particle(&mut w.effects.ending), Some(k));
            let p = &mut w.effects.ending.pool[k];
            (p.on, p.spawned, p.draw, p.frame, p.scale, p.brightness) = (true, false, Draw::Plain, tables::SPLASH_FRAMES, q12(1.0), 128);
        }
        w.effects.ending.pool[0].update = Update::MoveAndAnimate;
        (w.effects.ending.pool[1].update, w.effects.ending.pool[1].place) = (Update::Tilted, [q12(9.0), q12(-1.0), q12(9.0)]);
        // Slot 0's sprite drawn at its last frame and gone; a splash of slot 1's lands in its slot and is drawn.
        draw_particle(&mut w, 0, 0);
        w.effects.ending.pool[0].on = false;
        splash(&mut w, 1);
        assert!(w.effects.ending.pool[0].spawned);
        draw_particle(&mut w, 0, 0);
        let ids: Vec<Id> = w.effects.ending.items.iter().map(|item| item.id).collect();
        assert_ne!(ids[0], ids[1], "the splash drawn under the id of the sprite whose slot it took");
        w.effects.ending.items.clear();
        draw_particle(&mut w, 0, 0);
        assert_eq!(w.effects.ending.items[0].id, ids[1]);
    }
}
