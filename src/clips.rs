//! What was copied lately, for the search box. It is only kept in memory, and only when the user switched it on.
use crate::{app::app, deeds, search};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::*, Memory::*, Ole::*},
        UI::{Shell::HDROP, WindowsAndMessaging::*},
    },
    core::*,
};

const MOST: usize = 50;
/// Letters of all texts together. A larger one than half of this is not kept at all.
const ROOM: usize = 1 << 20;
const KEEP: Duration = Duration::from_secs(8 * 3600);

/// These say that a program does not want its text in such a list. Password managers use them.
const PRIVATE: [PCWSTR; 2] = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")];
const ALLOWED: PCWSTR = w!("CanIncludeInClipboardHistory"); // holds a 0 for no

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Text(String),
    Files(Vec<PathBuf>),
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub n: u32, // never the same again
    pub what: What,
    pub app: String,  // the name of the program it came from
    pub icon: String, // and its icon
    pub at: Instant,
}

impl What {
    fn size(&self) -> usize {
        match self {
            What::Text(t) => t.len(),
            What::Files(v) => v.iter().map(|p| p.as_os_str().len()).sum(),
        }
    }

    /// One line that tells what it is.
    pub fn title(&self) -> String {
        match self {
            What::Text(t) => t.split_whitespace().take(60).collect::<Vec<_>>().join(" ").chars().take(200).collect(),
            What::Files(v) => {
                let first = v.first().map_or(String::new(), |p| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()));
                if v.len() > 1 { format!("{first} and {} more", v.len() - 1) } else { first }
            }
        }
    }

    /// Whether all these words, in small letters, are in it.
    fn has(&self, words: &[String]) -> bool {
        let all = match self {
            What::Text(t) => t.to_lowercase(),
            What::Files(v) => v.iter().map(|p| p.display().to_string().to_lowercase()).collect::<Vec<_>>().join("\n"),
        };
        words.iter().all(|w| all.contains(w))
    }
}

/// The newest first.
#[derive(Default)]
struct Clips {
    all: Vec<Clip>,
    count: u32,
}

impl Clips {
    fn add(&mut self, what: What, app: String, icon: String, at: Instant) {
        let blank = match &what { What::Text(t) => t.trim().is_empty(), What::Files(v) => v.is_empty() };
        if blank || what.size() > ROOM / 2 {
            return;
        }
        // Copied again: it moves up, and keeps the program where it was first found.
        let (app, icon) = match self.all.iter().position(|c| c.what == what) {
            Some(i) => { let c = self.all.remove(i); (c.app, c.icon) }
            None => (app, icon),
        };
        self.count += 1;
        self.all.insert(0, Clip { n: self.count, what, app, icon, at });
        self.all.truncate(MOST);
        while self.all.iter().map(|c| c.what.size()).sum::<usize>() > ROOM {
            self.all.pop();
        }
    }

    fn tidy(&mut self, now: Instant) {
        self.all.retain(|c| now.duration_since(c.at) < KEEP);
        if self.all.is_empty() {
            self.all = vec![]; // gives the memory back
        }
    }

    fn find(&self, q: &str) -> Vec<Clip> {
        let words: Vec<String> = q.to_lowercase().split_whitespace().map(Into::into).collect();
        let hit = |c: &&Clip| c.what.has(&words) || words.iter().all(|w| c.app.to_lowercase().contains(w));
        self.all.iter().filter(hit).cloned().collect()
    }
}

thread_local! {
    static CLIPS: RefCell<Clips> = Default::default();
    static ON: Cell<bool> = Default::default();
    static TRIES: Cell<u32> = Default::default();
}

pub fn on() -> bool {
    ON.get()
}

/// Follows the settings. Switched off, it forgets everything at once.
pub fn apply(main: HWND) {
    let c = app().cfg();
    let want = c.b("search.enabled", true) && c.b("search.clipboard", false);
    if ON.replace(want) != want {
        unsafe {
            let _ = if want { AddClipboardFormatListener(main) } else { RemoveClipboardFormatListener(main) };
        }
        if !want {
            forget(None);
        }
    }
}

pub fn tidy() {
    CLIPS.with_borrow_mut(|c| c.tidy(Instant::now()));
}

pub fn find(q: &str) -> Vec<Clip> {
    tidy();
    CLIPS.with_borrow(|c| c.find(q))
}

/// Forgets one, or all of them.
pub fn forget(n: Option<u32>) {
    CLIPS.with_borrow_mut(|c| {
        c.all.retain(|c| n.is_some_and(|n| c.n != n));
        if c.all.is_empty() {
            c.all = vec![];
        }
    });
}

/// Puts one back on the clipboard.
pub fn put(n: u32) -> bool {
    let what = CLIPS.with_borrow(|c| c.all.iter().find(|c| c.n == n).map(|c| c.what.clone()));
    match what {
        Some(What::Text(t)) => search::copy(&t),
        Some(What::Files(paths)) => drop(deeds::put(app().main, &deeds::Clip { paths, cut: false })),
        None => return false,
    }
    true
}

