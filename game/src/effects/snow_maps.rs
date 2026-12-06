// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Each map's own rules for its snow and rain. Every map with snow or rain runs the one particle system (particles.rs)
//! with its own: whether it has snow, rain or both; how many particles (450 on map 7_s03, else 300); how far round the
//! system and how high the snow falls; the drizzle of maps 5_s00 and 6_s03; whether rain landed in water lingers;
//! whether the wind is heard; and where they are kept out (its shelters: a porch, a doorway, an awning) and the rooms
//! where they fall at all. The café's doorway keeps the snow out of the café, the street's porch keeps it from under the
//! porch's roof, and on some maps the snow falls only in a few rooms. A few maps' own steps (map 1_s06's flakes
//! spawning again as they land, map 7_s03's scene drifting past, map 5_s01's calm) are the system's, by map.
//!
//! A shelter is up to four edges (pairs of corners, x and z in 4096ths of a metre; a porch's y is its roof's height).
//! From a place, an edge's inner side is the one where the corners seen from it turn one way (the cross product of the
//! two, in 16ths, positive); a flake drawn there is drawn mirrored out across the edge's line, and a raindrop there
//! (on the maps whose rain is kept out) spawns again. Edges "in a row" make one shelter: a flake is inside only when
//! it is inside each, and the last edge moves it out.
//!
//! Facts: Version 1's maps/particles.rs:131-180 (which maps have the system, and each one's snow, rain, drizzle,
//! lingering, count, reach and height), :934-941 (where the wind is heard), :396-401 (the shelter's kinds), :661-799
//! (each map's first shelter and the shelter each frame, with the rooms where the particles go on), :801-844 (keeping a
//! place out of an edge), :1450-1478 (a resting particle near a shelter), :1560-1580 (the maps whose flakes are kept
//! out), :1673-1723 (each map's way of keeping a flake out), :1739-1760 (the maps whose rain is kept out).
//!
//! Left out, with who decided it: kind 2's flakes drawn further back in the console's depth order (and map 7_s03's
//! drawn no deeper than 64 after 7 seconds): the console sorted each primitive by one depth with no depth buffer, so a
//! flake beside a sheltering wall could be drawn over it; the renderer's depth puts each flake behind what stands in
//! front of it.

use crate::maths::Vector;

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// A map with snow or rain: each runs the particle system with its own shelters and rooms (the game's 22).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SnowMap {
    #[default]
    Map0S00,
    Map0S01,
    Map0S02,
    Map1S00,
    Map1S02,
    Map1S03,
    Map1S06,
    Map2S00,
    Map2S02,
    Map3S00,
    Map3S01,
    Map3S06,
    Map4S02,
    Map4S03,
    Map4S04,
    Map4S05,
    Map5S00,
    Map5S01,
    Map5S03,
    Map6S00,
    Map6S03,
    Map7S03,
}

/// A shelter near the camera, where the snow and rain are kept out. `kind`: 0 none; 1 one edge (on map 0_s00's and
/// 2_s00's porch sloping under the roof); 2 one edge (its flakes drawn further back by the console); 9, 10, 11 two,
/// three or four edges in a row (map 2_s00). `corners`: up to eight, in pairs, the edges; a porch's y its roof's
/// height (the game's y, down). Away from a shelter resting snow spawns again outside its diamond.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shelter {
    pub kind: u8,
    pub corners: [Vector; 8],
}

impl Shelter {
    /// Sets the shelter `kind` and the first corners' x and z (pairs of corners are its edges; the rest kept).
    fn set(&mut self, kind: u8, corners: &[(f32, f32)]) {
        self.kind = kind;
        self.set_corners(corners);
    }

    /// Sets the first corners' x and z.
    fn set_corners(&mut self, corners: &[(f32, f32)]) {
        for (corner, &(x, z)) in self.corners.iter_mut().zip(corners) {
            corner[0] = q12(x);
            corner[2] = q12(z);
        }
    }

