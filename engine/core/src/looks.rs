// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The new looks over the game's own light (the lead's design from the research, Nov 16; shown to the owner as
//! pictures before anything goes into his game). Three, each with its own switch; with all three off the renderer draws
//! today's picture exactly, by today's pipelines, and none of their code runs.
//!
//! - **Lighting**: the game's own light formula worked per pixel instead of per corner: the same light values, presets,
//!   holds and the flashlight's place, on rooms, models and characters. The flashlight's pool comes out round.
//! - **Shadows**: per pixel, from the frame's point light (the flashlight, the lighter, a light a script places in the
//!   world), soft as from a light of real size. A shadow takes away only the light's share, never the ambient light.
//!   None from a light from one way (the lit interiors' light: its angle jumps with the camera).
//! - **Grounding**: darkens where walls meet floors, in corners, under props and map objects, and under characters:
//!   the ambient light's share, and (its own strength) the light's share too, so it grounds in the dark places lit
//!   only by the flashlight as in the lit ones. Outdoors by day also by how much open sky a point sees. Open ground
//!   keeps exactly today's brightness, and the fog is never touched (it is laid over after).
//!
//! Every value is a key of the app's settings file (SH Studio can tune them later):
//! - `looks.lighting=on|off`, `looks.shadows=on|off`, `looks.grounding=on|off` (all off by default).
//! - `looks.lighting.beam=<%>`: how much of the light the game sends all round near the lamp Per-pixel leaves out on
//!   the rooms (default 0: the game's own; 100: only where the lamp shines; the owner, Nov 21: "It should be more like
//!   only on the place that the flashlight actually casts"). No row yet: pictures for him first.
//! - `looks.lighting.rim=<%>`: how softly Per-pixel's pool eases into its brightest (default 0: the game's hard rim).
//! - `looks.lighting.way=lamp|soft|today`: how Per-pixel throws and holds the flashlight's light (default `lamp`: as a
//!   hand lamp throws it; the owner, Nov 21, 11:09 pm: "Let's keep it at real lamp as the default, and then we can
//!   switch between them"). `soft`: the beam's middle held, its sides fading across the beam. `today`: the game's formula as it is, a hard line at Harry's sides; SH Studio's row alone offers
//!   it (the owner: "don't remove the old lighting system from SH Studio. Remove it from inside the game"). `LightWay`.
//! - `looks.shadows.size=<cm>`: the light's size, which sets how soft a shadow's edge is (default 5).
//! - `looks.shadows.strength=<%>`: how much of the light a shadow takes away (default 100).
//! - `looks.shadows.beam=on|off`: the flashlight's shadow takes only the beam's light (the light the game sends ahead of
//!   it), the light it sends all round near it left as it is (default off: the shadow takes all of the light's share).
//!   A carried light without a beam (the lighter, a gun's flash) always casts with all of its light.
//! - `looks.shadows.system=beam|cube`: how the shadows are made (default beam). `beam`: one depth picture along the
//!   light's way, out to the fog's reach, its soft edges sharper where a caster meets what it shades; the shadows of a
//!   light Harry carries taken from a point behind and above him, so his own shadow keeps a natural size. `cube`: the
//!   first system (Nov 16 morning), six depth pictures all round the light itself (kept to compare).
//! - `looks.shadows.edge=even|contact`: the beam's soft edge (default even). `even`: the same width everywhere, as
//!   Silent Hill 2 and 3 drew theirs (a fixed soft filter on a modest picture; the owner's pick, Nov 16). `contact`:
//!   sharp where a shadow meets what casts it, softer the farther it falls.
//! - `looks.shadows.harry=on|off`: Harry's own shadow from the light he carries: by the beam all of him, from the point
//!   behind and above him (on by default); by the cube his arms and what he holds, raised before the light (off by
//!   default: the owner found them distracting, Nov 16). Off: nothing of him casts from his own light. From a light
//!   placed in the world he always casts.
//! - `looks.shadows.harry.back=<m>`: how far behind Harry the beam's shadows of his own light are taken from (default
//!   2; the point rises half as much above the light): farther, his shadow smaller and nearer his own size.
//! - `looks.grounding.strength=<%>`: how much of the ambient light the grounding takes: 100 what the ray tracing
//!   works out, past it that many times as much, never past black (up to 300; open ground is never touched). Default
//!   200: plain to see in the picture (the owner chose it against 100 and against looks that spared the walls, Nov 23:
//!   "the ray tracing 200, 200 rule is better").
//! - `looks.grounding.light=<%>`: how much of a light's share the grounding takes (the flashlight's, the lighter's, a
//!   lamp's, the lit rooms' light from one way), as the strength. Default 200 (the owner, Nov 23: at 50 "when the
//!   flashlight is on them they nearly disappear, so I can't see the difference"); 0 makes it vanish. Where the place
//!   has no ambient light (the dark places) this is all it grounds.
//! - `looks.grounding.way=original|contact`: what the strengths take (the Graphics page's Grounding row; the owner, Nov
//!   23: "when I open it, it's off, original, and this"). `original` (the default): all the grounding, the shade where
//!   things meet and the sky's share together, so at 200 roofed rooms are darker as a whole. `contact`: the shade
//!   where things meet alone; the sky's share stays as ray tracing works it out whatever the strengths and is none of
//!   a carried light's or a lamp's, so rooms and flashlit walls keep more of their light. `GroundWay`.
//! - `looks.grounding.reach=<m>`: how far a wall, a prop or a step darkens what stands by it (default 1).
//! - `looks.grounding.sky=<%>`: how much the open sky a point sees counts (default 100 where the place has no light of
//!   its own: the fog by day; 0 elsewhere, where a roof would darken the whole room).
//! - `looks.grounding.characters=<%>`: the soft contact under characters (default 100).
//! - `looks.grounding.reference=on|off`: the grounding traced against the real shapes at every pixel, the yardstick for
//!   pictures (slow; off by default).
//! - A place of its own: `looks.<place>.<element>=<value>`, the place by the game's name of its map (`map3_s03`): the
//!   place takes these instead of the whole game's.

