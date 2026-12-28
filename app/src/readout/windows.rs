// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The readout's Windows half: this PC's numbers (engine_machine) taken into the same boxes, in the same order.
//!
//! What differs from the Mac's:
//! - A number this PC does not tell has no box. An ordinary PC shows four: CPU, GPU, RAM and the card's watts; two or
//!   three kinds of core have a box each; the processor's watts come where Windows meters them, the whole machine's while a
//!   laptop runs on its battery. There is no neural engine's.
//! - A processor's share of full power is against the clock it is sold by (Windows tells no boost clock), and boosting it
//!   does more than that: 100 % means that much or more, never a larger number. Its real clock stands under it.
//! - Before the first reading the frame rate stands alone, as only the reading says which boxes there are.

use engine_machine::{Meter, Reading, Tier};

use super::{Colour, Faces, KEPT, Kept, POWER_FLOOR, Panel, Shares, TOTAL_FLOOR, Watts};

/// The PC's meter, as the readout's thread asks it.
pub struct Sampler(Meter);

/// The PC's meter made (most of a second's work, on the readout's thread). It reads the card this game draws on.
pub fn sampler() -> Option<Sampler> {
    let made = std::panic::catch_unwind(|| Meter::new(Some(std::process::id()), None));
    if made.is_err() {
        eprintln!("[readout] this PC's numbers cannot be read: the pictures a second alone");
    }
    made.ok().map(Sampler)
}

impl Sampler {
    pub fn get_metrics_now(&mut self) -> Result<Reading, std::convert::Infallible> {
        Ok(self.0.read())
    }
}

/// The share of full power where it is told, else of the time: never above all of it (the module's rule).
fn share(full: Option<f32>, busy: f32) -> f32 {
    full.unwrap_or(busy).clamp(0.0, 1.0)
}

/// Watts told, or none now: then none of those before stand either.
fn take(watts: &mut Watts, now: Option<f32>) {
    match now {
        Some(now) => watts.push(now),
        None => *watts = Watts::default(),
    }
}

impl Kept {
    pub(super) fn push(&mut self, r: &Reading) {
        let label = |t: &Tier| t.label.clone();
        if self.tiers.len() != r.tiers.len() {
            self.tiers = r.tiers.iter().map(|t| (label(t), Shares::default())).collect();
        }
        for ((_, shares), tier) in self.tiers.iter_mut().zip(&r.tiers) {
            shares.push(share(tier.full, tier.busy), tier.mhz.unwrap_or(0));
        }
        (self.used, self.total) = r.memory;
        self.memory.insert(0, self.used);
        self.memory.truncate(KEPT);
        if let Some(card) = &r.card {
            self.card.push(share(card.full, card.busy), card.mhz.unwrap_or(0));
            self.card_degrees.push(card.degrees);
        }
        take(&mut self.card_watts, r.card.as_ref().and_then(|c| c.watts));
        take(&mut self.processor_watts, r.processor_watts);
        take(&mut self.mac_watts, r.machine_watts);
    }

    /// The boxes there are numbers for, in macmon's order.
    pub(super) fn panels(&self, columns: usize) -> Vec<Panel> {
        let mut panels: Vec<Panel> =
            self.tiers.iter().map(|(label, shares)| shares.panel(if self.tiers.len() == 1 { "CPU".into() } else { format!("{label}-CPU") })).collect();
        if !self.card.items.is_empty() {
            panels.push(self.card.panel("GPU".into()));
        }
        if self.total > 0 {
            let load = self.used as f64 / self.total as f64;
            panels.push(Panel {
                name: "RAM".into(),
                value: format!("{:.0}%", load * 100.0),
                value_colour: Colour::load(load),
                foot: Some((format!("{:.2} GB", self.used as f64 / (1u64 << 30) as f64), Colour::Text)),
                bars: self.memory.clone(),
                full: self.total,
                colour: None,
            });
        }
        let watts = [
            ("CPU", &self.processor_watts, POWER_FLOOR, self.processor_degrees.foot()),
            ("GPU", &self.card_watts, POWER_FLOOR, self.card_degrees.foot()),
            ("Total", &self.mac_watts, TOTAL_FLOOR, None),
        ];
        panels.extend(watts.into_iter().filter(|(_, w, ..)| !w.items.is_empty()).map(|(name, w, floor, foot)| {
            let mut panel = w.panel(name, floor, foot, columns);
            // (A hundred watts and more, as macmon never meets: a decimal less, so the title fits.)
            if w.shown >= 100.0 {
                panel.value = format!("{:.1}W", w.shown);
            }
            panel
        }));
        panels
    }
}

