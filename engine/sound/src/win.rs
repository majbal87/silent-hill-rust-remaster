// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The sound's way out on Windows: the PC's outputs, and a stream on one of them, straight through Windows' sound system.
//! `device` uses it where the Mac uses the sound library (cpal 0.15.3, which stays the Mac's), under the library's names.
//!
//! - **An output at another rate has sound.** The sound is made at one rate from the start to the end (the first
//!   output's own). An output that runs at that rate gets it as it is, asked for as the library asked: shared with the
//!   PC's other sound, Windows' own period, 32-bit floating point, no speaker places named, every block the room Windows
//!   says there is. For any other, Windows turns it into the output's rate, as the Mac does (the library refused such an
//!   output, and the game played on unheard).
//! - **The sound's thread goes before the PC's other work**, at the priority the library meant to give it: it handed
//!   Windows a thread's number where it takes a handle, so nothing was raised.
//! - **Never a controller.** Windows makes a DualSense or a DualShock 4 on the cable its default output when it is plugged
//!   in. The game then stays on the output it plays on; at a start, or when that one goes, it takes the output Windows
//!   itself would take without the controller (`the_games`).
//! - **The sound follows the player**, as on the Mac: Windows tells when its outputs or its default change (chosen,
//!   connected, unplugged), and at the keeper's next look the stream says whether the game's output is another now, or its
//!   own has ended (`Stream::moved`: its settings changed).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, S_OK, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE,
    DigitalAudioDisplayDevice, EndpointFormFactor, Headphones, Headset, IAudioClient, IAudioClock, IAudioRenderClient, IDeviceTopology, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
    IPart, LineLevel, MMDeviceEnumerator, SPDIF, Speakers, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0, eConsole, eRender,
};
use windows::Win32::Media::KernelStreaming::{IKsJackDescription2, JACKDESC2_PRESENCE_DETECT_CAPABILITY};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, STGM_READ};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_QWORD, RegGetValueW};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThread, INFINITE, SetEvent, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL, WaitForMultipleObjects};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::core::{BSTR, GUID, HSTRING, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, implement, interface, w};

type Answer<T> = windows::core::Result<T>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleRate(pub u32);

/// What a stream is opened with: the output's own channels, the rate the sound is made at.
#[derive(Clone, Copy, Debug)]
pub struct StreamConfig {
    pub channels: u16,
    pub sample_rate: SampleRate,
}

/// A moment on the PC's own clock (its performance counter, nanoseconds).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StreamInstant(u64);

impl StreamInstant {
    pub fn duration_since(&self, earlier: &StreamInstant) -> Option<Duration> {
        self.0.checked_sub(earlier.0).map(Duration::from_nanos)
    }
}

/// One of the PC's outputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Windows' own name for it, the same for as long as it is installed.
    pub id: String,
    /// Its name as the player sees it.
    pub name: String,
}

/// COM on this thread, for its stay.
pub struct Com(bool);

impl Com {
    /// For a thread of the sound's own.
    pub fn own() -> Com {
        Com::start(COINIT_MULTITHREADED)
    }

    /// For the caller's thread, which may hold windows: as a window's thread needs it, and let go again.
    fn callers() -> Com {
        Com::start(COINIT_APARTMENTTHREADED)
    }