    /// The porch of the house on the street (map 0_s00's room 3, map 2_s00's): its front edge, under a roof 4.5 m up.
    pub fn set_porch(&mut self) {
        self.set(1, &[(-5.0, 211.0), (15.0, 211.0)]);
        self.corners[0][1] = q12(-4.5);
        self.corners[1][1] = q12(-4.5);
    }
}

/// How an edge is used: a place on its inner side is moved out across it, or only noted (the next edge decides).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    MoveOut,
    TestOnly,
}

/// Keeps a place `at` (relative to the system's place `place`, x and z) out of a shelter by its edge from `start` to
/// `end` (absolute): on the edge's inner side `at`'s y is set to 0 and, with `MoveOut`, the place is mirrored across
/// the edge's line (an edge along z, same x at both ends, mirrors x; else z); otherwise its y is 1. An edge starting at
/// x -1 counts as outside.
fn keep_out(at: &mut Vector, place: Vector, start: Vector, end: Vector, how: Edge) {
    if start[0] == -1 {
        at[1] = 1;
        return;
    }
    let x = at[0].wrapping_add(place[0]);
    let z = at[2].wrapping_add(place[2]);
    let (mut nx, mut nz) = (x, z);
    let to_start_x = start[0].wrapping_sub(x) >> 4;
    let to_end_x = end[0].wrapping_sub(x) >> 4;
    let to_start_z = start[2].wrapping_sub(z) >> 4;
    let to_end_z = end[2].wrapping_sub(z) >> 4;
    if to_start_z.wrapping_mul(to_end_x) < to_start_x.wrapping_mul(to_end_z) {
        if how == Edge::MoveOut {
            // Mirrored across the line through `start`: the place's distance to it moved twice.
            let mirror = |p: i32, line: i32| {
                let twice = p.wrapping_sub(line).wrapping_abs().wrapping_mul(2);
                if line < p { p.wrapping_sub(twice) } else { p.wrapping_add(twice) }
            };
            if start[0] == end[0] {
                nx = mirror(x, start[0]);
            } else {
                nz = mirror(z, start[2]);
            }
        }
        at[1] = 0;
    } else {
        at[1] = 1;
    }
    at[0] = nx.wrapping_sub(place[0]);
    at[2] = nz.wrapping_sub(place[2]);
}

impl SnowMap {
    /// The map has snow (all but maps 1_s02, 1_s03, 4_s02 to 4_s05, 5_s00 and 6_s03).
    pub fn has_snow(self) -> bool {
        use SnowMap::*;
        !matches!(self, Map1S02 | Map1S03 | Map4S02 | Map4S03 | Map4S04 | Map4S05 | Map5S00 | Map6S03)
    }

    /// The map has rain (those, and maps 0_s00 and 6_s00 with both).
    pub fn has_rain(self) -> bool {
        use SnowMap::*;
        matches!(self, Map0S00 | Map1S02 | Map1S03 | Map4S02 | Map4S03 | Map4S04 | Map4S05 | Map5S00 | Map6S00 | Map6S03)
    }

    /// Maps 5_s00 and 6_s03's drizzle: a drop spawns a step at a time, falls slowly as a short streak (1/8 m) under a
    /// light gravity (3, not 30), drawn brighter.
    pub fn drizzle(self) -> bool {
        matches!(self, SnowMap::Map5S00 | SnowMap::Map6S03)
    }

    /// Rain landed in water goes on drifting down as a short streak once it has rested 32 steps: the rain maps but
    /// 0_s00, 1_s02 and 4_s03.
    pub fn rain_lingers(self) -> bool {
        self.has_rain() && !matches!(self, SnowMap::Map0S00 | SnowMap::Map1S02 | SnowMap::Map4S03)
    }

    /// The particles: 450 on map 7_s03, else 300.
    pub fn count(self) -> usize {
        if self == SnowMap::Map7S03 { 450 } else { 300 }
    }

