// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The baked shade of a room's surface carried on (engine::scene `Frame::shaded_as`; the game's map/carried.rs): a piece
//! we laid past a surface's end, its picture the surface's own mirrored at the edge. It has no bake of its own; its
//! corners' places in the atlas are the surface's, read back into its face as its picture is, so its shade is that of
//! the face it mirrors and runs on over the edge with no step. Worked from the places the surface has now (the room's
//! bake, or a face of it charted again under a still model), a few sums a corner, and written only when they moved.

use std::collections::HashMap;

use engine::scene::{Frame, MeshName, Shade};

use super::{Ground, PLACE_BYTES, RoomAt};
use crate::device::Gpu;

/// Each piece's corners' run of places, by its mesh's name: where it begins, how many.
pub(super) type Pieces = HashMap<MeshName, (u32, u32)>;

impl Ground {
    /// `rooms` (each room's places' start, in the frame's order) with those of the frame's pieces set, where the room each
    /// is a piece of has its bake laid.
    pub(super) fn shade_pieces(&mut self, gpu: &Gpu, frame: &Frame, mut rooms: Vec<u32>) -> Vec<u32> {
        for (id, shade) in &frame.shaded_as {
            let Some(r) = frame.rooms.iter().position(|room| room.id == *id) else { continue };
            let Some(&RoomAt::In { places, count, .. }) = self.rooms.get(shade.mesh.as_str()) else { continue };
            let places: Vec<[f32; 4]> = shade.corners.iter().map(|corner| self.mirrored(corner, places, count)).collect();
            let piece = &frame.rooms[r].mesh;
            let start = match self.pieces.get(piece) {
                Some(&(start, n)) if n == places.len() as u32 => {
                    for (k, place) in places.iter().enumerate() {
                        let mut bytes = [0u8; PLACE_BYTES as usize];
                        place.iter().zip(bytes.chunks_exact_mut(4)).for_each(|(v, b)| b.copy_from_slice(&v.to_le_bytes()));
                        self.set_place(start + k as u32, bytes);
                    }
                    start
                }
                _ => {
                    let n = places.len() as u32;
                    let start = self.blocks.take(n);
                    self.put_places(gpu, start, &places);
                    self.pieces.insert(piece.clone(), (start, n));
                    start
                }
            };
            rooms[r] = start;
        }
        rooms
    }

    /// The place between the surface's corners' (`corner`: each one's number and its share) of a room whose `count` places
    /// begin at `start`; never outside those corners' own (their face's chart).
    fn mirrored(&self, corner: &[(u32, f32); 4], start: u32, count: u32) -> [f32; 4] {
        let of = corner.map(|(n, share)| (self.place_of(start + n.min(count.saturating_sub(1))), share));
        let across = |k: usize| {
            let (least, most) = of.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), (p, _)| (a.min(p[k]), b.max(p[k])));
            of.iter().map(|(p, share)| p[k] * share).sum::<f32>().clamp(least, most)
        };
        [across(0), across(1), of[0].0[2], 0.0]
    }
}

/// A piece's corner that is the surface's corner `n` itself.
#[cfg(test)]
fn itself(n: u32) -> [(u32, f32); 4] {
    [(n, 1.0), (n, 0.0), (n, 0.0), (n, 0.0)]
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use engine::scene::{Id, Room, Transform};

    use super::*;

    /// A piece is shaded as the face it mirrors: its corner on the edge at the face's own place, its corner past it at the
    /// place as far back in the face, wherever the room's bake lies now; without the room's bake it has none.
    #[test]
    fn a_piece_takes_the_shade_of_the_face_it_mirrors() {
        let Ok(gpu) = Gpu::headless() else { return };
        let mut ground = Ground::new(&gpu);
        let mut frame = Frame::default();
        let room = |id: u64, mesh: &str| Room { id: Id(id), mesh: MeshName::new(mesh), world: Transform::IDENTITY, groups: vec![0] };
        frame.hand_room(room(1, "meshes/shop"));
        frame.hand_room_mended(room(2, "meshes/shop.mended"));
        // (The face's corners 4 to 7; the piece past its edge from 6 to 7: on the edge, and half its height back.)
        let half = |edge: u32, far: u32| [(edge, 0.5), (far, 0.5), (4, 0.0), (7, 0.0)];
        frame.shade_as(&Arc::new(Shade { mesh: MeshName::new("meshes/shop"), corners: vec![itself(6), itself(7), half(6, 4), half(7, 5)] }));
        let none = vec![9, u32::MAX];
        assert_eq!(ground.shade_pieces(&gpu, &frame, none.clone()), none, "the room's bake not in yet");
        let chart = |x: f32, layer: f32| -> Vec<[f32; 4]> {
            let corner = |u: f32, v: f32| [x + u * 0.1, 0.2 + v * 0.1, layer, 0.0];
            (0..4).map(|_| [0.9; 4]).chain([corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0)]).collect()
        };
        for (x, layer) in [(0.3f32, 2.0f32), (0.6, 1.0)] {
            let at = ground.blocks.take(8);
            ground.put_places(&gpu, at, &chart(x, layer));
            ground.rooms.insert("meshes/shop".into(), RoomAt::In { places: at, count: 8, layer: layer as u32 });
            let rooms = ground.shade_pieces(&gpu, &frame, none.clone());
            let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
            let places: Vec<[f32; 4]> = (0..4).map(|k| ground.place_of(rooms[1] + k)).collect();
            let want = [[x, 0.3, layer, 0.0], [x + 0.1, 0.3, layer, 0.0], [x, 0.25, layer, 0.0], [x + 0.1, 0.25, layer, 0.0]];
            assert!(places.iter().zip(want).all(|(p, w)| near(*p, w)), "{places:?}");
        }
        assert_eq!(ground.pieces.len(), 1, "one run of places, used again");
    }
}