    fn start(how: COINIT) -> Com {
        // SAFETY: this thread's own, ended by the drop when it was started here (refused: it runs already, the other way).
        Com(unsafe { CoInitializeEx(None, how) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances this thread's own start.
            unsafe { CoUninitialize() }
        }
    }
}

fn outputs() -> Answer<IMMDeviceEnumerator> {
    // SAFETY: Windows' own list of its sound devices, on a thread with COM.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// An endpoint's properties: its name.
const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };

fn text(device: &IMMDevice, key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: the device's own store, read; the value is freed by its drop.
    let value = unsafe { device.OpenPropertyStore(STGM_READ).ok()?.GetValue(key).ok()? };
    BSTR::try_from(&value).ok().map(|s| s.to_string())
}

fn id(device: &IMMDevice) -> Answer<String> {
    // SAFETY: Windows' own string, copied and freed.
    unsafe {
        let s = device.GetId()?;
        let id = String::from_utf16_lossy(s.as_wide());
        CoTaskMemFree(Some(s.0 as *const _));
        Ok(id)
    }
}

fn known(device: &IMMDevice) -> Option<Device> {
    Some(Device { id: id(device).ok()?, name: text(device, &NAME).unwrap_or_default() })
}

/// The game's sound never plays on a controller's own sound device (a DualSense's or a DualShock 4's on the cable).
fn a_controllers(name: &str) -> bool {
    name.contains("DualSense") || name.contains("Wireless Controller")
}

/// What Windows goes by when it chooses its default output itself (Microsoft, "Default Audio Endpoint Selection").
#[derive(Clone, Copy, Debug, Default)]
struct Standing {
    /// The place the player's own choices gave it: the output chosen last on top, those chosen before it below in their
    /// order. None: new since the last choice.
    level: Option<u64>,
    /// Windows' order where the player chose none: an output that tells whether something is plugged into it first, then
    /// its kind (headphones, speakers, line, a screen, digital), then how it is connected.
    rank: (bool, u8, u8),
}

/// The output Windows itself would take with every controller's sound device gone: `all` the outputs there now, their
/// name and standing. Windows' own rule: the new ones first, by rank; else the highest level, a tie by rank. So after a
/// choice of the player's it is the output chosen before the controller became the default.
fn without_controllers<'a, D>(all: &'a [D], name: impl Fn(&D) -> &str, standing: impl Fn(&D) -> Standing) -> Option<&'a D> {
    let mut best: Option<(&D, (bool, u64, (bool, u8, u8)))> = None;
    for d in all.iter().filter(|d| !a_controllers(name(d))) {
        let s = standing(d);
        let to = (s.level.is_none(), s.level.unwrap_or(0), s.rank);
        if best.as_ref().is_none_or(|(_, b)| to > *b) {
            best = Some((d, to));
        }
    }
    best.map(|(d, _)| d)
}

/// `device`'s standing, from what Windows keeps of it. (Left out of the rank, each deciding only between outputs of one
/// kind on one bus, or for a telephone's: where on the PC the socket is, and Windows' exceptions.)
#[allow(non_upper_case_globals)] // (Windows' own names.)
fn standing(device: &IMMDevice, id: &str) -> Standing {
    let bus = text(device, &BUS).unwrap_or_default();
    let kind = match number(device, &KIND).map(|n| EndpointFormFactor(n as i32)) {
        Some(Headphones | Headset) => 11,
        Some(Speakers) => 10,
        Some(LineLevel) => 9,
        Some(DigitalAudioDisplayDevice) => 8,
        Some(SPDIF) => 7,
        _ => 0,
    };
    let (by_bus, always_tells) = match bus.as_str() {
        "USB" => (3, true),
        "PCI" => (1, false),
        "BTHENUM" | "BTHHFENUM" => (0, true),
        _ => (2, false),
    };
    Standing { level: level(id), rank: (always_tells || tells_when_plugged(device).unwrap_or(false), kind, by_bus) }
}

/// What the output is (headphones, speakers: Windows' "form factor").
const KIND: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e), pid: 0 };
/// How the output is connected ("USB", "HDAUDIO").
const BUS: PROPERTYKEY = PROPERTYKEY { fmtid: NAME.fmtid, pid: 24 };

fn number(device: &IMMDevice, key: &PROPERTYKEY) -> Option<u32> {
    // SAFETY: the device's own store, read; the value is freed by its drop.
    let value = unsafe { device.OpenPropertyStore(STGM_READ).ok()?.GetValue(key).ok()? };
    u32::try_from(&value).ok()
}

/// The level Windows keeps for the default of games and other sound (role 0) beside the output's other settings.
fn level(id: &str) -> Option<u64> {
    let own = id.rsplit('.').next()?;
    let key = HSTRING::from(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\{own}"));
    let (mut level, mut size) = (0u64, 8u32);
    // SAFETY: a number read into our own eight bytes.
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, w!("Level:0"), RRF_RT_REG_QWORD, None, Some((&raw mut level).cast()), Some(&mut size)) }.is_ok().then_some(level)
}

/// The output's driver says when something is plugged into it.
fn tells_when_plugged(device: &IMMDevice) -> Answer<bool> {
    // SAFETY: the way from the output to its socket on the sound card, asked of Windows.
    unsafe {
        let ways: IDeviceTopology = device.Activate(CLSCTX_ALL, None)?;
        let socket: IPart = ways.GetConnector(0)?.GetConnectedTo()?.cast()?;
        let mut jack: Option<IKsJackDescription2> = None;
        socket.Activate(CLSCTX_ALL.0, &IKsJackDescription2::IID, Some((&raw mut jack).cast()))?;
        Ok(jack.is_some_and(|j| j.GetJackDescription2(0).is_ok_and(|d| d.JackCapabilities & JACKDESC2_PRESENCE_DETECT_CAPABILITY != 0)))
    }
}

