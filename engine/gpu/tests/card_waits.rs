// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The card's waits end on their own (gpu::device `settle`, 20 s): a command buffer the card never completes, here a
//! compute job that runs for ever (the Mac's card cancels it, or it runs on), is not waited for past the bound.
//!
//! It needs a graphics card and takes up to the bound, so it runs only when asked by name, alone:
//! `cargo test --release -p engine-gpu --test card_waits -- --ignored`.

use std::time::{Duration, Instant};

#[test]
#[ignore = "a card job that never ends: run alone, by name"]
fn a_card_job_that_never_ends_is_not_waited_for_past_the_bound() {
    let gpu = match gpu::Gpu::headless() {
        Ok(gpu) => gpu,
        Err(e) => panic!("NO GRAPHICS CARD: {e}. This test runs a job on a graphics card and checked nothing here."),
    };
    // (A loop whose end the card cannot know ahead: the number it waits for is never written.)
    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("for ever"),
        source: wgpu::ShaderSource::Wgsl(
            "@group(0) @binding(0) var<storage, read_write> n: array<u32>;\n\
             @compute @workgroup_size(1)\n\
             fn main() {\n\
                 loop {\n\
                     if (n[0] == 4294967295u) { break; }\n\
                     n[1] = n[1] + 1u;\n\
                 }\n\
             }\n"
                .into(),
        ),
    });
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("for ever"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let numbers = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("for ever"),
        size: 16,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("for ever"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: numbers.as_entire_binding() }],
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    gpu.queue.submit([encoder.finish()]);
    let started = Instant::now();
    gpu.wait();
    let took = started.elapsed();
    eprintln!("the wait for a job that never ends took {:.1} s", took.as_secs_f64());
    // The bound (20 s) and a margin for a slow machine; wgpu's own wait on the Mac gives up only after 60 s.
    assert!(took < Duration::from_secs(25), "the card was waited for {:.1} s, past the bound of 20 s", took.as_secs_f64());
    // (The card kept as it is: letting it go would wait for the job again, in wgpu's own drop.)
    std::mem::forget(gpu);
}