/// Windows' own letters of even columns: Consolas (every Windows since Vista), else Lucida Console alone.
pub fn load_faces() -> Option<Faces> {
    let folder = std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("Fonts");
    let face = |file: &str| ab_glyph::FontVec::try_from_vec(std::fs::read(folder.join(file)).ok()?).ok();
    let both = |plain: &str, bold: &str| Some(Faces { plain: face(plain)?, bold: face(bold)? });
    both("consola.ttf", "consolab.ttf").or_else(|| both("lucon.ttf", "lucon.ttf"))
}

/// The thread stays as it is made: the game's own runs two steps above it (platform::win). Not lower: Windows gives a
/// lower thread nothing while others fill the processor, and it would then hold what it shares with the picture's thread
/// (the card's own locks) for as long; so held back it drew no picture in 2 seconds beside a compiler.
pub fn below_the_game() {}

#[cfg(test)]
mod tests {
    use engine_machine::Card;

    use super::*;

    fn names(kept: &Kept) -> Vec<String> {
        kept.panels(14).iter().map(|p| format!("{} {}", p.name, p.value)).collect()
    }

    #[test]
    fn a_number_the_pc_does_not_tell_has_no_box() {
        let mut kept = Kept::default();
        assert!(names(&kept).is_empty(), "nothing read yet: no boxes");
        let tier = |label: &str, full| Tier { label: label.into(), busy: 0.5, full, mhz: Some(3481), ..Tier::default() };
        let card = Card { busy: 0.2, full: Some(0.08), mhz: Some(785), watts: Some(13.0), degrees: Some(44.0), ..Card::default() };
        let mut r = Reading { tiers: vec![tier("", Some(1.2))], memory: (8 << 30, 32 << 30), card: Some(card), ..Reading::default() };
        kept.push(&r);
        assert_eq!(names(&kept), ["CPU 100%", "GPU 8%", "RAM 25%", "GPU 13.00W"], "boosting: all of the named power, never more");
        let panels = kept.panels(14);
        assert_eq!(panels[0].foot.as_ref().unwrap().0, "@ 3481 MHz");
        assert_eq!(panels[3].foot.as_ref().unwrap().0, "44°C");
        // Everything told: every box, all of them titles and feet that fit.
        r.tiers = vec![tier("E", None), tier("P", Some(0.6))];
        (r.processor_watts, r.machine_watts) = (Some(45.0), Some(130.0));
        kept.push(&r);
        assert_eq!(names(&kept), ["E-CPU 50%", "P-CPU 60%", "GPU 8%", "RAM 25%", "CPU 45.00W", "GPU 13.00W", "Total 130.0W"]);
        assert!(names(&kept).iter().all(|n| n.len() <= super::super::COLUMNS - 4), "every title fits its border");
        // The charger back in, a card that tells nothing: their boxes go.
        (r.machine_watts, r.processor_watts, r.card) = (None, None, Some(Card { busy: 0.3, ..Card::default() }));
        kept.push(&r);
        assert_eq!(names(&kept), ["E-CPU 50%", "P-CPU 60%", "GPU 30%", "RAM 25%"]);
        assert_eq!(kept.panels(14)[2].foot, None, "no clock told: none shown");
    }

    /// What this PC tells, printed to look at: cargo test -p app this_pc_is_read -- --nocapture
    #[test]
    fn this_pc_is_read() {
        let mut sampler = sampler().expect("the meter");
        let mut kept = Kept::default();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let Ok(reading) = sampler.get_metrics_now();
        kept.push(&reading);
        println!("{:?}", names(&kept));
        assert!(names(&kept).len() >= 2 && load_faces().is_some());
    }
}
