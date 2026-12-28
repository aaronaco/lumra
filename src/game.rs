//! Game mode, for as long as a game has the whole screen. The desktop stops everything that nobody can see then, and the
//! programs that the user has chosen run slower, so that the processor is there for the game. Nothing is closed or frozen, and
//! the game itself is never opened or changed: Windows is only asked for the path that belongs to its process number.
//!
//! "Slower" is what Task Manager calls efficiency mode, but not with the lowest priority: a call in a chat program should go on.
//! How each program was before stands in a file until it is that way again, so that also a crash leaves nothing slow.
use crate::{
    app::app,
    cfg::{self, Cfg},
    full, lock,
    procs::{self, Open},
    quiz,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::c_void,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS},
    Win32::{Foundation::*, System::Registry::*, System::Threading::*, UI::WindowsAndMessaging::*},
    core::*,
};

/// Programs that were started meanwhile are found after this many looks of two seconds.
const AGAIN: u32 = 8;
const CALM: Duration = Duration::from_millis(1500);

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static LOOKS: Cell<u32> = const { Cell::new(0) };
    static LAST: Cell<(u32, Is)> = const { Cell::new((0, Is::Other)) }; // the program in front
    static UNSURE: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) }; // it has the screen since then, and nobody knows what it is
    static QUESTION: RefCell<Option<String>> = const { RefCell::new(None) }; // to ask when nothing has the whole screen any more
    static FREE: Cell<Option<Instant>> = const { Cell::new(None) }; // since when nothing has the whole screen
    static ASKED: RefCell<HashSet<String>> = RefCell::default();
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

#[derive(Clone, Copy, PartialEq, Debug)]
enum Is {
    Game,
    Other,
    Unsure,
}

/// Where the shops for games put them.
const SHELVES: [&str; 5] = ["\\steamapps\\common\\", "\\riot games\\", "\\xboxgames\\", "\\epic games\\", "\\gog games\\"];

/// These often have the whole screen, and nobody needs to be asked about them: browsers, players, slides, calls and remote screens.
const OTHERS: [&str; 34] = [
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe", "vlc.exe", "mpv.exe", "mpc-hc64.exe", "mpc-be64.exe", "potplayermini64.exe", "wmplayer.exe", "microsoft.media.player.exe", "video.ui.exe",
    "photos.exe", "powerpnt.exe", "winword.exe", "excel.exe", "acrobat.exe", "acrord32.exe", "sumatrapdf.exe", "zoom.exe", "ms-teams.exe", "discord.exe", "spotify.exe", "obs64.exe", "code.exe", "windowsterminal.exe", "virtualboxvm.exe", "vmware.exe",
    "mstsc.exe", "applicationframehost.exe", "mac-shell.exe",
];

/// Files that come with games: the engines Unity and Godot, the shops, players for videos in games, and guards against cheating.
const BESIDE: [&str; 19] = [
    "unityplayer.dll", "gameassembly.dll", "steam_api.dll", "steam_api64.dll", "steam_appid.txt", "galaxy.dll", "galaxy64.dll", "eossdk-win64-shipping.dll", "eossdk-win32-shipping.dll", "microsoftgame.config", "data.win", "bink2w64.dll", "bink2w32.dll", "binkw64.dll",
    "binkw32.dll", "easyanticheat", "battleye", "start_protected_game.exe", "gameoverlayrenderer64.dll",
];

/// `beside` are the names in the folder of the program `file`. All in small letters.
fn looks_like_a_game(file: &str, beside: &HashSet<String>) -> bool {
    let stem = file.trim_end_matches(".exe");
    let unreal = ["-win64-shipping", "-win32-shipping", "-wingdk-shipping"].iter().any(|e| stem.ends_with(e));
    unreal || BESIDE.iter().any(|b| beside.contains(*b)) || [".pck", "_data"].iter().any(|e| beside.contains(&format!("{stem}{e}")))
}

/// The names of the files beside a program. No file is opened.
fn neighbours(path: &str) -> HashSet<String> {
    let Some((dir, _)) = path.rsplit_once('\\') else { return Default::default() };
    // More than that is no folder of a game.
    std::fs::read_dir(format!("\\\\?\\GLOBALROOT{dir}")).map_or_else(|_| Default::default(), |d| d.flatten().take(3000).map(|f| f.file_name().to_string_lossy().to_lowercase()).collect())
}

