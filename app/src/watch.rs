// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A check's watch of a headless run (`--watch <file>`; tools/drawn-check reads the file): what each picture drew, by
//! the game's own names, so a thing that comes and goes when the game did not ask is found and named. Nothing here
//! runs unless a check asks; the picture written is the plain one either way.
//!
//! Each picture with a 3D scene is drawn three times from the same records (gpu::Check): its opaque draws as their
//! numbers (which thing is seen at each pixel), the picture with every corner shaken an eighth of a millimetre in
//! depth, and the picture as it is; the card counts each draw's pixels (gpu::tally). Then, a line a picture:
//!
//! ```text
//! N <number> <kind>:<id, hex>:<mesh>:<part>:<picture>      a thing's number, the first time it is seen or left out
//! P <picture> <game frame> <step> <t> <cut> <camera x> <y> <z> <pixels seen> <pixels undecided>
//!   then on the same line, a thing each: " <number>:<seen>:<of them undecided>:<of them lit>:<at the edge>"
//!   (number 0: nothing opaque; lit: not black in the picture the player sees; at the edge: 1 when it is seen on the
//!   outermost pixels of the 3D picture's area, so it may reach out of view)
//! L <picture> <number> <why>                               a thing the game named and the picture left out (or drew
//!                                                          from a layer its picture lacks: no-layer)
//! A <picture> +<number> ... -<number> ...                  the things drawn from this picture on, and no longer
//! W <picture> <game frame> <records> <ms>                   a step boundary before this picture waited for the
//!                                                          records the drawing read with the game's loads: how many
//!                                                          were still out, and how long (engine::loads `settle`; the
//!                                                          disk's time, told, not judged)
//! ```
//!
//! "Undecided": the pixel's colour in the shaken picture is not the plain picture's, so which face is seen there was
//! decided by less than the shake: two faces in one plane with no rule between them, the picture the player sees
//! flickering between them as the camera moves.
//!
//! With `--watch-pictures <folder>`, the plain picture and one with its undecided pixels marked, where the thing most
//! undecided is so on more than `WORTH_KEEPING` pixels at 960x720 (by the area at another size) and on twice as many
//! as when it was last kept, at most `KEPT` of them (ours, a check's).

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use engine::draw2d::Canvas;
use engine::scene::Frames;
use gpu::tally::Tally;
use gpu::{Check, Named, Offscreen, Renderer, Thing, Why};

const KEPT: usize = 40;
const WORTH_KEEPING: u64 = 24;

pub struct Watch {
    out: std::io::BufWriter<std::fs::File>,
    tally: Tally,
    /// Each thing's number in the file.
    numbers: HashMap<Named, u32>,
    /// Where the pictures of undecided places are kept (none: not kept), and those kept: the thing, its undecided pixels.
    pictures: Option<PathBuf>,
    kept: Vec<(u32, u32)>,
    /// The things the picture before drew (seen or hidden behind others), by number.
    drawn: Vec<u32>,
    pub error: Option<String>,
}

