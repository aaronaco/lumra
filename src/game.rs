//! Game mode, for as long as a game has the whole screen. The desktop stops everything that nobody can see then, and the
//! programs that the user has chosen run slower, so that the processor is there for the game. Nothing is closed or frozen, and
//! the game itself is never opened or changed: Windows is only asked for the path that belongs to its process number.
//!
//! "Slower" is what Task Manager calls efficiency mode, but not with the lowest priority: a call in a chat program should go on.
//! How each program was before stands in a file until it is that way again, so that also a crash leaves nothing slow.
use crate::{
    app::app,
    cfg::{self, Cfg},
    full,
    procs::{self, Open},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::c_void,
    path::PathBuf,
};
use windows::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS},
    Win32::{Foundation::*, System::Registry::*, System::Threading::*, UI::WindowsAndMessaging::*},
    core::*,
};

/// Programs that were started meanwhile are found after this many looks of two seconds.
const AGAIN: u32 = 8;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static LOOKS: Cell<u32> = const { Cell::new(0) };
    static LAST: Cell<(u32, bool)> = const { Cell::new((0, false)) }; // the program in front, and whether it is a game
    static SLOWED: RefCell<Vec<Before>> = const { RefCell::new(vec![]) };
}

/// A game has the screen, and the desktop keeps quiet.
pub fn on() -> bool {
    ON.get()
}

// ---- which programs are games ----

/// The path of a running program as Windows keeps it, "\Device\HarddiskVolume3\...", in small letters. This does not open it.
fn path(pid: u32) -> Option<String> {
    #[repr(C)]
    struct Ask {
        pid: usize,
        name: UNICODE_STRING,
    }
    let mut b = [0u16; 1024];
    let mut a = Ask { pid: pid as usize, name: UNICODE_STRING { Length: 0, MaximumLength: size_of_val(&b) as u16, Buffer: PWSTR(b.as_mut_ptr()) } };
    let r = unsafe { NtQuerySystemInformation(SYSTEM_INFORMATION_CLASS(88), &mut a as *mut _ as *mut c_void, size_of::<Ask>() as u32, &mut 0) };
    let n = a.name.Length as usize / 2;
    (r.is_ok() && n > 0).then(|| String::from_utf16_lossy(&b[..n]).to_lowercase())
}

/// Where the shops for games put them.
const SHELVES: [&str; 5] = ["\\steamapps\\common\\", "\\riot games\\", "\\xboxgames\\", "\\epic games\\", "\\gog games\\"];

/// `known` are the paths of the games that Windows knows, `more` the file names that the user added.
fn is_game(path: &str, known: &[String], more: &[String]) -> bool {
    let file = path.rsplit('\\').next().unwrap_or_default();
    SHELVES.iter().any(|s| path.contains(s)) || more.iter().any(|m| m == file) || known.iter().any(|k| k.split_once(':').is_some_and(|(_, k)| k.len() > 1 && path.ends_with(k)))
}

/// The list that Windows keeps for its own game mode and Game Bar.
fn known() -> Vec<String> {
    let mut v = vec![];
    unsafe {
        let mut all = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("System\\GameConfigStore\\Children"), None, KEY_READ, &mut all).is_err() {
            return v;
        }
        for i in 0.. {
            let (mut name, mut n) = ([0u16; 128], 128);
            if RegEnumKeyExW(all, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            let (mut b, mut size) = ([0u16; 520], 1040);
            if RegGetValueW(all, PCWSTR(name.as_ptr()), w!("MatchedExeFullPath"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)).is_ok() {
                v.push(String::from_utf16_lossy(&b[..(size as usize / 2).saturating_sub(1)]).to_lowercase());
            }
        }
        let _ = RegCloseKey(all);
    }
    v
}

/// The program in front has the whole screen: is it one to keep quiet for?
fn wanted(c: &Cfg) -> bool {
    if !c.b("game.enabled", true) || !full::on() {
        return false;
    }
    if c.s("game.when", "games") == "fullscreen" {
        return true;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    if pid == 0 {
        return on(); // between two windows
    }
    if LAST.get().0 != pid {
        LAST.set((pid, path(pid).is_some_and(|p| is_game(&p, &known(), &names(&c.s("game.games", ""))))));
    }
    LAST.get().1
}

// ---- on and off ----

/// Called every two seconds, and when a full-screen app or another window came or went.
pub fn check() {
    let c = app().cfg();
    let want = wanted(&c);
    if ON.replace(want) != want {
        LOOKS.set(0);
        if !want {
            stop();
        }
    }
    if want {
        let n = LOOKS.get();
        LOOKS.set(n + 1);
        if n % AGAIN == 0 {
            slow(&names(&c.s("game.slow", "")));
        }
    }
}

/// The settings have changed.
pub fn apply() {
    LAST.set((0, false));
    if on() {
        stop(); // the next look does it again, with the new list
        LOOKS.set(0);
    }
    check();
}

/// Gives all programs back what they had.
pub fn stop() {
    if !SLOWED.take().is_empty() {
        restore();
    }
}

// ---- slower programs ----

/// Names of programs with a slash between them, which no file name can have.
pub fn names(list: &str) -> Vec<String> {
    list.split('/').map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty()).collect()
}

