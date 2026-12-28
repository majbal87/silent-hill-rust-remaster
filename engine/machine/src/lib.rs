// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The PC's own numbers on Windows, for the performance readout and for measuring the game from outside (the owner,
//! Dec 26, 2026: "port the utility macmon so it works on Windows ... is it utilizing my hardware in an efficient or
//! non-efficient manner"). The Mac's readout keeps macmon; this gives a Windows PC the same kinds of numbers.
//!
//! A share of time alone says little, because the system slows the clocks when the work is light: a light game and a
//! heavy one can both keep the card busy three quarters of the time. So each load comes twice: `busy`, the share of the
//! time, and `full`, the share of full power as macmon counts it (busy time x clock, against the full clock).
//!
//! Where each number comes from (no administrator rights, no driver of ours, nothing to install):
//! - Processor, busy: the cycles each logical processor spent idle (`QueryIdleProcessorCycleTimeEx`) against the
//!   processor's steady counter. Exact, not sampled.
//! - Processor, clock: Windows' counter "% Processor Performance" (the mean clock while working, as a share of the named
//!   clock) x the named clock (`CallNtPowerInformation`), the one it is sold by. Its boost clock is told by no
//!   call that works on every PC (AMD's never, Intel's not while Windows' memory integrity is on), so `full` is against
//!   the named clock, as Task Manager counts it, and passes 1 while the processor boosts.
//! - Processor watts: Windows' own "Energy Meter" counter, where the PC has one (Windows 11 on real hardware). Windows 10
//!   has none for an ordinary PC: none.
//! - The card's busy time, clock, memory, temperature: Windows' graphics kernel (what Task Manager reads), for any maker's
//!   card (a clock or temperature its driver does not tell is none). NVIDIA's own library, which its driver installs,
//!   adds the watts.
//! - The whole machine's watts: only a laptop running on its battery knows them.
//! - The game's own share: the cycles its threads used, its memory, its time on the card.
//!
//! What the PC does not tell is none, never zero.

#[cfg(windows)]
mod card;
#[cfg(windows)]
mod nvidia;
#[cfg(windows)]
mod processor;
#[cfg(windows)]
pub mod process;

#[cfg(windows)]
mod meter;
#[cfg(windows)]
pub use meter::Meter;

use std::time::Duration;

/// One reading: everything over the time since the reading before.
#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub over: Duration,
    /// Each logical processor, in Windows' order.
    pub cores: Vec<Core>,
    /// Each kind of core, the slowest kind first (one on most PCs, two or three on newer ones).
    pub tiers: Vec<Tier>,
    /// The processor as a whole.
    pub processor: Tier,
    pub processor_watts: Option<f32>,
    /// The whole machine, told only while a laptop runs on its battery.
    pub machine_watts: Option<f32>,
    /// Bytes in use and in all.
    pub memory: (u64, u64),
    pub card: Option<Card>,
    /// The followed process; none when none is followed or it has ended.
    pub game: Option<Game>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Core {
    /// Its kind: the place of its tier in `Reading::tiers`.
    pub tier: usize,
    pub busy: f32,
    pub mhz: Option<u32>,
}

/// A kind of processor core, or the whole processor.
#[derive(Clone, Debug, Default)]
pub struct Tier {
    /// macmon's kind of label: "E", "P" ("LP" for a third, slowest kind); empty where there is one kind.
    pub label: String,
    /// Its logical processors.
    pub count: usize,
    pub busy: f32,
    /// The mean clock while working.
    pub mhz: Option<u32>,
    /// The clock it is sold by.
    pub base_mhz: u32,
    /// The work done, as a share of all its cores working the whole time at the named clock (boosting, it can pass 1).
    pub full: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct Card {
    pub name: String,
    /// The busiest of its engines, as Task Manager counts it.
    pub busy: f32,
    /// The mean clock over the glances, and the highest it may reach.
    pub mhz: Option<u32>,
    pub top_mhz: Option<u32>,
    /// Busy time x clock against the highest clock. The speed of its memory is not in it: at rest that drops too (on a
    /// card here to a twelfth), and the same work then keeps the card busy several times as long. Two readings compare
    /// only at the same `memory_mhz`; the watts always do.
    pub full: Option<f32>,
    /// Its memory's clock now, and the highest.
    pub memory_mhz: Option<u32>,
    pub memory_top_mhz: Option<u32>,
    pub watts: Option<f32>,
    /// Its draw as a share of what the maker allows it (some makers' cards tell this and no watts).
    pub watts_share: Option<f32>,
    pub degrees: Option<f32>,
    pub fan_rpm: Option<u32>,
    /// Bytes of its own memory in use and in all, and of the PC's memory it uses.
    pub memory: (u64, u64),
    pub shared: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Game {
    /// Its share of the whole processor's time, and the same in cores.
    pub processor: f32,
    pub cores: f32,
    /// Bytes: the memory only it uses (Task Manager's figure), the card's own memory it holds.
    pub memory: u64,
    pub card_memory: u64,
    /// The share of the time the card worked for it.
    pub card: Option<f32>,
}
