//! A first test, only for a virtual machine: can a sign-in add-on (a "credential provider") cover the whole sign-in
//! screen of Windows, and can it hand over a password or a PIN that was typed there?
//!
//! It runs inside LogonUI.exe, so three rules hold everywhere:
//! - It does nothing when nobody is signed in yet, so starting the PC always shows Windows' own sign-in.
//! - Windows' own ways to sign in stay. Esc takes our screen away and shows them.
//! - What is typed goes straight to Windows and is wiped after that. It is never written down, not even its length.
#![allow(non_snake_case)]
mod overlay;
mod provider;

use std::{ffi::c_void, fs::OpenOptions, io::Write, sync::atomic::AtomicIsize};
use windows::{
    Win32::{
        Foundation::*,
        System::{
            Com::*,
            LibraryLoader::*,
            RemoteDesktop::*,
            SystemInformation::GetLocalTime,
            SystemServices::DLL_PROCESS_ATTACH,
        },
    },
    core::*,
};

pub const CLSID: GUID = GUID::from_u128(0x5b0e6c52_7c1d_4f0a_9a53_1f6f0f6f7a11);
/// Windows' own provider for the PIN.
pub const PIN: GUID = GUID::from_u128(0xd6886603_9d2f_4eb2_b667_1971041fa96b);
pub static HERE: AtomicIsize = AtomicIsize::new(0);
const HOME: &str = "C:\\mac-signin";

/// Steps and error codes for the test. Never call this with anything that was typed.
pub fn log(s: impl AsRef<str>) {
    let t = unsafe { GetLocalTime() };
    if let Ok(mut f) = OpenOptions::new().append(true).create(true).open(format!("{HOME}\\log.txt")) {
        let _ = writeln!(f, "{:02}:{:02}:{:02}.{:03} {} {}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds, std::process::id(), s.as_ref());
    }
}

/// A word that the test wrote into a file.
pub fn setting(file: &str) -> String {
    std::fs::read_to_string(format!("{HOME}\\{file}")).unwrap_or_default().trim().to_string()
}

/// "password", "pin" or "crash". Nothing: this add-on does nothing.
pub fn mode() -> String {
    setting("mode.txt")
}

/// Windows starts a crashed sign-in screen again, with us in it, so a mistake of ours could lock somebody out. Each start
/// is counted here until our screen has lived for two seconds. After two starts that did not, we stay away.
const TRIES: &str = "C:\\mac-signin\\tries.txt";
pub fn may_try() -> bool {
    let n: u32 = setting("tries.txt").parse().unwrap_or(0);
    // Without a way to count there is no way to stop, so then we stay away too.
    n < 2 && std::fs::write(TRIES, (n + 1).to_string()).is_ok()
}
pub fn lived() {
    let _ = std::fs::remove_file(TRIES);
}

/// Whether somebody is signed in behind this sign-in screen. Windows says "sign in" for unlocking too, so it does not tell us.
pub fn someone_is_signed_in() -> bool {
    unsafe {
        let (mut p, mut n) = (PWSTR::null(), 0);
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSUserName, &mut p, &mut n).is_err() || p.is_null() {
            return false;
        }
        let yes = *p.0 != 0;
        WTSFreeMemory(p.0.cast());
        yes
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        unsafe { *out = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let p: IUnknown = provider::Provider::default().into();
        unsafe { p.query(iid, out).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllMain(h: HMODULE, why: u32, _: *mut c_void) -> BOOL {
    if why == DLL_PROCESS_ATTACH {
        HERE.store(h.0 as isize, std::sync::atomic::Ordering::Relaxed);
        let _ = unsafe { DisableThreadLibraryCalls(h) };
    }
    true.into()
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(class: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    unsafe {
        *out = std::ptr::null_mut();
        if *class != CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let f: IClassFactory = Factory.into();
        f.query(iid, out)
    }
}

/// Our own thread may still be drawing, so this stays loaded until LogonUI ends. It always does after signing in.
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