pub fn turned(mut v: Vec<String>, name: &str) -> String {
    match v.iter().position(|n| n == name) {
        Some(i) => drop(v.remove(i)),
        None => v.push(name.into()),
    }
    v.join(" / ")
}

/// These stay as they are, whatever the settings say: Windows, the sound, and what belongs to a game or watches over it.
fn hands_off(file: &str) -> bool {
    const NOT: [&str; 12] = ["audiodg.exe", "ctfmon.exe", "textinputhost.exe", "taskmgr.exe", "vgc.exe", "vgtray.exe", "vgm.exe", "battleye.exe", "beservice.exe", "beservice_x64.exe", "gamebar.exe", "faceit.exe"];
    const PARTS: [&str; 6] = ["riot", "league", "valorant", "vanguard", "easyanticheat", "anticheat"];
    procs::ALWAYS.contains(&file) || NOT.contains(&file) || PARTS.iter().any(|p| file.contains(p))
}

const SPEED: u32 = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;

/// How a program was before.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Before {
    pid: u32,
    born: u64, // Windows gives the numbers of programs that ended to new ones
    priority: u32,
    control: u32,
    state: u32,
}

impl Before {
    fn line(&self) -> String {
        format!("{} {} {} {} {}\n", self.pid, self.born, self.priority, self.control, self.state)
    }
    fn read(l: &str) -> Option<Self> {
        let v: Vec<u64> = l.split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let [pid, born, priority, control, state] = v[..] else { return None };
        Some(Self { pid: pid as u32, born, priority: priority as u32, control: control as u32, state: state as u32 })
    }
}

fn now(pid: u32, o: &Open) -> Option<Before> {
    unsafe {
        let (mut born, mut a, mut b, mut c) = Default::default();
        GetProcessTimes(o.0, &mut born, &mut a, &mut b, &mut c).ok()?;
        let mut t = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
        GetProcessInformation(o.0, ProcessPowerThrottling, &mut t as *mut _ as *mut c_void, size_of_val(&t) as u32).ok()?;
        let priority = GetPriorityClass(o.0);
        (priority != 0).then_some(Before { pid, born: (born.dwHighDateTime as u64) << 32 | born.dwLowDateTime as u64, priority, control: t.ControlMask, state: t.StateMask })
    }
}

fn throttle(o: &Open, control: u32, state: u32) {
    let t = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: control, StateMask: state };
    let _ = unsafe { SetProcessInformation(o.0, ProcessPowerThrottling, &t as *const _ as *const c_void, size_of_val(&t) as u32) };
}

/// Browsers already do this to their own pages in the background.
fn low(priority: u32) -> bool {
    [IDLE_PRIORITY_CLASS.0, BELOW_NORMAL_PRIORITY_CLASS.0].contains(&priority)
}

fn paper() -> PathBuf {
    cfg::dir().join("slowed.txt")
}

/// Slows all programs with these file names that are not slow yet.
fn slow(files: &[String]) {
    let files: HashSet<&str> = files.iter().map(String::as_str).filter(|f| !hands_off(f)).collect();
    if files.is_empty() {
        return;
    }
    let me = procs::session(std::process::id());
    let had: HashSet<(u32, u64)> = SLOWED.with_borrow(|s| s.iter().map(|b| (b.pid, b.born)).collect());
    let mut new = vec![];
    for p in procs::read() {
        if !files.contains(p.name.to_lowercase().as_str()) || procs::session(p.pid) != me {
            continue;
        }
        let Ok(o) = Open::new(p.pid, PROCESS_SET_INFORMATION) else { continue }; // it runs as an administrator
        if let Some(b) = now(p.pid, &o).filter(|b| !had.contains(&(b.pid, b.born))) {
            new.push((b, o));
        }
    }
    if new.is_empty() {
        return;
    }
    SLOWED.with_borrow_mut(|s| s.extend(new.iter().map(|n| n.0)));
    let text: String = SLOWED.with_borrow(|s| s.iter().map(Before::line).collect());
    if std::fs::write(paper(), text).is_err() {
        SLOWED.with_borrow_mut(|s| s.truncate(s.len() - new.len()));
        return; // without the paper nobody could undo it after a crash
    }
    for (b, o) in &new {
        if !low(b.priority) {
            let _ = unsafe { SetPriorityClass(o.0, BELOW_NORMAL_PRIORITY_CLASS) };
        }
        throttle(o, b.control | SPEED, b.state | SPEED);
    }
}

