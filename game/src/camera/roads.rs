// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Camera roads: the ones near the subject, the best of them, and which one the camera takes (it keeps its road
//! unless another is clearly better, warping where a road says so). Distances to a road are measured to its box on the
//! ground, along x plus along z (negative inside it, the depth to its nearer edge).

use super::{Camera, NearRoad, RoadRef, bounds, clamp, road_flag, road_kind};
use crate::maths::wrap;
use crate::records::maps::RoadArea;

/// What `best_road` and `nearest_of_kind` measure to: the road's box, or its switch box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Check {
    Road,
    Switch,
}

impl Camera {
    /// Finds the roads whose box or switch box is within `half_width` of the subject on the ground (those for when an
    /// enemy is near, or none is, as `near_enemy` says): each with its distance from the subject, axis and priority,
    /// and its boxes.
    pub(super) fn find_near(&mut self, half_width: i32, near_enemy: bool) {
        self.near_roads.clear();
        let (x, z) = (self.subject[0], self.subject[2]);
        let (min_x, max_x) = (x.wrapping_sub(half_width), x.wrapping_add(half_width));
        let (min_z, max_z) = (z.wrapping_sub(half_width), z.wrapping_add(half_width));
        let overlaps = |(x0, x1, z0, z1): (i32, i32, i32, i32)| max_x >= x0 && x1 >= min_x && max_z >= z0 && z1 >= min_z;
        let skip = if near_enemy { road_flag::NO_ENEMY } else { road_flag::NEAR_ENEMY };
        for (place, road) in self.roads.iter().enumerate() {
            if road.flags & skip != 0 {
                continue;
            }
            let area = bounds(&road.area);
            let switch = bounds(&road.switch_area);
            if overlaps(switch) || overlaps(area) {
                let (rx0, rx1, rz0, rz1) = area;
                let axis = (rz1.wrapping_sub(rz0) < rx1.wrapping_sub(rx0)) as u8;
                let (sx0, sx1, sz0, sz1) = switch;
                let merge = road.flags & road_flag::MERGE != 0;
                let (distance, back_x, back_z) = box_distance(x, z, sx0, sx1, sz0, sz1, merge);
                self.near_roads.push(NearRoad {
                    road: RoadRef { list: self.roads_list, place },
                    axis,
                    priority: priority(road.kind) as u8,
                    distance,
                    back_x,
                    back_z,
                    area: to_area(area),
                    switch_area: to_area(switch),
                });
            }
        }
    }

    /// Picks the camera's road this frame: the best near road by switch box, unless the current one is still near and
    /// better kept (it has priority and the subject is not far out of it, or the new one is not clearly nearer, or the
    /// subject is inside it heading along it). Returns whether the change warps the camera (into a road that warps
    /// in, out of one that warps out).
    pub(super) fn choose_current(&mut self) -> bool {
        let (best, best_distance) = self.best_road(Check::Switch, self.subject[0], self.subject[2]);
        let old = self.near_roads.iter().filter(|n| n.road == self.current.road).last().copied();
        let change = |cam: &mut Camera| {
            let warp = cam.road(best.road).flags & road_flag::WARP_IN != 0
                || cam.current_road().flags & road_flag::WARP_OUT != 0;
            cam.current = best;
            warp
        };
        let Some(old) = old else {
            return change(self);
        };
        let advantage = old_road_advantage(self.road(old.road).kind);
        if (best.priority as i32) < old.priority as i32 && old.distance < advantage.wrapping_mul(2) {
            self.current = old;
            return false;
        }
        if (old.priority as i32) < best.priority as i32 && best.distance <= 0 {
            return change(self);
        }
        let old_distance = old.distance;
        let axis_heading = if old.axis == 1 { 1024 } else { 0 };
        // The subject's heading against the road's axis, either way along it: 0 to a quarter turn.
        let mut across = wrap(self.subject_heading as i32 - axis_heading);
        if across < 0 {
            across += 2048;
        }
        if across > 1024 {
            across = 2048 - across;
        }
        if best_distance >= old_distance.wrapping_sub(advantage) || (old_distance < 0 && across < 227) {
            self.current = old;
            false
        } else {
            change(self)
        }
    }

