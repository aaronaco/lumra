//! Live system facts: theme, battery, CPU, memory, network, volume and clock.
use crate::win::wide;
use std::{
    cell::{Cell, RefCell},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Globalization::*,
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        NetworkManagement::IpHelper::*,
        Storage::FileSystem::*,
        System::{Com::*, IO::DeviceIoControl, Power::*, Registry::*, SystemInformation::*, WindowsProgramming::QueryIdleProcessorCycleTime},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

pub fn reg_dword(path: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, path, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut n))
    };
    r.is_ok().then_some(v)
}

/// Whether something is in the Recycle Bin. Windows keeps the matching picture in the registry, which is read at once.
/// Counting what is inside took 1.5 seconds with 148 things in it.
pub fn bin_full() -> bool {
    let read = |name| {
        let (mut b, mut n) = ([0u16; 260], 520u32);
        let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CLSID\\{645FF040-5081-101B-9F08-00AA002F954E}\\DefaultIcon");
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) };
        r.is_ok().then(|| String::from_utf16_lossy(&b[..(n as usize / 2).min(b.len())]).to_lowercase())
    };
    read(PCWSTR::null()).is_some_and(|now| read(w!("full")).as_ref() == Some(&now))
}

const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

pub fn light(theme: &str) -> bool {
    match theme {
        "light" => true,
        "dark" => false,
        _ => reg_dword(PERSONALIZE, w!("SystemUsesLightTheme")).unwrap_or(1) != 0,
    }
}
pub fn transparency() -> bool {
    reg_dword(PERSONALIZE, w!("EnableTransparency")).unwrap_or(1) != 0
}

/// Switches Windows and all programs that follow it between dark and light.
pub fn set_dark(on: bool) {
    let v = !on as u32;
    for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
        let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, name, REG_DWORD.0, Some(&v as *const _ as *const _), 4) };
    }
    // Programs look again when told so. A program that hangs must not hold us up, hence the thread.
    std::thread::spawn(|| unsafe {
        let what = w!("ImmersiveColorSet");
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    });
}

/// Asks the built-in screen something. Fails when there is none, such as with only an external monitor.
fn lcd(code: u32, send: &[u8], back: &mut [u8]) -> Result<u32> {
    unsafe {
        let h = Owned::new(CreateFileW(w!("\\\\.\\LCD"), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)?);
        let mut n = 0;
        DeviceIoControl(*h, code, Some(send.as_ptr() as *const _), send.len() as u32, Some(back.as_mut_ptr() as *mut _), back.len() as u32, Some(&mut n), None)?;
        Ok(n)
    }
}
/// Brightness of the built-in screen in percent.
pub fn brightness() -> Option<u32> {
    let mut b = [0u8; 3]; // which value is in use (1 = charger), the one for the charger, the one for the battery
    let n = lcd(0x230498, &[], &mut b).ok()?;
    (n == 3).then_some(if b[0] == 1 { b[1] } else { b[2] }.min(100) as u32)
}
pub fn set_brightness(p: u32) {
    let p = p.min(100) as u8;
    let _ = lcd(0x23049C, &[3, p, p], &mut []); // 3 = on the charger and on the battery
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Battery {
    pub present: bool,
    pub pct: u8,
    pub plugged: bool,
    pub charging: bool,
    /// Minutes until it is empty, as Windows thinks. 0 when it does not know, and with the charger.
    pub left: u32,
}

pub fn battery() -> Battery {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return Battery::default();
    }
    Battery {
        present: s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100,
        pct: s.BatteryLifePercent.min(100),
        plugged: s.ACLineStatus == 1,
        charging: s.BatteryFlag != 255 && s.BatteryFlag & 8 != 0,
        left: if s.ACLineStatus == 1 || s.BatteryLifeTime == u32::MAX { 0 } else { s.BatteryLifeTime / 60 },
    }
}

/// When it was measured, the cycles until then in which a processor was idle and all there were, and the percentage.
#[derive(Default)]
pub struct Cpu(Cell<Option<(Instant, u64, u64, u32)>>);

