// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's state structs as `engine::named::Named` (design section 2): each one's fields visited by name, nested
//! structs entered and left, lists by their length, the game's states by their names. The named-state line (U6) and
//! later the black box read `World` through this. The structs whose fields a unit still names (`Mist`, `Run`,
//! `Requests`, `Voices`, `Songs`) visit nothing until that unit adds them here. `World::data` is the game's read-only
//! tables, not state, and is not visited.

use engine::controller::{Buttons, Stick};
use engine::draw2d::{Point, TexId};
use engine::loads::LoadId;
use engine::named::{Field, Leaf, Named, Visitor};

use crate::files::{After, Entry, Queue};
use crate::input::{Input, Pad, Run, Vibration};
use crate::maths::Random;
use crate::screens::{Logos, Mist, OptionsScreen, Title};
use crate::sound::{SongPlayer, Sound, notes::Voices, requests::Requests, song::Songs};
use crate::{Clock, Fade, GameState, Options, PlayState, States, Text, World};

/// The fields of `$s` by their own names: `leaf` kinds, `named` structs, or a custom visit.
macro_rules! leaves {
    ($v:ident, $s:ident; $($kind:ident $field:ident),* $(,)?) => {
        $( $v.leaf(stringify!($field), Leaf::$kind(&mut $s.$field)); )*
    };
}

/// An enum kept by its variants' names (the match is exhaustive, so a new variant must be named here).
macro_rules! by_name {
    ($t:ident { $($variant:ident),* $(,)? }) => {
        impl $t {
            fn name(self) -> &'static str {
                match self { $($t::$variant => stringify!($variant)),* }
            }
            fn from_name(name: &str) -> Option<$t> {
                match name { $(stringify!($variant) => Some($t::$variant),)* _ => None }
            }
        }
    };
}

by_name!(GameState {
    Init, KonamiLogo, KcetLogo, MovieIntroFadeIn, AutoLoadSavegame, MovieIntroAlternate, MovieIntro, MainMenu,
    LoadSavegameScreen, MovieOpening, LoadScreen, InGame, MapEvent, ExitMovie, InventoryScreen, PaperMapScreen,
    SaveScreen, DebugMoviePlayer, Options, LoadStatusScreen, LoadMapScreen, Credits,
});
by_name!(PlayState {
    Gameplay, OptionsMenu, StatusMenu, MapScreen, Movie, LoadArea, LoadAreaNext, ReadMessage, SaveMenuOpen, SaveMenu,
    EventCall, EventSetFlag, EventPlaySound, GameOver, Paused,
});
by_name!(After { Nothing, Picture, LetGo });

/// A by-name enum field: written as its name; a name read back that is not a variant leaves the value as it was.
macro_rules! enum_field {
    ($v:ident, $name:expr, $value:expr, $t:ident) => {{
        let mut text = $value.name().to_string();
        $v.leaf($name, Leaf::Text(&mut text));
        if let Some(read) = $t::from_name(&text) {
            $value = read;
        }
    }};
}

fn nested(v: &mut dyn Visitor, name: &str, value: &mut dyn Named) {
    v.enter(name);
    value.visit(v);
    v.leave();
}

/// A fixed list of i32 (its length is the field's value; all its elements are visited).
fn i32s(v: &mut dyn Visitor, name: &str, values: &mut [i32]) {
    let mut len = values.len();
    v.list(name, &mut len);
    for value in values.iter_mut() {
        v.leaf(name, Leaf::I32(value));
    }
}

fn buttons(v: &mut dyn Visitor, name: &str, value: &mut Buttons) {
    v.leaf(name, Leaf::U32(&mut value.0));
}

fn stick(v: &mut dyn Visitor, name: &str, value: &mut Stick) {
    v.enter(name);
    v.leaf("x", Leaf::F32(&mut value.x));
    v.leaf("y", Leaf::F32(&mut value.y));
    v.leave();
}

fn point(v: &mut dyn Visitor, name: &str, value: &mut Point) {
    v.enter(name);
    v.leaf("x", Leaf::I32(&mut value.x));
    v.leaf("y", Leaf::I32(&mut value.y));
    v.leave();
}

/// A growing list of `Named` elements: a reader sets the length, then each element is visited by `item`.
fn list<T>(
    v: &mut dyn Visitor,
    name: &str,
    values: &mut Vec<T>,
    fresh: impl FnMut() -> T,
    mut item: impl FnMut(&mut dyn Visitor, &mut T),
) {
    let mut len = values.len();
    v.list(name, &mut len);
    values.resize_with(len, fresh);
    for value in values.iter_mut() {
        item(v, value);
    }
}

