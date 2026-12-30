//! signin.exe puts the sign-in page in, switches it on and off, and takes it out again.
//!
//! The sign-in screen has all rights, so everything it loads from us lies in a folder of `Program Files` that only
//! administrators can change. Windows is told about the page last, and it forgets the page first, so there is never half
//! of it. Windows' own ways to sign in are never touched.
mod names;

use names::*;
use std::{
    ffi::OsStr,
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::ExitCode,
};
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{Com::*, Registry::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const USAGE: &str = "signin install [pin | password] [--straight] [--on-this-pc]   puts the page in and switches it on
signin on | off | status                                     Windows' own sign-in always stays
signin remove                                                takes everything out again
--straight: no clock picture of Windows before the page";

/// Windows and administrators may do everything, everybody else may only read. Nothing comes from the folder above.
const RIGHTS: PCWSTR = w!("O:BAG:BAD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)");
const TITLE: &str = "Lumra Sign-in";
const DLL: &str = "lumra_signin.dll";
const EXE: &str = "signin.exe";
/// The font may be passed on together with this.
const LICENSE: &str = "Inter-LICENSE.txt";
/// What the setting for Windows' clock picture was before: a number, or "none". The same for the language bar.
const BEFORE: &str = "straight.txt";
const BAR_BEFORE: &str = "language-bar.txt";
const PROVIDERS: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Authentication\\Credential Providers";
const APPS: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\lumra-signin";
const POLICY: (HKEY, &str, &str) = (HKEY_LOCAL_MACHINE, "SOFTWARE\\Policies\\Microsoft\\Windows\\Personalization", "NoLockScreen");
/// With more than one keyboard layout and the old language bar, Windows puts that bar over the sign-in screen, "EN English"
/// at the top. This is the setting "Hidden" from its own menu, for the account that the sign-in screen runs with. The
/// bar of whoever signs in has a setting of its own, and that stays as it is.
const BAR: (HKEY, &str, &str) = (HKEY_USERS, ".DEFAULT\\Software\\Microsoft\\CTF\\LangBar", "ShowStatus");
const HIDDEN: u32 = 3;

/// Also the exit code, because the part with administrator rights is a process of its own and has no window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fail {
    Other = 1,
    NotAllowed = 2,
    Missing = 3,
    Files = 4,
    Registry = 5,
    Absent = 6,
    RealPc = 7,
    Usage = 8,
}
use Fail::*;

impl Fail {
    fn words(self) -> &'static str {
        match self {
            Other => "Something went wrong.",
            NotAllowed => "Nothing was changed, because administrator rights were not given.",
            Missing => "lumra_signin.dll, Inter.ttf and Inter-LICENSE.txt have to lie next to signin.exe.",
            Files => "The files could not be written. The page is off.",
            Registry => "Windows did not take the setting.",
            Absent => "The page is not installed.",
            RealPc => "This is a real PC, and the page was mostly tested in a virtual machine. Add --on-this-pc if you want it anyway.",
            Usage => USAGE,
        }
    }
    fn from(code: u32) -> Self {
        [NotAllowed, Missing, Files, Registry, Absent, RealPc, Usage].into_iter().find(|f| *f as u32 == code).unwrap_or(Other)
    }
}
type Did = std::result::Result<(), Fail>;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Now {
    Absent,
    Off,
    On,
    Away,
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn id() -> String {
    format!("{{{CLSID:?}}}")
}
fn provider() -> String {
    format!("{PROVIDERS}\\{}", id())
}
fn class() -> String {
    format!("SOFTWARE\\Classes\\CLSID\\{}", id())
}

fn known(folder: &GUID) -> std::result::Result<PathBuf, Fail> {
    unsafe {
        let p = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).map_err(|_| Files)?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from).map_err(|_| Files)
    }
}
fn home() -> std::result::Result<PathBuf, Fail> {
    Ok(known(&FOLDERID_ProgramFiles)?.join("lumra-signin"))
}
/// Version 0.1.0 had another name: its folder, its entry in Settings > Apps and its shortcut.
const OLD: (&str, &str, &str) = ("mac-signin", "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\mac-signin", "Mac sign-in.lnk");
fn link() -> std::result::Result<PathBuf, Fail> {
    Ok(known(&FOLDERID_CommonPrograms)?.join(format!("{TITLE}.lnk")))
}

// The registry: the part for the whole PC, and one value of the sign-in screen's own part.