impl Cpu {
    /// Percent of the whole processor used in the last seconds. It counts cycles, as Windows does for its own idle threads.
    /// The times in GetSystemTimes only move in steps of 16 ms for each processor: a quiet PC then shows anything from 0 to
    /// 30%. A new look needs time to pass, so clicks in between change nothing.
    pub fn read(&self) -> u32 {
        let was = self.0.get();
        if let Some((at, _, _, p)) = was && at.elapsed() < Duration::from_millis(1500) {
            return p;
        }
        let Some((idle, all)) = cycles() else { return 0 };
        let p = was.map_or(0, |w| busy(idle.saturating_sub(w.1), all.saturating_sub(w.2)));
        self.0.set(Some((Instant::now(), idle, all, p)));
        p
    }
}

/// The cycles of all processors so far: idle ones, and all.
pub fn cycles() -> Option<(u64, u64)> {
    let mut idle = [0u64; 64]; // a group of processors is never larger
    let mut n = size_of_val(&idle) as u32;
    let all = unsafe {
        QueryIdleProcessorCycleTime(&mut n, Some(idle.as_mut_ptr())).ok()?;
        core::arch::x86_64::_rdtsc()
    };
    let n = n as usize / size_of::<u64>();
    Some((idle[..n].iter().sum(), all * n as u64))
}

fn busy(idle: u64, total: u64) -> u32 {
    if total == 0 { 0 } else { ((100 * total.saturating_sub(idle) + total / 2) / total) as u32 }
}

/// (percent used, used GB, total GB)
pub fn memory() -> (u32, f32, f32) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() {
        return (0, 0.0, 0.0);
    }
    let gb = |b: u64| b as f32 / 1073741824.0;
    (m.dwMemoryLoad, gb(m.ullTotalPhys - m.ullAvailPhys), gb(m.ullTotalPhys))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Net {
    Off,
    Wifi,
    Wired,
}

pub fn net() -> Net {
    unsafe {
        let mut idx = 0u32;
        // Asks the routing table only. Nothing is sent to this address.
        if GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut idx) != 0 {
            return Net::Off;
        }
        let mut row = MIB_IF_ROW2 { InterfaceIndex: idx, ..Default::default() };
        if GetIfEntry2(&mut row).is_err() {
            return Net::Off;
        }
        if row.Type == 71 { Net::Wifi } else { Net::Wired }
    }
}

/// Counts how often Windows chose another loudspeaker, or one came or went.
static SPEAKERS: AtomicU32 = AtomicU32::new(0);

#[implement(IMMNotificationClient)]
struct Watch;

impl IMMNotificationClient_Impl for Watch_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        SPEAKERS.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        SPEAKERS.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender {
            SPEAKERS.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// The loudspeaker in use. Opening its volume takes Windows about 4 ms and reading an open one 0.02 ms, so it stays open
/// until there is another loudspeaker.
struct Speaker {
    all: IMMDeviceEnumerator,
    told: bool, // Windows tells us about changes
    seen: u32,
    now: Option<(String, IAudioEndpointVolume)>,
}

thread_local!(static SPEAKER: RefCell<Option<Speaker>> = const { RefCell::new(None) });

impl Speaker {
    fn new() -> Result<Self> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            // Windows does not hold on to the listener itself, and calls it until the program ends. So it is never let go:
            // without this the next change of a sound device ended the program.
            let ears = std::mem::ManuallyDrop::new(IMMNotificationClient::from(Watch));
            let told = all.RegisterEndpointNotificationCallback(&*ears).is_ok();
            let mut s = Self { all, told, seen: 0, now: None };
            s.look();
            Ok(s)
        }
    }

    fn look(&mut self) {
        self.seen = SPEAKERS.load(Ordering::Relaxed);
        self.now = self.open().ok();
    }

    fn open(&self) -> Result<(String, IAudioEndpointVolume)> {
        unsafe {
            let d = self.all.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let id = d.GetId()?;
            let name = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as *const _));
            Ok((name, d.Activate(CLSCTX_ALL, None)?))
        }
    }
}

/// The loudspeaker in use: its name for Windows, and its volume.
pub fn speaker() -> Result<(String, IAudioEndpointVolume)> {
    SPEAKER.with_borrow_mut(|s| {
        let s = match s {
            Some(s) => s,
            None => s.insert(Speaker::new()?),
        };
        if !s.told || s.seen != SPEAKERS.load(Ordering::Relaxed) {
            s.look();
        }
        s.now.clone().ok_or(ERROR_NOT_FOUND.to_hresult().into())
    })
}

fn sound<T>(f: impl Fn(&IAudioEndpointVolume) -> Result<T>) -> Option<T> {
    f(&speaker().ok()?.1).ok().or_else(|| {
        // It can be gone before Windows says so.
        SPEAKER.with_borrow_mut(|s| s.iter_mut().for_each(Speaker::look));
        f(&speaker().ok()?.1).ok()
    })
}