use crate::settings::Settings;

/// The looks at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub lighting: bool,
    pub shadows: bool,
    pub grounding: bool,
    /// The lighting's: how much of the light the game sends all round near the lamp is left out on surfaces (0: the
    /// game's own .. 1: the beam alone; `looks.lighting.beam`).
    pub light_beam: f32,
    /// The lighting's: how softly the pool eases into its brightest (0: the game's hard rim .. 1; `looks.lighting.rim`).
    pub light_rim: f32,
    /// The lighting's: how the flashlight's light is thrown and held (`looks.lighting.way`).
    pub light_way: LightWay,
    /// The light's size (metres).
    pub shadow_size: f32,
    /// How much of the light a shadow takes away (0 .. 1).
    pub shadow_strength: f32,
    /// The shadow takes only the beam's light (`looks.shadows.beam`).
    pub shadow_beam: bool,
    /// How the shadows are made (`looks.shadows.system`).
    pub shadow_system: ShadowSystem,
    /// The beam's soft edge (`looks.shadows.edge`).
    pub shadow_edge: ShadowEdge,
    /// Harry casts from the light he carries (`looks.shadows.harry`); none: the system's own default (`harry_casts`).
    pub shadow_harry: Option<bool>,
    /// How far behind Harry the shadows of his own light are taken from (metres; `looks.shadows.harry.back`).
    pub shadow_back: f32,
    pub ground_strength: f32,
    /// How much of a light's share the grounding takes (`looks.grounding.light`), as `ground_strength` the ambient's.
    pub ground_light: f32,
    /// What the strengths take (`looks.grounding.way`).
    pub ground_way: GroundWay,
    /// Metres.
    pub ground_reach: f32,
    /// How much the open sky counts (0 .. 1); none: the place's own default (`sky_at`).
    pub ground_sky: Option<f32>,
    pub ground_characters: f32,
    pub reference: bool,
    /// (Ours, for looking at the grounding alone: `looks.grounding.show=on`.) Each surface's pixel drawn as how much
    /// of its light the grounding leaves it, grey, nothing else.
    pub show_ground: bool,
    /// (Ours, likewise: `looks.shadows.show=on`.) Each lit pixel drawn as how much of the light reaches it, grey.
    pub show_shadow: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            lighting: false,
            shadows: false,
            grounding: false,
            light_beam: 0.0,
            light_rim: 0.0,
            light_way: LightWay::Lamp,
            shadow_size: 0.05,
            shadow_strength: 1.0,
            shadow_beam: false,
            shadow_system: ShadowSystem::Beam,
            shadow_edge: ShadowEdge::Even,
            shadow_harry: None,
            shadow_back: 2.0,
            ground_strength: 2.0,
            ground_light: 2.0,
            ground_way: GroundWay::Original,
            ground_reach: 1.0,
            ground_sky: None,
            ground_characters: 1.0,
            reference: false,
            show_ground: false,
            show_shadow: false,
        }
    }
}

