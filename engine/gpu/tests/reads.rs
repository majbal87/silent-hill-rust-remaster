// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The narrowing's proof against naga itself (vendor/wgpu-hal-25.0.2/src/metal/reads.rs, vendor/wgpu-hal-25.0.2.md).
//!
//! Each program is made only for the constants its entry point reaches, as `Reads` reads them from the module. Here
//! naga is the judge, apart from that reading: for every module the renderer makes, every entry point and every
//! constant, the constant is set to two values, the module processed as the Metal device does
//! (`process_overrides`), reduced to what the entry point uses (the other entry points dropped, the functions it never
//! calls emptied, everything unused compacted away), and the two compared. A constant that changes what the entry point
//! uses must be one `Reads` keeps (else a program would be made with the module's default in its place: a stage drawn
//! the general way, or wrongly). The other constants' values are taken at their defaults and at several mixed values.
//! Also counted: the constants `Reads` keeps that naga finds make no difference (none expected).

#[path = "../../../vendor/wgpu-hal-25.0.2/src/metal/reads.rs"]
#[allow(dead_code)]
mod reads;

use std::collections::{HashMap, HashSet};

use naga::back::PipelineConstants;

/// Every module the renderer makes, by its label, as made (the same files joined in the same order).
const MODULES: &[(&str, &str)] = &[
    ("output+hdr", concat!(include_str!("../src/output.wgsl"), include_str!("../src/hdr.wgsl"))),
    ("scene", concat!(include_str!("../src/scene.wgsl"), include_str!("../src/facing.wgsl"))),
    ("output", include_str!("../src/output.wgsl")),
    ("looks", concat!(include_str!("../src/scene.wgsl"), include_str!("../src/facing.wgsl"), include_str!("../src/looks.wgsl"))),
    ("trace", include_str!("../src/trace.wgsl")),
    ("beam", include_str!("../src/beam.wgsl")),
    ("kept", include_str!("../src/kept.wgsl")),
    ("overlay", include_str!("../src/overlay.wgsl")),
    ("lay", include_str!("../src/lay.wgsl")),
    ("area", include_str!("../src/area.wgsl")),
    ("again", include_str!("../src/again.wgsl")),
    ("softened", include_str!("../src/softened.wgsl")),
    ("relit", include_str!("../src/relit.wgsl")),
    ("blur", include_str!("../src/blur.wgsl")),
    ("item", concat!(include_str!("../src/item.wgsl"), include_str!("../src/facing.wgsl"))),
];

/// What the entry point `(stage, name)` uses of `module` with `constants`, as text.
fn used(module: &naga::Module, info: &naga::valid::ModuleInfo, stage: naga::ShaderStage, name: &str, constants: &PipelineConstants) -> String {
    let (m, _) = naga::back::pipeline_constants::process_overrides(module, info, constants).expect("process_overrides");
    let mut m = m.into_owned();
    m.entry_points.retain(|ep| ep.stage == stage && ep.name == name);
    // The functions it calls, and those they call (naga calls a function only by a Call statement).
    fn calls(block: &naga::Block, into: &mut Vec<naga::Handle<naga::Function>>) {
        for s in block.iter() {
            match s {
                naga::Statement::Call { function, .. } => into.push(*function),
                naga::Statement::Block(b) => calls(b, into),
                naga::Statement::If { accept, reject, .. } => {
                    calls(accept, into);
                    calls(reject, into);
                }
                naga::Statement::Switch { cases, .. } => cases.iter().for_each(|c| calls(&c.body, into)),
                naga::Statement::Loop { body, continuing, .. } => {
                    calls(body, into);
                    calls(continuing, into);
                }
                _ => {}
            }
        }
    }
    let mut todo = Vec::new();
    calls(&m.entry_points[0].function.body, &mut todo);
    let mut reached = HashSet::new();
    while let Some(f) = todo.pop() {
        if reached.insert(f) {
            calls(&m.functions[f].body, &mut todo);
        }
    }
    for (h, f) in m.functions.iter_mut() {
        if !reached.contains(&h) {
            f.expressions = Default::default();
            f.named_expressions = Default::default();
            f.local_variables = Default::default();
            f.body = Default::default();
        }
    }
    // (compact keeps every named constant and override: their names taken off, so only the used ones stay.)
    for (_, c) in m.constants.iter_mut() {
        c.name = None;
    }
    for (_, o) in m.overrides.iter_mut() {
        o.name = None;
        o.id = None;
    }
    naga::compact::compact(&mut m);
    format!("{m:?}")
}

