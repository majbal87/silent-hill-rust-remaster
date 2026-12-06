// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Brightness screen's five small pictures, and its real picture with HDR on, in the app (game::previews): the
//! places made once, on a thread of their own from the app's start, by the game's own rules from the player's
//! records; each picture the game names (the
//! canvas's views) drawn alone by a renderer of its own dressed as the picture's (gpu `Renderer::dress_like`,
//! `set_window`: play's rules, its own Black Level grey, HDR's look of its place), at the game's pixels the picture
//! has, then laid on the finished picture under the screen's fade (gpu::lay).
//!
//! The window never waits for them: a picture whose place is not made yet, or whose records are not in, shows what is
//! in (the screen's black at first), and their renderer is made on a thread of its own once the Options open
//! (`make_renderer`). A headless run waits for both (`waits`), so its pictures never depend on how
//! fast the disk was.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use engine::draw2d::Canvas;
use gpu::lay::{Fade, Lay, Laid};
use gpu::{Gpu, Offscreen, Output, Renderer};

/// The longest the places may take to be made, and the longest a headless run waits for them.
const MAKING: Duration = Duration::from_secs(120);

type Places = Arc<Mutex<Option<Vec<Option<game::previews::Made>>>>>;

/// The real pictures' places made as play makes them: its steps' question to their picture (the lens flare's light in
/// sight) asked of each step's own scene by a renderer of its own and answered as play's drawing answers it (gpu
/// `Renderer::ask_with_records`, `Sight`). Dropped once the places are made.
struct Asker {
    renderer: Renderer,
}

struct Answers(gpu::Sight);

impl game::effects::flare::Answers for Answers {
    fn now(&mut self) -> Option<Option<(u64, bool)>> {
        self.0.answer_now()
    }

    fn wait(&mut self) -> Option<(u64, bool)> {
        self.0.answer()
    }
}

impl game::previews::Asking for Asker {
    fn answers(&mut self) -> Box<dyn game::effects::flare::Answers> {
        Box::new(Answers(self.renderer.sight()))
    }

    fn ask(&mut self, scene: &engine::scene::Frame) {
        self.renderer.ask_with_records(scene, ASK_WAIT);
    }
}

/// The longest the asking renderer waits for a record its question needs.
const ASK_WAIT: Duration = Duration::from_secs(5);

/// The picture of one piece of a place (a view's place and piece), and what it was last drawn as (its view, the fade
/// left out) and whether it was whole (every record in, every look made, its grounding laid: gpu
/// `Renderer::drawn_whole`): it is drawn again only when it, or the settings it is drawn with, changed, or until whole.
struct Slot {
    place: u8,
    src: engine::draw2d::Rect,
    picture: Option<Offscreen>,
    drawn: Option<(engine::draw2d::View, bool)>,
}

pub struct Previews {
    /// The places once their making began (`start`).
    places: Option<Places>,
    records: PathBuf,
    renderer: Option<Renderer>,
    /// The renderer being made on a thread of its own (`make_renderer`, the window's), with the laying's pipeline,
    /// taken in once made.
    making: Option<std::sync::mpsc::Receiver<(Renderer, Lay)>>,
    /// A picture for each piece the game has named (`Slot`): the Brightness screen's two states (the small pictures,
    /// the two real pictures with HDR on) each keep their own, so going from one to the other never makes a picture
    /// again.
    pictures: Vec<Slot>,
    lay: Option<Lay>,
    /// A headless run: wait for the places and for each picture's records (up to this long a record).
    waits: Option<Duration>,
    /// The looks' pipelines made aside (the window's: switching the Lighting row never stops the picture).
    looks_aside: bool,
}

impl Previews {
    /// The small pictures from the records in `records`, their places not made yet (`start`; else at the first picture
    /// that shows them).
    pub fn new(records: &Path, waits: Option<Duration>, looks_aside: bool) -> Previews {
        Previews { places: None, records: records.to_path_buf(), renderer: None, making: None, pictures: Vec::new(), lay: None, waits, looks_aside }
    }

    /// Whether their renderer is still to be made (neither made nor being made).
    pub fn wants_renderer(&self) -> bool {
        self.renderer.is_none() && self.making.is_none()
    }

    /// Their renderer made from here on, on a thread of its own, with what a first picture into `format` makes there
    /// (gpu `Renderer::make_ahead`: HDR's drawing with `hdr`, the drawing of `looks`) and the laying's pipeline for
    /// `format`, and taken in at the first picture after it is made: the window's, so the picture never stops for them
    /// (made at the first picture that showed them, they stopped the window's picture). Until then no small picture is
    /// laid (the screen's black shows).
    pub fn make_renderer(&mut self, gpu: &Gpu, format: wgpu::TextureFormat, hdr: bool, looks: engine::looks::Looks) {
        if !self.wants_renderer() {
            return;
        }
        let (send, made) = std::sync::mpsc::channel();
        let (gpu, records, aside) = (gpu.clone(), self.records.clone(), self.looks_aside);
        let spawned = std::thread::Builder::new().name("previews' drawing".into()).spawn(move || {
            let mut r = Renderer::new(gpu, Some(&records));
            r.set_looks_aside(aside);
            r.make_ahead(format, hdr, looks);
            let mut lay = Lay::new(r.gpu());
            lay.make(r.gpu(), format);
            let _ = send.send((r, lay));
        });
        match spawned {
            Ok(_) => self.making = Some(made),
            Err(e) => eprintln!("[previews] no thread for their drawing ({e}): made at their first picture"),
        }
    }

