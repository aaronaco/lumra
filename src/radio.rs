//! Wi-Fi and Bluetooth switches, and the networks nearby. Windows can take seconds to answer, so every call runs on a thread of its own
//! and the answer comes back to the main window as a message.
use crate::nets::{self, Around, Near};
use windows::{
    Devices::Radios::*,
    Networking::Connectivity::*,
    Win32::{
        Foundation::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::*,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Wifi,
    Bluetooth,
}

/// What to do before reading how things are.
#[derive(Clone, PartialEq, Debug)]
pub enum Job {
    Look,
    Switch(Kind, bool),
    /// Also read the networks nearby, and look around for new ones or not.
    List(bool),
    Join(Near),
}

/// `None` means this computer has no such radio, or Windows does not let programs switch it.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub network: String, // name of the Wi-Fi network in use
    pub around: Around,  // only read while the list is open
    pub refused: bool,   // Windows did not even try to join
}

fn kind(k: Kind) -> RadioKind {
    match k {
        Kind::Wifi => RadioKind::WiFi,
        Kind::Bluetooth => RadioKind::Bluetooth,
    }
}

fn read(job: &Job) -> Result<Radios> {
    let mut r = Radios::default();
    if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
        return Ok(r);
    }
    for radio in Radio::GetRadiosAsync()?.join()? {
        let k = radio.Kind()?;
        if let Job::Switch(which, on) = job
            && kind(*which) == k
        {
            let _ = radio.SetStateAsync(if *on { RadioState::On } else { RadioState::Off })?.join();
        }
        let on = Some(radio.State()? == RadioState::On);
        match k {
            RadioKind::WiFi => r.wifi = r.wifi.max(on),
            RadioKind::Bluetooth => r.bluetooth = r.bluetooth.max(on),
            _ => {}
        }
    }
    if r.wifi == Some(true) {
        for p in NetworkInformation::GetConnectionProfiles()? {
            if p.IsWlanConnectionProfile()? && p.GetNetworkConnectivityLevel()? != NetworkConnectivityLevel::None {
                r.network = p.ProfileName()?.to_string();
            }
        }
        match job {
            Job::List(scan) => r.around = nets::around(*scan),
            Job::Join(n) => {
                r.refused = !nets::join(n);
                r.around = nets::around(false);
            }
            _ => {}
        }
    }
    Ok(r)
}

/// Does the job, then sends the state of both radios to `main`. `ask` comes back with the answer.
pub fn ask(main: HWND, ask: usize, job: Job) {
    let main = main.0 as isize;
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let p = Box::into_raw(Box::new(read(&job).unwrap_or_default()));
        if PostMessageW(Some(HWND(main as *mut _)), crate::RADIOS, WPARAM(ask), LPARAM(p as isize)).is_err() {
            drop(Box::from_raw(p));
        }
        CoUninitialize();
    });
}