impl Look {
    /// Any of the three on.
    pub fn any(&self) -> bool {
        self.lighting || self.shadows || self.grounding
    }

    /// Harry casts from the light he carries: the setting, or by default by the beam (all of him, from behind him) and
    /// not by the cube (his arms).
    pub fn harry_casts(&self) -> bool {
        self.shadow_harry.unwrap_or(self.shadow_system == ShadowSystem::Beam)
    }

    /// How much the open sky counts in a frame whose place has a light of its own (`lit`) or not: the setting, or by
    /// default all of it where there is none (the fog by day) and none where there is.
    pub fn sky_at(&self, lit: bool) -> f32 {
        self.ground_sky.unwrap_or(if lit { 0.0 } else { 1.0 })
    }

    /// One element set from its settings key (after `looks.` and the place) and value.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let on = |v: &str| match v {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err("on or off".to_string()),
        };
        let number = |v: &str, least: f32, most: f32| -> Result<f32, String> {
            v.trim().parse::<f32>().ok().filter(|x| x.is_finite()).map(|x| x.clamp(least, most)).ok_or_else(|| "a number".to_string())
        };
        match key {
            "lighting" => self.lighting = on(value)?,
            "shadows" => self.shadows = on(value)?,
            "grounding" => self.grounding = on(value)?,
            "lighting.beam" => self.light_beam = number(value, 0.0, 100.0)? / 100.0,
            "lighting.rim" => self.light_rim = number(value, 0.0, 100.0)? / 100.0,
            "lighting.way" => self.light_way = LightWay::named(value)?,
            "shadows.size" => self.shadow_size = number(value, 0.0, 100.0)? / 100.0,
            "shadows.strength" => self.shadow_strength = number(value, 0.0, 100.0)? / 100.0,
            "shadows.beam" => self.shadow_beam = on(value)?,
            "shadows.system" => {
                self.shadow_system = match value {
                    "beam" => ShadowSystem::Beam,
                    "cube" => ShadowSystem::Cube,
                    _ => return Err("beam or cube".into()),
                }
            }
            "shadows.edge" => {
                self.shadow_edge = match value {
                    "contact" => ShadowEdge::Contact,
                    "even" => ShadowEdge::Even,
                    _ => return Err("contact or even".into()),
                }
            }
            "shadows.harry" => self.shadow_harry = Some(on(value)?),
            "shadows.harry.back" => self.shadow_back = number(value, 0.0, 6.0)?,
            "grounding.strength" => self.ground_strength = number(value, 0.0, 300.0)? / 100.0,
            "grounding.light" => self.ground_light = number(value, 0.0, 300.0)? / 100.0,
            "grounding.way" => self.ground_way = GroundWay::named(value)?,
            "grounding.reach" => self.ground_reach = number(value, 0.1, 4.0)?,
            "grounding.sky" => self.ground_sky = Some(number(value, 0.0, 100.0)? / 100.0),
            "grounding.characters" => self.ground_characters = number(value, 0.0, 100.0)? / 100.0,
            "grounding.reference" => self.reference = on(value)?,
            "grounding.show" => self.show_ground = on(value)?,
            "shadows.show" => self.show_shadow = on(value)?,
            _ => return Err("no such element".into()),
        }
        Ok(())
    }
}

