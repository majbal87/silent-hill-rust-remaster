// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! A thread's wait on Windows: for its bell or for a time to pass, to the millisecond. A plain wait goes by Windows'
//! clock tick (an 8 ms wait took 15.7 on the owner's PC); the high-resolution timer does not (8.1 to 8.3), and changes
//! nothing for the rest of the PC.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, OpenThread, SetEvent, SetThreadPriority, SetWaitableTimer,
    THREAD_PRIORITY_HIGHEST, THREAD_SET_INFORMATION, TIMER_ALL_ACCESS, TerminateProcess, WaitForMultipleObjects, WaitForSingleObject,
};

/// A Windows handle this side owns.
struct Handle(HANDLE);
// SAFETY: events and timers are the system's own objects, used from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Wakes the thread that waits on it; a ring before the wait ends the wait at once.
#[derive(Clone)]
pub struct Bell(Arc<Handle>);

impl Bell {
    pub fn new() -> Result<Bell, String> {
        // SAFETY: an event of our own, lowered by the wait it ends.
        unsafe { CreateEventW(None, false, false, None) }.map(|h| Bell(Arc::new(Handle(h)))).map_err(|e| e.to_string())
    }

    pub fn ring(&self) {
        // SAFETY: our own event.
        unsafe {
            let _ = SetEvent(self.0.0);
        }
    }

    /// The event itself, for a system service that rings it.
    pub fn handle(&self) -> HANDLE {
        self.0.0
    }
}

/// One thread's own timer.
pub struct Timer(Option<Handle>);

impl Timer {
    pub fn new() -> Timer {
        // SAFETY: a timer of our own.
        let t = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) };
        if let Err(e) = &t {
            eprintln!("[controller] no high-resolution timer here ({e}): the plain wait");
        }
        Timer(t.ok().map(Handle))
    }

    /// Waits for `bell`, at most `wait`; true: it rang.
    pub fn wait(&self, bell: &Bell, wait: Duration) -> bool {
        // SAFETY: our own event and timer.
        unsafe {
            if let Some(timer) = &self.0 {
                let due = -((wait.as_nanos() / 100).max(1) as i64);
                if SetWaitableTimer(timer.0, &due, 0, None, None, false).is_ok() {
                    // (The time out is a guard only: the timer ends the wait.)
                    let most = wait.as_millis() as u32 + 1000;
                    return WaitForMultipleObjects(&[bell.handle(), timer.0], false, most).0 == 0;
                }
            }
            WaitForSingleObject(bell.handle(), wait.as_millis().max(1) as u32).0 == 0
        }
    }
}

/// This thread goes before the PC's other work: its few microseconds a pass are due on time.
pub fn on_time() {
    // SAFETY: this thread's own priority.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

/// A thread's stay in calls of Windows' that can take seconds (a sound device opened, a look for pads), counted while
/// it lasts.
pub struct Inside;

static INSIDE: AtomicUsize = AtomicUsize::new(0);

impl Inside {
    pub fn begin() -> Inside {
        INSIDE.fetch_add(1, Ordering::AcqRel);
        Inside
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        INSIDE.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The program's last act, everything of its own saved and let go: ended at once when such a thread is still inside.
/// (Windows' usual end stops the threads where they are and then calls every library's own end; one stopped while it
/// opened the sound device left the program hanging there for good, its window gone: 8 of 14 quick closes on the
/// owner's PC, Dec 26, 2026.)
///
/// Every thread runs once more to end, and the last of them clears the whole program away. Direct3D 12 keeps two of its own
/// ("D3D Background Thread") at Windows' lowest priority, so on a PC busy with other work they stood in line, the window
/// gone and the program there for up to 25 s more (up to 36 with every core loaded on purpose; 0.5 so, measured the same
/// day). So each goes first now.
pub fn leave(code: i32) {
    every_thread_first();
    if INSIDE.load(Ordering::Acquire) > 0 {
        let _ = std::io::stdout().flush();
        // SAFETY: this program's own end.
        unsafe {
            let _ = TerminateProcess(GetCurrentProcess(), code as u32);
        }
    }
}

/// Every thread of this program before the PC's other work, whoever started it.
fn every_thread_first() {
    // SAFETY: a list of the threads, read and let go; our own threads' priority.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return };
        let list = Handle(list);
        let ours = GetCurrentProcessId();
        let mut t = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut more = Thread32First(list.0, &mut t);
        while more.is_ok() {
            if t.th32OwnerProcessID == ours
                && let Ok(thread) = OpenThread(THREAD_SET_INFORMATION, false, t.th32ThreadID)
            {
                let _ = SetThreadPriority(Handle(thread).0, THREAD_PRIORITY_HIGHEST);
            }
            more = Thread32Next(list.0, &mut t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A thread that gives way goes first once the program ends.
    #[test]
    fn at_the_end_every_thread_goes_first() {
        use windows::Win32::System::Threading::GetThreadPriority;
        let (go, gone) = std::sync::mpsc::channel::<()>();
        let (up, is_up) = std::sync::mpsc::channel();
        let t = std::thread::spawn(move || {
            crate::system::give_way();
            up.send(()).unwrap();
            let _ = gone.recv();
            // SAFETY: this thread's own priority, asked.
            unsafe { GetThreadPriority(GetCurrentThread()) }
        });
        is_up.recv().unwrap();
        every_thread_first();
        drop(go);
        assert_eq!(t.join().unwrap(), THREAD_PRIORITY_HIGHEST.0);
    }

    /// The bell ends a wait at once, also when it rang before; no bell: the time asked, and not Windows' tick of 15.6
    /// ms (the shortest wait judged alone: another program can hold any thread longer).
    #[test]
    fn the_bell_and_the_time() {
        on_time();
        let (bell, timer) = (Bell::new().unwrap(), Timer::new());
        bell.ring();
        assert!(timer.wait(&bell, Duration::from_secs(5)));
        let mut took: Vec<f64> = (0..50)
            .map(|_| {
                let t = Instant::now();
                assert!(!timer.wait(&bell, Duration::from_millis(8)));
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        took.sort_by(f64::total_cmp);
        println!("8 ms asked: the shortest {:.2} ms, the middle {:.2}, the longest {:.2}", took[0], took[25], took[49]);
        assert!(took[0] >= 7.9 && took[0] < 12.0, "{took:?}");
    }
}