    /// How far round the system snow falls, in metres (the diamond |x| + |z|): 6 on map 1_s06, 8 on map 7_s03, else
    /// 5. Rain falls within 6 everywhere.
    pub fn snow_range(self) -> i32 {
        match self {
            SnowMap::Map1S06 => 6,
            SnowMap::Map7S03 => 8,
            _ => 5,
        }
    }

    /// The height the snow spawns at (4096ths of a metre; y is down): 10 m up on map 1_s06, else 6 m.
    pub fn spawn_height(self) -> i32 {
        if self == SnowMap::Map1S06 { q12(-10.0) } else { q12(-6.0) }
    }

    /// The wind is heard on the map (its loudness following the rain): on the maps with rain, while the save's map is
    /// 0_s00, 0_s01, 1_s02, 1_s03 or 4_s02 (its numbers 0, 1, 5, 6 and 24).
    pub fn wind_heard(self, save_map: i32) -> bool {
        self.has_rain() && matches!(save_map, 0 | 1 | 5 | 6 | 24)
    }

    /// The map named `name` (its file's name in lower case), if its snow and rain run.
    pub fn of(name: &str) -> Option<SnowMap> {
        use SnowMap::*;
        Some(match name {
            "map0_s00" => Map0S00,
            "map0_s01" => Map0S01,
            "map0_s02" => Map0S02,
            "map1_s00" => Map1S00,
            "map1_s02" => Map1S02,
            "map1_s03" => Map1S03,
            "map1_s06" => Map1S06,
            "map2_s00" => Map2S00,
            "map2_s02" => Map2S02,
            "map3_s00" => Map3S00,
            "map3_s01" => Map3S01,
            "map3_s06" => Map3S06,
            "map4_s02" => Map4S02,
            "map4_s03" => Map4S03,
            "map4_s04" => Map4S04,
            "map4_s05" => Map4S05,
            "map5_s00" => Map5S00,
            "map5_s01" => Map5S01,
            "map5_s03" => Map5S03,
            "map6_s00" => Map6S00,
            "map6_s03" => Map6S03,
            "map7_s03" => Map7S03,
            _ => return None,
        })
    }

    /// The shelter as the system starts in room `room`: map 0_s00's porch, map 0_s01's café doorway, the shelters of
    /// some rooms on maps 1_s06, 2_s00, 3_s00, 3_s01, 3_s06 (none in the others) and 4_s03 (room 20; other rooms keep
    /// theirs, as do map 1_s06's), map 2_s02's corners (no shelter yet), map 5_s03's kind 2; the other maps keep theirs.
    pub fn first_shelter(self, s: &mut Shelter, room: i32) {
        use SnowMap::*;
        match self {
            Map0S00 => s.set_porch(),
            Map0S01 => s.set(1, &[(-0.30, 275.0), (-0.30, 265.0)]),
            Map1S06 => match room {
                12 => s.set(1, &[(105.5, 67.0), (105.5, 50.0)]),
                13 => s.set(1, &[(145.0, 24.0), (132.0, 24.0)]),
                9 => s.set(1, &[(55.0, 137.0), (62.0, 137.0)]),
                14 => s.set(2, &[(96.5, 15.0), (103.5, 15.0)]),
                _ => {}
            },
            Map2S00 => match room {
                38 => s.set(10, &[(120.0, 303.5), (110.0, 303.5), (128.3, 295.0), (128.3, 305.0), (111.3, 298.0), (111.3, 295.0)]),
                23 => s.set(1, &[(-186.0, 301.0), (-188.0, 301.0)]),
                37 => s.set(9, &[(121.0, 223.0), (114.0, 223.0), (128.3, 215.0), (128.3, 220.0)]),
                40 => s.set(
                    11,
                    &[(-48.0, 349.0), (-48.0, 343.0), (-39.0, 343.0), (-39.0, 349.0), (-39.0, 349.0), (-48.0, 349.0), (-48.0, 343.0), (-39.0, 343.0)],
                ),
                _ => s.kind = 0,
            },
            Map2S02 => s.set(0, &[(-31.0, -8.0), (-31.0, -11.0), (-25.5, -8.0), (-31.0, -8.0), (-25.5, -11.0), (-25.5, -8.0)]),
            Map3S00 | Map3S01 | Map3S06 => match room {
                3 => s.set(2, &[(101.5, 100.0), (101.5, 105.0)]),
                5 => s.set(1, &[(17.7, 30.0), (17.7, 17.0), (17.5, 15.0), (15.0, 15.0)]),
                8 => s.set(2, &[(63.5, 57.0), (63.5, 63.0)]),
                9 => s.set(2, &[(104.0, 56.0), (104.0, 61.5)]),
                11 => s.set(2, &[(143.8, 18.0), (143.8, 22.0)]),
                _ => s.kind = 0,
            },
            Map4S03 => {
                if room == 20 {
                    s.set(1, &[(133.0, 130.0), (133.0, 150.0)]);
                }
            }
            Map5S03 => s.kind = 2,
            _ => {}
        }
    }

