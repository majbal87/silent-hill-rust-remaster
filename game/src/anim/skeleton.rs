// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A model's skeleton (translation anim/skeleton.rs): its nodes, each a part of the model's file and the bone it is
//! drawn with, in the file's drawing order; parts shown and hidden. Drawing it is the scene's (decision CHARS-DRAW).
//!
//! Which parts a rule works on is a list of numbers: a part, `RUN` then n (every part after the one before, up to n),
//! `END` (the list's end).

/// A part list's end and a run of parts (skeleton.rs:21-22).
pub const END: i8 = -2;
pub const RUN: i8 = -3;

/// What a skeleton needs of a model's file: its parts, the order they are drawn in (a part number at each place), and
/// the first two letters of each part's name.
pub trait Parts {
    fn count(&self) -> usize;
    fn draw_order(&self, place: usize) -> i32;
    fn name(&self, part: usize) -> [u8; 2];
}

/// A node: the part of the model's file it draws, the bone it is drawn with, whether the part is hidden, and whether it
/// is drawn with no turn (the view's rotation cleared: skeleton.rs:307-314).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub part: i32,
    pub bone: i8,
    pub hidden: bool,
    pub no_rotation: bool,
}

/// A model's skeleton: its nodes, how many have a part so far, whether it is drawn, and its nodes in drawing order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Skeleton {
    pub nodes: Vec<Node>,
    pub assigned: usize,
    pub drawn: bool,
    pub draw_order: Vec<usize>,
}

/// The parts of a part list in turn, to its end (skeleton.rs:61-79). A run continues from the part before it; a list
/// begins with none before (the game's lists never begin with a run).
pub fn parts(list: &[i8]) -> impl Iterator<Item = i8> + '_ {
    let entry = |at: usize| list.get(at).copied().unwrap_or(END);
    let (mut at, mut last) = (0, -1i8);
    std::iter::from_fn(move || {
        if entry(at) != RUN {
            last = entry(at);
            at += 1;
        } else {
            // In a run (`RUN`, n): the part after the last; at n - 1 the list moves on to n, the next part.
            last = last.wrapping_add(1);
            if last as i32 >= entry(at + 1) as i32 - 1 {
                at += 1;
            }
        }
        (last != END).then_some(last)
    })
}

impl Skeleton {
    /// Set up over `count` nodes (those it has kept, the new ones cleared): none given a part, drawn, no drawing order,
    /// every node shown (skeleton.rs:85-92).
    pub fn init(&mut self, count: usize) {
        self.nodes.resize(count, Node::default());
        self.assigned = 0;
        self.drawn = true;
        self.draw_order.clear();
        self.clear_flags();
    }

    /// Every node shown, with its turn (skeleton.rs:97-104).
    pub fn clear_flags(&mut self) {
        for node in &mut self.nodes {
            node.hidden = false;
            node.no_rotation = false;
        }
    }

    /// Gives the skeleton every part of the model's file, one node each, in order, linked in drawing order, hidden
    /// (skeleton.rs:110-129).
    pub fn assign_parts(&mut self, file: &dyn Parts) {
        let list: &[i8] = match file.count() {
            0 => &[END],
            1 => &[0, END],
            n => &[0, RUN, (n - 1) as i8, END],
        };
        self.assign_list(file, list, false);
    }

    /// Gives the next nodes (after those it has when `keep`, else from the first) the parts of `list`, links them
    /// after the drawing order's last in the file's drawing order, and hides every node (skeleton.rs:135-150).
    pub fn assign_list(&mut self, file: &dyn Parts, list: &[i8], keep: bool) {
        if !keep {
            self.assigned = 0;
            self.draw_order.clear();
        }
        let first = self.assigned;
        for part in parts(list) {
            if self.nodes.len() <= self.assigned {
                self.nodes.resize(self.assigned + 1, Node::default());
            }
            self.nodes[self.assigned].part = part as i32;
            self.assigned += 1;
        }
        // Each place of the file's drawing order in turn, the new nodes drawing that part (skeleton.rs:172-191).
        for place in 0..file.count() {
            let wanted = file.draw_order(place);
            for node in first..self.assigned {
                if self.nodes[node].part == wanted {
                    self.draw_order.push(node);
                }
            }
        }
        self.show_all(false);
    }

