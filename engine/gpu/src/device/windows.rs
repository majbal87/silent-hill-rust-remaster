// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Windows' ways to the card, in our order: Direct3D 12, then Vulkan behind it (wgpu left alone would take Vulkan
//! first). The lowest each is asked for: Direct3D's feature level 11_0 and shader model 6.0, Vulkan 1.1.
//!
//! Direct3D 12 compiles with Microsoft's newer compiler only (DXC: dxcompiler.dll beside the program): the older one
//! inside Windows does not take the game's programs. No compiler found: Vulkan.
//!
//! A card that is only a program on the processor (Windows' own stand-in when a PC has no driver) is refused, with words
//! a player can act on: the game cannot be played on it.

use std::path::{Path, PathBuf};

use super::{Gpu, GpuError, block_on};

/// The ways in our order. `SH_CARD=vulkan` (or `d3d12`): that one alone, for a check.
fn ways() -> Vec<wgpu::Backend> {
    match std::env::var("SH_CARD").as_deref() {
        Ok("vulkan") => vec![wgpu::Backend::Vulkan],
        Ok("d3d12") => vec![wgpu::Backend::Dx12],
        _ => vec![wgpu::Backend::Dx12, wgpu::Backend::Vulkan],
    }
}

/// Microsoft's compiler, and the file that checks and signs what it made: beside the program, as the game carries it; else
/// (a developer's PC, the tests) the newest one of an installed Windows SDK. The compiler has signed by itself since its
/// version 1.8.2505, which is open source whole: the game carries that one file (app/windows/compiler.txt). An older one,
/// as the SDK's, needs dxil.dll beside it, which is not.
pub fn compiler() -> Option<[PathBuf; 2]> {
    let named = |folder: &Path| ["dxcompiler.dll", "dxil.dll"].map(|name| folder.join(name));
    let both = |folder: &Path| Some(named(folder)).filter(|files| files.iter().all(|f| f.is_file()));
    let carried = |folder: &Path| {
        let [dxc, dxil] = named(folder);
        dxc.is_file().then(|| if dxil.is_file() { [dxc, dxil] } else { [dxc.clone(), dxc] })
    };
    let beside = std::env::current_exe().ok().and_then(|exe| carried(exe.parent()?));
    beside.or_else(|| {
        let kits = PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
        let mut versions: Vec<PathBuf> = std::fs::read_dir(kits).ok()?.flatten().map(|e| e.path()).collect();
        versions.sort();
        let machine = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
        versions.iter().rev().find_map(|v| both(&v.join(machine)))
    })
}

/// wgpu on one way alone. None: Direct3D 12 with no compiler for it.
fn instance(way: wgpu::Backend) -> Option<wgpu::Instance> {
    let mut options = wgpu::BackendOptions::default();
    if way == wgpu::Backend::Dx12 {
        let [dxc_path, dxil_path] = compiler()?.map(|p| p.to_string_lossy().into_owned());
        // (Shader model 6.0 whatever more the card takes: the programs are then the same on every PC, and the carried
        // ones, gpu::programs, serve them all.)
        options.dx12.shader_compiler = wgpu::Dx12Compiler::DynamicDxc { dxc_path, dxil_path, max_shader_model: wgpu::DxcShaderModel::V6_0 };
    }
    Some(wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: way.into(), backend_options: options, ..Default::default() }))
}

/// Whether the card behind `adapter` takes Vulkan 1.1 (Direct3D's lowest levels are asked by wgpu itself).
fn new_enough(adapter: &wgpu::Adapter) -> bool {
    // SAFETY: only the card's own properties read, while the adapter lives.
    unsafe {
        adapter.as_hal::<wgpu::hal::api::Vulkan, _, _>(|vulkan| {
            vulkan.is_none_or(|a| a.shared_instance().raw_instance().get_physical_device_properties(a.raw_physical_device()).api_version >= VULKAN_1_1)
        })
    }
}

/// Vulkan 1.1.0 as Vulkan writes a version.
const VULKAN_1_1: u32 = 1 << 22 | 1 << 12;

struct Found {
    gpu: Gpu,
    adapter: wgpu::Adapter,
    surface: Option<wgpu::Surface<'static>>,
    driver: String,
    vulkan: bool,
}

/// The first way, in our order, that gives a real card; with `window`, one that draws into it (its surface with it).
fn find(window: Option<&dyn Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>>) -> Result<Found, GpuError> {
    let mut said = Vec::new();
    for way in ways() {
        let tried: Result<_, String> = (|| {
            let instance = instance(way).ok_or("no dxcompiler.dll beside the program")?;
            let surface = window.map(|make| make(&instance)).transpose()?;
            let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: surface.as_ref(),
            }))
            .ok_or("the card did not answer in time")?
            .map_err(|e| e.to_string())?;
            let info = adapter.get_info();
            if info.device_type == wgpu::DeviceType::Cpu {
                return Err(format!("only {}, which is no graphics card", info.name));
            }
            if !new_enough(&adapter) {
                return Err(format!("{} takes no Vulkan 1.1", info.name));
            }
            // (With no window, small blocks: the tests hold many renderers at once, each with blocks of its own.)
            let memory = if window.is_some() { wgpu::MemoryHints::Performance } else { wgpu::MemoryHints::MemoryUsage };
            let gpu = Gpu::open_taking(&adapter, memory).map_err(|e| e.to_string())?;
            let driver = [info.driver, info.driver_info].join(" ").trim().to_string();
            eprintln!("[gpu] {} through {} (driver {driver})", info.name, word(way));
            Ok(Found { gpu, adapter, surface, driver, vulkan: way == wgpu::Backend::Vulkan })
        })();
        match tried {
            Ok(found) => {
                if way != wgpu::Backend::Dx12 {
                    // (The programs file is Direct3D 12's.)
                    wgpu::hal::programs::set_aside();
                }
                return Ok(found);
            }
            Err(e) => {
                eprintln!("[gpu] not through {}: {e}", word(way));
                said.push(format!("{}: {e}", word(way)));
            }
        }
    }
    Err(GpuError::NoAdapter(said.join("; ")))
}

fn word(way: wgpu::Backend) -> &'static str {
    match way {
        wgpu::Backend::Dx12 => "Direct3D 12",
        wgpu::Backend::Vulkan => "Vulkan",
        _ => "another way",
    }
}

/// The PC's graphics card, with no window.
pub(super) fn headless() -> Result<Gpu, GpuError> {
    find(None).map(|found| found.gpu)
}

/// The card that draws into a window.
pub struct ForWindow {
    pub gpu: Gpu,
    pub surface: wgpu::Surface<'static>,
    /// What the window's pictures may be on this way (not every way takes the 16-bit ones).
    pub capabilities: wgpu::SurfaceCapabilities,
    /// The card's driver, by its version; whether the way is Vulkan.
    pub driver: String,
    pub vulkan: bool,
}

/// The card that draws into the window whose surface `make` makes.
pub fn for_window(make: &dyn Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>) -> Result<ForWindow, GpuError> {
    let Found { gpu, adapter, surface, driver, vulkan } = find(Some(make))?;
    let surface = surface.ok_or_else(|| GpuError::NoAdapter("no window to draw into".into()))?;
    let capabilities = surface.get_capabilities(&adapter);
    Ok(ForWindow { gpu, surface, capabilities, driver, vulkan })
}