/// How Per-pixel throws and holds the flashlight's light (`looks.lighting.way`; the owner, Nov 21: "it feels like a
/// wall of light, especially on the sides... it should be fading a little bit naturally").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightWay {
    /// The game's formula as it is: each place's light held by itself, after its falloff from the beam: flat at the
    /// brightest right up to the plane through the lamp (a hard line at Harry's sides). SH Studio's row alone offers it.
    Today,
    /// The beam's middle held (eased), the sides taking the formula's own share of it, eased into the middle
    /// (looks.wgsl `soft_light`).
    Soft,
    /// As a hand lamp throws it: a beam brightest in its middle, fading to nothing at its sides (looks.wgsl
    /// `lamp_shade`). The flashlight alone; every other light is today's. The game's default (the owner, Nov 21).
    #[default]
    Lamp,
}

impl LightWay {
    pub fn named(value: &str) -> Result<LightWay, String> {
        match value {
            "today" => Ok(LightWay::Today),
            "soft" => Ok(LightWay::Soft),
            "lamp" => Ok(LightWay::Lamp),
            _ => Err("today, soft or lamp".into()),
        }
    }

    /// The way as the settings write it.
    pub fn name(self) -> &'static str {
        match self {
            LightWay::Today => "today",
            LightWay::Soft => "soft",
            LightWay::Lamp => "lamp",
        }
    }
}

/// What the grounding's strengths take (`looks.grounding.way`; the Graphics page's Grounding row beside Off).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroundWay {
    /// All of it: the shade where things meet and the sky's share as one (the owner's pick at 200 / 200, Nov 23).
    #[default]
    Original,
    /// The shade where things meet alone; the sky's share as it is, and for the place's own light only (looks.wgsl
    /// `looked`).
    Contact,
}

impl GroundWay {
    pub fn named(value: &str) -> Result<GroundWay, String> {
        match value {
            "original" => Ok(GroundWay::Original),
            "contact" => Ok(GroundWay::Contact),
            _ => Err("original or contact".into()),
        }
    }

    /// The way as the settings write it.
    pub fn name(self) -> &'static str {
        match self {
            GroundWay::Original => "original",
            GroundWay::Contact => "contact",
        }
    }
}

/// How the shadows are made (`looks.shadows.system`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowSystem {
    /// One depth picture along the light's way (gpu::looks `Beam`).
    Beam,
    /// Six depth pictures all round the light (the first system).
    Cube,
}

/// The beam's soft edge (`looks.shadows.edge`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowEdge {
    /// Sharp where a shadow meets its caster, softer farther away.
    Contact,
    /// The same width everywhere (Silent Hill 2 and 3).
    Even,
}

/// A place's name as the settings write it: the game's map name (`map<n>_s<nn>`).
fn is_place(word: &str) -> bool {
    word.starts_with("map") && word.contains("_s")
}

/// The looks of the whole game and each place's own keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks {
    pub general: Look,
    pub places: Vec<(String, Vec<(String, String)>)>,
}

impl Looks {
    pub fn from_settings(settings: &Settings) -> Looks {
        let mut looks = Looks::default();
        for (key, value) in settings.under("looks.") {
            let key = &key["looks.".len()..];
            match key.split_once('.') {
                Some((place, rest)) if is_place(place) => {
                    if let Err(e) = Look::default().set(rest, value) {
                        eprintln!("[settings] looks.{key}={value}: {e}");
                        continue;
                    }
                    match looks.places.iter_mut().find(|(p, _)| p == place) {
                        Some((_, keys)) => keys.push((rest.to_string(), value.to_string())),
                        None => looks.places.push((place.to_string(), vec![(rest.to_string(), value.to_string())])),
                    }
                }
                _ => {
                    if let Err(e) = looks.general.set(key, value) {
                        eprintln!("[settings] looks.{key}={value}: {e}");
                    }
                }
            }
        }
        looks
    }

