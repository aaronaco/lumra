//! A sign-in page for Windows that looks like the lock screen of a Mac. It is a "credential provider", an add-on for the
//! sign-in screen of Windows. `signin.exe` (main.rs) puts it in and takes it out.
//!
//! It runs inside LogonUI.exe, so four rules hold everywhere:
//! - A restart helps: when nobody got in with our page, the next start shows Windows' own sign-in.
//! - Windows' own ways to sign in stay. Esc takes our screen away and shows them.
//! - Windows' own screen takes over when we crash or freeze.
//! - What is typed goes straight to Windows and is wiped after that. It is never written down, not even its length.
#![allow(non_snake_case)]
mod names;
mod overlay;
mod provider;
mod user;
// The drawing comes from mac-shell, so this page and its lock screen always look the same.
#[allow(dead_code)]
#[path = "../../mac-shell/src/dates.rs"]
mod dates;
#[allow(dead_code)]
#[path = "../../mac-shell/src/gfx.rs"]
mod gfx;
#[path = "../../mac-shell/src/page.rs"]
mod page;
#[allow(dead_code)]
#[path = "../../mac-shell/src/signs.rs"]
mod signs;
#[allow(dead_code)]
#[path = "../../mac-shell/src/sys.rs"]
mod sys;
#[allow(dead_code)]
#[path = "../../mac-shell/src/win.rs"]
mod win;

use names::*;
use std::{
    ffi::c_void,
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicIsize, Ordering::Relaxed},
    },
};
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::ConvertSidToStringSidW, LookupAccountNameW, PSID, SECURITY_MAX_SID_SIZE, SID_NAME_USE},
        System::{
            Com::*,
            Diagnostics::ToolHelp::*,
            LibraryLoader::*,
            RemoteDesktop::*,
            SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime},
            SystemServices::DLL_PROCESS_ATTACH,
            Threading::{GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, TerminateProcess},
        },
    },
    core::*,
};

pub static HERE: AtomicIsize = AtomicIsize::new(0);

/// The folder that this add-on lies in, which only administrators can change. Everything it reads and writes is there.
pub fn home() -> &'static Path {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let mut b = [0u16; 1024];
        let n = unsafe { GetModuleFileNameW(Some(HMODULE(HERE.load(Relaxed) as *mut _)), &mut b) } as usize;
        PathBuf::from(String::from_utf16_lossy(&b[..n])).parent().map(Path::to_path_buf).unwrap_or_default()
    })
}

/// Steps and error codes, for finding mistakes. Never call this with anything that was typed, nor how long it is.
pub fn log(s: impl AsRef<str>) {
    let t = unsafe { GetLocalTime() };
    if let Ok(mut f) = OpenOptions::new().append(true).create(true).open(home().join(LOG)) {
        let _ = writeln!(f, "{:02}:{:02}:{:02}.{:03} {} {}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds, std::process::id(), s.as_ref());
    }
}

/// Starts the log again when it is long.
pub fn short_log() {
    if std::fs::metadata(home().join(LOG)).is_ok_and(|m| m.len() > 256 << 10) {
        forget(LOG);
    }
}

fn setting(file: &str) -> String {
    std::fs::read_to_string(home().join(file)).unwrap_or_default().trim().to_string()
}

pub fn mode() -> String {
    setting(MODE)
}

fn count(file: &str) -> u32 {
    setting(file).parse().unwrap_or(0)
}
fn one_more(file: &str) -> bool {
    std::fs::write(home().join(file), (count(file) + 1).to_string()).is_ok()
}
fn forget(file: &str) {
    let _ = std::fs::remove_file(home().join(file));
}
pub fn may_try() -> bool {
    // Without a way to count there is no way to stop, so then we stay away too.
    count(STARTS) < ENOUGH && count(SENDS) < ENOUGH && one_more(STARTS)
}
pub fn lived() {
    forget(STARTS);
}

/// Whether our page may come while nobody is signed in. A restart must always help somebody who cannot get in: when the
/// last page of that kind did not end well, Windows' own sign-in is there until the next start.
pub fn may_come_first() -> bool {
    let Some(now) = this_session() else { return false };
    let come = first(&setting(ALONE), &now);
    log(format!("nobody is signed in, our page may come: {come}"));
    if !come {
        keep(ALONE, &format!("away {now}"));
    }
    come
}

/// Our page comes now, with nobody signed in. Without a note of that there is no way back, so then it must not.
pub fn comes_first() -> bool {
    this_session().is_some_and(|now| keep(ALONE, &format!("page {now}")))
}

/// Whether our page may come after this note from before.
fn first(note: &str, now: &str) -> bool {
    match note.split_once(' ') {
        Some(("page", at)) => at == now,
        Some(("away", at)) => at != now,
        _ => note.is_empty(),
    }
}

#[test]
fn a_restart_helps() {
    assert!(first("", "2"));
    assert!(first("page 2", "2")); // the same screen, back after a while
    assert!(!first("page 1", "2")); // nobody got in before the restart
    assert!(!first("away 2", "2")); // and that holds for the whole start
    assert!(first("away 1", "2")); // but not for the one after it
    assert!(!first("nonsense", "2"));
}

/// Somebody is in, or has Windows' own screen in front.
pub fn not_stuck() {
    if setting(ALONE).starts_with("page") {
        forget(ALONE);
    }
}

/// Writes it to the disk right away, because the next thing may be the power button.
fn keep(file: &str, text: &str) -> bool {
    std::fs::File::create(home().join(file)).and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.sync_all())).is_ok()
}