    /// Numbers each node in drawing order with the bone its part's name starts with (two digits, "00" to "99"; 0 if
    /// not: skeleton.rs:197-207).
    pub fn number_bones_by_name(&mut self, file: &dyn Parts) {
        for &node in &self.draw_order {
            let name = file.name(self.nodes[node].part as usize);
            let ones = (name[1] as u32).wrapping_sub(b'0' as u32);
            let tens = name[0] as i32 - b'0' as i32;
            let bone = if ones < 10 && (0..10).contains(&tens) { tens * 10 + ones as i32 } else { 0 };
            self.nodes[node].bone = bone as i8;
        }
    }

    /// Every node's part shown or hidden (skeleton.rs:212-219).
    pub fn show_all(&mut self, show: bool) {
        for node in &mut self.nodes {
            node.hidden = !show;
        }
    }

    /// The parts of `list` (node numbers) shown or hidden (skeleton.rs:224-231).
    pub fn show_parts(&mut self, list: &[i8], show: bool) {
        for part in parts(list) {
            if let Some(node) = usize::try_from(part).ok().and_then(|i| self.nodes.get_mut(i)) {
                node.hidden = !show;
            }
        }
    }

    /// The nodes to draw, in drawing order: those shown (skeleton.rs:304-305).
    pub fn shown(&self) -> impl Iterator<Item = &Node> + '_ {
        self.draw_order.iter().map(|&n| &self.nodes[n]).filter(|n| !n.hidden)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of three parts named "01x", "zz", "12", drawn 2, 0, 1.
    struct File;
    impl Parts for File {
        fn count(&self) -> usize {
            3
        }
        fn draw_order(&self, place: usize) -> i32 {
            [2, 0, 1][place]
        }
        fn name(&self, part: usize) -> [u8; 2] {
            [*b"01", *b"zz", *b"12"][part]
        }
    }

    /// A run gives every part after the one before up to its end: 0, run to 4, then 7, 9.
    #[test]
    fn part_lists() {
        assert_eq!(parts(&[0, RUN, 4, END]).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
        assert_eq!(parts(&[2, RUN, 5, 7, 9, END]).collect::<Vec<_>>(), [2, 3, 4, 5, 7, 9]);
        assert_eq!(parts(&[END]).count(), 0);
        assert_eq!(parts(&[0, END]).collect::<Vec<_>>(), [0]);
    }

    /// The parts given in order, linked in the file's drawing order, hidden; numbered by name; shown by list.
    #[test]
    fn assign_and_show() {
        let mut s = Skeleton::default();
        s.init(56);
        assert!(s.drawn);
        s.assign_parts(&File);
        assert_eq!(s.assigned, 3);
        assert_eq!(s.draw_order, [2, 0, 1]);
        assert!(s.nodes.iter().all(|n| n.hidden));
        s.number_bones_by_name(&File);
        assert_eq!([s.nodes[0].bone, s.nodes[1].bone, s.nodes[2].bone], [1, 0, 12]);
        s.show_all(true);
        s.show_parts(&[0, END], false);
        assert_eq!(s.shown().map(|n| n.part).collect::<Vec<_>>(), [2, 1]);
        // Kept: more nodes after the three, linked after them.
        s.assign_list(&File, &[1, END], true);
        assert_eq!((s.assigned, s.draw_order.clone()), (4, vec![2, 0, 1, 3]));
        s.init(56);
        assert_eq!((s.assigned, s.draw_order.len(), s.nodes[0].hidden), (0, 0, false));
    }
}