/// What Windows tells of its sound devices (its `IMMNotificationClient`, under our own name).
#[interface("7991EEC9-7E89-4D85-8390-6C703CEC60C0")]
unsafe trait Listener: IUnknown {
    fn state(&self, id: PCWSTR, state: u32) -> HRESULT;
    fn added(&self, id: PCWSTR) -> HRESULT;
    fn removed(&self, id: PCWSTR) -> HRESULT;
    fn default(&self, flow: i32, role: i32, id: PCWSTR) -> HRESULT;
    fn property(&self, id: PCWSTR, key: PROPERTYKEY) -> HRESULT;
}

/// Windows says that its default output or its list of outputs changed: the next look asks which it is now. (Asked at every
/// look instead, it took Windows 1.7 ms each time.)
#[implement(Listener)]
struct Told(Arc<AtomicBool>);

impl Told_Impl {
    fn changed(&self) -> HRESULT {
        self.0.store(true, Ordering::Release);
        S_OK
    }
}

impl Listener_Impl for Told_Impl {
    unsafe fn state(&self, _: PCWSTR, _: u32) -> HRESULT {
        self.changed()
    }
    unsafe fn added(&self, _: PCWSTR) -> HRESULT {
        self.changed()
    }
    unsafe fn removed(&self, _: PCWSTR) -> HRESULT {
        self.changed()
    }
    unsafe fn default(&self, _: i32, _: i32, _: PCWSTR) -> HRESULT {
        self.changed()
    }
    unsafe fn property(&self, _: PCWSTR, _: PROPERTYKEY) -> HRESULT {
        S_OK
    }
}

/// Windows' name for the output the game's sound last played on.
static LAST: Mutex<String> = Mutex::new(String::new());

/// The output the game plays on, of `all` there now: the PC's default, but never a controller's sound device. (Windows
/// makes a DualSense or a DualShock 4 on the cable the default when it is plugged in.) Then it is the one the game `last`
/// played on, while that is there; else the output Windows would take without the controller.
fn the_games<'a, D>(all: &'a [D], default: &str, last: &str, device: impl Fn(&D) -> &Device, standing: impl Fn(&D) -> Standing) -> Option<&'a D> {
    let there = |id: &str| all.iter().find(|d| device(d).id == id && !a_controllers(&device(d).name));
    there(default).or_else(|| there(last)).or_else(|| without_controllers(all, |d| &device(d).name, standing))
}

/// The output the game plays on now (`the_games`).
pub fn the_output() -> Result<Device, String> {
    let outputs = outputs().map_err(|e| e.to_string())?;
    // SAFETY: Windows' sound devices asked, on a thread with COM.
    unsafe {
        let default = outputs.GetDefaultAudioEndpoint(eRender, eConsole).ok().and_then(|d| known(&d)).ok_or("no sound output device")?;
        if !a_controllers(&default.name) {
            return Ok(default);
        }
        let list = outputs.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(|e| e.to_string())?;
        let all: Vec<(Device, IMMDevice)> = (0..list.GetCount().unwrap_or(0)).filter_map(|i| list.Item(i).ok()).filter_map(|d| Some((known(&d)?, d))).collect();
        let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).clone();
        the_games(&all, &default.id, &last, |(d, _)| d, |(d, i)| standing(i, &d.id)).map(|(d, _)| d.clone()).ok_or("no sound output but the controller's".into())
    }
}

/// `device`'s own channels and rate.
fn own_format(client: &IAudioClient) -> Answer<(u16, u32)> {
    // SAFETY: Windows' own answer, read and freed.
    unsafe {
        let mix = client.GetMixFormat()?;
        let own = ((*mix).nChannels, (*mix).nSamplesPerSec);
        CoTaskMemFree(Some(mix as *const _));
        Ok(own)
    }
}

fn client(id: &str) -> Answer<IAudioClient> {
    // SAFETY: the output by Windows' own name for it, on a thread with COM.
    unsafe { outputs()?.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None) }
}

