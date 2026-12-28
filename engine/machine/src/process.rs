// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! A process followed: found by its program's name, its cycles and memory read. Only its counts are read, never its
//! memory's contents, and nothing of it is changed.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::System::WindowsProgramming::QueryProcessCycleTime;

pub struct Process {
    pub id: u32,
    pub(crate) handle: HANDLE,
}

impl Process {
    pub fn open(id: u32) -> Option<Process> {
        // (Its time on the card asks for the fuller right; the rest does with the lesser.)
        [PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION].iter().find_map(|&right| {
            let handle = unsafe { OpenProcess(right, 0, id) };
            (!handle.is_null()).then_some(Process { id, handle })
        })
    }

    pub fn runs(&self) -> bool {
        const STILL_RUNNING: u32 = 259;
        let mut code = 0;
        unsafe { GetExitCodeProcess(self.handle, &mut code) != 0 && code == STILL_RUNNING }
    }

    /// The cycles all its threads have used, in the processor's steady counter's beats.
    pub(crate) fn cycles(&self) -> Option<u64> {
        let mut cycles = 0;
        (unsafe { QueryProcessCycleTime(self.handle, &mut cycles) } != 0).then_some(cycles)
    }

    /// Bytes: the part of its memory in use that is its alone (Task Manager's figure); before Windows 10 22H2, which does
    /// not tell it, all it has asked for.
    pub(crate) fn memory(&self) -> u64 {
        let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        if unsafe { K32GetProcessMemoryInfo(self.handle, (&raw mut m).cast(), size) } != 0 {
            return m.PrivateWorkingSetSize as u64;
        }
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if unsafe { K32GetProcessMemoryInfo(self.handle, (&raw mut m).cast(), size) } != 0 { m.PrivateUsage as u64 } else { 0 }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle) };
    }
}

/// The running processes whose program is `name` (with or without ".exe", capitals or not), this one left out, lowest number first.
pub fn named(name: &str) -> Vec<u32> {
    let wanted = name.to_lowercase();
    let wanted = wanted.strip_suffix(".exe").unwrap_or(&wanted);
    let mut found: Vec<u32> = running().into_iter().filter(|(id, n)| n.to_lowercase().strip_suffix(".exe") == Some(wanted) && *id != std::process::id()).map(|(id, _)| id).collect();
    found.sort_unstable();
    found
}

/// The program's name of process `id`.
pub fn name_of(id: u32) -> Option<String> {
    running().into_iter().find(|(i, _)| *i == id).map(|(_, n)| n)
}

fn running() -> Vec<(u32, String)> {
    let mut all = Vec::new();
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return all;
        }
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 {
            all.push((entry.th32ProcessID, crate::card::text(&entry.szExeFile)));
            more = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
    }
    all
}