    /// The looks at `place` (the game's map name).
    pub fn at(&self, place: &str) -> Look {
        let mut look = self.general;
        if let Some((_, keys)) = self.places.iter().find(|(p, _)| p == place) {
            for (k, v) in keys {
                let _ = look.set(k, v);
            }
        }
        look
    }

    /// Some place, or the whole game, has a look on.
    pub fn any(&self) -> bool {
        self.general.any() || self.places.iter().any(|(p, _)| self.at(p).any())
    }

    /// Some place, or the whole game, has the baked grounding on.
    pub fn grounds(&self) -> bool {
        let on = |l: &Look| l.grounding && !l.reference;
        on(&self.general) || self.places.iter().any(|(p, _)| on(&self.at(p)))
    }

    /// The looks of the game he plays, by the Graphics page's two rows of them (engine::picture `lighting`, `light_way`
    /// and `grounding`): with `lighting` (Per-pixel; the owner, Nov 20) the lighting with its own behaviour (the
    /// `lighting.` keys) and the row's way; with `grounding` (the owner, Nov 22: "the grounding effects in the game...
    /// a switch on and off inside the game") the grounding by the file's numbers (`grounding.strength`, `.light`,
    /// `.reach`, `.sky`, `.characters`) and the row's way (none: the row Off); each the whole game's but where a place of its own sets it (SH Studio's Light &
    /// Shadows page). Never the shadows, whatever the file says (parked: the owner, Nov 20), and never the grounding's
    /// yardstick or its grey picture (`grounding.reference`, `grounding.show`): nothing is traced while playing (the
    /// owner, Nov 22: "in the game itself, there is no ray tracing for the grounding effects"). Both off: every look off.
    pub fn in_game(&self, lighting: bool, way: LightWay, grounding: Option<GroundWay>) -> Looks {
        let kept = |k: &str| {
            let of = |look: &str| k == look || k.strip_prefix(look).is_some_and(|rest| rest.starts_with('.'));
            (lighting && of("lighting")) || (grounding.is_some() && of("grounding") && k != "grounding.reference" && k != "grounding.show")
        };
        let places = self
            .places
            .iter()
            .filter_map(|(place, keys)| {
                let own: Vec<(String, String)> = keys.iter().filter(|(k, _)| kept(k)).cloned().collect();
                (!own.is_empty()).then(|| (place.clone(), own))
            })
            .collect();
        let g = &self.general;
        let mut general = Look::default();
        if lighting {
            general = Look { lighting: true, light_beam: g.light_beam, light_rim: g.light_rim, light_way: way, ..general };
        }
        if let Some(ground_way) = grounding {
            general = Look {
                grounding: true,
                ground_strength: g.ground_strength,
                ground_light: g.ground_light,
                ground_way,
                ground_reach: g.ground_reach,
                ground_sky: g.ground_sky,
                ground_characters: g.ground_characters,
                ..general
            };
        }
        Looks { general, places }
    }