/// `known` are the paths of the games that Windows knows, `more` and `not` the file names of which the user said what they are.
fn kind(path: &str, known: &[String], more: &[String], not: &[String], beside: impl FnOnce() -> HashSet<String>) -> Is {
    let file = path.rsplit('\\').next().unwrap_or_default();
    let has = |v: &[String]| v.iter().any(|m| m == file);
    if has(more) {
        return Is::Game;
    }
    let own = path.split('\\').nth(3) == Some("windows"); // after \Device\HarddiskVolume3
    if has(not) || own || OTHERS.contains(&file) {
        return Is::Other;
    }
    if SHELVES.iter().any(|s| path.contains(s)) || known.iter().any(|k| k.split_once(':').is_some_and(|(_, k)| k.len() > 1 && path.ends_with(k))) || looks_like_a_game(file, &beside()) {
        return Is::Game;
    }
    Is::Unsure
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
        wonder(c);
        let p = path(pid).unwrap_or_default();
        let is = if p.is_empty() { Is::Other } else { kind(&p, &known(), &names(&c.s("game.games", "")), &names(&c.s("game.not_games", "")), || neighbours(&p)) };
        LAST.set((pid, is));
        if is == Is::Unsure {
            UNSURE.set(Some((p.rsplit('\\').next().unwrap_or_default().into(), Instant::now())));
        }
    }
    LAST.get().1 == Is::Game
}

// ---- the question ----

/// The app that nobody knows has lost the screen. Was it there long enough to ask about it?
fn wonder(c: &Cfg) {
    let Some((file, since)) = UNSURE.take() else { return };
    let long = since.elapsed() >= Duration::from_secs_f32(c.n("game.ask_after", 60.0, 0.0, 3600.0));
    if long && c.b("game.ask", true) && ASKED.with_borrow_mut(|a| a.insert(file.clone())) {
        QUESTION.set(Some(file));
    }
}

/// Something covers the question that nobody has answered yet. It comes back after that.
pub fn covered() {
    if let Some(file) = quiz::close() {
        QUESTION.set(Some(file));
    }
}

/// The user said what it was.
pub fn answer(file: &str, game: bool) {
    let key = if game { "games" } else { "not_games" };
    let mut v = names(&app().cfg().s(&format!("game.{key}"), ""));
    if !v.iter().any(|n| n == file) {
        v.push(file.into());
    }
    if cfg::set("game", key, &format!("\"{}\"", v.join(" / "))).is_ok() {
        crate::apply_settings();
    }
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
    if full::on() {
        FREE.set(None);
    } else {
        let free = FREE.get().unwrap_or_else(Instant::now);
        FREE.set(Some(free));
        if LAST.get().1 == Is::Unsure {
            wonder(&c);
            LAST.set((0, Is::Other)); // it counts anew when it comes back
        }
        // Not at once: while a game ends, Windows may say for a moment that it is there again.
        if free.elapsed() > CALM && QUESTION.with_borrow(|q| q.is_some()) && !full::busy() && !lock::locked()
            && let Some(file) = QUESTION.take()
        {
            let _ = quiz::show(&file);
        }
    }
}

/// The settings have changed.
pub fn apply() {
    LAST.set((0, Is::Other));
    UNSURE.take();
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
    format!("on={} slowed={} front={:?} question={}\n", on(), SLOWED.with_borrow(Vec::len), LAST.get().1, QUESTION.with_borrow(|q| q.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_told_from_other_programs() {
        let known = vec!["d:\\riot\\game\\league.exe".to_string(), "x:".into(), "".into()];
        let vol = "\\device\\harddiskvolume3";
        let is = |p: &str, k: &[String], more: &str, beside: &[&str]| kind(&format!("{vol}{p}"), k, &names(more), &names("notes.exe"), || beside.iter().map(|b| b.to_string()).collect());
        assert_eq!(is("\\riot\\game\\league.exe", &known, "", &[]), Is::Game);
        assert_eq!(is("\\riot\\game\\other.exe", &known, "", &[]), Is::Unsure);
        assert_eq!(is("\\steamapps\\common\\some game\\play.exe", &[], "", &[]), Is::Game);
        assert_eq!(is("\\program files\\google\\chrome\\application\\chrome.exe", &known, "", &[]), Is::Other, "a video in full screen");
        assert_eq!(is("\\windows\\system32\\some.scr", &known, "", &[]), Is::Other);
        assert_eq!(is("\\old\\chess.exe", &[], "Chess.exe / go.exe", &[]), Is::Game);
        assert_eq!(is("\\old\\notes.exe", &[], "", &["steam_api64.dll"]), Is::Other, "the user said no");
        for b in ["steam_api64.dll", "unityplayer.dll", "chess_data", "chess.pck"] {
            assert_eq!(is("\\old\\chess.exe", &[], "", &["readme.txt", b]), Is::Game, "{b}");
        }
        assert_eq!(is("\\old\\chess.exe", &[], "", &["go_data", "data", "readme.txt"]), Is::Unsure);
        assert_eq!(is("\\old\\chess-win64-shipping.exe", &[], "", &[]), Is::Game);
    }

    #[test]
    fn the_files_beside_a_program_are_found() {
        let v = neighbours(&path(std::process::id()).unwrap());
        assert!(v.contains(&std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase()));
        assert!(neighbours("\\device\\harddiskvolume3\\no such folder\\a.exe").is_empty());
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