fn there(key: &str) -> bool {
    unsafe {
        let mut k = HKEY::default();
        let yes = RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wide(key).as_ptr()), None, KEY_READ, &mut k).is_ok();
        if yes {
            let _ = RegCloseKey(k);
        }
        yes
    }
}
/// Windows writes changes of the registry to the disk a little later. Without this, a power cut right after "off" could
/// bring the page back, and one after "install" lost the setting of the language bar in the VM.
fn keep() {
    for (root, key) in [(HKEY_LOCAL_MACHINE, w!("SOFTWARE")), (HKEY_USERS, w!(".DEFAULT"))] {
        unsafe {
            let mut k = HKEY::default();
            if RegOpenKeyExW(root, key, None, KEY_QUERY_VALUE, &mut k).is_ok() {
                let _ = RegFlushKey(k);
                let _ = RegCloseKey(k);
            }
        }
    }
}
fn set(root: HKEY, key: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Did {
    unsafe { RegSetKeyValueW(root, PCWSTR(wide(key).as_ptr()), PCWSTR(wide(name).as_ptr()), kind.0, Some(data.as_ptr().cast()), data.len() as u32) }.ok().map_err(|_| Registry)
}
fn set_text(key: &str, name: &str, text: impl AsRef<OsStr>) -> Did {
    set(HKEY_LOCAL_MACHINE, key, name, REG_SZ, &wide(text).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>())
}
fn set_number(key: &str, name: &str, n: u32) -> Did {
    set(HKEY_LOCAL_MACHINE, key, name, REG_DWORD, &n.to_le_bytes())
}
fn number((root, key, name): (HKEY, &str, &str)) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4);
    unsafe { RegGetValueW(root, PCWSTR(wide(key).as_ptr()), PCWSTR(wide(name).as_ptr()), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) }.is_ok().then_some(v)
}
/// Not being there is fine.
fn gone(e: WIN32_ERROR) -> Did {
    if e == ERROR_SUCCESS || e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND { Ok(()) } else { Err(Registry) }
}
fn drop_key(key: &str) -> Did {
    gone(unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(wide(key).as_ptr())) })
}
fn drop_value((root, key, name): (HKEY, &str, &str)) -> Did {
    gone(unsafe { RegDeleteKeyValueW(root, PCWSTR(wide(key).as_ptr()), PCWSTR(wide(name).as_ptr())) })
}

fn now() -> Now {
    let Ok(home) = home() else { return Now::Absent };
    let count = |f| fs::read_to_string(home.join(f)).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0u32);
    if !home.join(DLL).exists() {
        Now::Absent
    } else if !there(&provider()) {
        Now::Off
    } else if count(STARTS).max(count(SENDS)) >= ENOUGH {
        Now::Away
    } else {
        Now::On
    }
}

/// The folder with the right owner and the right rights from its first moment on.
fn folder(at: &Path) -> Did {
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(RIGHTS, SDDL_REVISION_1, &mut sd, None).map_err(|_| Files)?;
        let a = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
        let p = wide(at);
        let r = match CreateDirectoryW(PCWSTR(p.as_ptr()), Some(&a)) {
            Err(e) if e.code() == ERROR_ALREADY_EXISTS.to_hresult() => {
                SetFileSecurityW(PCWSTR(p.as_ptr()), OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, sd).ok()
            }
            r => r,
        };
        LocalFree(Some(HLOCAL(sd.0)));
        r.map_err(|_| Files)
    }
}