    /// The game's looks with the grounding off (`in_game`): SH Studio's pages call it for the game as it was before the
    /// Grounding row.
    pub fn lighting_only(&self, on: bool, way: LightWay) -> Looks {
        self.in_game(on, way, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_by_default_and_places_override() {
        let path = std::env::temp_dir().join(format!("looks-keys-{}.txt", std::process::id()));
        std::fs::write(&path, "looks.shadows=on\nlooks.shadows.size=8\nlooks.map3_s03.grounding=on\nlooks.map3_s03.shadows=off\n").unwrap();
        let looks = Looks::from_settings(&Settings::open(&path));
        let _ = std::fs::remove_file(&path);
        assert!(!Looks::default().any());
        assert!(looks.general.shadows && !looks.general.lighting && !looks.general.grounding);
        assert_eq!(looks.general.shadow_size, 0.08);
        let at = looks.at("map3_s03");
        assert!(at.grounding && !at.shadows && at.shadow_size == 0.08);
        assert_eq!(looks.at("map0_s00"), looks.general);
        assert_eq!((looks.general.sky_at(false), looks.general.sky_at(true)), (1.0, 0.0));
        assert_eq!(looks.general.shadow_system, ShadowSystem::Beam);
        let mut l = Look::default();
        l.set("shadows.system", "cube").unwrap();
        l.set("shadows.harry", "off").unwrap();
        l.set("shadows.harry.back", "1.5").unwrap();
        assert!(l.shadow_system == ShadowSystem::Cube && !l.harry_casts() && l.shadow_back == 1.5);
        assert!(Look::default().harry_casts() && !Look { shadow_system: ShadowSystem::Cube, ..Look::default() }.harry_casts());
        assert!(l.set("shadows.system", "other").is_err());
    }

    /// The game's looks: the lighting alone (a place's own lighting kept), never the shadows or the grounding; off,
    /// nothing at all.
    #[test]
    fn the_game_takes_the_lighting_alone() {
        let path = std::env::temp_dir().join(format!("looks-game-{}.txt", std::process::id()));
        std::fs::write(&path, "looks.lighting=off\nlooks.shadows=on\nlooks.grounding=on\nlooks.map3_s03.lighting=off\nlooks.map3_s03.shadows=on\nlooks.map0_s00.grounding=on\n").unwrap();
        let file = Looks::from_settings(&Settings::open(&path));
        let _ = std::fs::remove_file(&path);
        assert!(!file.lighting_only(false, LightWay::Soft).any());
        let game = file.lighting_only(true, LightWay::default());
        assert_eq!(game.at("map1_s02"), Look { lighting: true, ..Look::default() });
        assert!(!game.at("map3_s03").any(), "a place SH Studio set off stays off; its shadows never");
        assert_eq!(game.at("map0_s00"), Look { lighting: true, ..Look::default() });
        assert_eq!(game.places.len(), 1);
    }

    /// The lighting's own behaviour: today's picture by default; the game takes it with the lighting, a place's own too.
    #[test]
    fn the_lightings_behaviour_goes_with_the_lighting() {
        assert_eq!((Look::default().light_beam, Look::default().light_rim), (0.0, 0.0));
        let path = std::env::temp_dir().join(format!("looks-behaviour-{}.txt", std::process::id()));
        std::fs::write(&path, "looks.lighting.beam=25\nlooks.lighting.rim=40\nlooks.shadows=on\nlooks.map3_s03.lighting.rim=0\n").unwrap();
        let file = Looks::from_settings(&Settings::open(&path));
        let _ = std::fs::remove_file(&path);
        let game = file.lighting_only(true, LightWay::default());
        assert_eq!(game.at("map1_s02"), Look { lighting: true, light_beam: 0.25, light_rim: 0.4, ..Look::default() });
        assert_eq!(game.at("map3_s03"), Look { lighting: true, light_beam: 0.25, light_rim: 0.0, ..Look::default() });
        assert!(!file.lighting_only(false, LightWay::Soft).any());
    }

    /// The lighting's way: the lamp by default; the game takes the picture's way (its Lighting row) with the lighting, a
    /// place's own too.
    #[test]
    fn the_lightings_way_goes_with_the_lighting() {
        assert_eq!(Look::default().light_way, LightWay::Lamp);
        assert!(Look::default().set("lighting.way", "other").is_err());
        for (name, way) in [("soft", LightWay::Soft), ("lamp", LightWay::Lamp), ("today", LightWay::Today)] {
            assert_eq!((LightWay::named(name), way.name()), (Ok(way), name));
            let path = std::env::temp_dir().join(format!("looks-way-{name}-{}.txt", std::process::id()));
            std::fs::write(&path, "looks.map3_s03.lighting.way=today\n").unwrap();
            let file = Looks::from_settings(&Settings::open(&path));
            let _ = std::fs::remove_file(&path);
            let game = file.lighting_only(true, way);
            assert_eq!(game.at("map1_s02"), Look { lighting: true, light_way: way, ..Look::default() });
            assert_eq!(game.at("map3_s03"), Look { lighting: true, light_way: LightWay::Today, ..Look::default() });
        }
    }

    /// The game's grounding (its Grounding row): the file's numbers, a place's own too; off, exactly the game without it;
    /// never the shadows, the yardstick or the grey picture, whatever the file says, nor a place's own grounding with
    /// the row off.
    #[test]
    fn the_game_takes_the_grounding_by_its_row() {
        let path = std::env::temp_dir().join(format!("looks-grounding-{}.txt", std::process::id()));
        std::fs::write(
            &path,
            "looks.grounding=on\nlooks.grounding.strength=200\nlooks.grounding.light=150\nlooks.grounding.reach=1.5\nlooks.grounding.sky=55\nlooks.grounding.characters=80\nlooks.grounding.reference=on\nlooks.grounding.show=on\nlooks.shadows=on\nlooks.shadows.show=on\nlooks.lighting.rim=40\nlooks.map3_s03.grounding.reach=0.5\nlooks.map3_s03.grounding.reference=on\nlooks.map3_s03.grounding.show=on\nlooks.map3_s03.shadows=on\nlooks.map0_s00.grounding=off\nlooks.map1_s01.grounding=on\nlooks.map1_s01.lighting=on\n",
        )
        .unwrap();
        let file = Looks::from_settings(&Settings::open(&path));
        let _ = std::fs::remove_file(&path);
        assert!(file.general.reference && file.general.show_ground && file.general.shadows, "the file has them all");
        // Off: exactly the game before the row, with the lighting on or off.
        for (on, way) in [(true, LightWay::Lamp), (true, LightWay::Soft), (false, LightWay::Lamp)] {
            let game = file.in_game(on, way, None);
            assert_eq!(game, file.lighting_only(on, way));
            assert!(!game.general.grounding && !game.at("map1_s01").grounding, "a place's own grounding with the row off: none");
            assert_eq!(game.at("map1_s01").lighting, on, "nor a place's own lighting with the lighting off");
        }
        let grounding = Look {
            grounding: true,
            ground_strength: 2.0,
            ground_light: 1.5,
            ground_reach: 1.5,
            ground_sky: Some(0.55),
            ground_characters: 0.8,
            ..Look::default()
        };
        // On with the lighting Original: the grounding alone, the file's numbers.
        let game = file.in_game(false, LightWay::Lamp, Some(GroundWay::Original));
        assert_eq!(game.at("map2_s00"), grounding);
        assert_eq!(game.at("map3_s03"), Look { ground_reach: 0.5, ..grounding }, "a place's own number");
        assert!(!game.at("map0_s00").any(), "a place SH Studio set off stays off");
        assert_eq!(game.at("map1_s01"), grounding, "a place's own lighting needs the lighting row");
        // On with Per-pixel: both, each with its own numbers.
        let game = file.in_game(true, LightWay::Soft, Some(GroundWay::Contact));
        let both = Look { lighting: true, light_rim: 0.4, light_way: LightWay::Soft, ground_way: GroundWay::Contact, ..grounding };
        assert_eq!(game.at("map2_s00"), both);
        assert_eq!(game.at("map3_s03"), Look { ground_reach: 0.5, ..both });
        assert_eq!(game.at("map0_s00"), Look { grounding: false, ..both });
        // Never traced, never grey, never shadows: anywhere, whatever the file says.
        for place in ["map2_s00", "map3_s03", "map0_s00", "map1_s01"] {
            let l = game.at(place);
            assert!(!l.reference && !l.show_ground && !l.shadows && !l.show_shadow, "{place}");
        }
    }
}