/// Each system's struct by its name, listed once. A system that keeps its `Named` in its own module (the save's is in
/// saves/record.rs) adds one line here; the ones below this list keep theirs in this file.
impl Named for World {
    fn visit(&mut self, v: &mut dyn Visitor) {
        nested(v, "clock", &mut self.clock);
        nested(v, "states", &mut self.states);
        nested(v, "options", &mut self.options);
        nested(v, "fade", &mut self.fade);
        nested(v, "text", &mut self.text);
        point(v, "picture_offset", &mut self.picture_offset);
        nested(v, "logos", &mut self.logos);
        nested(v, "title", &mut self.title);
        nested(v, "options_screen", &mut self.options_screen);
        nested(v, "input", &mut self.input);
        nested(v, "vibration", &mut self.vibration);
        nested(v, "sound", &mut self.sound);
        nested(v, "songs", &mut self.songs);
        nested(v, "files", &mut self.files);
        nested(v, "random", &mut self.random);
        nested(v, "save", &mut self.save);
    }
}

impl Named for Clock {
    fn visit(&mut self, v: &mut dyn Visitor) {
        let s = self;
        leaves!(v, s; U32 ticks, I32 frames, I32 uncapped_frames, I32 min_frames, I32 delta_time, I32 delta_time_raw,
            I32 gravity);
    }
}

impl Named for States {
    fn visit(&mut self, v: &mut dyn Visitor) {
        enum_field!(v, "game_state", self.game_state, GameState);
        enum_field!(v, "previous", self.previous, GameState);
        i32s(v, "steps", &mut self.steps);
        let s = &mut *self;
        leaves!(v, s; I32 state_time, I32 step_time);
        enum_field!(v, "play_state", self.play_state, PlayState);
        i32s(v, "play_steps", &mut self.play_steps);
        i32s(v, "play_step_data", &mut self.play_step_data);
        v.leaf("play_state_time", Leaf::I32(&mut self.play_state_time));
    }
}

impl Named for Options {
    fn visit(&mut self, v: &mut dyn Visitor) {
        let mut len = self.controls.len();
        v.list("controls", &mut len);
        for control in self.controls.iter_mut() {
            buttons(v, "controls", control);
        }
        let s = self;
        leaves!(v, s; I8 screen_x, I8 screen_y, Bool mono, U8 music_volume, U8 effects_volume, U8 vibration,
            U8 brightness, U8 weapon_control, U8 blood_colour, Bool auto_load, U8 extras_unlocked, Bool view_reversed,
            Bool self_view, Bool retreat_turn, Bool walk_run, Bool auto_aim, I8 more_ammo, U16 tips_seen);
    }
}

impl Named for Fade {
    fn visit(&mut self, v: &mut dyn Visitor) {
        let s = self;
        leaves!(v, s; I32 status, I32 progress, I32 previous_progress, I32 speed);
    }
}

impl Named for Text {
    fn visit(&mut self, v: &mut dyn Visitor) {
        let s = self;
        leaves!(v, s; I32 x, I32 y, I32 colour, I32 layer);
    }
}

impl Named for Logos {
    fn visit(&mut self, v: &mut dyn Visitor) {
        enum_field!(v, "next_state", self.next_state, GameState);
    }
}

impl Named for Title {
    fn visit(&mut self, v: &mut dyn Visitor) {
        let s = &mut *self;
        leaves!(v, s; I32 state, I32 selected, I32 shown, I32 attract_count, I32 difficulty_chosen, I32 saves_before);
        nested(v, "mist", &mut self.mist);
        let s = self;
        leaves!(v, s; I32 wave, I32 frames, Bool start_waited);
    }
}

impl Named for OptionsScreen {
    fn visit(&mut self, v: &mut dyn Visitor) {
        let s = self;
        leaves!(v, s; I32 main_chosen, I32 main_before, I32 extra_chosen, I32 extra_before, I32 highlight_time,
            I32 ammo_settings, I32 blood_chosen, I32 extra_entries, Bool arrow_held);
    }
}

impl Named for Input {
    fn visit(&mut self, v: &mut dyn Visitor) {
        list(v, "pads", &mut self.pads, Pad::default, |v, pad| nested(v, "pad", pad));
    }
}