fn at_restart(p: &Path) {
    let _ = unsafe { MoveFileExW(PCWSTR(wide(p).as_ptr()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
}

/// Takes a file away, also one that is in use: then it gets another place, and Windows deletes it when the PC restarts.
fn away(p: &Path) -> Did {
    if !p.exists() || fs::remove_file(p).is_ok() {
        return Ok(());
    }
    let windows = known(&FOLDERID_Windows)?;
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let to = windows.join("Temp").join(format!("lumra-signin-{n}.old"));
    fs::rename(p, &to).map_err(|_| Files)?;
    at_restart(&to);
    Ok(())
}

/// A new file, so it gets the rights of the folder and not those of where it came from.
fn put(to: &Path, data: &[u8]) -> Did {
    if fs::read(to).is_ok_and(|b| b == data) {
        return Ok(());
    }
    away(to)?;
    fs::write(to, data).map_err(|_| Files)?;
    if fs::read(to).is_ok_and(|b| b == data) { Ok(()) } else { Err(Files) }
}

fn forget_crashes(home: &Path) -> Did {
    away(&home.join(STARTS))?;
    away(&home.join(SENDS))?;
    away(&home.join(ALONE))
}

/// Writes down what a setting is now, once, so that it can be given back.
fn note(home: &Path, file: &str, what: (HKEY, &str, &str)) -> Did {
    let to = home.join(file);
    if to.exists() { Ok(()) } else { put(&to, number(what).map_or("none".into(), |n| n.to_string()).as_bytes()) }
}
/// Gives a setting this number, or back what was there before. Nothing without a note about that.
fn change(home: &Path, file: &str, (root, key, name): (HKEY, &str, &str), to: Option<u32>) -> Did {
    let Ok(before) = fs::read_to_string(home.join(file)) else { return Ok(()) };
    match to.or(before.trim().parse().ok()) {
        Some(n) => set(root, key, name, REG_DWORD, &n.to_le_bytes()),
        None => drop_value((root, key, name)),
    }
}
/// Takes Windows' clock picture and the language bar away, or gives both back.
fn clear(home: &Path, yes: bool) -> Did {
    change(home, BEFORE, POLICY, yes.then_some(1))?;
    change(home, BAR_BEFORE, BAR, yes.then_some(HIDDEN))
}

fn shortcut(exe: &Path) -> Did {
    let to = link()?;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let make = || -> Result<()> {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(PCWSTR(wide(exe).as_ptr()))?;
            l.SetDescription(w!("Switches the macOS-style sign-in page on or off"))?;
            l.SetIconLocation(w!("%SystemRoot%\\System32\\shell32.dll"), 47)?; // a padlock
            l.cast::<IPersistFile>()?.Save(PCWSTR(wide(&to).as_ptr()), true)
        };
        make().map_err(|_| Files)
    }
}

fn on() -> Did {
    let home = home()?;
    if !home.join(DLL).exists() {
        return Err(Absent);
    }
    forget_crashes(&home)?;
    let c = class();
    set_text(&c, "", TITLE)?;
    set_text(&format!("{c}\\InprocServer32"), "", home.join(DLL))?;
    set_text(&format!("{c}\\InprocServer32"), "ThreadingModel", "Apartment")?;
    clear(&home, true)?;
    set_text(&provider(), "", TITLE)
}

fn off() -> Did {
    drop_key(&provider())?; // first, so Windows does not ask us again whatever comes after
    clear(&home()?, false)?;
    drop_key(&class())
}

fn install(args: &[String]) -> Did {
    let has = |a: &str| args.iter().any(|x| x == a);
    let me = std::env::current_exe().map_err(|_| Missing)?;
    let from = me.parent().ok_or(Missing)?;
    let files = [DLL, FONT, LICENSE].map(|f| fs::read(from.join(f)).map(|b| (f, b)));
    let program = fs::read(&me).map_err(|_| Missing)?;
    let home = home()?;
    off()?; // an older one
    // One with the old name goes, after it has given back Windows' settings. So ours writes down the true ones.
    let old = known(&FOLDERID_ProgramFiles)?.join(OLD.0);
    let clock = fs::read(old.join(CLOCK));
    clear(&old, false)?;
    take_out(&old, OLD.1, &known(&FOLDERID_CommonPrograms)?.join(OLD.2))?;
    folder(&home)?;
    if let Ok(c) = clock {
        put(&home.join(CLOCK), &c)?;
    }
    for f in files {
        let (name, data) = f.map_err(|_| Missing)?;
        put(&home.join(name), &data)?;
    }
    put(&home.join(EXE), &program)?;
    put(&home.join(MODE), if has("password") { b"password" } else { b"pin" })?;
    note(&home, BAR_BEFORE, BAR)?;
    if has("--straight") { note(&home, BEFORE, POLICY)? } else { away(&home.join(BEFORE))? }
    let exe = home.join(EXE);
    shortcut(&exe)?;
    set_text(APPS, "DisplayName", TITLE)?;
    set_text(APPS, "DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    set_text(APPS, "DisplayIcon", format!("{}\\System32\\shell32.dll,47", known(&FOLDERID_Windows)?.display()))?;
    set_text(APPS, "InstallLocation", &home)?;
    set_text(APPS, "UninstallString", format!("\"{}\" remove --ask", exe.display()))?;
    set_number(APPS, "NoModify", 1)?;
    set_number(APPS, "NoRepair", 1)?;
    on()
}

/// The entry in Settings > Apps, the shortcut and the folder.
fn take_out(home: &Path, entry: &str, link: &Path) -> Did {
    drop_key(entry)?;
    away(link)?;
    if !home.exists() {
        return Ok(());
    }
    for f in fs::read_dir(home).map_err(|_| Files)?.flatten() {
        away(&f.path())?;
    }
    fs::remove_dir(home).map_err(|_| Files)
}

fn remove() -> Did {
    off()?;
    take_out(&home()?, APPS, &link()?)
}

fn is_admin() -> bool {
    unsafe {
        let (mut t, mut e, mut n) = (HANDLE::default(), TOKEN_ELEVATION::default(), 0);
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
            return false;
        }
        let r = GetTokenInformation(t, TokenElevation, Some((&raw mut e).cast()), size_of_val(&e) as u32, &mut n);
        let _ = CloseHandle(t);
        r.is_ok() && e.TokenIsElevated != 0
    }
}

/// The same command again, after Windows has asked for administrator rights.
fn as_admin(args: &[String]) -> Did {
    unsafe {
        let me = wide(std::env::current_exe().map_err(|_| Other)?);
        let args = wide(args.join(" ")); // only words that we know, see `run`
        let mut x = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: PCWSTR(me.as_ptr()), lpParameters: PCWSTR(args.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
        ShellExecuteExW(&mut x).map_err(|_| NotAllowed)?;
        let mut code = 1;
        WaitForSingleObject(x.hProcess, INFINITE);
        let r = GetExitCodeProcess(x.hProcess, &mut code);
        let _ = CloseHandle(x.hProcess);
        if r.is_ok() && code == 0 { Ok(()) } else { Err(Fail::from(code)) }
    }
}

/// Changes something: "install", "on", "off" or "remove".
fn run(args: &[String]) -> Did {
    // All of this before Windows asks for rights, and nothing else ever goes into that second command.
    let what = args.first().map_or("", String::as_str);
    let options: &[&str] = if what == "install" { &["pin", "password", "--straight", "--on-this-pc"] } else { &[] };
    if !["install", "on", "off", "remove"].contains(&what) || args.iter().skip(1).any(|a| !options.contains(&a.as_str())) {
        return Err(Usage);
    }
    if what == "install" && !there("SOFTWARE\\Oracle\\VirtualBox Guest Additions") && !args.iter().any(|a| a == "--on-this-pc") {
        return Err(RealPc);
    }
    if !is_admin() {
        return as_admin(args);
    }
    let r = match what {
        "install" => install(&args[1..]),
        "on" => on(),
        "off" => off(),
        _ => remove(),
    };
    keep();
    r
}

fn state(n: Now) -> &'static str {
    match n {
        Now::Absent => "not installed",
        Now::Off => "off: Windows' own sign-in is there",
        Now::On => "on: unlocking shows our page, and Esc shows Windows' own sign-in",
        Now::Away => "stays away: it crashed or froze, so Windows' own sign-in is there. \"signin on\" lets it try again",
    }
}

fn say(words: &str, how: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, PCWSTR(wide(words).as_ptr()), PCWSTR(wide(TITLE).as_ptr()), how | MB_SETFOREGROUND) }
}