    /// The shelter each step by where Harry is (`harry`, in room `room`), and whether the particles go on this step:
    /// map 0_s00's porch in room 3 past z 200; map 0_s02's rooms 2, 3 and 4 (kind 2 everywhere); on map 2_s00 the
    /// same porch, and the shelters of rooms 7, 1, 6 and 27 when Harry is near them (none elsewhere in those rooms;
    /// other rooms keep theirs); none on map 2_s02; map 5_s01's two by where Harry is; map 5_s03's rooms 7 and 8. The
    /// others keep theirs. Snow falls only in rooms 9, 12, 13 and 14 of map 1_s06, 3, 5, 8, 9 and 11 of maps 3_s00,
    /// 3_s01 and 3_s06, 7 and 8 of map 5_s03, and not in room 17 of maps 2_s02 and 4_s02; rain on map 4_s03 only in
    /// room 20: elsewhere the particles stop where they are (not moved, not drawn).
    pub fn shelter_now(self, s: &mut Shelter, room: i32, harry: Vector) -> bool {
        use SnowMap::*;
        let (x, z) = (harry[0], harry[2]);
        let within = |v: i32, low: f32, high: f32| v > q12(low) && v < q12(high);
        match self {
            Map0S00 => s.kind = (room == 3 && z > q12(200.0)) as u8,
            Map0S02 => {
                s.kind = 2;
                match room {
                    2 => s.set_corners(&[
                        (-101.5, 23.8),
                        (-101.5, 17.0),
                        (-98.5, 17.0),
                        (-98.5, 23.8),
                        (-98.5, 23.8),
                        (-101.5, 23.8),
                        (-101.5, 17.0),
                        (-98.5, 17.0),
                    ]),
                    3 => s.set_corners(&[(-145.0, 15.5), (-135.0, 15.5)]),
                    4 => s.set_corners(&[(-184.0, 23.0), (-184.0, 16.0)]),
                    _ => {}
                }
            }
            Map1S06 => return matches!(room, 9 | 12 | 13 | 14),
            Map2S00 => match room {
                3 if z > q12(200.0) => s.set_porch(),
                7 if within(x, -55.0, -33.0) && within(z, -14.0, 0.0) => {
                    s.set(10, &[(-44.5, -11.2), (-44.5, -13.0), (-43.0, -13.0), (-43.0, -11.2), (-43.0, -11.2), (-44.5, -11.2)])
                }
                7 if within(x, -90.0, -56.0) && within(z, -14.0, 0.0) => {
                    s.set(10, &[(-79.0, -10.5), (-79.0, -13.0), (-66.5, -13.0), (-66.5, -10.5), (-66.5, -10.5), (-79.0, -10.5)])
                }
                1 if within(x, -240.0, -226.0) && z > q12(136.0) => {
                    s.set(10, &[(-232.0, 151.0), (-229.0, 151.0), (-232.0, 158.0), (-232.0, 151.0), (-228.0, 151.0), (-228.0, 158.0)])
                }
                1 if x <= q12(-240.0) && z > q12(133.0) => s.set(9, &[(-251.0, 142.0), (-248.2, 142.0), (-248.2, 142.0), (-248.2, 147.0)]),
                6 if within(x, -225.0, -195.0) && within(z, -100.0, -72.0) => {
                    s.set(10, &[(-208.0, -93.0), (-208.0, -91.0), (-212.0, -91.0), (-212.0, -93.0), (-208.0, -91.0), (-212.0, -91.0)])
                }
                27 if x < q12(-275.0) && z < q12(-175.0) => {
                    s.set(10, &[(-287.0, -182.5), (-285.5, -182.5), (-285.5, -177.5), (-287.0, -177.5), (-285.5, -181.5), (-285.5, -178.4)])
                }
                3 | 7 | 1 | 6 | 27 => s.kind = 0,
                _ => {}
            },
            Map2S02 => {
                if room == 17 {
                    return false;
                }
                s.kind = 0;
            }
            Map3S00 | Map3S01 | Map3S06 => return matches!(room, 3 | 5 | 8 | 9 | 11),
            Map4S02 => return room != 17,
            Map4S03 => return room == 20,
            Map5S01 => {
                s.kind = 1;
                if within(z, -33.0, -20.0) && within(x, 13.0, 44.0) {
                    s.set_corners(&[(24.0, -19.0), (24.0, -21.5), (31.5, -21.5), (31.5, -19.0), (24.0, -21.5), (31.5, -21.5)]);
                } else if within(z, -82.0, -56.0) && within(x, 43.0, 70.0) {
                    s.set_corners(&[(58.7, -70.5), (58.7, -68.0), (54.5, -68.0), (54.5, -70.5), (54.5, -70.5), (58.7, -70.5)]);
                } else {
                    s.kind = 0;
                }
            }
            Map5S03 => {
                s.kind = 2;
                match room {
                    7 => s.set_corners(&[(55.5, 63.0), (55.5, 58.0)]),
                    8 => s.set_corners(&[(100.0, 56.5), (104.0, 56.5)]),
                    _ => return false,
                }
            }
            _ => {}
        }
        true
    }