    /// The places made from here on, on a thread of their own (once); the real picture's flare question answered by a
    /// renderer of their own on `gpu` (`Asker`; none: not answered).
    pub fn start(&mut self, gpu: Option<Gpu>) {
        if self.places.is_some() {
            return;
        }
        let places: Places = Arc::default();
        let (into, dir) = (places.clone(), self.records.clone());
        let spawned = std::thread::Builder::new().name("previews".into()).spawn(move || {
            let started = Instant::now();
            let mut asker = gpu.map(|gpu| Asker { renderer: Renderer::new(gpu, Some(&dir)) });
            let made = match game::GameData::read(&dir) {
                Ok(data) => game::previews::make(Arc::new(data), &dir, MAKING, asker.as_mut().map(|a| a as &mut dyn game::previews::Asking)),
                Err(e) => {
                    eprintln!("[previews] the game's tables in {}: {e}: no small pictures", dir.display());
                    Vec::new()
                }
            };
            let count = made.iter().filter(|m| m.is_some()).count();
            eprintln!("[previews] {count} of {} places made in {:.1} s", game::previews::PLACES, started.elapsed().as_secs_f64());
            if let Ok(mut p) = into.lock() {
                *p = Some(made);
            }
        });
        if let Err(e) = spawned {
            eprintln!("[previews] no thread for the places: {e}");
        }
        self.places = Some(places);
    }

    /// The canvas's views drawn and laid on `output`, after `main` drew its picture there (its settings, and where it
    /// had the game's screen).
    pub fn draw(&mut self, main: &Renderer, canvas: &Canvas, output: &Output<'_>) {
        if canvas.views.is_empty() {
            return;
        }
        self.start(Some(main.gpu().clone()));
        let Some(places) = self.places.clone() else { return };
        if self.waits.is_some() {
            let until = Instant::now() + MAKING;
            while places.lock().map(|p| p.is_none()).unwrap_or(false) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let Ok(places) = places.lock() else { return };
        let Some(places) = places.as_ref() else { return };
        // (Their renderer made aside: taken in once made, never waited for.)
        if let Some(making) = &self.making {
            match making.try_recv() {
                Ok((r, lay)) => {
                    self.renderer = Some(r);
                    self.lay.get_or_insert(lay);
                    self.making = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    eprintln!("[previews] their drawing's thread ended without it: made here");
                    self.making = None;
                }
            }
        }
        let gpu = main.gpu().clone();
        let renderer = self.renderer.get_or_insert_with(|| {
            let mut r = Renderer::new(gpu.clone(), Some(&self.records));
            r.set_looks_aside(self.looks_aside);
            r
        });
        let dressed = renderer.dress_like(main);
        let (screen_at, game_pixel) = main.screen_on_output();
        let screen = canvas.screen();
        if game_pixel <= 0.0 || screen.width == 0 || screen.height == 0 {
            return;
        }
        let (sx, sy) = (screen_at[2] / screen.width as f32, screen_at[3] / screen.height as f32);
        // (Dressed anew: every picture is drawn again when it is next shown, those of the other state too.)
        if dressed {
            for slot in &mut self.pictures {
                slot.drawn = None;
            }
        }
        let mut laid = Vec::new();
        for view in &canvas.views {
            let Some(Some(place)) = places.get(view.scene as usize) else { continue };
            let size = [view.src.width, view.src.height].map(|v| ((v as f32 * game_pixel).round() as u32).max(1));
            let i = match self.pictures.iter().position(|s| s.place == view.scene && s.src == view.src) {
                Some(i) => i,
                None => {
                    self.pictures.push(Slot { place: view.scene, src: view.src, picture: None, drawn: None });
                    self.pictures.len() - 1
                }
            };
            let slot = &mut self.pictures[i];
            let mut fresh = false;
            if slot.picture.as_ref().is_none_or(|p| [p.width, p.height] != size || p.format != output.format) {
                slot.picture = Some(Offscreen::new(&gpu, size[0], size[1], output.format));
                fresh = true;
            }
            let picture = slot.picture.as_ref().expect("made above");
            let key = engine::draw2d::View { fade: (0, false), ..*view };
            let again = fresh || slot.drawn.is_none_or(|(was, whole)| was != key || !whole);
            if again {
                let (frame, twod) = game::previews::frame_at(place, view.level);
                let window = [view.src.x, view.src.y, view.src.width, view.src.height].map(|v| v as f32);
                renderer.set_window(Some(window));
                loop {
                    let uploads = renderer.resources.uploads();
                    renderer.draw(&frame, Some(&twod), &picture.output());
                    let Some(wait) = self.waits else { break };
                    renderer.resources.wait(wait);
                    if renderer.stats().left_out == 0 || renderer.resources.uploads() == uploads {
                        break;
                    }
                }
                let whole = renderer.drawn_whole();
                slot.drawn = Some((key, whole));
            }
            let d = view.dst;
            let at = [screen_at[0] + d.x as f32 * sx, screen_at[1] + d.y as f32 * sy, d.width as f32 * sx, d.height as f32 * sy];
            laid.push((i, at));
        }
        let fade = laid.first().map(|_| canvas.views[0].fade).map_or(Fade::default(), |(level, white)| Fade { level, white });
        let pictures: Vec<Laid<'_>> = laid
            .iter()
            .filter_map(|&(i, at)| self.pictures[i].picture.as_ref().map(|p| Laid { picture: &p.view, size: [p.width, p.height], at }))
            .collect();
        self.lay.get_or_insert_with(|| Lay::new(&gpu)).pass(&gpu, output, &pictures, fade);
    }
}