/// (percent, muted). None when there is no sound device.
pub fn volume() -> Option<(u32, bool)> {
    sound(|v| unsafe { Ok(((v.GetMasterVolumeLevelScalar()? * 100.0).round() as u32, v.GetMute()?.as_bool())) })
}
pub fn change_volume(step: i32) {
    if let Some((now, _)) = volume() {
        sound(|v| unsafe { v.SetMasterVolumeLevelScalar((now as i32 + step).clamp(0, 100) as f32 / 100.0, std::ptr::null()) });
    }
}
/// Sets the volume, and turns the sound back on if it was muted.
pub fn set_volume(p: u32) {
    sound(|v| unsafe {
        v.SetMasterVolumeLevelScalar(p.min(100) as f32 / 100.0, std::ptr::null())?;
        if p > 0 && v.GetMute()?.as_bool() { v.SetMute(false, std::ptr::null()) } else { Ok(()) }
    });
}
pub fn toggle_mute() {
    if let Some((_, m)) = volume() {
        sound(|v| unsafe { v.SetMute(!m, std::ptr::null()) });
    }
}

/// The time now, in the way Windows writes a format, for example "h:mm tt".
pub fn time(format: &str) -> String {
    time_at(None, format)
}
/// The same for another time.
pub fn time_at(t: Option<&SYSTEMTIME>, format: &str) -> String {
    let mut b = [0u16; 80];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), t.map(|t| t as *const _), PCWSTR(wide(format).as_ptr()), Some(&mut b)) };
    String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize])
}

pub fn clock(date: &str, time: &str) -> String {
    let mut d = [0u16; 80];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, PCWSTR(wide(date).as_ptr()), Some(&mut d), PCWSTR::null()) };
    format!("{}  {}", String::from_utf16_lossy(&d[..(n.max(1) - 1) as usize]), self::time(time)).trim().to_string()
}


#[cfg(test)]
mod tests {
    use super::*;

    static GONE: AtomicU32 = AtomicU32::new(0);
    impl Drop for Watch {
        fn drop(&mut self) {
            GONE.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn the_processor_is_measured_over_a_while() {
        assert_eq!((busy(100, 100), busy(0, 100), busy(994, 1000), busy(996, 1000), busy(0, 0)), (0, 100, 1, 0, 0));
        let c = Cpu::default();
        let first = c.read();
        let end = Instant::now() + Duration::from_millis(60);
        while Instant::now() < end {
            assert_eq!(c.read(), first, "asking again at once changes nothing");
        }
    }

    #[test]
    fn the_listener_for_loudspeakers_stays() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        drop(IMMNotificationClient::from(Watch));
        assert_eq!(GONE.load(Ordering::SeqCst), 1, "one that is let go is gone at once");
        let s = Speaker::new().unwrap();
        assert!(s.told);
        drop(s);
        assert_eq!(GONE.load(Ordering::SeqCst), 1, "Windows still calls this one");
    }

    /// What the bar would say, every two seconds, to compare with Task Manager.
    /// cargo test how_busy_it_is -- --ignored --nocapture
    #[test]
    #[ignore]
    fn how_busy_it_is() {
        let c = Cpu::default();
        c.read();
        for _ in 0..8 {
            std::thread::sleep(Duration::from_secs(2));
            println!("{}%", c.read());
        }
    }

    /// How long each look takes on this PC. It only reads.
    /// cargo test what_a_look_costs -- --ignored --nocapture
    #[test]
    #[ignore]
    fn what_a_look_costs() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let time = |what: &str, f: &dyn Fn()| {
            let mut v: Vec<f64> = (0..200).map(|_| { let t = std::time::Instant::now(); f(); t.elapsed().as_secs_f64() * 1000.0 }).collect();
            let first = v[0];
            v.sort_by(f64::total_cmp);
            println!("{what}: first {first:.3} ms, middle {:.3}, 95% {:.3}, longest {:.3}", v[100], v[190], v[199]);
        };
        time("volume", &|| { volume(); });
        time("cycles", &|| { cycles(); });
        time("battery", &|| { battery(); });
        time("net", &|| { net(); });
        time("clock", &|| drop(clock("ddd MMM d", "h:mm tt")));
        time("brightness", &|| { brightness(); });
        time("theme", &|| { light("auto"); });
    }
}
