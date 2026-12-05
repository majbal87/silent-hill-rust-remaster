//! The Remaster's one addition to this folder besides the lock (vendor/wgpu-hal-25.0.2.md): each program made only
//! for the pipeline-overridable constants its entry point reaches.
//!
//! wgpu 25 gives naga every constant a pipeline names and writes the whole module (every function, every constant) into
//! each program's Metal text, so a constant a stage never reads still changes its text, and Metal compiles it again for
//! each value. wgpu 26 and later reduce the module to the one entry point before the constants are put in
//! (naga::back::pipeline_constants::process_overrides with an entry point, then `compact`), so there the text no longer
//! depends on what the stage does not reach. Here the same effect in its smallest form: the constants the entry point
//! cannot reach are left out before `process_overrides` (they keep the module's own defaults), and nothing else of the
//! text changes. What a stage reaches is read from the module itself (below), never from a list.
//!
//! Reached: every override an `Override` expression of the entry point's function names, or of any function it calls
//! (and those they call); every override a global expression it uses may name (conservatively: any `Override`
//! expression at or before that global expression in the arena, an expression's operands coming before it), through
//! constants, global variables' starting values and the workgroup size; every override an array size waits on; and the
//! overrides each of those reads for its own default. An override with no default of its own is always kept (naga
//! needs its value whether reached or not). A stage left unknown (no entry point of that name and stage) keeps every
//! constant, as before.

use std::{
    collections::{HashMap, HashSet},
    string::{String, ToString},
    vec::Vec,
};

use naga::{Expression, Handle, Module, Override, ShaderStage, Statement};

/// The constants' keys (names and ids, as `PipelineConstants` names them) each entry point reaches.
#[derive(Debug, Default)]
pub struct Reads {
    entries: Vec<(ShaderStage, String, HashSet<String>)>,
}

impl Reads {
    /// What each entry point of `module` reaches (see the top of this file).
    pub fn of(module: &Module) -> Self {
        // `Override` expressions of the global arena, by position: a global expression may reach every override named
        // at or before it.
        let named_at: Vec<(usize, Handle<Override>)> = module
            .global_expressions
            .iter()
            .filter_map(|(h, e)| match *e {
                Expression::Override(o) => Some((h.index(), o)),
                _ => None,
            })
            .collect();
        let global = |h: Handle<Expression>, into: &mut Vec<Handle<Override>>| {
            into.extend(named_at.iter().filter(|(at, _)| *at <= h.index()).map(|(_, o)| *o));
        };
        // Reached by every stage: array sizes that wait on an override, global variables' starting values.
        let mut always: Vec<Handle<Override>> = Vec::new();
        for (_, ty) in module.types.iter() {
            if let naga::TypeInner::Array { size: naga::ArraySize::Pending(o), .. }
            | naga::TypeInner::BindingArray { size: naga::ArraySize::Pending(o), .. } = ty.inner
            {
                always.push(o);
            }
        }
        for (_, var) in module.global_variables.iter() {
            if let Some(init) = var.init {
                global(init, &mut always);
            }
        }
        // Each function's own reads and the functions it calls.
        let own = |f: &naga::Function| -> (Vec<Handle<Override>>, Vec<Handle<naga::Function>>) {
            let mut reads = Vec::new();
            for (_, e) in f.expressions.iter() {
                match *e {
                    Expression::Override(o) => reads.push(o),
                    Expression::Constant(c) => global(module.constants[c].init, &mut reads),
                    _ => {}
                }
            }
            let mut calls = Vec::new();
            calls_in(&f.body, &mut calls);
            (reads, calls)
        };
        let functions: HashMap<Handle<naga::Function>, (Vec<Handle<Override>>, Vec<Handle<naga::Function>>)> =
            module.functions.iter().map(|(h, f)| (h, own(f))).collect();
        let entries = module
            .entry_points
            .iter()
            .map(|ep| {
                let (mut reads, mut todo) = own(&ep.function);
                reads.extend_from_slice(&always);
                if let Some(sizes) = ep.workgroup_size_overrides {
                    for h in sizes.into_iter().flatten() {
                        global(h, &mut reads);
                    }
                }
                let mut called = HashSet::new();
                while let Some(f) = todo.pop() {
                    if called.insert(f) {
                        let (r, c) = &functions[&f];
                        reads.extend_from_slice(r);
                        todo.extend_from_slice(c);
                    }
                }
                // Each override's own default may read others.
                let mut reached = HashSet::new();
                reads.extend(module.overrides.iter().filter(|(_, o)| o.init.is_none()).map(|(h, _)| h));
                while let Some(o) = reads.pop() {
                    if reached.insert(o) {
                        if let Some(init) = module.overrides[o].init {
                            global(init, &mut reads);
                        }
                    }
                }
                let mut keys = HashSet::new();
                for o in reached {
                    let o = &module.overrides[o];
                    keys.extend(o.name.clone());
                    keys.extend(o.id.map(|id| id.to_string()));
                }
                (ep.stage, ep.name.clone(), keys)
            })
            .collect();
        Reads { entries }
    }

    /// The keys the entry point `entry` of `stage` reaches; none when the module has no such entry point.
    pub fn of_entry(&self, stage: ShaderStage, entry: &str) -> Option<&HashSet<String>> {
        self.entries.iter().find(|(s, name, _)| *s == stage && name == entry).map(|(_, _, keys)| keys)
    }

    /// `constants` less those the entry point cannot reach (all of them kept for an unknown entry point).
    pub fn narrow(&self, stage: ShaderStage, entry: &str, constants: &naga::back::PipelineConstants) -> naga::back::PipelineConstants {
        match self.of_entry(stage, entry) {
            Some(keys) => constants.iter().filter(|(k, _)| keys.contains(k.as_str())).map(|(k, v)| (k.clone(), *v)).collect(),
            None => constants.clone(),
        }
    }
}

/// The functions the statements of `block` call, nested blocks included.
fn calls_in(block: &naga::Block, into: &mut Vec<Handle<naga::Function>>) {
    for s in block.iter() {
        match *s {
            Statement::Call { function, .. } => into.push(function),
            Statement::Block(ref b) => calls_in(b, into),
            Statement::If { ref accept, ref reject, .. } => {
                calls_in(accept, into);
                calls_in(reject, into);
            }
            Statement::Switch { ref cases, .. } => {
                for case in cases {
                    calls_in(&case.body, into);
                }
            }
            Statement::Loop { ref body, ref continuing, .. } => {
                calls_in(body, into);
                calls_in(continuing, into);
            }
            _ => {}
        }
    }
}
