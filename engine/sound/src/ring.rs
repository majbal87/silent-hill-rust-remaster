// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A one-writer, one-reader ring: how each step's events reach the sound's thread, and how what it no longer uses
//! comes back, without a lock and without the sound's thread making or freeing memory.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Shared<T> {
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
    /// Items written so far (the writer's) and taken so far (the reader's), counted up forever.
    written: AtomicUsize,
    taken: AtomicUsize,
}

// The writer only writes slots the reader has given back, and the reader only reads slots the writer has finished
// (the counters' release and acquire order them), so each slot has one user at a time.
unsafe impl<T: Send> Sync for Shared<T> {}
unsafe impl<T: Send> Send for Shared<T> {}

impl<T> Drop for Shared<T> {
    fn drop(&mut self) {
        let (taken, written) = (*self.taken.get_mut(), *self.written.get_mut());
        for n in taken..written {
            let slot = &mut self.slots[n % self.slots.len()];
            unsafe { slot.get_mut().assume_init_drop() };
        }
    }
}

/// The writing end.
pub struct Writer<T> {
    shared: Arc<Shared<T>>,
}

/// The reading end.
pub struct Reader<T> {
    shared: Arc<Shared<T>>,
}

/// A ring holding up to `size` items.
pub fn ring<T: Send>(size: usize) -> (Writer<T>, Reader<T>) {
    assert!(size > 0);
    let slots = (0..size).map(|_| UnsafeCell::new(MaybeUninit::uninit())).collect();
    let shared = Arc::new(Shared { slots, written: AtomicUsize::new(0), taken: AtomicUsize::new(0) });
    (Writer { shared: shared.clone() }, Reader { shared })
}

impl<T: Send> Writer<T> {
    /// Adds `item`, or hands it back when the ring is full.
    pub fn push(&mut self, item: T) -> Result<(), T> {
        let s = &self.shared;
        let written = s.written.load(Ordering::Relaxed);
        if written - s.taken.load(Ordering::Acquire) == s.slots.len() {
            return Err(item);
        }
        unsafe { (*s.slots[written % s.slots.len()].get()).write(item) };
        s.written.store(written + 1, Ordering::Release);
        Ok(())
    }
}

impl<T: Send> Reader<T> {
    /// The oldest item, if any.
    pub fn pop(&mut self) -> Option<T> {
        let s = &self.shared;
        let taken = s.taken.load(Ordering::Relaxed);
        if taken == s.written.load(Ordering::Acquire) {
            return None;
        }
        let item = unsafe { (*s.slots[taken % s.slots.len()].get()).assume_init_read() };
        s.taken.store(taken + 1, Ordering::Release);
        Some(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::within;

    #[test]
    fn in_order_full_and_across_threads() {
        within(30, || {
            let (mut w, mut r) = ring::<u32>(3);
            assert!(w.push(1).is_ok() && w.push(2).is_ok() && w.push(3).is_ok());
            assert_eq!(w.push(4), Err(4));
            assert_eq!((r.pop(), r.pop()), (Some(1), Some(2)));
            assert!(w.push(4).is_ok());
            assert_eq!((r.pop(), r.pop(), r.pop()), (Some(3), Some(4), None));

            let (mut w, mut r) = ring::<Box<u64>>(8);
            let writer = std::thread::spawn(move || {
                for n in 0..100_000u64 {
                    let mut item = Box::new(n);
                    while let Err(back) = w.push(item) {
                        item = back;
                        std::thread::yield_now();
                    }
                }
            });
            let mut next = 0u64;
            while next < 100_000 {
                match r.pop() {
                    Some(item) => {
                        assert_eq!(*item, next);
                        next += 1;
                    }
                    None => std::thread::yield_now(),
                }
            }
            writer.join().unwrap();
            // What is left in a ring is let go with it.
            let (mut w, r) = ring::<Arc<()>>(4);
            let held = Arc::new(());
            w.push(held.clone()).unwrap();
            drop((w, r));
            assert_eq!(Arc::strong_count(&held), 1);
        });
    }
}