/// The output the game plays on and its settings: at its own rate, or at `rate` (the sound already made at it; Windows
/// converts to the output's own).
pub fn output(rate: Option<u32>) -> Result<(Device, StreamConfig), String> {
    let _com = Com::callers();
    let device = the_output()?;
    let (channels, own) = client(&device.id).and_then(|c| own_format(&c)).map_err(|e| format!("the sound device's settings: {e}"))?;
    eprintln!("[sound] the output: {}, {channels} channels at {own} Hz", device.name);
    Ok((device, StreamConfig { channels, sample_rate: SampleRate(rate.unwrap_or(own)) }))
}

/// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT.
const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

/// 32-bit floating point, no speaker places named.
fn format(config: &StreamConfig) -> WAVEFORMATEXTENSIBLE {
    let align = config.channels * 4;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xFFFE,
            nChannels: config.channels,
            nSamplesPerSec: config.sample_rate.0,
            nAvgBytesPerSec: config.sample_rate.0 * u32::from(align),
            nBlockAlign: align,
            wBitsPerSample: 32,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
        dwChannelMask: 0,
        SubFormat: FLOAT,
    }
}

/// An event of Windows', ours.
struct Bell(HANDLE);
// SAFETY: the system's own object, used from any thread.
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}

impl Bell {
    fn new() -> Answer<Bell> {
        // SAFETY: an event of our own, lowered by the wait it ends.
        unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.map(Bell)
    }
}

impl Drop for Bell {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// A stream playing on an output, on a thread of its own; dropped, it stops at once.
pub struct Stream {
    /// The output it plays on, and Windows' list, to ask it again.
    id: String,
    all: IMMDeviceEnumerator,
    told: IMMNotificationClient,
    /// Windows told of a change since the last look (at first too: it may have come while the stream opened).
    changed: Arc<AtomicBool>,
    end: Arc<Bell>,
    gone: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Stream {
    /// Opens `device` and plays it: `on_block` fills each block (its samples, and when its first one plays), on the
    /// stream's thread; `on_error` once, when the output ends by itself (unplugged, its settings changed).
    pub fn open(device: &Device, config: &StreamConfig, on_block: impl FnMut(&mut [f32], StreamInstant) + Send + 'static, on_error: impl FnOnce() + Send + 'static) -> Result<Stream, String> {
        let all = outputs().map_err(|e| e.to_string())?;
        let changed = Arc::new(AtomicBool::new(true));
        let end = Arc::new(Bell::new().map_err(|e| e.to_string())?);
        let gone = Arc::new(AtomicBool::new(false));
        let (e, g, id, config) = (end.clone(), gone.clone(), device.id.clone(), *config);
        let (answer, answered) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || {
                let _com = Com::own();
                let open = match Open::new(&id, &config) {
                    Ok(open) => open,
                    Err(e) => return drop(answer.send(Err(format!("the sound device: {e}")))),
                };
                let _ = answer.send(Ok(()));
                if let Err(why) = open.play(&e, on_block) {
                    eprintln!("[sound] the output ended: {why}");
                    on_error();
                    g.store(true, Ordering::Release);
                }
            })
            .map_err(|e| format!("the sound's thread: {e}"))?;
        answered.recv().map_err(|_| "the sound's thread ended".to_string())??;
        device.id.clone_into(&mut LAST.lock().unwrap_or_else(PoisonError::into_inner));
        let told = Listener::from(Told(changed.clone())).cast::<IMMNotificationClient>().map_err(|e| e.to_string())?;
        // SAFETY: Windows keeps it until the stream's drop takes it back.
        if let Err(e) = unsafe { all.RegisterEndpointNotificationCallback(&told) } {
            eprintln!("[sound] Windows will not tell when the PC's output changes: {e}");
        }
        Ok(Stream { id: device.id.clone(), all, told, changed, end, gone, thread: Some(thread) })
    }

