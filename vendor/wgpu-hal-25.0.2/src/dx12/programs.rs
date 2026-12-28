//! The programs file on Direct3D 12 (programs.rs; why there is one: metal/programs.rs): a stage's DXIL, compiled ahead by
//! Microsoft's compiler (DXC) from the very text the game would write for it, by a key made of everything that text is
//! made from. A key in the file: no text written, nothing compiled. A key not in it, or a pipeline the PC does not make of
//! a stage from the file: the published way (device.rs, `load_shader`), counted.
//!
//! With SH_PROGRAMS=dump:DIR each stage's text is listed (DIR/<key>.hlsl, and .info: its entry point and its profile);
//! `compile_listed` compiles them (<key>.dxil), and gpu::programs packs them. The keys are the build's that listed them,
//! and hold the shader model: the app asks for one, whatever the card can do beyond it (gpu::device).

use std::{
    format,
    path::Path,
    string::{String, ToString as _},
    vec::Vec,
};

use windows::Win32::Graphics::Direct3D12;

use super::shader_compilation::{compile_text, get_dynamic_dxc_container};
use crate::auxil::dxgi::result::HResult as _;

/// What the keys are made with: changed whenever the text a key stands for, or how it is compiled, could change.
pub(super) const SALT: &str = "Remaster programs 1, Direct3D 12, naga 25.0.1, wgpu-hal 25.0.2";

/// The listed texts of `folder` (<key>.hlsl and .info) compiled into <key>.dxil, `threads` at once, with the compiler of
/// `dxc` and `dxil`; those already compiled are left. How many texts there are; an error names the first that failed.
pub fn compile_listed(folder: &Path, dxc: &Path, dxil: &Path, threads: usize) -> Result<usize, String> {
    let said = |e: std::io::Error| format!("{}: {e}", folder.display());
    let mut keys = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(said)? {
        let name = entry.map_err(said)?.file_name().to_string_lossy().into_owned();
        if let Some(key) = name.strip_suffix(".hlsl") {
            keys.push(key.to_string());
        }
    }
    keys.sort_unstable();
    let next = core::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..threads.max(1))
            .map(|_| {
                let (keys, next) = (&keys, &next);
                scope.spawn(move || -> Result<(), String> {
                    // (A compiler of its own for each thread, as Microsoft asks.)
                    let compiler = get_dynamic_dxc_container(dxc.into(), dxil.into(), wgt::DxcShaderModel::V6_0).map_err(|e| e.to_string())?;
                    while let Some(key) = keys.get(next.fetch_add(1, core::sync::atomic::Ordering::Relaxed)) {
                        let to = folder.join(format!("{key}.dxil"));
                        if to.exists() {
                            continue;
                        }
                        let read = |kind: &str| std::fs::read_to_string(folder.join(format!("{key}.{kind}"))).map_err(|e| format!("{key}.{kind}: {e}"));
                        let (text, info) = (read("hlsl")?, read("info")?);
                        let mut facts = info.lines();
                        let (Some(entry), Some(profile)) = (facts.next(), facts.next()) else { return Err(format!("{key}.info: not a stage's facts")) };
                        let code = compile_text(&compiler, &text, None, entry, wgt::ShaderStages::NONE, profile, false, false).map_err(|e| format!("{key}: {e}"))?;
                        let part = folder.join(format!("{key}.part"));
                        std::fs::write(&part, code.bytes()).and_then(|()| std::fs::rename(&part, &to)).map_err(|e| format!("{key}.dxil: {e}"))?;
                    }
                    Ok(())
                })
            })
            .collect();
        jobs.into_iter().try_for_each(|job| job.join().unwrap_or_else(|_| Err("a compiling thread stopped".to_string())))
    })?;
    Ok(keys.len())
}

/// The pipeline a dry thread (programs.rs `dry_here`) is answered with in place of its own: nothing, never drawn.
pub(super) fn stand_in(device: &super::Device, signature: &Option<Direct3D12::ID3D12RootSignature>) -> Result<Direct3D12::ID3D12PipelineState, crate::PipelineError> {
    let stage = wgt::ShaderStages::COMPUTE;
    let compiler = device.dxc_container.as_ref().ok_or_else(|| crate::PipelineError::Linkage(stage, "no compiler for the stand-in".to_string()))?;
    let code = device.made.stage(0, || compile_text(compiler, "[numthreads(1, 1, 1)] void stand_in() {}", None, "stand_in", stage, "cs_6_0", false, false).map(|c| c.bytes().to_vec()))?;
    let what = Direct3D12::D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: unsafe { super::borrow_optional_interface_temporarily(signature) },
        CS: Direct3D12::D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    };
    unsafe { device.raw.CreateComputePipelineState(&what) }.into_device_result("the stand-in's pipeline").map_err(crate::PipelineError::Device)
}
