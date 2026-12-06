// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The grounding atlas's room, kept on the drawing's thread (gpu::ground): which layer holds what, when each layer was
//! last drawn from, and the corners' places' room, so a long walk never runs out (the lead, Nov 22: the old town alone
//! needs about 33 layers of 16 MB, every room of the game about 85).
//!
//! **Layers** (`Atlas`): charts are laid on shelves in layers of `SIDE` texels a side. The atlas starts small and grows
//! by doubling up to `MOST_LAYERS` (each growth copies the layers it had once). Past that, the layer least lately drawn
//! from, holding nothing drawn this frame, is emptied whole for the new chart: what it held (rooms, still models'
//! charts, room faces charted again) is dropped and read again off the drawing's thread when it is drawn again.
//!
//! **Places** (`Blocks`): each room's and still model's run of corners' places is taken from the free runs first,
//! and given back when it is dropped, so the places stop growing once the walk has seen its largest set.
//!
//! Fixed numbers, ours: the most layers (`MOST_LAYERS`, 8 of 16 MB: the four rooms a frame draws at most, the town's
//! largest three to a layer, with the rooms walked from lately kept).

use super::SIDE;

/// The atlas's layers at most (16 MB each).
pub(super) const MOST_LAYERS: u32 = 8;

/// Rows of charts in a layer, each as tall as its tallest (a shelf).
#[derive(Clone, Debug, Default)]
pub(super) struct Shelves {
    /// Each shelf's top, height and how far along it is filled.
    rows: Vec<(u32, u32, u32)>,
    top: u32,
}

impl Shelves {
    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        for row in &mut self.rows {
            if h <= row.1 && row.2 + w <= SIDE && (h * 4 >= row.1 * 3 || row.1 <= 8) {
                let x = row.2;
                row.2 += w;
                return Some((x, row.0));
            }
        }
        if self.top + h > SIDE {
            return None;
        }
        self.rows.push((self.top, h, w));
        self.top += h;
        Some((0, self.top - h))
    }
}

/// A chart placed: its first texel and layer, the layers the atlas had before it grew for it (none: it did not), and
/// what was dropped to make room for it.
#[derive(Debug, PartialEq)]
pub(super) struct Placed<O> {
    pub at: [u32; 3],
    pub grew_from: Option<u32>,
    pub dropped: Vec<O>,
}

/// The atlas's layers: their shelves, who owns what in each, and the frame each was last drawn from.
#[derive(Debug)]
pub(super) struct Atlas<O> {
    pub layers: u32,
    most: u32,
    shelves: Vec<Shelves>,
    owners: Vec<Vec<O>>,
    drawn: Vec<u64>,
}

impl<O: Clone + PartialEq> Atlas<O> {
    /// An atlas of `layers` layers, growing to `most`.
    pub fn new(layers: u32, most: u32) -> Atlas<O> {
        let n = layers as usize;
        Atlas { layers, most: most.max(layers), shelves: vec![Shelves::default(); n], owners: vec![Vec::new(); n], drawn: vec![0; n] }
    }

    /// Room for a chart `w` by `h` texels owned by `owner`, in frame `now`: in a layer with room, else a layer more
    /// (doubling, up to the most), else the layer least lately drawn from that holds nothing drawn in `now`, emptied.
    /// None: every layer is drawn from now.
    pub fn place(&mut self, w: u32, h: u32, now: u64, owner: O) -> Option<Placed<O>> {
        if w > SIDE || h > SIDE {
            return None;
        }
        let mut placed = Placed { at: [0; 3], grew_from: None, dropped: Vec::new() };
        let at = match self.find(w, h) {
            Some(at) => at,
            None if self.layers < self.most => {
                placed.grew_from = Some(self.layers);
                let layers = (self.layers * 2).clamp(1, self.most);
                self.grow(layers);
                self.find(w, h)?
            }
            None => {
                let layer = (0..self.layers as usize).filter(|&l| self.drawn[l] < now).min_by_key(|&l| self.drawn[l])?;
                placed.dropped = std::mem::take(&mut self.owners[layer]);
                self.shelves[layer] = Shelves::default();
                let (x, y) = self.shelves[layer].place(w, h)?;
                [x, y, layer as u32]
            }
        };
        let l = at[2] as usize;
        if !self.owners[l].contains(&owner) {
            self.owners[l].push(owner);
        }
        self.drawn[l] = self.drawn[l].max(now);
        placed.at = at;
        Some(placed)
    }

    fn find(&mut self, w: u32, h: u32) -> Option<[u32; 3]> {
        self.shelves.iter_mut().enumerate().find_map(|(l, s)| s.place(w, h).map(|(x, y)| [x, y, l as u32]))
    }