impl Named for Pad {
    fn visit(&mut self, v: &mut dyn Visitor) {
        buttons(v, "held", &mut self.held);
        buttons(v, "pressed", &mut self.pressed);
        buttons(v, "released", &mut self.released);
        buttons(v, "repeated", &mut self.repeated);
        stick(v, "left", &mut self.left);
        stick(v, "right", &mut self.right);
        v.leaf("repeat_timer", Leaf::I32(&mut self.repeat_timer));
    }
}

impl Named for Vibration {
    fn visit(&mut self, v: &mut dyn Visitor) {
        list(v, "runs", &mut self.runs, Run::default, |v, run| nested(v, "run", run));
        let s = self;
        leaves!(v, s; Bool small, U8 large);
    }
}

impl Named for Sound {
    fn visit(&mut self, v: &mut dyn Visitor) {
        nested(v, "requests", &mut self.requests);
        nested(v, "voices", &mut self.voices);
    }
}

impl Named for SongPlayer {
    fn visit(&mut self, v: &mut dyn Visitor) {
        nested(v, "songs", &mut self.songs);
    }
}

impl Named for Queue {
    fn visit(&mut self, v: &mut dyn Visitor) {
        let mut len = self.entries.len();
        v.list("entries", &mut len);
        self.entries.resize(len, Entry::new(0, LoadId(0), After::Nothing));
        for entry in self.entries.iter_mut() {
            nested(v, "entry", entry);
        }
        let s = &mut *self;
        leaves!(v, s; U32 asked, U32 finished, Bool waiting, U32 asked_by_frame);
        list(v, "pictures", &mut self.pictures, || (0, TexId(0)), |v, (number, texture): &mut (u32, TexId)| {
            v.enter("picture");
            v.leaf("number", Leaf::U32(number));
            v.leaf("texture", Leaf::U32(&mut texture.0));
            v.leave();
        });
    }
}

impl Named for Entry {
    fn visit(&mut self, v: &mut dyn Visitor) {
        v.leaf("number", Leaf::U32(&mut self.number));
        v.leaf("load", Leaf::U64(&mut self.load.0));
        enum_field!(v, "after", self.after, After);
        let s = self;
        leaves!(v, s; Bool read, Bool timed, Bool free, U8 step);
        s.file.visit_field("file", v);
    }
}

impl Named for Random {
    fn visit(&mut self, v: &mut dyn Visitor) {
        v.leaf("seed", Leaf::U32(&mut self.seed));
    }
}

/// Named by U9a, U5, U8c, U8b and U8a as they name their fields.
macro_rules! not_yet_named {
    ($($t:ty),*) => { $( impl Named for $t { fn visit(&mut self, _: &mut dyn Visitor) {} } )* };
}

not_yet_named!(Mist, Run, Requests, Voices, Songs);

#[cfg(test)]
mod tests {
    use super::*;

    /// Lists every leaf's full name, and sets each i32 leaf to 7 and each text leaf to "MainMenu".
    #[derive(Default)]
    struct Names {
        path: Vec<String>,
        seen: Vec<String>,
    }

    impl Visitor for Names {
        fn leaf(&mut self, name: &str, value: Leaf<'_>) {
            let mut full = self.path.clone();
            full.push(name.to_string());
            self.seen.push(full.join("."));
            match value {
                Leaf::I32(x) => *x = 7,
                Leaf::Text(t) => *t = "MainMenu".to_string(),
                _ => {}
            }
        }
        fn enter(&mut self, name: &str) {
            self.path.push(name.to_string());
        }
        fn leave(&mut self) {
            self.path.pop();
        }
        fn list(&mut self, name: &str, len: &mut usize) {
            if name == "pads" {
                *len = 2;
            }
        }
    }

    #[test]
    fn world_is_visited_and_set_by_name() {
        let mut world = World::default();
        let mut names = Names::default();
        world.visit(&mut names);
        for name in ["clock.gravity", "states.game_state", "states.steps", "options.tips_seen", "fade.progress",
            "picture_offset.x", "title.selected", "options_screen.arrow_held", "input.pad.left.x",
            "files.finished", "random.seed", "save.health", "save.stats.continues"]
        {
            assert!(names.seen.iter().any(|seen| seen == name), "{name} not visited");
        }
        assert_eq!(world.states.game_state, GameState::MainMenu);
        assert_eq!(world.states.steps, [7, 7, 7]);
        assert_eq!(world.fade.progress, 7);
        assert_eq!(world.title.selected, 7);
        assert_eq!(world.input.pads.len(), 2);
        assert_eq!(world.input.pads[1].repeat_timer, 7);
        assert!(names.path.is_empty(), "every enter has its leave");
    }
}