    /// Why the sound must be opened again, if it must: its output ended, or the PC's output is another now.
    pub fn moved(&self) -> Option<String> {
        if self.gone.load(Ordering::Acquire) {
            return Some("the output went away, or its settings changed".into());
        }
        if !self.changed.swap(false, Ordering::AcqRel) {
            return None;
        }
        let next = the_output().ok()?;
        if next.id == self.id {
            return None;
        }
        // (Said again at each look until the sound has gone over.)
        self.changed.store(true, Ordering::Release);
        Some(format!("the PC's output is {} now", next.name))
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: what the start gave Windows, and our own event.
        unsafe {
            let _ = self.all.UnregisterEndpointNotificationCallback(&self.told);
            let _ = SetEvent(self.end.0);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// An output opened, on its stream's thread.
struct Open {
    client: IAudioClient,
    out: IAudioRenderClient,
    clock: IAudioClock,
    ready: Bell,
    /// The room Windows holds, in frames.
    room: u32,
    config: StreamConfig,
}

impl Open {
    fn new(id: &str, config: &StreamConfig) -> Answer<Open> {
        let client = client(id)?;
        let (_, own) = own_format(&client)?;
        let mut flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
        if own != config.sample_rate.0 {
            flags |= AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        }
        let f = format(config);
        let ready = Bell::new()?;
        // SAFETY: Windows' sound calls with a format of our own that lives through them, and our own event.
        unsafe {
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, (&raw const f).cast::<WAVEFORMATEX>(), None)?;
            client.SetEventHandle(ready.0)?;
            Ok(Open { room: client.GetBufferSize()?, out: client.GetService()?, clock: client.GetService()?, client, ready, config: *config })
        }
    }

    /// Plays until `end` rings (nothing said) or the output goes (why).
    fn play(self, end: &Bell, mut on_block: impl FnMut(&mut [f32], StreamInstant)) -> Answer<()> {
        // SAFETY: this thread's own priority.
        if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) } {
            eprintln!("[sound] the sound's thread stays with the PC's other work: {e}");
        }
        let wide = usize::from(self.config.channels);
        // SAFETY: the client is this thread's own; each buffer is written within its frames.
        unsafe {
            self.client.Start()?;
            loop {
                let rang = WaitForMultipleObjects(&[end.0, self.ready.0], false, INFINITE);
                if rang == WAIT_OBJECT_0 {
                    return self.client.Stop();
                }
                let frames = self.room - self.client.GetCurrentPadding()?;
                if frames == 0 {
                    continue;
                }
                let to = self.out.GetBuffer(frames)?;
                let (mut at, mut now) = (0u64, 0u64);
                self.clock.GetPosition(&mut at, Some(&mut now))?;
                // (Windows says the moment in 100 ns.)
                let plays = now * 100 + (f64::from(frames) / f64::from(self.config.sample_rate.0) * 1e9) as u64;
                on_block(std::slice::from_raw_parts_mut(to.cast::<f32>(), frames as usize * wide), StreamInstant(plays));
                self.out.ReleaseBuffer(frames, 0)?;
            }
        }
    }
}

/// An output of this PC's that is not its default, played at `rate` (a check's).
#[cfg(test)]
pub fn not_the_default(rate: u32) -> Option<(Device, StreamConfig)> {
    // SAFETY: Windows' sound devices asked, on a thread with COM.
    unsafe {
        let all = outputs().ok()?;
        let default = id(&all.GetDefaultAudioEndpoint(eRender, eConsole).ok()?).ok()?;
        let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        let other = (0..list.GetCount().ok()?).filter_map(|i| known(&list.Item(i).ok()?)).find(|d| d.id != default)?;
        let (channels, _) = own_format(&client(&other.id).ok()?).ok()?;
        Some((other, StreamConfig { channels, sample_rate: SampleRate(rate) }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PC: &str = "Speakers (Realtek(R) Audio)";
    const FIVE: &str = "Lautsprecher (DualSense Wireless Controller)";
    const FOUR: &str = "Speakers (Wireless Controller)";
    const SCREEN: &str = "LG TV (NVIDIA High Definition Audio)";
    const HEADPHONES: &str = "Headphones (USB Audio)";

    const SPEAKERS: (bool, u8, u8) = (false, 10, 2);
    const A_SCREEN: (bool, u8, u8) = (true, 8, 2);
    const USB: (bool, u8, u8) = (true, 11, 3);

    fn pick(all: &[(&'static str, Option<u64>, (bool, u8, u8))]) -> Option<&'static str> {
        without_controllers(all, |d| d.0, |d| Standing { level: d.1, rank: d.2 }).map(|d| d.0)
    }

    /// The controller is Windows' default: the game takes the output Windows would take without it, wherever it stands in
    /// the list; never a controller.
    #[test]
    fn never_a_controllers_output() {
        // The player chose the speakers last, the screen before them: the speakers, though the screen is listed first (the
        // levels as the owner's PC keeps them); the other way round, the screen.
        assert_eq!(pick(&[(SCREEN, Some(2), A_SCREEN), (FIVE, Some(1), USB), (PC, Some(4), SPEAKERS)]), Some(PC));
        assert_eq!(pick(&[(PC, Some(2), SPEAKERS), (SCREEN, Some(4), A_SCREEN), (FIVE, None, USB)]), Some(SCREEN));
        // Headphones that came since the player last chose go before what he chose then.
        assert_eq!(pick(&[(PC, Some(4), SPEAKERS), (FIVE, None, USB), (HEADPHONES, None, USB)]), Some(HEADPHONES));
        // None ever chosen, or passed over together: Windows' own rank.
        assert_eq!(pick(&[(FIVE, None, USB), (PC, None, (true, 10, 2)), (SCREEN, None, A_SCREEN)]), Some(PC));
        assert_eq!(pick(&[(SCREEN, Some(1), A_SCREEN), (FIVE, Some(2), USB), (PC, Some(1), (true, 10, 2))]), Some(PC));
        assert_eq!(pick(&[(FOUR, None, USB), (FIVE, Some(3), USB)]), None);
    }

    /// A controller plugged in while the game plays: the sound stays where it is. Any other new default gets the sound, also
    /// one that comes while the controller is the default; its own output gone, Windows' next.
    #[test]
    fn the_sound_follows_the_player_but_not_to_a_controller() {
        let all = [PC, FIVE, SCREEN, HEADPHONES].map(|n| Device { id: n.into(), name: n.into() });
        let level = |d: &Device| Standing { level: Some(if d.name == SCREEN { 4 } else { 2 }), ..Default::default() };
        let pick = |all: &[Device], default: &str, last: &str| the_games(all, default, last, |d| d, level).map(|d| d.name.clone());
        assert_eq!(pick(&all, PC, "").as_deref(), Some(PC));
        assert_eq!(pick(&all, FIVE, PC).as_deref(), Some(PC));
        assert_eq!(pick(&all, HEADPHONES, PC).as_deref(), Some(HEADPHONES));
        assert_eq!(pick(&all[1..], FIVE, PC).as_deref(), Some(SCREEN));
        assert_eq!(pick(&all[1..2], FIVE, PC), None);
    }

    /// What Windows tells reaches the stream's flag, through Windows' own interface; a property changed (a volume moved, a
    /// name) does not.
    #[test]
    fn windows_tells() {
        let changed = Arc::new(AtomicBool::new(false));
        let told: IMMNotificationClient = Listener::from(Told(changed.clone())).cast().unwrap();
        let id = w!("an output");
        // SAFETY: Windows' own calls, on our own object.
        unsafe {
            told.OnPropertyValueChanged(id, NAME).unwrap();
            assert!(!changed.swap(false, Ordering::AcqRel));
            told.OnDefaultDeviceChanged(eRender, eConsole, id).unwrap();
            assert!(changed.swap(false, Ordering::AcqRel));
            told.OnDeviceStateChanged(id, DEVICE_STATE_ACTIVE).unwrap();
            assert!(changed.swap(false, Ordering::AcqRel));
            told.OnDeviceAdded(id).unwrap();
            assert!(changed.swap(false, Ordering::AcqRel));
            told.OnDeviceRemoved(id).unwrap();
            assert!(changed.swap(false, Ordering::AcqRel));
        }
    }

    /// What this PC's own outputs stand at (only read, nothing opened).
    #[test]
    #[ignore = "reads this PC's outputs: cargo test -p engine-sound --lib -- --ignored this_pcs_outputs --nocapture"]
    fn this_pcs_outputs() {
        let _com = Com::own();
        let list = unsafe { outputs().unwrap().EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).unwrap() };
        let there: Vec<(Device, Standing)> = (0..unsafe { list.GetCount().unwrap() })
            .map(|i| {
                let d = unsafe { list.Item(i).unwrap() };
                let k = known(&d).unwrap();
                let s = standing(&d, &k.id);
                println!("{}: {s:?}, tells when plugged: {:?}", k.name, tells_when_plugged(&d));
                (k, s)
            })
            .collect();
        println!("the default's: {:?}", the_output().map(|d| d.name));
        println!("with a controller as the default: {:?}", without_controllers(&there, |d| &d.0.name, |d| d.1).map(|d| &d.0.name));
    }
}