    fn grow(&mut self, layers: u32) {
        let n = layers as usize;
        self.shelves.resize_with(n, Shelves::default);
        self.owners.resize_with(n, Vec::new);
        self.drawn.resize(n, 0);
        self.layers = layers;
    }

    /// Layer `layer` drawn from in frame `now`.
    pub fn drawn(&mut self, layer: u32, now: u64) {
        if let Some(d) = self.drawn.get_mut(layer as usize) {
            *d = (*d).max(now);
        }
    }

    /// `owner` dropped by its own (it owns nothing now).
    pub fn forget(&mut self, owner: &O) {
        for o in &mut self.owners {
            o.retain(|x| x != owner);
        }
    }

    /// Every layer empty (the conversion's bake, a picture at a time).
    pub fn clear(&mut self) {
        for l in 0..self.layers as usize {
            self.shelves[l] = Shelves::default();
            self.owners[l].clear();
            self.drawn[l] = 0;
        }
    }
}

/// Runs of places taken and free: a run taken from the free ones first (the first that fits), else from the end.
#[derive(Debug, Default)]
pub(super) struct Blocks {
    free: Vec<(u32, u32)>,
    pub end: u32,
}

impl Blocks {
    /// A run of `n`: its first.
    pub fn take(&mut self, n: u32) -> u32 {
        if let Some(i) = self.free.iter().position(|&(_, len)| len >= n) {
            let (start, len) = self.free[i];
            if len == n {
                self.free.remove(i);
            } else {
                self.free[i] = (start + n, len - n);
            }
            return start;
        }
        self.end += n;
        self.end - n
    }

    /// The run of `n` from `start` given back (joined with the free runs beside it).
    pub fn give(&mut self, start: u32, n: u32) {
        if n == 0 {
            return;
        }
        self.free.push((start, n));
        self.free.sort_unstable();
        let mut joined: Vec<(u32, u32)> = Vec::with_capacity(self.free.len());
        for (s, n) in self.free.drain(..) {
            match joined.last_mut() {
                Some(last) if last.0 + last.1 == s => last.1 += n,
                _ => joined.push((s, n)),
            }
        }
        // (A free run at the end shortens the places.)
        if let Some(&(s, n)) = joined.last()
            && s + n == self.end
        {
            self.end = s;
            joined.pop();
        }
        self.free = joined;
    }

    /// Nothing taken.
    pub fn clear(&mut self) {
        self.free.clear();
        self.end = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long walk past rooms the old town's size (2048 by 700 texels, three to a layer), four drawn at a time: the
    /// atlas never passes its most, each room drawn is laid, and only rooms not drawn now are dropped.
    #[test]
    fn a_long_walk_never_runs_out() {
        let mut atlas: Atlas<u32> = Atlas::new(2, MOST_LAYERS);
        let mut laid: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut dropped = 0;
        for step in 0..2000u64 {
            let now = step + 1;
            // Rooms 0, 1, 2 … walked past, four at a time, back and forth over 120 rooms.
            let first = (step / 10 % 240) as u32;
            let first = if first < 120 { first } else { 239 - first };
            let drawn: Vec<u32> = (first..first + 4).collect();
            for &r in &drawn {
                match laid.get(&r) {
                    Some(&layer) => atlas.drawn(layer, now),
                    None => {
                        let p = atlas.place(2048, 700, now, r).expect("room for a room drawn now");
                        for d in &p.dropped {
                            assert!(!drawn.contains(d), "room {d} dropped while drawn");
                            laid.remove(d);
                            dropped += 1;
                        }
                        laid.insert(r, p.at[2]);
                    }
                }
            }
            assert!(atlas.layers <= MOST_LAYERS);
        }
        assert_eq!(atlas.layers, MOST_LAYERS);
        assert!(dropped > 0, "the walk came back to rooms dropped before");
    }

    /// A layer drawn from this frame is never emptied: with every layer drawn now, there is no room.
    #[test]
    fn a_layer_drawn_now_is_kept() {
        let mut atlas: Atlas<u32> = Atlas::new(1, 1);
        assert!(atlas.place(2048, 2048, 1, 0).is_some());
        assert_eq!(atlas.place(16, 16, 1, 1), None);
        let p = atlas.place(16, 16, 2, 1).expect("the old layer emptied");
        assert_eq!(p.dropped, vec![0]);
    }

    /// Runs given back are taken again, joined with their neighbours, and the end shortens.
    #[test]
    fn places_are_taken_again() {
        let mut b = Blocks::default();
        let (a, c, d) = (b.take(10), b.take(20), b.take(5));
        assert_eq!((a, c, d, b.end), (0, 10, 30, 35));
        b.give(a, 10);
        b.give(c, 20);
        assert_eq!(b.take(25), 0, "the two runs joined");
        b.give(d, 5);
        assert_eq!(b.end, 25, "a run at the end shortens the places");
    }
}