/// Undoes what stands on the paper, also what a copy that crashed left behind. Only what is still as we left it: a program may
/// have chosen something else for itself meanwhile.
pub fn restore() {
    let Ok(text) = std::fs::read_to_string(paper()) else { return };
    for b in text.lines().filter_map(Before::read) {
        let Ok(o) = Open::new(b.pid, PROCESS_SET_INFORMATION) else { continue };
        let Some(n) = now(b.pid, &o).filter(|n| n.born == b.born) else { continue };
        if !low(b.priority) && n.priority == BELOW_NORMAL_PRIORITY_CLASS.0 {
            let _ = unsafe { SetPriorityClass(o.0, PROCESS_CREATION_FLAGS(b.priority)) };
        }
        if n.control & n.state & SPEED != 0 {
            throttle(&o, n.control & !SPEED | b.control & SPEED, n.state & !SPEED | b.state & SPEED);
        }
    }
    let _ = std::fs::remove_file(paper());
}

/// The programs to choose from, with what they call themselves: the chosen ones, then the largest others that are running.
pub fn choices(chosen: &[String]) -> Vec<(String, String)> {
    let me = procs::session(std::process::id());
    let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()).to_lowercase();
    let mut all = procs::Sampler::default().look();
    all.retain(|g| !hands_off(&g.key) && g.pids.iter().any(|p| procs::session(*p) == me));
    all.sort_by_key(|g| std::cmp::Reverse(g.memory));
    let mut v: Vec<(String, String)> = chosen.iter().map(|c| (c.clone(), c.trim_end_matches(".exe").to_string())).collect();
    for g in all {
        let old = v.iter().position(|c| c.0 == g.key);
        if old.is_none() && v.len() >= 16.max(chosen.len()) {
            continue;
        }
        let a = procs::about(&g.file, &g.pids);
        match old {
            Some(i) => v[i].1 = a.name,
            None if a.path.is_empty() || a.path.to_lowercase().starts_with(&windows) => {}
            None => v.push((g.key, a.name)),
        }
    }
    v
}

/// For the tests.
pub fn describe() -> String {
    format!("on={} slowed={}\n", on(), SLOWED.with_borrow(Vec::len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_told_from_other_programs() {
        let known = vec!["d:\\riot\\game\\league.exe".to_string(), "x:".into(), "".into()];
        let vol = "\\device\\harddiskvolume3";
        assert!(is_game(&format!("{vol}\\riot\\game\\league.exe"), &known, &[]));
        assert!(!is_game(&format!("{vol}\\riot\\game\\other.exe"), &known, &[]));
        assert!(is_game(&format!("{vol}\\steamapps\\common\\some game\\play.exe"), &[], &[]));
        assert!(!is_game(&format!("{vol}\\program files\\google\\chrome\\application\\chrome.exe"), &known, &[]), "a video in full screen");
        assert!(is_game(&format!("{vol}\\old\\chess.exe"), &[], &names("Chess.exe / go.exe")));
    }

    #[test]
    fn windows_tells_the_path_without_opening_anything() {
        let mine = std::env::current_exe().unwrap().display().to_string().to_lowercase();
        let p = path(std::process::id()).unwrap();
        assert!(p.starts_with("\\device\\") && p.ends_with(mine.split_once(':').unwrap().1), "{p}");
        assert_eq!(path(0xffff_fff0), None);
    }

    #[test]
    fn some_programs_are_never_slowed() {
        for f in ["explorer.exe", "dwm.exe", "mac-shell.exe", "audiodg.exe", "vgc.exe", "riotclientservices.exe", "leagueclientux.exe", "league of legends.exe", "easyanticheat_eos.exe"] {
            assert!(hands_off(f), "{f}");
        }
        for f in ["msedge.exe", "discord.exe", "code.exe"] {
            assert!(!hands_off(f), "{f}");
        }
    }

    #[test]
    fn the_paper_can_be_read_again() {
        let b = Before { pid: 7, born: 133_000_000_000_000_001, priority: 32, control: 0, state: 0 };
        assert_eq!(Before::read(&b.line()), Some(b));
        assert_eq!(Before::read("7 x 32"), None);
        assert_eq!(Before::read(""), None);
    }

    #[test]
    fn a_program_goes_on_the_list_and_off() {
        assert_eq!(turned(names("A.exe"), "b.exe"), "a.exe / b.exe");
        assert_eq!(turned(names("a.exe / b.exe"), "a.exe"), "b.exe");
        assert_eq!(turned(names(""), "a.exe"), "a.exe");
    }
}