/// Something was copied. The program may still have the clipboard open; then this says no, and wants to be asked again.
pub fn heard(main: HWND) -> bool {
    if !ON.get() {
        return true;
    }
    let from = unsafe { GetClipboardOwner() }.ok().map(|h| unsafe { GetAncestor(h, GA_ROOTOWNER) });
    let a = app();
    match read(main) {
        Some(what) => {
            TRIES.set(0);
            if let Some(what) = what {
                // Many programs copy with a window that nobody sees. Then it was the one in front.
                let e = from.and_then(|h| a.entry(h)).or_else(|| a.entry(a.active.get()));
                let (name, icon) = e.map_or(Default::default(), |e| (e.name, e.id));
                CLIPS.with_borrow_mut(|c| c.add(what, name, icon, Instant::now()));
            }
            true
        }
        None => {
            TRIES.set(TRIES.get() + 1);
            let enough = TRIES.get() > 8;
            if enough {
                TRIES.set(0);
            }
            enough
        }
    }
}

fn is_there(f: PCWSTR) -> bool {
    unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(f)) }.is_ok()
}

/// None: the clipboard is in use. Some(None): nothing for us.
fn read(main: HWND) -> Option<Option<What>> {
    if PRIVATE.iter().any(|f| is_there(*f)) {
        return Some(None);
    }
    unsafe {
        OpenClipboard(Some(main)).ok()?;
        let word = |f: u32| {
            let g = HGLOBAL(GetClipboardData(f).ok()?.0);
            let p = GlobalLock(g).cast::<u32>();
            let v = (!p.is_null() && GlobalSize(g) >= 4).then(|| p.read_unaligned());
            let _ = GlobalUnlock(g);
            v
        };
        let allowed = !is_there(ALLOWED) || word(RegisterClipboardFormatW(ALLOWED)) != Some(0);
        let what = if !allowed {
            None
        } else if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
            Some(What::Files(deeds::unpack(HDROP(h.0))))
        } else if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
            let g = HGLOBAL(h.0);
            let (p, max) = (GlobalLock(g).cast::<u16>(), GlobalSize(g) / 2);
            // Far too much is not even copied.
            let t = (!p.is_null() && max <= ROOM / 2).then(|| {
                let b = std::slice::from_raw_parts(p, max);
                String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(max)])
            });
            let _ = GlobalUnlock(g);
            t.map(What::Text)
        } else {
            None
        };
        let _ = CloseClipboard();
        Some(what)
    }
}

/// For the tests: how many there are, without what they are.
pub fn describe() -> String {
    CLIPS.with_borrow(|c| {
        let kinds = c.all.iter().map(|c| match &c.what { What::Text(t) => format!("text {}", t.chars().count()), What::Files(v) => format!("files {}", v.len()) });
        format!("on={} count={}\n{}\n", on(), c.all.len(), kinds.collect::<Vec<_>>().join("\n"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> What {
        What::Text(s.into())
    }
    fn titles(v: &[Clip]) -> Vec<String> {
        v.iter().map(|c| c.what.title()).collect()
    }

    #[test]
    fn the_newest_is_first_and_nothing_is_there_twice() {
        let (mut c, t) = (Clips::default(), Instant::now());
        for s in ["one", "two", "  \n ", "one", "three"] {
            c.add(text(s), format!("app {s}"), String::new(), t);
        }
        assert_eq!(titles(&c.all), ["three", "one", "two"]);
        assert_eq!(c.all.iter().map(|c| c.n).collect::<std::collections::HashSet<_>>().len(), 3);
        c.add(What::Files(vec![]), String::new(), String::new(), t);
        assert_eq!(c.all.len(), 3);
    }

    #[test]
    fn it_cannot_grow_without_end() {
        let (mut c, t) = (Clips::default(), Instant::now());
        (0..200).for_each(|i| c.add(text(&i.to_string()), String::new(), String::new(), t));
        assert_eq!((c.all.len(), c.all[0].what.title()), (MOST, "199".into()));
        c.add(text(&"x".repeat(ROOM / 2 + 1)), String::new(), String::new(), t);
        assert_eq!(c.all[0].what.title(), "199", "too long to be kept");
        for l in ["a", "b", "c"] {
            c.add(text(&l.repeat(ROOM / 2)), String::new(), String::new(), t);
        }
        assert_eq!(c.all.len(), 2);
        assert_eq!(c.all[0].what.title().len(), 200);
    }

    #[test]
    fn it_forgets_after_a_while() {
        let (mut c, t) = (Clips::default(), Instant::now());
        c.add(text("old"), String::new(), String::new(), t);
        c.add(text("new"), String::new(), String::new(), t + Duration::from_secs(3600));
        c.tidy(t + KEEP - Duration::from_secs(1));
        assert_eq!(c.all.len(), 2);
        c.tidy(t + KEEP);
        assert_eq!(titles(&c.all), ["new"]);
    }

    #[test]
    fn it_can_be_searched() {
        let (mut c, t) = (Clips::default(), Instant::now());
        c.add(text("Buy milk\r\n  and   bread"), "Notepad".into(), String::new(), t);
        c.add(What::Files(vec!["C:\\a\\Holiday.jpg".into(), "C:\\a\\b.png".into()]), "Finder".into(), String::new(), t);
        assert_eq!(titles(&c.find("")), ["Holiday.jpg and 1 more", "Buy milk and bread"]);
        assert_eq!(titles(&c.find("bread MILK")), ["Buy milk and bread"]);
        assert_eq!(titles(&c.find("b.png")), ["Holiday.jpg and 1 more"]);
        assert_eq!(titles(&c.find("notepad")), ["Buy milk and bread"]);
        assert!(c.find("bread cheese").is_empty());
    }
}