    /// The map keeps its flakes out of its shelter (all but maps 1_s00, 6_s00 and 7_s03).
    pub fn flakes_kept_out(self) -> bool {
        !matches!(self, SnowMap::Map1S00 | SnowMap::Map6S00 | SnowMap::Map7S03)
    }

    /// The map keeps its rain out of its shelter, a drop that would fall in it spawning again (maps 0_s00, 4_s02 and
    /// 4_s03).
    pub fn rain_kept_out(self) -> bool {
        matches!(self, SnowMap::Map0S00 | SnowMap::Map4S02 | SnowMap::Map4S03)
    }

    /// A resting particle near the map's shelter stays (does not spawn again outside its diamond): all maps but 1_s00,
    /// 1_s02, 1_s03, 4_s04, 4_s05, 5_s00, 6_s00, 6_s03 and 7_s03.
    pub fn rests_by_shelter(self) -> bool {
        use SnowMap::*;
        !matches!(self, Map1S00 | Map1S02 | Map1S03 | Map4S04 | Map4S05 | Map5S00 | Map6S00 | Map6S03 | Map7S03)
    }

    /// Keeps a snowflake's place `at` (relative to the system's place `place`; its y the flake's height) out of the
    /// shelter `s` by the map's way (Harry at x `harry_x`, in room `room`): one edge (maps 0_s01, 1_s06, 5_s03 and
    /// the rest); a porch's front edge sloping below its roof (map 0_s00; map 2_s00's kind 1, which also has two, three
    /// or four edges in a row, kinds 9 to 11); three edges in a row (maps 2_s02 and 5_s01); four, or one when Harry is
    /// west of x -120 (map 0_s02); one, and a second in room 5 (maps 3_s00, 3_s01, 3_s06). With edges in a row, a place
    /// inside one (y 0) is tested by the next, and the last moves it out. `at`'s y is left as the last test's.
    pub fn keep_flake_out(self, s: &Shelter, place: Vector, at: &mut Vector, harry_x: i32, room: i32) {
        use SnowMap::*;
        let height = at[1];
        let edge = &s.corners;
        let edges = |at: &mut Vector, n: usize| {
            for i in 0..n {
                keep_out(at, place, edge[2 * i], edge[2 * i + 1], if i == n - 1 { Edge::MoveOut } else { Edge::TestOnly });
                if at[1] != 0 {
                    break;
                }
            }
        };
        let slope = |at: &mut Vector| {
            if height < edge[0][1] {
                keep_out(at, place, edge[0], edge[1], Edge::MoveOut);
            } else {
                // Below the roof: the porch's front edge slopes with the height (5/4 m out, and a quarter of it).
                let z = edge[0][2].wrapping_add(0x1400).wrapping_add(height >> 2);
                keep_out(at, place, [edge[0][0], 0, z], [edge[1][0], 0, z], Edge::MoveOut);
            }
        };
        match self {
            Map0S00 => slope(at),
            Map2S00 => match s.kind {
                1 => slope(at),
                kind @ 9..=11 => edges(at, kind as usize - 7),
                _ => {}
            },
            Map2S02 | Map5S01 => edges(at, 3),
            Map0S02 => {
                if harry_x < q12(-120.0) {
                    keep_out(at, place, edge[0], edge[1], Edge::MoveOut);
                } else {
                    edges(at, 4);
                }
            }
            Map3S00 | Map3S01 | Map3S06 => {
                keep_out(at, place, edge[0], edge[1], Edge::MoveOut);
                if room == 5 {
                    keep_out(at, place, edge[2], edge[3], Edge::MoveOut);
                }
            }
            _ => keep_out(at, place, edge[0], edge[1], Edge::MoveOut),
        }
    }