/// The time format of who is signed in, for the next start.
pub fn clock(theirs: Option<String>) -> String {
    match theirs {
        Some(t) => {
            if t != setting(CLOCK) {
                keep(CLOCK, &t);
            }
            t
        }
        None => setting(CLOCK),
    }
}

/// How long this sign-in screen has been there, in milliseconds.
pub fn age() -> u64 {
    let (mut born, mut a, mut b, mut c) = Default::default();
    let _ = unsafe { GetProcessTimes(GetCurrentProcess(), &mut born, &mut a, &mut b, &mut c) };
    let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    n(unsafe { GetSystemTimeAsFileTime() }).saturating_sub(n(born)) / 10_000
}

/// When the program that started this sign-in screen began. Windows starts a new one with the PC, also when it was only
/// asleep on the disk, and after signing out. Not when the screen comes back after a while.
fn this_session() -> Option<String> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let (me, mut parent, mut more) = (std::process::id(), None, Process32FirstW(all, &mut p).is_ok());
        while more && parent.is_none() {
            parent = (p.th32ProcessID == me).then_some(p.th32ParentProcessID);
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = CloseHandle(all);
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, parent?).ok()?;
        let (mut born, mut a, mut b, mut c) = Default::default();
        let r = GetProcessTimes(h, &mut born, &mut a, &mut b, &mut c);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(format!("{}-{}", born.dwHighDateTime, born.dwLowDateTime))
    }
}

pub fn sending() {
    one_more(SENDS);
}
pub fn answered() {
    forget(SENDS);
}

/// Our page does not move any more and covers Windows' own. Ends the sign-in screen. Windows starts it again, and we stay
/// away from then on.
pub fn frozen() -> ! {
    log("our page is frozen, ending this sign-in screen");
    let _ = std::fs::write(home().join(STARTS), ENOUGH.to_string());
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 1) };
    std::process::abort()
}

/// What Windows knows about the session behind this sign-in screen.
fn session(what: WTS_INFO_CLASS) -> String {
    unsafe {
        let (mut p, mut n) = (PWSTR::null(), 0);
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, what, &mut p, &mut n).is_err() || p.is_null() {
            return String::new();
        }
        let s = p.to_string().unwrap_or_default();
        WTSFreeMemory(p.0.cast());
        s
    }
}

/// Whether somebody is signed in behind this sign-in screen. Windows says "sign in" for unlocking too, so it does not tell us.
pub fn someone_is_signed_in() -> bool {
    !session(WTSUserName).is_empty()
}

/// The id of who is signed in, such as S-1-5-21-... A PC can have several accounts, and only this one can unlock.
pub fn who_is_signed_in() -> Option<String> {
    let (name, domain) = (session(WTSUserName), session(WTSDomainName));
    if name.is_empty() {
        return None;
    }
    let full = win::wide(&if domain.is_empty() { name } else { format!("{domain}\\{name}") });
    unsafe {
        let (mut sid, mut n) = ([0u8; SECURITY_MAX_SID_SIZE as usize], SECURITY_MAX_SID_SIZE);
        let (mut place, mut m, mut kind) = ([0u16; 256], 256, SID_NAME_USE::default());
        let sid = PSID(sid.as_mut_ptr().cast());
        LookupAccountNameW(None, PCWSTR(full.as_ptr()), Some(sid), &mut n, Some(PWSTR(place.as_mut_ptr())), &mut m, &mut kind).ok()?;
        let mut p = PWSTR::null();
        ConvertSidToStringSidW(sid, &mut p).ok()?;
        let s = p.to_string().ok();
        LocalFree(Some(HLOCAL(p.0.cast())));
        s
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
        HERE.store(h.0 as isize, Relaxed);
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