#[test]
fn every_stage_keeps_every_constant_it_reads() {
    let mut checked = 0usize;
    let mut missed: Vec<String> = Vec::new();
    let mut extra: Vec<String> = Vec::new();
    let mut kept_total = 0usize;
    let mut given_total = 0usize;
    let mut matters_total = 0usize;
    for (label, source) in MODULES {
        let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{label}: {e}"));
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let names: Vec<String> = module.overrides.iter().filter_map(|(_, o)| o.name.clone()).collect();
        assert_eq!(names.len(), module.overrides.len(), "{label}: every override named");
        let reads = reads::Reads::of(&module);
        // The other constants: at their defaults, and three mixes of values (each 0 or 1, by a fixed rule).
        let mixes: Vec<PipelineConstants> = std::iter::once(PipelineConstants::default())
            .chain((1..4u32).map(|seed| names.iter().enumerate().map(|(i, n)| (n.clone(), f64::from(((i as u32 * 7 + seed * 13) / 3 + seed) % 2))).collect()))
            .collect();
        for ep in &module.entry_points {
            let keeps = reads.of_entry(ep.stage, &ep.name).expect("every entry point read");
            given_total += names.len();
            kept_total += keeps.len();
            let mut matters: HashSet<&str> = HashSet::new();
            for n in &names {
                for mix in &mixes {
                    let mut a = mix.clone();
                    let mut b = mix.clone();
                    a.insert(n.clone(), 0.0);
                    b.insert(n.clone(), 1.0);
                    checked += 1;
                    if used(&module, &info, ep.stage, &ep.name, &a) != used(&module, &info, ep.stage, &ep.name, &b) {
                        matters.insert(n);
                        break;
                    }
                }
            }
            matters_total += matters.len();
            for n in &matters {
                if !keeps.contains(*n) {
                    missed.push(format!("{label} {:?} {}: {n}", ep.stage, ep.name));
                }
            }
            for n in keeps {
                if !matters.contains(n.as_str()) {
                    extra.push(format!("{label} {:?} {}: {n}", ep.stage, ep.name));
                }
            }
        }
    }
    eprintln!("reads: {checked} comparisons; constants given {given_total} (every override, every entry point), kept {kept_total}; naga finds {matters_total} make a difference");
    eprintln!("reads: kept although naga finds no difference: {} {:?}", extra.len(), extra);
    assert!(missed.is_empty(), "a stage would lose a constant it reads: {missed:#?}");
}

/// The narrowing itself: a pipeline's constants less those its entry point cannot reach, every reached one as given.
#[test]
fn narrow_keeps_what_is_reached() {
    let (_, source) = MODULES.iter().find(|(l, _)| *l == "lay").unwrap();
    let module = naga::front::wgsl::parse_str(source).unwrap();
    let reads = reads::Reads::of(&module);
    let given: PipelineConstants = [("IN_LIGHT".to_string(), 0.0), ("NOT_HERE".to_string(), 1.0)].into_iter().collect();
    let mut seen: HashMap<String, PipelineConstants> = HashMap::new();
    for ep in &module.entry_points {
        seen.insert(ep.name.clone(), reads.narrow(ep.stage, &ep.name, &given));
    }
    // lay.wgsl's fs_lay reads IN_LIGHT (the name clash the hand table missed).
    assert_eq!(seen["fs_lay"].get("IN_LIGHT"), Some(&0.0));
    assert!(seen.values().all(|c| !c.contains_key("NOT_HERE")));
    // An entry point the module lacks keeps everything.
    assert_eq!(reads.narrow(naga::ShaderStage::Fragment, "no_such_entry", &given).len(), 2);
}
