//! Apps that go on running after their last window closed, such as chat programs. The dock keeps them, with a grey dot.
use crate::{
    apps::Entry,
    icons::{APPS, BIN},
    own, procs, trace,
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

/// These run for many programs or for Windows itself, so that one of them runs says nothing about an app.
const SHARED: [&str; 26] = [
    "explorer.exe", "applicationframehost.exe", "systemsettings.exe", "svchost.exe", "dllhost.exe", "rundll32.exe", "mmc.exe", "conhost.exe", "openconsole.exe", "cmd.exe", "powershell.exe", "pwsh.exe",
    "bash.exe", "wsl.exe", "python.exe", "pythonw.exe", "java.exe", "javaw.exe", "node.exe", "wscript.exe", "cscript.exe", "mshta.exe", "msiexec.exe", "update.exe", "msedgewebview2.exe", "mac-shell.exe",
];

fn file(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn tells(path: &str) -> bool {
    path.ends_with(".exe") && !SHARED.contains(&file(path))
}

/// Paths of programs, in small letters.
type Paths = HashSet<String>;

/// The programs an app may be running as: those that have shown windows for it, and the one the Start menu starts.
fn programs(e: &Entry, seen: &HashMap<String, Paths>) -> Paths {
    if own::by_id(&e.id).is_some() || [APPS, BIN].contains(&e.id.as_str()) {
        return Default::default();
    }
    let mut target = e.target.to_lowercase();
    // Many chat programs are started by an updater, which stands beside the folders of all their versions.
    if let Some(dir) = target.strip_suffix("\\update.exe") {
        target = format!("{dir}\\*\\{}.exe", e.name.to_lowercase());
    }
    let of = seen.get(&e.id).into_iter().flatten().cloned();
    of.chain([target]).filter(|p| tells(p)).collect()
}

/// Which of these apps run. A program that shows windows for another app is running for that one.
fn running(want: &HashMap<String, Paths>, busy: &Paths, now: &[String]) -> HashSet<String> {
    want.iter().filter(|(_, p)| now.iter().any(|n| p.iter().any(|p| procs::fits(p, n)) && !busy.iter().any(|b| procs::fits(b, n)))).map(|(id, _)| id.clone()).collect()
}

#[derive(Default)]
pub struct Behind {
    seen: RefCell<HashMap<String, Paths>>,
    known: RefCell<HashSet<isize>>, // the windows that were asked already
    want: RefCell<HashMap<String, Paths>>,
    now: RefCell<HashSet<String>>,
    changed: Cell<Option<Instant>>, // when an app last lost its windows
    looked: Cell<Option<Instant>>,
}

impl Behind {
    /// Remembers which programs these windows belong to.
    pub fn learn<'a>(&self, all: impl Iterator<Item = (&'a str, &'a [HWND])>) {
        let (mut known, mut seen, mut new) = (self.known.borrow_mut(), self.seen.borrow_mut(), HashSet::new());
        for (id, wins) in all {
            for h in wins {
                if !known.contains(&(h.0 as isize)) && let Some(p) = procs::path_of(*h) {
                    seen.entry(id.into()).or_default().insert(p);
                }
                new.insert(h.0 as isize);
            }
        }
        *known = new; // Windows gives the numbers of closed windows to new ones
    }

    /// Whether this app has shown a window since the desktop started.
    pub fn met(&self, id: &str) -> bool {
        self.seen.borrow().contains_key(id)
    }

    /// Looks which of these apps, that have no window, still run. That takes a list of all processes, so it is only read when
    /// other apps are asked for, or after a while.
    pub fn look<'a>(&self, quiet: impl Iterator<Item = &'a Entry>, open: impl Iterator<Item = &'a Entry>) {
        let seen = self.seen.borrow();
        let want: HashMap<String, Paths> = quiet.map(|e| (e.id.clone(), programs(e, &seen))).filter(|w| !w.1.is_empty()).collect();
        if *self.want.borrow() == want && !self.due() {
            return;
        }
        self.looked.set(Some(Instant::now()));
        let busy: Paths = open.flat_map(|e| programs(e, &seen)).collect();
        let _t = trace::Span::new("processes");
        let now = if want.is_empty() { vec![] } else { procs::paths(&want.values().flatten().map(|p| file(p)).collect()) };
        *self.now.borrow_mut() = running(&want, &busy, &now);
        *self.want.borrow_mut() = want;
    }

    /// An app closed its last window, or was told to stop. Most programs end soon after that, so it is watched for a while.
    pub fn watch(&self) {
        self.changed.set(Some(Instant::now()));
        self.looked.set(None);
    }

    /// Time to look again.
    pub fn due(&self) -> bool {
        let soon = self.changed.get().is_some_and(|t| t.elapsed() < Duration::from_secs(12));
        self.looked.get().is_none_or(|t| t.elapsed() >= if soon { Duration::from_millis(400) } else { Duration::from_secs(10) })
    }

    pub fn has(&self, id: &str) -> bool {
        self.now.borrow().contains(id)
    }

    /// Ends an app that has no window any more.
    pub fn stop(&self, id: &str) {
        let Some(p) = self.want.borrow().get(id).cloned() else { return };
        std::thread::spawn(move || procs::end(&p));
        self.watch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, target: &str) -> Entry {
        Entry { name: id.into(), id: id.into(), target: target.into() }
    }
    fn set(v: &[&str]) -> Paths {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn an_app_is_known_by_its_programs() {
        let seen = HashMap::from([("chat".to_string(), set(&["c:\\chat\\app-2\\chat.exe"])), ("calc".into(), set(&["c:\\windows\\system32\\applicationframehost.exe"]))]);
        assert_eq!(programs(&app("chat", "C:\\chat\\Update.exe"), &seen), set(&["c:\\chat\\app-2\\chat.exe", "c:\\chat\\*\\chat.exe"]), "the updater starts it, but is not it");
        assert_eq!(programs(&app("mail", "c:\\mail\\Mail.exe"), &seen), set(&["c:\\mail\\mail.exe"]));
        for (id, target) in [("calc", ""), ("files", "c:\\windows\\explorer.exe"), ("store!app", ""), (APPS, ""), (BIN, ""), (own::FINDER.id, "c:\\x\\finder.exe"), ("manual", "c:\\x\\manual.pdf")] {
            assert!(programs(&app(id, target), &seen).is_empty(), "{id}");
        }
    }

    #[test]
    fn a_program_runs_for_the_app_that_shows_it() {
        let want = HashMap::from([("web app".to_string(), set(&["c:\\web.exe"])), ("chat".into(), set(&["c:\\chat.exe"])), ("gone".into(), set(&["c:\\gone.exe"]))]);
        let now = ["c:\\web.exe", "c:\\chat.exe"].map(String::from);
        assert_eq!(running(&want, &set(&["c:\\web.exe"]), &now), set(&["chat"]), "the browser itself is open, so its web app may well be closed");
        let old = HashMap::from([("chat".to_string(), set(&["c:\\chat\\*\\chat.exe"]))]);
        for (path, yes) in [("c:\\chat\\app-3\\chat.exe", true), ("c:\\chat\\update.exe", false), ("c:\\other\\app-3\\chat.exe", false)] {
            assert_eq!(!running(&old, &set(&[]), &[path.to_string()]).is_empty(), yes, "{path}");
        }
        assert_eq!(running(&want, &set(&[]), &now), set(&["chat", "web app"]));
    }

    #[test]
    fn it_looks_again_soon_after_a_change() {
        let b = Behind::default();
        assert!(b.due());
        b.looked.set(Some(Instant::now()));
        assert!(!b.due());
        b.watch();
        assert!(b.due());
    }
}