    /// The best near road for the point (`x`, `z`) (none near: the no-near road), and its distance: of the nearest
    /// event, ordinary and effect road in that order, each taken over the one so far if it has a higher priority and
    /// the point is in it or nearer, the same priority and nearer, or a lower one and nearer while the point is outside
    /// the one so far.
    pub(super) fn best_road(&self, check: Check, x: i32, z: i32) -> (NearRoad, i32) {
        let mut chosen: Option<NearRoad> = None;
        let mut chosen_distance = i32::MAX;
        let mut chosen_priority = 0;
        let (event, event_distance) = self.nearest_of_kind(check, road_kind::EVENT, x, z, false);
        let (effect, effect_distance) = self.nearest_of_kind(check, road_kind::EFFECT, x, z, false);
        let (road, road_distance) = self.nearest_of_kind(check, road_kind::ROAD, x, z, false);
        let better = |candidate: &Option<NearRoad>, distance: i32, chosen_distance: i32, chosen_priority: i32| match candidate {
            None => false,
            Some(c) if chosen_priority < c.priority as i32 => distance <= 0 || distance < chosen_distance,
            Some(c) if c.priority as i32 >= chosen_priority => distance < chosen_distance,
            Some(_) => chosen_distance > 0 && distance < chosen_distance,
        };
        if better(&event, event_distance, chosen_distance, chosen_priority) {
            chosen = event;
            chosen_distance = event_distance;
            chosen_priority = event.map_or(0, |e| e.priority as i32);
        }
        if better(&road, road_distance, chosen_distance, chosen_priority) {
            chosen = road;
            chosen_distance = road_distance;
            chosen_priority = road.map_or(0, |r| r.priority as i32);
        }
        if better(&effect, effect_distance, chosen_distance, chosen_priority) {
            chosen = effect;
            chosen_distance = effect_distance;
        }
        match chosen {
            Some(c) => (c, chosen_distance),
            None => {
                let none = NearRoad::none(&self.tables.no_near_road);
                let (x0, x1, z0, z1) = bounds(&none.area);
                let merge = self.road(none.road).flags & road_flag::MERGE != 0;
                (none, box_distance(x, z, x0, x1, z0, z1, merge).0)
            }
        }
    }

    /// The near road of kind `kind` nearest to the point (`x`, `z`) (the last of equals; only merging roads if
    /// `only_merging`), or none, and its distance (`i32::MAX` for none), to its box or switch box as `check` says.
    pub(super) fn nearest_of_kind(&self, check: Check, kind: u8, x: i32, z: i32, only_merging: bool) -> (Option<NearRoad>, i32) {
        let mut found = None;
        let mut min = i32::MAX;
        for near in &self.near_roads {
            let road = self.road(near.road);
            if road.kind == kind && (!only_merging || road.flags & road_flag::MERGE != 0) {
                let area = match check {
                    Check::Road => &near.area,
                    Check::Switch => &near.switch_area,
                };
                let (x0, x1, z0, z1) = bounds(area);
                let distance = box_distance(x, z, x0, x1, z0, z1, road.flags & road_flag::MERGE != 0).0;
                if min >= distance {
                    min = distance;
                    found = Some(*near);
                }
            }
        }
        (found, min)
    }
}

/// World-unit bounds back as a road box (16 to a metre).
fn to_area((x0, x1, z0, z1): (i32, i32, i32, i32)) -> RoadArea {
    RoadArea { min_x: (x0 >> 8) as i16, max_x: (x1 >> 8) as i16, min_z: (z0 >> 8) as i16, max_z: (z1 >> 8) as i16 }
}

/// A road kind's priority where roads overlap: event 2, effect 1, others 0.
fn priority(kind: u8) -> i32 {
    match kind {
        road_kind::EVENT => 2,
        road_kind::EFFECT => 1,
        _ => 0,
    }
}

/// How much nearer another road must be to take the camera off a road of kind `kind`: 0.15 metres off an event road,
/// 0.35 off others.
fn old_road_advantage(kind: u8) -> i32 {
    if kind == road_kind::EVENT { 614 } else { 1433 }
}

/// The distance from (`x`, `z`) to the box `min_x..max_x`, `min_z..max_z`: along x plus along z outside it; inside on
/// an axis, the depth to the nearer edge (negative), the larger depth when inside on both; 0 for inside unless
/// `can_be_negative`. With it the way back into the box on each axis (0 inside), x then z.
#[allow(clippy::too_many_arguments)]
pub(super) fn box_distance(x: i32, z: i32, min_x: i32, max_x: i32, min_z: i32, max_z: i32, can_be_negative: bool) -> (i32, i32, i32) {
    let axis = |v: i32, min: i32, max: i32| {
        if max < v {
            let d = max.wrapping_sub(v);
            (d.wrapping_neg(), d)
        } else if v < min {
            let d = min.wrapping_sub(v);
            (d, d)
        } else {
            (if v >= max.wrapping_add(min) >> 1 { v.wrapping_sub(max) } else { min.wrapping_sub(v) }, 0)
        }
    };
    let (dx, back_x) = axis(x, min_x, max_x);
    let (dz, back_z) = axis(z, min_z, max_z);
    let mut distance = if dx >= 0 {
        if dz >= 0 { dx.wrapping_add(dz) } else { dx }
    } else if dz < 0 && dz < dx {
        dx
    } else {
        dz
    };
    if !can_be_negative && distance < 0 {
        distance = 0;
    }
    (distance, back_x, back_z)
}

/// The point (`x`, `z`) held in the box `area` shrunk by a metre on each side (to its middle where it is narrower).
pub(super) fn keep_in_road(x: i32, z: i32, area: &RoadArea) -> (i32, i32) {
    let (min_x, max_x) = shrink_axis(area.min_x, area.max_x);
    let (min_z, max_z) = shrink_axis(area.min_z, area.max_z);
    (clamp(x, min_x, max_x), clamp(z, min_z, max_z))
}