/// From the Start menu: how it is, and one question.
fn window() -> Did {
    let (words, what) = match now() {
        Now::Absent => return Err(Absent),
        Now::On => ("The Lumra sign-in page is on.\n\nSwitch it off? The next time you lock the PC, Windows' own sign-in is there.", "off"),
        Now::Off => ("The Lumra sign-in page is off.\n\nSwitch it on? It comes when you lock the PC. Esc always shows Windows' own sign-in.", "on"),
        Now::Away => ("The Lumra sign-in page crashed or froze, so it stays away and Windows' own sign-in is there.\n\nLet it try again?", "on"),
    };
    if say(words, MB_YESNO | MB_ICONQUESTION) != IDYES {
        return Ok(());
    }
    run(&[what.into()])?;
    say(if what == "on" { "The Lumra sign-in page is on." } else { "The Lumra sign-in page is off." }, MB_ICONINFORMATION);
    Ok(())
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let ask = args.iter().position(|a| a == "--ask").map(|i| args.remove(i)).is_some();
    let r = match args.first().map(String::as_str) {
        None => window(),
        Some("status") => {
            println!("{}", state(now()));
            return ExitCode::SUCCESS;
        }
        _ if ask && say("Remove the Lumra sign-in page? Windows' own sign-in stays as it is.", MB_YESNO | MB_ICONQUESTION) != IDYES => return ExitCode::SUCCESS,
        _ => run(&args),
    };
    match r {
        Ok(()) => {
            if !args.is_empty() && !ask {
                println!("{}", state(now()));
            }
            ExitCode::SUCCESS
        }
        Err(f) => {
            if args.is_empty() || ask {
                say(f.words(), MB_ICONWARNING);
            } else {
                eprintln!("{}", f.words());
            }
            ExitCode::from(f as u8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_written_as_windows_wants_it() {
        assert_eq!(id(), "{5B0E6C52-7C1D-4F0A-9A53-1F6F0F6F7A11}");
    }

    #[test]
    fn exit_codes_come_back_as_the_same_words() {
        for f in [Other, NotAllowed, Missing, Files, Registry, Absent, RealPc, Usage] {
            assert_eq!(Fail::from(f as u32), f);
        }
        assert_eq!(Fail::from(0xc0000005), Other); // it crashed
    }

    /// None of these may ask for rights or change anything.
    #[test]
    fn unknown_words_change_nothing() {
        for a in ["", "pin", "instal", "off now", "on pin", "install pin&calc", "install --straight remove", "remove --on-this-pc", "ON"] {
            let words: Vec<String> = a.split_whitespace().map(String::from).collect();
            assert_eq!(run(&words), Err(Usage), "{a}");
        }
    }
}