impl Watch {
    pub fn new(file: &Path, pictures: Option<&Path>, renderer: &mut Renderer) -> Result<Watch, String> {
        renderer.watch();
        let out = std::fs::File::create(file).map_err(|e| format!("{}: {e}", file.display()))?;
        if let Some(dir) = pictures {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        Ok(Watch {
            out: std::io::BufWriter::new(out),
            tally: Tally::new(renderer.gpu()),
            numbers: HashMap::new(),
            pictures: pictures.map(Path::to_path_buf),
            kept: Vec::new(),
            drawn: Vec::new(),
            error: None,
        })
    }

    /// The picture drawn into `out` (the plain one last, so it is what `out` holds), and its lines written.
    pub fn draw(&mut self, renderer: &mut Renderer, frames: &Frames, t: f32, canvas: &Canvas, out: &Offscreen, game_frame: u64, picture: u64) {
        renderer.draw_frames_checked(frames, t, Some(canvas), &out.output(), Check::Names);
        let named: Vec<Named> = renderer.named_draws().to_vec();
        let left: Vec<(Named, Why)> = renderer.named_left().to_vec();
        if named.is_empty() && left.is_empty() {
            renderer.draw_frames_checked(frames, t, Some(canvas), &out.output(), Check::Picture);
            return;
        }
        if let Some(names) = renderer.names_texture() {
            self.tally.keep_names(renderer.gpu(), names, &out.texture);
        }
        renderer.draw_frames_checked(frames, t, Some(canvas), &out.output(), Check::Shaken);
        self.tally.keep_shaken(renderer.gpu(), &out.texture);
        renderer.draw_frames_checked(frames, t, Some(canvas), &out.output(), Check::Picture);
        // The 3D picture's area in the output (its 4:3 middle, in whole pixels): its outermost pixels.
        let area = gpu::camera::fitted(out.width, out.height);
        let edge = [
            area.x as u32,
            area.y as u32,
            ((area.x + area.width) as u32).max(1) - 1,
            ((area.y + area.height) as u32).max(1) - 1,
        ];
        let counts = self.tally.count(renderer.gpu(), &out.texture, named.len() as u32, edge);

        // By thing (a part's solid and see-through draws are one thing), in the things' numbers' order.
        let mut things: Vec<(u32, [u32; 4])> = Vec::new();
        let mut text = String::new();
        for (record, c) in counts.iter().enumerate().skip(1).filter(|(_, c)| c[0] > 0) {
            let Some(&thing) = named.get(record - 1) else { continue };
            let number = self.number(renderer, thing, &mut text);
            match things.iter_mut().find(|(n, _)| *n == number) {
                Some((_, t)) => *t = [t[0] + c[0], t[1] + c[1], t[2] + c[2], t[3] | c[3]],
                None => things.push((number, *c)),
            }
        }
        things.sort_by_key(|&(n, _)| n);
        // What is drawn now and was not before, and the other way round (effects apart: they are born and die).
        let mut drawn: Vec<u32> = Vec::with_capacity(named.len());
        for thing in named.iter().filter(|t| t.thing != Thing::Effect) {
            drawn.push(self.number(renderer, *thing, &mut text));
        }
        drawn.sort_unstable();
        drawn.dedup();
        if drawn != self.drawn {
            text.push_str(&format!("A {picture}"));
            for n in drawn.iter().filter(|n| self.drawn.binary_search(n).is_err()) {
                text.push_str(&format!(" +{n}"));
            }
            for n in self.drawn.iter().filter(|n| drawn.binary_search(n).is_err()) {
                text.push_str(&format!(" -{n}"));
            }
            text.push('\n');
            self.drawn = drawn;
        }
        let current = frames.current();
        let cam = current.camera.world.translation;
        let seen: u32 = things.iter().map(|(_, c)| c[0]).sum();
        let undecided: u32 = counts.iter().map(|c| c[1]).sum();
        text.push_str(&format!(
            "P {picture} {game_frame} {} {t:.3} {} {:.3} {:.3} {:.3} {seen} {undecided}",
            current.clock.step, current.camera.cut as u8, cam[0], cam[1], cam[2]
        ));
        if let Some(c) = counts.first().filter(|c| c[1] > 0) {
            text.push_str(&format!(" 0:{}:{}:{}:0", c[0], c[1], c[2]));
        }
        for (number, c) in &things {
            text.push_str(&format!(" {number}:{}:{}:{}:{}", c[0], c[1], c[2], c[3]));
        }
        text.push('\n');
        for (thing, why) in left {
            let number = self.number(renderer, thing, &mut text);
            let why = match why {
                Why::MeshNotIn => "mesh-not-in-yet",
                Why::NoMesh => "no-mesh-record",
                Why::PictureNotIn => "picture-not-in-yet",
                Why::NoPicture => "no-picture-record",
                Why::PastTheFog => "past-the-fog",
                Why::NoLayer => "no-layer",
            };
            text.push_str(&format!("L {picture} {number} {why}\n"));
        }
        if let Err(e) = self.out.write_all(text.as_bytes()) {
            self.error = Some(format!("the watch file: {e}"));
        }
        // The place, the first time a thing is undecided on more than a few pixels.
        let worth = WORTH_KEEPING * u64::from(out.width) * u64::from(out.height) / (960 * 720);
        if let Some(dir) = &self.pictures
            && self.kept.len() < KEPT
            && let Some(&(n, c)) = things.iter().filter(|(_, c)| u64::from(c[1]) > worth).max_by_key(|(_, c)| c[1])
            && self.kept.iter().filter(|(k, _)| *k == n).all(|&(_, most)| c[1] > most.saturating_mul(2))
        {
            self.kept.push((n, c[1]));
            let plain = out.read(renderer.gpu());
            // Beside it, the undecided pixels marked (where the shaken drawing differs).
            let mut marked = plain.clone();
            if let Some(shaken) = self.tally.shaken() {
                let other = gpu::device::read_texture(renderer.gpu(), shaken, out.format, out.width, out.height);
                for (m, o) in marked.chunks_exact_mut(4).zip(other.chunks_exact(4)) {
                    if m[..3] != o[..3] {
                        m.copy_from_slice(&[255, 0, 255, 255]);
                    }
                }
            }
            for (name, bytes) in [("plain", &plain), ("marked", &marked)] {
                let path = dir.join(format!("frame-{game_frame:06}-thing-{n}-{name}.png"));
                if let Err(e) = crate::headless::write_png(&path, out.width, out.height, bytes) {
                    self.error = Some(e);
                }
            }
        }
    }

    /// The game's steps before picture `picture` that waited for the drawing's records, a `W` line each.
    pub fn waited(&mut self, waited: &[crate::play::Waited], picture: u64) {
        let mut text = String::new();
        for w in waited {
            text.push_str(&format!("W {picture} {} {} {:.3}\n", w.frame, w.out, crate::play::ms(w.took)));
        }
        if let Err(e) = self.out.write_all(text.as_bytes()) {
            self.error = Some(format!("the watch file: {e}"));
        }
    }

    /// `thing`'s number in the file, its `N` line written the first time.
    fn number(&mut self, renderer: &Renderer, mut thing: Named, text: &mut String) -> u32 {
        // An effect by its kind (the top of its id), not one by one: a snowflake is not a thing to follow.
        if thing.thing == Thing::Effect {
            thing.id >>= 48;
        }
        if let Some(&n) = self.numbers.get(&thing) {
            return n;
        }
        let n = self.numbers.len() as u32 + 1;
        self.numbers.insert(thing, n);
        let kind = match thing.thing {
            Thing::Room => "room",
            Thing::Model => "model",
            Thing::Character => "character",
            Thing::Effect => "effect",
            Thing::Item => "item",
        };
        let mesh = thing.mesh.and_then(|m| renderer.resources.mesh_name(m)).unwrap_or("-");
        let picture = thing.picture.and_then(|p| renderer.resources.picture_name(p)).unwrap_or("-");
        text.push_str(&format!("N {n} {kind}:{:x}:{mesh}:{}:{picture}\n", thing.id, thing.part));
        n
    }

    pub fn end(&mut self) -> Result<(), String> {
        self.out.flush().map_err(|e| format!("the watch file: {e}"))
    }
}
