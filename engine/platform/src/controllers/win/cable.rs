// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The DualSense's own sound device on the cable, on Windows: 4 channels at 48 kHz, 1-2 its speaker, 3-4 the grips'
//! actuators, played by `feel::CablePlay` as on the Mac (cable.rs), but opened straight through Windows' sound system:
//!
//! - It is the one that belongs to the very controller the rumble plays on (Windows gives every part of the one thing
//!   plugged in the same number), whatever its name in the player's language.
//! - Found, opened and played on a thread of its own: the sound library's list of the PC's devices took a second the
//!   first time, and the motors, the light and R2 waited for it. Until it is open the pass goes on without it, as on the
//!   Mac while the device is looked for.
//! - Asked for as the library asked (shared with the PC's other sound, Windows' own period, 32-bit floating point, no
//!   speaker places named). With its rate changed in Windows' settings, Windows turns our 48 kHz into it; with its
//!   channels brought down to 2 there is only the speaker, as on the Mac, and the log says so.
//!
//! The device's volume and mute are the player's own, read for the log, never changed.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AUDCLNT_E_UNSUPPORTED_FORMAT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
    DEVICE_STATE_ACTIVE, IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0,
    eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, STGM_READ};
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, WaitForMultipleObjects};
use windows::Win32::System::Variant::VT_CLSID;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::core::{GUID, w};

use super::super::feel::{CABLE_RATE, CablePlay, Sound};
use super::wait::{Bell, Inside};

const OPENING: u8 = 0;
const SPEAKER: u8 = 1;
const GRIPS: u8 = 2;
const GONE: u8 = 3;

/// The sound device being opened, playing, or gone. Dropped, it stops at once.
pub struct Cable {
    state: Arc<AtomicU8>,
    end: Bell,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Cable {
    /// Starts opening the sound device of the controller `container` (its thread says how it went: `open`, `gone`).
    pub fn open(container: Option<u128>, sound: &Arc<Sound>) -> Option<Cable> {
        let container = GUID::from_u128(container?);
        let state = Arc::new(AtomicU8::new(OPENING));
        let end = Bell::new().ok()?;
        let (s, e, sound) = (state.clone(), end.clone(), sound.clone());
        let thread = std::thread::Builder::new().name("controller sound".into()).spawn(move || {
            let _inside = Inside::begin();
            if let Err(why) = play(container, &sound, &s, &e) {
                if s.load(Ordering::Acquire) != OPENING {
                    eprintln!("[feel] the DualSense's sound: {why}");
                }
            }
            s.store(GONE, Ordering::Release);
        });
        Some(Cable { state, end, thread: Some(thread.ok()?) })
    }

    fn state(&self) -> u8 {
        self.state.load(Ordering::Acquire)
    }

    /// It is not there, would not open, or went away (unplugged).
    pub fn gone(&self) -> bool {
        self.state() == GONE
    }

    /// It plays.
    pub fn playing(&self) -> bool {
        matches!(self.state(), SPEAKER | GRIPS)
    }

    /// It plays the grips (its 4 channels).
    pub fn grips(&self) -> bool {
        self.state() == GRIPS
    }
}

impl Drop for Cable {
    /// (One still opening, which Windows can take seconds over on a busy PC, is not waited for: its thread ends once it
    /// is open, nothing played.)
    fn drop(&mut self) {
        self.end.ring();
        if self.playing()
            && let Some(t) = self.thread.take()
        {
            let _ = t.join();
        }
    }
}

/// Windows' name for the number a device's parts share (its device property "container id").
const CONTAINER_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
/// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT.
const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

type Answer<T> = windows::core::Result<T>;

/// COM on this thread, for its stay.
struct Com(bool);
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances this thread's own start.
            unsafe { CoUninitialize() }
        }
    }
}

/// The thread's place with the PC's sound work ("Pro Audio"), for its stay.
struct ProAudio(Option<HANDLE>);
impl Drop for ProAudio {
    fn drop(&mut self) {
        if let Some(h) = self.0 {
            // SAFETY: this thread's own.
            unsafe {
                let _ = AvRevertMmThreadCharacteristics(h);
            }
        }
    }
}

/// `channels` of 32-bit floating point at 48 kHz, no speaker places named.
fn format(channels: u16) -> WAVEFORMATEXTENSIBLE {
    let align = channels * 4;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xFFFE,
            nChannels: channels,
            nSamplesPerSec: CABLE_RATE,
            nAvgBytesPerSec: CABLE_RATE * u32::from(align),
            nBlockAlign: align,
            wBitsPerSample: 32,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
        dwChannelMask: 0,
        SubFormat: FLOAT,
    }
}