/// An axis of a box (16 to a metre) shrunk by a metre each side, in world units: its middle where it is narrower.
pub(super) fn shrink_axis(min: i16, max: i16) -> (i32, i32) {
    let low = ((min as i32) << 8) + 4096;
    let high = ((max as i32) << 8) - 4096;
    if high < low {
        let middle = (low + high) >> 1;
        (middle, middle)
    } else {
        (low, high)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{data, tables};
    use super::super::{RoadList, Subject};
    use super::*;
    use crate::records::maps::CameraRoad;

    #[test]
    fn distances_to_a_box() {
        // Outside on both axes: the sum; the way back on each.
        assert_eq!(box_distance(-10, 30, 0, 20, 0, 20, true), (20, 10, -10));
        // Inside: the depth to the nearer edge, negative only when allowed.
        assert_eq!(box_distance(5, 10, 0, 20, 0, 20, true), (-5, 0, 0));
        assert_eq!(box_distance(5, 10, 0, 20, 0, 20, false), (0, 0, 0));
        // Inside on x, outside on z: the z distance.
        assert_eq!(box_distance(5, 25, 0, 20, 0, 20, true), (5, 0, -5));
        assert_eq!(keep_in_road(0, 100_000, &RoadArea { min_x: -8, max_x: 8, min_z: -64, max_z: 64 }), (0, 12288));
        assert_eq!(shrink_axis(-64, 64), (-12288, 12288));
    }

    fn road(min_x: i16, max_x: i16, kind: u8, flags: u8) -> CameraRoad {
        let area = RoadArea { min_x, max_x, min_z: -64, max_z: 64 };
        CameraRoad { switch_area: area, area, kind, flags, ..CameraRoad::default() }
    }

    fn camera(roads: &[CameraRoad]) -> Camera {
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&data(), roads, 0, &tables(), [0; 3], &mut switches, 224);
        cam
    }

    #[test]
    fn road_choice_on_map_roads() {
        // Two ordinary roads side by side (x -4..0 and 0..4 metres) and an event road far off.
        let mut cam = camera(&[road(-64, 0, 0, 0), road(0, 64, 0, road_flag::WARP_IN), road(4000, 4100, 2, 0)]);
        cam.set_subject(&Subject { position: [-8192, 0, 0], ..Subject::default() }, 0, 0);
        cam.find_near(0x14000, false);
        assert_eq!(cam.near_roads.len(), 2);
        assert_eq!(cam.near_roads[0].axis, 0);
        // On no road: the best is taken (no warp onto the first).
        assert!(!cam.choose_current());
        assert_eq!(cam.current.road, RoadRef { list: RoadList::Map, place: 0 });
        // Just across the line: the old road is kept (the new one is not 0.35 metres nearer).
        cam.set_subject(&Subject { position: [1000, 0, 0], ..Subject::default() }, 0, 0);
        cam.find_near(0x14000, false);
        assert!(!cam.choose_current());
        assert_eq!(cam.current.road.place, 0);
        // Well inside the second (its depth 1.5 metres; the old one 0.5 metres off): taken, warping in.
        cam.set_subject(&Subject { position: [2048, 0, 0], heading: 1024, ..Subject::default() }, 0, 0);
        cam.find_near(0x14000, false);
        assert!(cam.choose_current());
        assert_eq!(cam.current.road.place, 1);
    }

    #[test]
    fn road_choice_on_no_roads() {
        // A map with no roads: the no-roads road, its reference the no-near road's.
        let mut cam = camera(&[]);
        cam.set_subject(&Subject { position: [12345, 0, -999], ..Subject::default() }, 0, 0);
        cam.find_near(0x14000, false);
        assert_eq!(cam.near_roads.len(), 1);
        assert_eq!(cam.near_roads[0].road, RoadRef { list: RoadList::NoRoads, place: 0 });
        assert!(!cam.choose_current());
        assert_eq!(cam.current.road, RoadRef { list: RoadList::NoRoads, place: 0 });
        assert_eq!(cam.current_road().size, 2);
        // Roads only for an enemy near, and none near: the no-near road, its distance to its box.
        let mut cam = camera(&[road(-64, 64, 0, road_flag::NEAR_ENEMY)]);
        cam.set_subject(&Subject { position: [0, 0, 0], ..Subject::default() }, 0, 0);
        cam.find_near(0x14000, false);
        assert!(cam.near_roads.is_empty());
        let (best, distance) = cam.best_road(Check::Switch, 0, 0);
        assert_eq!(best, NearRoad::none(&tables().no_near_road));
        assert_eq!(distance, 0);
        // With an enemy near the road is found.
        cam.find_near(0x14000, true);
        assert_eq!(cam.near_roads.len(), 1);
    }

    #[test]
    fn priorities() {
        // An event road overlapping an ordinary one: inside it, the event road wins.
        let cam_roads = [road(-64, 64, 0, 0), road(-16, 16, 2, 0)];
        let mut cam = camera(&cam_roads);
        cam.set_subject(&Subject { position: [0, 0, 0], ..Subject::default() }, 0, 0);
        cam.find_near(0x14000, false);
        let (best, _) = cam.best_road(Check::Switch, 0, 0);
        assert_eq!(best.road.place, 1);
        assert_eq!(best.priority, 2);
    }
}
