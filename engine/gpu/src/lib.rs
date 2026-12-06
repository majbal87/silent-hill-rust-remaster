// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The engine's renderer (Part 8, first slice): the graphics card draws the real 3D scene the game hands over each
//! step (`engine::scene::Frame`), and the game's 2D canvas over it, with wgpu (on Metal on the Mac).
//!
//! **What reaches the card.** Meshes, pictures and skeletons by our record names (`engine::assets`), each read once
//! off the game's thread and put on the card once under a lasting id (`Resources`). Each frame only the new things are
//! written: the camera, one small record per draw (where it is, its look, which texels it draws), the characters'
//! bones, the effects' corners and the 2D corners. Corners stay in world metres with their facing to the pixel stage;
//! characters are bent by their bones in the vertex shader; nothing is turned into screen pixels on the processor.
//!
//! **Depth.** A 32-bit floating-point depth buffer, reversed (cleared to 0, nearer is greater), with no far plane and
//! nothing clamped (`camera`). The depth buffer alone decides what is in front: nothing is sorted on the processor.
//!
//! **See-through texels** (the game's own blends, per material, model, character or effect):
//! - A picture's texels carry the disc's marks: clear ones are never drawn (cut out), solid ones are drawn opaque
//!   with their depth, see-through ones are drawn after all the opaque ones with the blend, tested against the depth
//!   and never writing it.
//! - The see-through draws (average, add, subtract, add a quarter) are laid far to near, as the game draws them, each
//!   over what the ones before it left: an averaged one halves what is behind it and nothing in front. Each write is
//!   held in the console's range: a subtract at black and an add at white, by a second draw of the same shape (the
//!   acid's light over what it took away; the blood's subtracts after its light).
//!
//! **Colour** (scene.wgsl): the game's own picture, as Version 1 shows it in Full Color. Each corner's colour is worked
//! out as the game works it out (its own shade, the game's ambient light, brightest and tint, its light by the game's
//! own formula, the fog by the ramp's entry for the corner's depth) and spread across the shape; each pixel is its
//! texel's own colour (5 bits a channel, as the disc holds it) times its corner colour (128 = the texel as it is, held
//! at 255), the fog's colour laid over as the game lays it. Each write is laid by Version 1's Full Color rule (`laid`):
//! no dither and no dots; a shape the game dithers keeps its whole value, 4 lower (as light as the console's picture on
//! average), one it does not keeps its 5 bits; an averaged layer loses 4 more, a quarter-added one 12. The pictures
//! hold those whole values (the scene's over the game's white, 248 is 1; the graded picture the values themselves),
//! so the game's blends, its 3D's and its 2D's, work on the game's values, as the game's did. One rule, for the 3D and
//! the 2D alike (docs/notes/one-colour-rule.md): the 2D canvas and the Brightness Level's grey are writes laid the
//! same way (output.wgsl `laid`), a 2D average is Version 1's own on the whole values (half the sum less 4, the half
//! dropped), and only the final pass shows the values as the screen does (output.wgsl `shown`: the byte nearest
//! Version 1's line, where the console's step v is v x 8 + v / 4) and takes them into light for the output.
//!
//! **Sharp.** Textures read their own texels, nearest, at the place the depth gives; nothing is multisampled, averaged
//! down or smoothed. The picture is the output's own size, laid on it pixel for pixel; the 3D is drawn in its 4:3
//! middle (`camera::fitted`), the 2D canvas over the same 4:3 (`canvas`). What the game itself asks of the whole
//! picture is the game's and is drawn: the picture last shown behind a load's (`blur`), the step before's laid over
//! it (`relit`), a vision's softened picture (`softened`), the item view (`item_view`).
//!
//! **A place in sight** (`sight`, `Renderer::ask`): where a step asks whether a place is still in sight once everything
//! it draws is drawn (the lens flare's light: the console's white pixel read back), the step's own scene is drawn
//! again, as it is handed over, into a picture of that one pixel, which starts white at the place's depth; the game
//! reads that step's answer before its next step, waiting for the card as the game waited for its drawing.
//!
//! **Light and fog** (`lighting`): the game's light and fog values per area, the frame's first light, a character's
//! fog worked out once for the whole character as the game does; the fog's end is the game's drawing limit.
//!
//! The four questions (GUARD.md):
//! - The game's logic: none here. The game's numbers used (the projection distance and logical screen, the picture's
//!   aspect 3822/4096, its blends, its marks, its shade of 128 as the texel as it is, its light's formula) are read as
//!   the game gives them.
//! - The console's limits removed: no depth range or whole-number depth, no clamping of colour sums between layers,
//!   no sorted draw list, no screen-pixel corners, no dither's dots, no limit on things, bones, draws or pictures
//!   (buffers grow). The picture's lightness is Version 1's Full Color's, the benchmark's (`laid`).
//! - The creators' intent: the 4:3 picture the game was made for is kept unstretched (`camera`).
//!
//! Fixed numbers, who decided them: `camera` (the game's 3822/4096, the 4:3 picture, our 0.05 m near plane),
//! `AVERAGE_SHARE` 0.5 (the game's averaged blend), the order-independent weights (McGuire and Bavoil's published
//! curve, ours), the scene's 16-bit float colour and 32-bit float depth (ours: no clamped sums or depth), the game's
//! white of 248 (its 5-bit 31, eight to a step), the 4 a dithered write is laid lower and the 4 and 12 an averaged and
//! a quarter-added layer lose (Version 1's Full Color rule, the benchmark's), three read-back buffers for the pass
//! times (ours).

pub mod again;
pub mod black_level;
mod area;
mod blur;
pub mod camera;
pub mod canvas;
pub mod device;
pub mod flames;
pub mod hdr;
pub mod ground;
mod item_view;
pub mod lay;
pub mod lighting;
mod looks;
pub mod picture;
pub mod programs;
mod kept;
mod overlay;
mod relit;
mod softened;
pub mod tally;
pub mod renderer;
pub mod resources;
mod sight;
pub mod timing;

pub use black_level::BlackLevel;
pub use device::{Gpu, GpuError, Offscreen};
pub use flames::{FireLook, Flames, OwnLook};
pub use renderer::{Check, Named, Output, Renderer, Stats, Thing, Why};
pub use resources::{MeshId, PictureId, Resources, SkeletonId};
pub use overlay::{Overlay, Strip};
pub use sight::Sight;
pub use timing::PassTimes;