    /// Keeps a raindrop's place `at` (relative to the system's place `place`) out of the shelter's first edge: its y
    /// is 0 when it was inside (it spawns again), else 1.
    pub fn keep_drop_out(s: &Shelter, place: Vector, at: &mut Vector) {
        keep_out(at, place, s.corners[0], s.corners[1], Edge::MoveOut);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const METRE: i32 = 4096;

    #[test]
    fn keeping_out_of_the_porch() {
        let mut s = Shelter::default();
        s.set_porch();
        let place = [0; 3];
        // 1 m up, under the roof: the edge moved out to z 211 + 1.25 - 0.25 = 212 m. In front of it, outside.
        let mut at = [0, -4096, 211 * METRE];
        SnowMap::Map0S00.keep_flake_out(&s, place, &mut at, 0, 3);
        assert_eq!((at[1], at[2]), (1, 211 * METRE));
        // A metre behind it, under the porch: mirrored out across the edge's line to 211 m.
        let mut at = [0, -4096, 213 * METRE];
        SnowMap::Map0S00.keep_flake_out(&s, place, &mut at, 0, 3);
        assert_eq!((at[1], at[2]), (0, 211 * METRE));
        // Above the roof the edge is the porch's own at 211 m.
        let mut at = [0, -20000, 212 * METRE];
        SnowMap::Map0S00.keep_flake_out(&s, place, &mut at, 0, 3);
        assert_eq!((at[1], at[2]), (0, 210 * METRE));
    }

    /// The café (map 0_s01): its doorway's edge along z at x -0.30 m keeps every flake east of it (the café, Harry at
    /// its counter at x 4.6 m) mirrored out to the street, at any height; west of it the street keeps its snow.
    #[test]
    fn the_cafe_keeps_its_snow_out() {
        let mut s = Shelter::default();
        SnowMap::Map0S01.first_shelter(&mut s, 36);
        assert_eq!((s.kind, s.corners[0], s.corners[1]), (1, [-1228, 0, 275 * METRE], [-1228, 0, 265 * METRE]));
        assert!(SnowMap::Map0S01.shelter_now(&mut s, 36, [q12(4.591), 0, q12(266.996)]));
        assert_eq!(s.kind, 1, "the map keeps its shelter");
        let place = [q12(4.0), 0, q12(270.0)];
        for height in [-4 * METRE, -METRE, 0] {
            // At x 5 m (1 m east of the place): mirrored across x -0.30 to x -5.6 m.
            let mut at = [METRE, height, 0];
            SnowMap::Map0S01.keep_flake_out(&s, place, &mut at, q12(4.591), 36);
            assert_eq!((at[0] + place[0], at[1]), (-1228 - (q12(5.0) + 1228), 0));
            // At x -3 m: outside, kept.
            let mut at = [-7 * METRE, height, 0];
            SnowMap::Map0S01.keep_flake_out(&s, place, &mut at, q12(4.591), 36);
            assert_eq!((at[0] + place[0], at[1]), (-3 * METRE, 1));
        }
    }

    /// The rooms where the snow falls at all: on map 3_s00 only 3, 5, 8, 9 and 11; on map 4_s03 rain only in 20.
    #[test]
    fn the_rooms_where_it_falls() {
        let mut s = Shelter::default();
        assert!(SnowMap::Map3S00.shelter_now(&mut s, 5, [0; 3]));
        assert!(!SnowMap::Map3S00.shelter_now(&mut s, 4, [0; 3]));
        assert!(SnowMap::Map4S03.shelter_now(&mut s, 20, [0; 3]));
        assert!(!SnowMap::Map4S03.shelter_now(&mut s, 19, [0; 3]));
        assert!(!SnowMap::Map2S02.shelter_now(&mut s, 17, [0; 3]));
        // Map 0_s00: the porch only in room 3 past z 200 m, the snow falling everywhere.
        assert!(SnowMap::Map0S00.shelter_now(&mut s, 3, [0, 0, 201 * METRE]));
        assert_eq!(s.kind, 1);
        assert!(SnowMap::Map0S00.shelter_now(&mut s, 4, [0, 0, 201 * METRE]));
        assert_eq!(s.kind, 0);
    }

    /// Edges in a row (map 2_s00's kind 10, room 7's awning): a place is moved out only when inside all three.
    #[test]
    fn edges_in_a_row() {
        let mut s = Shelter::default();
        assert!(SnowMap::Map2S00.shelter_now(&mut s, 7, [q12(-44.0), 0, q12(-12.0)]));
        assert_eq!(s.kind, 10);
        // Under the awning (x -43.75, z -12.1): inside the three, mirrored across the last edge's line (z -11.2).
        let mut at = [q12(-43.75), 0, q12(-12.1)];
        SnowMap::Map2S00.keep_flake_out(&s, [0; 3], &mut at, q12(-44.0), 7);
        assert_eq!(at[1], 0);
        assert_eq!(at[2], q12(-11.2) + (q12(-11.2) - q12(-12.1)));
        // West of it (x -46): outside the first edge, kept.
        let mut at = [q12(-46.0), 0, q12(-12.1)];
        SnowMap::Map2S00.keep_flake_out(&s, [0; 3], &mut at, q12(-44.0), 7);
        assert_eq!((at[0], at[1], at[2]), (q12(-46.0), 1, q12(-12.1)));
    }

    #[test]
    fn every_map_by_name() {
        assert_eq!(SnowMap::of("map0_s01"), Some(SnowMap::Map0S01));
        assert_eq!(SnowMap::of("map7_s03"), Some(SnowMap::Map7S03));
        assert_eq!(SnowMap::of("map1_s04"), None);
    }
}