/// The active output that belongs to `container` (none: Windows has none, or it is switched off).
fn find(container: GUID) -> Answer<Option<IMMDevice>> {
    // SAFETY: Windows' sound devices asked, on a thread with COM; the values are theirs and freed by their own drops.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            let device = list.Item(i)?;
            let Ok(value) = device.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&CONTAINER_ID)) else { continue };
            let v = &value.as_raw().Anonymous.Anonymous;
            if v.vt == VT_CLSID.0 && !v.Anonymous.puuid.is_null() {
                let g = *v.Anonymous.puuid;
                let its = GUID { data1: g.data1, data2: g.data2, data3: g.data3, data4: g.data4 };
                if its == container {
                    return Ok(Some(device));
                }
            }
        }
        Ok(None)
    }
}

/// The device set up for our 48 kHz: how many channels it took.
fn set_up(device: &IMMDevice) -> Answer<(IAudioClient, u16)> {
    // SAFETY: Windows' sound calls with a format of our own that lives through them.
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let mix = client.GetMixFormat()?;
        let has = (*mix).nChannels;
        CoTaskMemFree(Some(mix as *const _));
        let channels = if has >= 4 { 4 } else { 2 };
        let f = format(channels);
        let f = (&raw const f).cast::<WAVEFORMATEX>();
        match client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 0, 0, f, None) {
            Ok(()) => Ok((client, channels)),
            Err(e) if e.code() == AUDCLNT_E_UNSUPPORTED_FORMAT => {
                // Another rate in Windows' settings: Windows turns ours into it.
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
                let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, f, None)?;
                eprintln!("[feel] the DualSense's sound device is not at 48 kHz in Windows' settings: Windows turns the game's sound into its rate");
                Ok((client, channels))
            }
            Err(e) => Err(e),
        }
    }
}

/// Opens the device and plays it until `end` rings or it goes.
fn play(container: GUID, sound: &Arc<Sound>, state: &AtomicU8, end: &Bell) -> Result<(), String> {
    let from = std::time::Instant::now();
    // SAFETY: this thread's own COM, ended by its drop after everything below it.
    let _com = Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
    let said = |e: windows::core::Error| e.to_string();
    let Some(device) = find(container).map_err(said)? else { return Err("not there".into()) };
    let found = from.elapsed();
    let (client, channels) = set_up(&device).map_err(said)?;
    let wide = usize::from(channels);
    let ready = Bell::new()?;
    // SAFETY: the client is ours, played on this thread alone; each buffer is written within its frames.
    unsafe {
        client.SetEventHandle(ready.handle()).map_err(said)?;
        let frames = client.GetBufferSize().map_err(said)?;
        let out: IAudioRenderClient = client.GetService().map_err(said)?;
        let mut task = 0u32;
        let _pro = ProAudio(AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task).ok());
        let mut play = CablePlay::new(sound.clone(), wide);
        client.Start().map_err(said)?;
        let volume = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok().and_then(|v| Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())));
        eprintln!(
            "[feel] the DualSense's sound: {channels} channels at 48 kHz (1-2 the speaker, 3-4 the grips), open after {:.0} ms (found after {:.0}); {}",
            from.elapsed().as_secs_f64() * 1e3,
            found.as_secs_f64() * 1e3,
            match volume {
                Some((v, muted)) => format!("its volume in Windows {:.0} %{}", v * 100.0, if muted { ", MUTED: Windows keeps it silent" } else { "" }),
                None => "its volume in Windows not known".into(),
            }
        );
        if channels < 4 {
            eprintln!("[feel] the DualSense's sound device is set to {channels} channels in Windows' settings: no grips, only its speaker");
        }
        state.store(if channels >= 4 { GRIPS } else { SPEAKER }, Ordering::Release);
        let played = (|| loop {
            match WaitForMultipleObjects(&[end.handle(), ready.handle()], false, Duration::from_secs(2).as_millis() as u32).0 {
                0 => return Ok(()),
                1 => {}
                _ => return Err("it stopped asking for blocks".to_string()),
            }
            let room = frames - client.GetCurrentPadding().map_err(said)?;
            if room == 0 {
                continue;
            }
            let to = out.GetBuffer(room).map_err(said)?;
            play.fill(std::slice::from_raw_parts_mut(to.cast::<f32>(), room as usize * wide));
            out.ReleaseBuffer(room, 0).map_err(said)?;
        })();
        let _ = client.Stop();
        played
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A controller Windows has no sound device for: said gone, soon, and nothing waits on it.
    #[test]
    fn none_there() {
        let from = std::time::Instant::now();
        let c = Cable::open(Some(0x1234), &Arc::default()).expect("a thread");
        assert!(from.elapsed() < Duration::from_millis(100), "the caller does not wait");
        while !c.gone() {
            assert!(from.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!c.playing() && !c.grips());
        assert!(Cable::open(None, &Arc::default()).is_none());
    }
}
