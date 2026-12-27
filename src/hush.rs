//! Keeps Windows' own banners away while ours are on. For each app Windows has a switch "Show notification banners"; off
//! only means that nothing pops up, the notification still goes into the list. Windows keeps it as the value ShowBanner in
//! the registry of the user. That place is not documented, so this file does as little as it can: it writes down what was
//! there before it changes anything, changes only that value, and puts exactly that back.
//!
//! A value that is not ours any more is left alone: the user changed it in Windows' settings meanwhile.
use crate::{cfg, notes, win::wide};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};
use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::*,
};

const APPS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings";

/// What an app's value is, or was.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Was {
    NoKey, // Windows has nothing about this app
    Nothing,
    Value(u32),
}
use Was::*;

const OFF: Was = Value(0);

/// Where Windows keeps these values. The tests have one of their own.
trait Store {
    fn apps(&self) -> Vec<String>;
    /// `None` when it cannot be read, or is something else than a number. Then it stays alone.
    fn get(&self, app: &str) -> Option<Was>;
    fn set(&self, app: &str, to: Was) -> bool;
}

/// Whose banner a notification gets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Whose {
    Ours,
    Windows, // it shows its own this time
    Nobody,  // the user does not want any from this app
}

/// These keep Windows' banner, because it has buttons that ours cannot show: questions of Windows itself, alarms and calls.
fn theirs(app: &str) -> bool {
    let a = app.to_lowercase();
    ["windows.", "microsoft.windowsalarms_", "microsoft.yourphone_"].iter().any(|p| a.starts_with(p))
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn line(app: &str, was: Was) -> String {
    let v = match was {
        NoKey => "no key".into(),
        Nothing => "nothing".into(),
        Value(v) => v.to_string(),
    };
    format!("{v}\t{app}\n")
}

fn lines(text: &str) -> Vec<(String, Was)> {
    let one = |l: &str| {
        let (v, app) = l.split_once('\t')?;
        let was = match v {
            "no key" => NoKey,
            "nothing" => Nothing,
            v => Value(v.parse().ok()?),
        };
        Some((app.to_string(), was))
    };
    text.lines().filter_map(one).collect()
}

fn noted(note: &Path) -> Vec<(String, Was)> {
    fs::read_to_string(note).map(|t| lines(&t)).unwrap_or_default()
}

/// The whole list, on the disk before anything goes on. Half of a list can never be there.
fn write_down(note: &Path, all: &[(String, Was)]) -> std::io::Result<()> {
    let new = note.with_extension("new");
    let mut f = fs::File::create(&new)?;
    f.write_all(all.iter().map(|(a, w)| line(a, *w)).collect::<String>().as_bytes())?;
    f.sync_all()?;
    drop(f);
    fs::rename(new, note)
}

/// Switches Windows' banners off for these apps, after writing down what was there.
fn take(s: &dyn Store, note: &Path, apps: &[String]) -> bool {
    let mut all = noted(note);
    let mut new = vec![];
    for a in apps.iter().filter(|a| !theirs(a)) {
        let Some(was) = s.get(a).filter(|w| *w != OFF) else { continue }; // off already: the user's own choice, or ours
        if !all.iter().any(|(b, _)| same(a, b)) {
            all.push((a.clone(), was));
        }
        new.push(a);
    }
    if new.is_empty() {
        return true;
    }
    if write_down(note, &all).is_err() {
        return false; // then nothing could be put back, so leave it alone
    }
    new.into_iter().fold(true, |ok, a| s.set(a, OFF) && ok)
}

/// Puts back what was there. What cannot be put back now stays written down for the next time.
fn back(s: &dyn Store, note: &Path) {
    if !note.exists() {
        return;
    }
    let left: Vec<_> = noted(note)
        .into_iter()
        .filter(|(app, was)| match s.get(app) {
            Some(OFF) => !s.set(app, *was),
            Some(_) => false,
            None => true,
        })
        .collect();
    if left.is_empty() {
        let _ = fs::remove_file(note);
    } else {
        let _ = write_down(note, &left);
    }
}

/// For a notification that has just arrived. An app that is not ours yet is taken over, so its next one is.
fn decide(s: &dyn Store, note: &Path, app: &str) -> Whose {
    let ours = noted(note).iter().any(|(a, _)| same(a, app));
    match s.get(app) {
        Some(OFF) if ours => Whose::Ours,
        Some(OFF) => Whose::Nobody,
        // taken over once, and on again: that was the user, so it stays until the next start
        Some(_) if !ours => {
            take(s, note, &[app.into()]);
            Whose::Windows
        }
        _ => Whose::Windows,
    }
}

struct Registry {
    root: HKEY,
    at: String,
}

impl Registry {
    fn path(&self, app: &str) -> Vec<u16> {
        wide(&if app.is_empty() { self.at.clone() } else { format!("{}\\{app}", self.at) })
    }

    /// The names below a key, and how many values it has.
    fn look(&self, app: &str) -> Option<(Vec<String>, u32)> {
        unsafe {
            let mut k = HKEY::default();
            RegOpenKeyExW(self.root, PCWSTR(self.path(app).as_ptr()), None, KEY_READ, &mut k).ok().ok()?;
            let k = Owned::new(k);
            let mut values = 0;
            RegQueryInfoKeyW(*k, None, None, None, None, None, None, Some(&mut values), None, None, None, None).ok().ok()?;
            let mut all = vec![];
            loop {
                let mut b = [0u16; 256]; // as long as a name can be
                let mut n = b.len() as u32;
                if RegEnumKeyExW(*k, all.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                    return Some((all, values));
                }
                all.push(String::from_utf16_lossy(&b[..n as usize]));
            }
        }
    }

    /// An app that is known by its path has a key for every folder in it. Those have no values.
    fn walk(&self, at: &str, all: &mut Vec<String>) {
        let Some((below, values)) = self.look(at) else { return };
        if !at.is_empty() && (values > 0 || below.is_empty()) {
            all.push(at.into());
        }
        for b in below {
            self.walk(&if at.is_empty() { b } else { format!("{at}\\{b}") }, all);
        }
    }
}

impl Store for Registry {
    fn apps(&self) -> Vec<String> {
        let mut all = vec![];
        self.walk("", &mut all);
        all
    }

    fn get(&self, app: &str) -> Option<Was> {
        let (path, mut v, mut n) = (self.path(app), 0u32, 4u32);
        match unsafe { RegGetValueW(self.root, PCWSTR(path.as_ptr()), w!("ShowBanner"), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) } {
            ERROR_SUCCESS => Some(Value(v)),
            ERROR_FILE_NOT_FOUND => Some(if self.look(app).is_some() { Nothing } else { NoKey }),
            _ => None,
        }
    }

    fn set(&self, app: &str, to: Was) -> bool {
        let path = self.path(app);
        let path = PCWSTR(path.as_ptr());
        unsafe {
            match to {
                Value(v) => RegSetKeyValueW(self.root, path, w!("ShowBanner"), REG_DWORD.0, Some((&raw const v).cast()), 4).is_ok(),
                Nothing => RegDeleteKeyValueW(self.root, path, w!("ShowBanner")).is_ok(),
                NoKey => {
                    let gone = RegDeleteKeyValueW(self.root, path, w!("ShowBanner")).is_ok();
                    // The key was ours too, unless Windows has put something into it since.
                    let mut at = Some(app);
                    while let Some(a) = at.filter(|a| self.look(a).is_some_and(|(below, values)| below.is_empty() && values == 0)) {
                        if RegDeleteKeyW(self.root, PCWSTR(self.path(a).as_ptr())).is_err() {
                            break;
                        }
                        at = a.rsplit_once('\\').map(|p| p.0);
                    }
                    gone
                }
            }
        }
    }
}

/// Made-up values.
#[derive(Default)]
struct Made(RefCell<BTreeMap<String, Was>>);

impl Store for Made {
    fn apps(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }
    fn get(&self, app: &str) -> Option<Was> {
        Some(self.0.borrow().get(app).copied().unwrap_or(NoKey))
    }
    fn set(&self, app: &str, to: Was) -> bool {
        if to == NoKey { self.0.borrow_mut().remove(app) } else { self.0.borrow_mut().insert(app.into(), to) };
        true
    }
}

/// For a copy under test: reads what is there, and only writes down every change it would have made. The last line about an
/// app is how it would be now.
struct Paper {
    under: Box<dyn Store>,
    log: PathBuf,
}

impl Store for Paper {
    fn apps(&self) -> Vec<String> {
        self.under.apps()
    }
    fn get(&self, app: &str) -> Option<Was> {
        noted(&self.log).into_iter().rfind(|(a, _)| same(a, app)).map(|p| p.1).or_else(|| self.under.get(app))
    }
    fn set(&self, app: &str, to: Was) -> bool {
        fs::File::options().create(true).append(true).open(&self.log).and_then(|mut f| f.write_all(line(app, to).as_bytes())).is_ok()
    }
}

/// The registry. A test with made-up notifications has made-up values too, for the apps those come from.
fn store() -> Box<dyn Store> {
    let real = || Box::new(Registry { root: HKEY_CURRENT_USER, at: APPS.into() });
    if std::env::var_os("MAC_SHELL_CONFIG").is_none() {
        return real();
    }
    let under: Box<dyn Store> = match notes::sample_apps() {
        Some(apps) => Box::new(Made(RefCell::new(apps.into_iter().map(|a| (a, Nothing)).collect()))),
        None => real(),
    };
    Box::new(Paper { under, log: cfg::dir().join("banners.txt") })
}

fn note() -> PathBuf {
    cfg::dir().join("banners.before")
}

#[derive(Clone, Copy, PartialEq)]
enum Now {
    Off,
    Wanted, // ours are on, but Windows has not let us read notifications yet, so its own have to stay
    On,
}

/// One thing at a time, from whichever thread.
static NOW: Mutex<Now> = Mutex::new(Now::Off);

/// Ours are switched on or off. Windows' own only go once ours can really take their place, see `begin`.
pub fn want(on: bool) {
    let Ok(mut now) = NOW.lock() else { return };
    if !on {
        *now = Now::Off;
        back(&*store(), &note());
    } else if *now == Now::Off {
        *now = Now::Wanted;
    }
}

/// Windows lets us read its notifications.
pub fn begin() {
    let Ok(mut now) = NOW.lock() else { return };
    if *now == Now::Wanted {
        let (s, n) = (store(), note());
        back(&*s, &n); // left by a crash
        take(&*s, &n, &s.apps());
        *now = Now::On;
    }
}

/// It does not, or not any more. Nobody may miss something because of that.
pub fn sorry() {
    let Ok(mut now) = NOW.lock() else { return };
    if *now == Now::On {
        *now = Now::Wanted;
        back(&*store(), &note());
    }
}

pub fn whose(app: &str) -> Whose {
    match NOW.lock() {
        Ok(now) if *now == Now::On => decide(&*store(), &note(), app),
        _ => Whose::Windows,
    }
}

pub fn on() -> bool {
    NOW.lock().is_ok_and(|n| *n == Now::On)
}

/// Puts everything back, also when nothing is running or after a crash.
pub fn restore() {
    back(&*store(), &note());
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("mac-shell-hush-{name}-{}", std::process::id()));
            fs::create_dir_all(&d).unwrap();
            Self(d)
        }
        fn note(&self) -> PathBuf {
            self.0.join("banners.before")
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn made(all: &[(&str, Was)]) -> Made {
        Made(RefCell::new(all.iter().map(|(a, w)| (a.to_string(), *w)).collect()))
    }
    fn look(m: &Made) -> Vec<(String, Was)> {
        m.0.borrow().iter().map(|(a, w)| (a.clone(), *w)).collect()
    }

    const MIXED: [(&str, Was); 5] = [("Loud", Value(1)), ("Mail!App", Nothing), ("Odd", Value(7)), ("Silent", Value(0)), ("Windows.SystemToast.Share", Nothing)];

    #[test]
    fn everything_goes_back_as_it_was() {
        let d = Dir::new("back");
        let m = made(&MIXED);
        assert!(take(&m, &d.note(), &m.apps()));
        assert_eq!(look(&m).iter().map(|p| p.1).collect::<Vec<_>>(), [OFF, OFF, OFF, OFF, Nothing], "all but Windows' own questions");
        assert_eq!(noted(&d.note()), [("Loud".into(), Value(1)), ("Mail!App".into(), Nothing), ("Odd".into(), Value(7))], "nothing about an app that was off before");
        back(&m, &d.note());
        assert_eq!(look(&m), look(&made(&MIXED)));
        assert!(!d.note().exists());
        // switched off twice
        m.set("Mail!App", OFF);
        back(&m, &d.note());
        assert_eq!(m.get("Mail!App"), Some(OFF), "nothing of ours is left to put back");
    }

    #[test]
    fn switching_on_twice_keeps_the_first_note() {
        let d = Dir::new("twice");
        let m = made(&MIXED);
        take(&m, &d.note(), &m.apps());
        let n = noted(&d.note());
        take(&m, &d.note(), &m.apps());
        m.set("Loud", Value(1)); // as if that one had not worked
        take(&m, &d.note(), &m.apps());
        assert_eq!((noted(&d.note()), m.get("Loud")), (n, Some(OFF)));
        back(&m, &d.note());
        assert_eq!(look(&m), look(&made(&MIXED)));
    }

    #[test]
    fn an_app_that_comes_later_is_taken_over_with_its_first_notification() {
        let d = Dir::new("later");
        let m = made(&MIXED);
        take(&m, &d.note(), &m.apps());
        let whose = |a| decide(&m, &d.note(), a);
        assert_eq!((whose("Loud"), whose("Silent")), (Whose::Ours, Whose::Nobody), "the user wanted none from the second one");
        assert_eq!((whose("New"), whose("New")), (Whose::Windows, Whose::Ours), "Windows was faster with the first one");
        m.set("Late", Nothing); // Windows has already made its key
        assert_eq!((whose("Late"), whose("Late")), (Whose::Windows, Whose::Ours));
        for _ in 0..2 {
            assert_eq!(whose("Windows.SystemToast.Share"), Whose::Windows, "never taken over");
            assert_eq!(whose("Microsoft.WindowsAlarms_8wekyb3d8bbwe!App"), Whose::Windows);
        }
        back(&m, &d.note());
        assert_eq!((m.get("New"), m.get("Late")), (Some(NoKey), Some(Nothing)));
        m.set("Late", NoKey);
        assert_eq!(look(&m), look(&made(&MIXED)));
    }

    #[test]
    fn what_the_user_changed_meanwhile_stays() {
        let d = Dir::new("user");
        let m = made(&MIXED);
        take(&m, &d.note(), &m.apps());
        m.set("Mail!App", Value(1));
        assert_eq!((decide(&m, &d.note(), "Mail!App"), m.get("Mail!App")), (Whose::Windows, Some(Value(1))), "on again in Windows' settings");
        m.set("Odd", NoKey); // the app was removed
        back(&m, &d.note());
        assert_eq!((m.get("Mail!App"), m.get("Odd"), m.get("Loud")), (Some(Value(1)), Some(NoKey), Some(Value(1))));
        assert!(!d.note().exists());
    }

    /// Stops working after some changes, as a crash does.
    struct Weak<'a>(&'a Made, std::cell::Cell<usize>);
    impl Store for Weak<'_> {
        fn apps(&self) -> Vec<String> {
            self.0.apps()
        }
        fn get(&self, app: &str) -> Option<Was> {
            self.0.get(app)
        }
        fn set(&self, app: &str, to: Was) -> bool {
            let n = self.1.get();
            self.1.set(n.saturating_sub(1));
            n > 0 && self.0.set(app, to)
        }
    }

    #[test]
    fn a_crash_at_any_moment_is_put_right_at_the_next_start() {
        for on in 0..4 {
            for off in 0..4 {
                let d = Dir::new(&format!("crash{on}{off}"));
                let m = made(&MIXED);
                take(&Weak(&m, on.into()), &d.note(), &m.apps()); // with 0 it was only written down
                assert!(d.note().exists());
                let changed = look(&m).iter().zip(&MIXED).filter(|(a, b)| a.1 != b.1).count();
                assert_eq!(changed, on);
                back(&Weak(&m, off.into()), &d.note()); // and once more while putting it back
                back(&m, &d.note());
                assert_eq!((look(&m), d.note().exists()), (look(&made(&MIXED)), false), "after {on} and {off} changes");
            }
        }
    }

    #[test]
    fn without_a_note_nothing_changes() {
        let d = Dir::new("full");
        let m = made(&MIXED);
        assert!(!take(&m, &d.0.join("no such folder").join("banners.before"), &m.apps()));
        assert_eq!(look(&m), look(&made(&MIXED)));
        fs::write(d.note(), "garbage\n1\n\nx\tLoud\n").unwrap(); // a note that somebody spoiled
        back(&m, &d.note());
        assert_eq!((look(&m), d.note().exists()), (look(&made(&MIXED)), false));
    }

    #[test]
    fn a_copy_under_test_only_writes_what_it_would_do() {
        let d = Dir::new("paper");
        let log = d.0.join("banners.txt");
        let paper = || Paper { under: Box::new(made(&MIXED)), log: log.clone() };
        let p = paper();
        take(&p, &d.note(), &p.apps());
        assert_eq!(fs::read_to_string(&log).unwrap(), "0\tLoud\n0\tMail!App\n0\tOdd\n");
        assert_eq!(p.under.get("Loud"), Some(Value(1)), "nothing really changed");
        back(&paper(), &d.note()); // another run finds its way with that file alone
        assert_eq!(fs::read_to_string(&log).unwrap(), "0\tLoud\n0\tMail!App\n0\tOdd\n1\tLoud\nnothing\tMail!App\n7\tOdd\n");
        assert_eq!(paper().get("Odd"), Some(Value(7)));
    }

    /// The real calls, on a registry file of its own that only this test can see. Nothing of the user's registry is opened.
    #[test]
    #[ignore = "opens a registry file of its own: run it in a virtual machine first, with -- --ignored"]
    fn the_registry_does_the_same() {
        let d = Dir::new("registry");
        let mut root = HKEY::default();
        unsafe { RegLoadAppKeyW(PCWSTR(wide(&d.0.join("own.dat").display().to_string()).as_ptr()), &mut root, KEY_ALL_ACCESS.0, 0, None) }.ok().unwrap();
        let r = Registry { root, at: "Settings".into() };
        let deep = "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\Some\\v1.0\\app.exe";
        assert!(r.apps().is_empty() && r.get("Loud") == Some(NoKey));
        for (app, was) in [("Loud", Value(1)), ("Mail!App", OFF), (deep, Value(1))] {
            assert!(r.set(app, was));
        }
        assert!(r.set("Mail!App", Nothing));
        let before: Vec<_> = r.apps().into_iter().map(|a| (r.get(&a), a)).collect();
        assert_eq!(before, [(Some(Value(1)), "Loud".into()), (Some(Nothing), "Mail!App".into()), (Some(Value(1)), deep.to_string())]);
        assert!(take(&r, &d.note(), &r.apps()));
        let other = "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\Other\\new.exe";
        assert_eq!((decide(&r, &d.note(), other), decide(&r, &d.note(), other), decide(&r, &d.note(), deep)), (Whose::Windows, Whose::Ours, Whose::Ours));
        back(&r, &d.note());
        assert_eq!(r.apps().into_iter().map(|a| (r.get(&a), a)).collect::<Vec<_>>(), before);
        assert!(r.look("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\Other").is_none() && !d.note().exists());
        let _ = unsafe { RegCloseKey(root) };
    }
}
