//! Finder: a light window for files, for those who like the look. File Explorer stays as it is.
use crate::{
    app::app,
    apps, cfg,
    deeds,
    field::Did,
    files::*,
    folder::*,
    icons,
    menu::{At, Item as Entry},
    own::{self, FINDER, Frame, Inside},
    pace::Pace,
    pics::{Pics, wishes},
    win::*,
};
use std::{
    cell::{Cell, RefCell},
    ffi::OsString,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const LIST: u32 = WM_APP + 21; // the reader has something
const CHANGED: u32 = WM_APP + 22; // something happened in the folder
const IMAGE: u32 = WM_APP + 23;
const DRIVES: u32 = WM_APP + 24;
const TICK: u32 = WM_APP + 25; // the folder is scrolling
// timers
const NOTE: usize = 1;
const AGAIN: usize = 2;
const SEARCH: usize = 3;
const BAND: usize = 4;

/// What the mouse holds down.
#[derive(Clone, Default)]
struct Press {
    at: (f32, f32),
    item: Option<usize>, // it was chosen already, so only the end of a click makes it the only one
    band: bool,
    thumb: Option<f32>, // where the folder was scrolled to
}

struct Finder {
    frame: Frame,
    view: RefCell<View>,
    pics: Pics,
    reader: Reader,
    watch: RefCell<Option<Watch>>,
    history: RefCell<History>,
    /// What to choose and how far to scroll when the folder has been read.
    then: RefCell<Option<(Vec<OsString>, Option<f32>)>>,
    asked: Cell<bool>,     // the reader is at work
    stale: Cell<bool>,     // something happened since it began, or while nobody could see it
    read: Cell<Instant>,
    looked: Cell<Option<Instant>>, // at the drives
    press: RefCell<Option<Press>>,
    mouse: Cell<isize>,
    goal: Cell<f32>, // where the scrolling goes
    pace: Pace,
    typed: RefCell<(String, Option<Instant>)>,
}

/// How the last window looked, for the next one.
struct Past {
    mode: Mode,
    sort: Sort,
    hidden: bool,
    size: (f32, f32),
}

impl Past {
    fn read(t: &str) -> Self {
        let c = cfg::Cfg::parse(t);
        let of = |k: &str| c.s(k, "").to_lowercase();
        let by = [By::Name, By::Date, By::Size, By::Kind].into_iter().find(|b| format!("{b:?}").to_lowercase() == of("sort")).unwrap_or_default();
        Self {
            mode: if of("view") == "list" { Mode::List } else { Mode::Icons },
            sort: Sort { by, down: c.b("down", false) },
            hidden: c.b("hidden", false),
            size: (c.n("width", W, LEAST.0, 4000.0), c.n("height", H, LEAST.1, 3000.0)),
        }
    }
    fn write(&self) -> String {
        format!("view = \"{:?}\"\nsort = \"{:?}\"\ndown = {}\nhidden = {}\nwidth = {:.0}\nheight = {:.0}\n", self.mode, self.sort.by, self.sort.down, self.hidden, self.size.0, self.size.1)
    }
}

fn past_file() -> PathBuf {
    cfg::dir().join("finder-view.txt")
}
fn added_file() -> PathBuf {
    cfg::dir().join("finder-sidebar.txt")
}
/// The folders that the user put into the sidebar.
fn added() -> Vec<PathBuf> {
    std::fs::read_to_string(added_file()).unwrap_or_default().lines().filter(|l| !l.trim().is_empty()).map(Into::into).collect()
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

impl Inside for Finder {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn render(&self) -> Result<()> {
        let a = app();
        {
            let mut v = self.view.borrow_mut();
            let way = v.way();
            if way.len() != v.crumbs.len() || way.iter().zip(&v.crumbs).any(|(w, c)| w.1 != c.to || w.0 != c.name) {
                v.crumbs = measure(&a.gfx, way);
            }
        }
        let v = self.view.borrow();
        let n = picture_size(v.mode, a.scale);
        // What one sees comes first, then the page before and the one after it.
        let (seen, near) = (v.seen(), v.near());
        let around = seen.clone().chain(seen.end..near.end).chain(near.start..seen.start);
        self.pics.near(around.filter_map(|i| v.items.get(i)).flat_map(|i| wishes(v.dir(), i, n)).collect());
        self.frame.surf().draw(|rt| paint(&Look { g: &a.gfx, rt, s: a.scale, light: a.light(), active: self.frame.active.get(), solid: self.frame.solid.get(), now: now() }, &v, &self.pics))?;
        drop(v);
        self.frame.present()
    }

    fn grip(&self, x: f32, y: f32) -> bool {
        y < 52.0 && self.view.borrow().zone_at(x, y).is_none()
    }

    fn front(&self) {
        let _ = self.render();
        // A stick is not watched, and a folder may have changed while the window was minimised.
        if self.stale.get() || self.watch.borrow().is_none() && self.read.get().elapsed() > Duration::from_secs(2) {
            self.again();
        }
        if self.looked.get().is_none_or(|t| t.elapsed() > Duration::from_secs(20)) {
            self.look_at_drives();
        }
    }

    fn resized(&self) {
        let mut v = self.view.borrow_mut();
        // The one in the first line stays there when the number of columns changes.
        let first = v.seen().start;
        let into = v.scroll - v.reach_top(first);
        let was = v.grid().cols;
        v.size = self.frame.size();
        if was != v.grid().cols {
            v.scroll = v.reach_top(first) + into;
        }
        v.hold();
        self.goal.set(v.scroll);
    }
}

impl Finder {
    fn hwnd(&self) -> HWND {
        self.frame.hwnd
    }

    fn timer(&self, id: usize, ms: u32) {
        unsafe { SetTimer(Some(self.hwnd()), id, ms, None) };
    }

    fn show(&self) -> Result<()> {
        app().tint(&self.frame.glass)?;
        self.render()
    }

    /// Says something at the bottom for a moment.
    fn say(&self, t: &str) {
        self.view.borrow_mut().note = Some(t.into());
        self.timer(NOTE, 2500 + 45 * t.chars().count() as u32);
        let _ = self.render();
    }

    fn spot(&self) -> Option<Spot> {
        let v = self.view.borrow();
        Some(Spot { place: v.place.clone()?, scroll: v.scroll, chosen: v.chosen.names() })
    }

    /// Goes to another place and remembers this one.
    fn go(&self, to: Place) {
        let now = self.spot();
        if let Some(n) = now.filter(|n| n.place != to) {
            self.history.borrow_mut().leave(n);
        }
        self.enter(to, vec![], None);
    }

    fn back(&self, forward: bool) {
        let Some(now) = self.spot() else { return };
        let next = self.history.borrow_mut().step(now, forward);
        if let Some(s) = next {
            self.enter(s.place, s.chosen, Some(s.scroll));
        }
    }

    /// To the folder around this one, where this one is chosen.
    fn up(&self) {
        let Some(now) = self.spot() else { return };
        if let Some(up) = now.place.up() {
            let one = now.place.dir().and_then(Path::file_name).map(Into::into);
            self.history.borrow_mut().leave(now);
            self.enter(up, one.into_iter().collect(), None);
        }
    }

    fn enter(&self, to: Place, choose: Vec<OsString>, scroll: Option<f32>) {
        {
            let mut v = self.view.borrow_mut();
            (v.items, v.done, v.trouble, v.scroll) = (vec![], false, None, 0.0);
            v.chosen.clear();
            v.find = Default::default();
            (v.finding, v.edit, v.band, v.free) = (false, None, None, None);
            v.place = Some(to.clone());
            v.can = (self.history.borrow().can(false), self.history.borrow().can(true));
            let _ = unsafe { SetWindowTextW(self.hwnd(), &HSTRING::from(to.name())) };
        }
        self.pace.set(false);
        self.goal.set(0.0);
        *self.press.borrow_mut() = None;
        *self.watch.borrow_mut() = None;
        *self.then.borrow_mut() = Some((choose, scroll));
        self.read(false);
        self.free();
        let _ = self.render();
    }

    /// Reads the folder, or searches in it. `quiet` leaves what is shown until all is there.
    fn read(&self, quiet: bool) {
        let v = self.view.borrow();
        let Some(place) = v.place.clone() else { return };
        self.asked.set(true);
        self.stale.set(false);
        self.read.set(Instant::now());
        self.reader.ask(Ask { place, find: v.find.text(), hidden: v.hidden, sort: v.sort, quiet });
    }

    /// Something happened in the folder. A large one that changes all the time is not read all the time.
    fn again(&self) {
        if self.asked.get() || unsafe { IsIconic(self.hwnd()) }.as_bool() {
            self.stale.set(true);
            return;
        }
        let rest = Duration::from_millis(200 + self.view.borrow().items.len() as u64 / 10);
        match rest.checked_sub(self.read.get().elapsed()) {
            Some(d) if !d.is_zero() => self.timer(AGAIN, d.as_millis() as u32 + 1),
            _ => self.read(true),
        }
    }

    fn arrived(&self, l: List) {
        if l.turn != self.reader.now() {
            return;
        }
        {
            let mut v = self.view.borrow_mut();
            let old = std::mem::replace(&mut v.items, l.items);
            (v.done, v.trouble) = (l.done, l.trouble);
            if l.done {
                let v = &mut *v;
                v.chosen.keep(&old, &v.items);
                if v.edit.as_ref().is_some_and(|e| !v.items.iter().any(|i| i.rel == e.rel)) {
                    v.edit = None;
                }
            }
            // The bar belongs to the old places, and so does what the mouse is on.
            v.hover = None;
            v.hold();
            self.mouse.set(-1);
        }
        if l.done {
            self.asked.set(false);
            *self.watch.borrow_mut() = l.watch;
            self.choose_then();
            if self.stale.get() {
                self.again();
            }
        }
        let v = self.view.borrow();
        self.goal.set(self.goal.get().clamp(0.0, v.end()));
        drop(v);
        let _ = self.render();
    }

    fn choose_then(&self) {
        let Some((names, scroll)) = self.then.borrow_mut().take() else { return };
        let mut v = self.view.borrow_mut();
        let here: Vec<OsString> = names.into_iter().filter(|n| v.items.iter().any(|i| i.rel == *n)).collect();
        if !here.is_empty() {
            v.chosen.only(here);
        }
        if let Some(s) = scroll {
            v.scroll = s.clamp(0.0, v.end());
        } else if let Some(i) = v.chosen.at(&v.items) {
            v.scroll = v.reach(i);
        }
        self.goal.set(v.scroll);
    }

    /// Looks at the drives beside the window. One in the network can take long.
    fn look_at_drives(&self) {
        self.looked.set(Some(Instant::now()));
        let to = self.hwnd().0 as isize;
        std::thread::spawn(move || {
            let all = Box::into_raw(Box::new(drives()));
            if unsafe { PostMessageW(Some(HWND(to as *mut _)), DRIVES, WPARAM(0), LPARAM(all as isize)) }.is_err() {
                drop(unsafe { Box::from_raw(all) });
            }
        });
    }

    fn sidebar(&self, all: &[Drive]) {
        let cloud = known(&FOLDERID_SkyDrive);
        let mut v = self.view.borrow_mut();
        v.side = sidebar(&v.usual, &added(), cloud.as_deref(), all);
        v.hover = None;
        v.hold();
        drop(v);
        self.free();
    }

    /// The free space of the drive one is on.
    fn free(&self) {
        let mut v = self.view.borrow_mut();
        let root = v.dir().and_then(|d| d.ancestors().last()).map(Path::to_path_buf);
        v.free = root.and_then(|r| v.side.iter().find(|l| l.free.is_some() && matches!(&l.to, Some(Place::Dir(d)) if same(d, &r))).and_then(|l| l.free));
    }

    fn set_mode(&self, m: Mode) {
        let mut v = self.view.borrow_mut();
        if v.mode == m {
            return;
        }
        let first = v.chosen.at(&v.items).unwrap_or(v.seen().start);
        v.mode = m;
        v.scroll = 0.0;
        v.scroll = v.reach(first);
        self.goal.set(v.scroll);
        drop(v);
        self.pics.clear();
        self.keep_look();
        let _ = self.render();
    }

    fn set_sort(&self, by: By) {
        {
            let mut v = self.view.borrow_mut();
            // Dates and sizes are more useful from the top.
            v.sort = if v.sort.by == by { Sort { by, down: !v.sort.down } } else { Sort { by, down: matches!(by, By::Date | By::Size) } };
            let s = v.sort;
            arrange(&mut v.items, s);
        }
        if self.asked.get() {
            self.read(true); // what is still on its way would come in the old order
        }
        self.keep_look();
        let _ = self.render();
    }

    fn toggle_hidden(&self) {
        self.view.borrow_mut().hidden ^= true;
        self.keep_look();
        self.read(true);
        let on = self.view.borrow().hidden;
        self.say(if on { "Hidden files are shown." } else { "Hidden files are not shown." });
    }

    fn keep_look(&self) {
        let v = self.view.borrow();
        let _ = std::fs::write(past_file(), Past { mode: v.mode, sort: v.sort, hidden: v.hidden, size: v.size }.write());
    }

    /// Scrolls there on a short, soft way.
    fn scroll_to(&self, y: f32) {
        self.goal.set(y.clamp(0.0, self.view.borrow().end()));
        self.pace.set(true);
    }

    fn tick(&self) {
        let (now, goal) = (self.view.borrow().scroll, self.goal.get());
        let next = now + (goal - now) * 0.38;
        let there = (goal - next).abs() < 0.6;
        self.view.borrow_mut().scroll = if there { goal } else { next };
        if there {
            self.pace.set(false);
        }
        let _ = self.render();
        self.pace.done();
    }

    fn see(&self, i: usize) {
        let y = self.view.borrow().reach(i);
        self.pace.set(false);
        self.goal.set(y);
        self.view.borrow_mut().scroll = y;
        let _ = self.render();
    }

    /// Opens what is chosen: one folder here, more in windows of their own, everything else with its program.
    fn open(&self) {
        let (place, picked) = {
            let v = self.view.borrow();
            let Some(p) = v.place.clone() else { return };
            (p, v.chosen.of(&v.items).cloned().collect::<Vec<_>>())
        };
        let Some(dir) = place.dir() else {
            for i in picked.iter().take(10) {
                let id = i.rel.to_string_lossy();
                if !deeds::only_told(&format!("Open {id}")) {
                    apps::open(&id);
                }
            }
            return;
        };
        if picked.len() > 20 {
            return self.say("Not more than 20 at once.");
        }
        let (dirs, files): (Vec<_>, Vec<_>) = picked.iter().partition(|i| i.dir);
        match &dirs[..] {
            [one] if files.is_empty() => return self.go(Place::Dir(dir.join(&one.rel))),
            all => all.iter().for_each(|d| window(Some(&dir.join(&d.rel)))),
        }
        if !files.is_empty() {
            deeds::open(files.iter().map(|f| dir.join(&f.rel)).collect());
        }
    }

    fn go_side(&self, i: usize) {
        let l = self.view.borrow().side.get(i).cloned();
        match l {
            Some(Line { to: Some(p), .. }) => self.go(p),
            Some(_) if !deeds::only_told("Open the Recycle Bin") => apps::open("shell:RecycleBinFolder"),
            _ => {}
        }
    }

    /// Where on the screen the lower left corner of a button is.
    fn below(&self, z: Zone) -> At {
        let (s, p) = (app().scale, self.frame.corner());
        let r = self.view.borrow().place_of(z).unwrap_or_default();
        At::Below(p.0 + (r.left * s) as i32, p.1 + ((r.bottom + 6.0) * s) as i32)
    }

    fn sort_menu(self: &Rc<Self>) -> Vec<Entry> {
        let now = self.view.borrow().sort;
        let one = |(by, name): (By, &str)| {
            let me = self.clone();
            Entry::new(name, move || me.set_sort(by)).check(now.by == by).detail(if now.by != by { "" } else if now.down { "Down" } else { "Up" })
        };
        By::ALL.into_iter().map(one).collect()
    }

    /// A press on one of the parts that are no files.
    fn run(self: &Rc<Self>, z: Zone) {
        match z {
            Zone::Close => unsafe { let _ = PostMessageW(Some(self.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0)); },
            Zone::Mini => own::minimise(&**self),
            Zone::Zoom => self.frame.zoom(),
            Zone::Back => self.back(false),
            Zone::Forward => self.back(true),
            Zone::Mode(m) => self.set_mode(m),
            Zone::Sort => drop(app().menu().show(self.below(z), self.sort_menu())),
            Zone::Clear => self.search(false),
            Zone::Side(i) => self.go_side(i),
            Zone::Head(by) => self.set_sort(by),
            Zone::Crumb(i) => {
                let c = self.view.borrow().crumbs.get(i).cloned();
                if let Some(c) = c.filter(|c| c.dir) {
                    self.go(c.to);
                }
            }
            Zone::Find | Zone::Item(_) | Zone::Blank | Zone::Thumb => {}
        }
    }

    /// Goes into the search, or ends it.
    fn search(&self, on: bool) {
        let had = !self.view.borrow().find.is_empty();
        {
            let mut v = self.view.borrow_mut();
            v.finding = on;
            v.edit = None;
            if on {
                v.find.all();
            } else {
                v.find = Default::default();
            }
        }
        if had && !on {
            self.find_now();
        }
        let _ = self.render();
    }

    /// Asks again, with the words that are there now.
    fn find_now(&self) {
        let _ = unsafe { KillTimer(Some(self.hwnd()), SEARCH) };
        {
            let mut v = self.view.borrow_mut();
            (v.items, v.done, v.trouble, v.scroll) = (vec![], false, None, 0.0);
            v.chosen.clear();
        }
        self.pace.set(false);
        self.goal.set(0.0);
        *self.watch.borrow_mut() = None;
        self.read(false);
        let _ = self.render();
    }

    /// The text of the search is another one.
    fn searched(&self) {
        self.timer(SEARCH, 180); // not for each letter of a fast typist
        let _ = self.render();
    }

    /// Letters typed one after the other lead to the name that begins with them.
    fn jump(&self, c: char) {
        let mut t = self.typed.borrow_mut();
        if t.1.is_none_or(|t| t.elapsed() > Duration::from_millis(1000)) {
            t.0.clear();
        }
        if t.0.is_empty() && c == ' ' {
            return;
        }
        t.0.push(c);
        t.1 = Some(Instant::now());
        let to = {
            let v = self.view.borrow();
            jump(&v.items, &t.0, v.chosen.at(&v.items))
        };
        if let Some(i) = to {
            self.pick(i, false);
        }
    }

    fn pick(&self, i: usize, shift: bool) {
        {
            let v = &mut *self.view.borrow_mut();
            v.chosen.click(&v.items, i, false, shift);
        }
        self.see(i);
    }

    fn arrow(&self, dx: i32, dy: i32, shift: bool) {
        let to = self.view.borrow().step(dx, dy);
        if let Some(i) = to {
            self.pick(i, shift);
        }
    }

    fn page(&self) -> i32 {
        let v = self.view.borrow();
        let r = v.seen();
        ((r.len() / v.grid().cols) as i32 - 2).max(1)
    }

    fn key(self: &Rc<Self>, k: VIRTUAL_KEY) -> bool {
        let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
        if self.view.borrow().finding && self.key_in_search(k, ctrl, shift) {
            return true;
        }
        let list = self.view.borrow().mode == Mode::List;
        match k {
            VK_LEFT if alt => self.back(false),
            VK_RIGHT if alt => self.back(true),
            VK_UP if alt || ctrl => self.up(),
            _ if alt => return false,
            VK_BACK => self.back(false),
            VK_RETURN => self.open(),
            VK_DOWN if ctrl => self.open(),
            VK_LEFT if !list => self.arrow(-1, 0, shift),
            VK_RIGHT if !list => self.arrow(1, 0, shift),
            VK_UP => self.arrow(0, -1, shift),
            VK_DOWN => self.arrow(0, 1, shift),
            VK_PRIOR => self.arrow(0, -self.page(), shift),
            VK_NEXT => self.arrow(0, self.page(), shift),
            VK_HOME | VK_END => {
                let n = self.view.borrow().items.len();
                if n > 0 {
                    self.pick(if k == VK_HOME { 0 } else { n - 1 }, shift);
                }
            }
            VK_ESCAPE => {
                let find = !self.view.borrow().find.is_empty();
                if find {
                    self.search(false);
                } else {
                    self.view.borrow_mut().chosen.clear();
                    let _ = self.render();
                }
            }
            VK_F5 => self.read(true),
            VK_A if ctrl => {
                let v = &mut *self.view.borrow_mut();
                v.chosen.all(&v.items);
                unsafe { let _ = PostMessageW(Some(self.hwnd()), TICK, WPARAM(0), LPARAM(0)); }
            }
            VK_F if ctrl => self.search(true),
            VK_H if ctrl => self.toggle_hidden(),
            VK_N if ctrl && !shift => window(self.view.borrow().dir()),
            VK_W if ctrl => self.run(Zone::Close),
            VK_1 if ctrl => self.set_mode(Mode::Icons),
            VK_2 if ctrl => self.set_mode(Mode::List),
            _ => return false,
        }
        true
    }

    fn key_in_search(&self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        match k {
            VK_ESCAPE => self.search(false),
            VK_RETURN | VK_DOWN | VK_TAB => {
                self.view.borrow_mut().finding = false;
                let none = self.view.borrow().chosen.len() == 0;
                if k == VK_DOWN && none { self.arrow(0, 1, false) } else { drop(self.render()) }
            }
            VK_W | VK_F | VK_N | VK_H | VK_1 | VK_2 if ctrl => return false,
            VK_V if ctrl => {
                if let Some(t) = deeds::clip_text(self.hwnd()) {
                    self.view.borrow_mut().find.put(t.trim());
                    self.searched();
                }
            }
            _ => {
                let did = self.view.borrow_mut().find.key(k, ctrl, shift);
                match did {
                    Did::Changed => self.searched(),
                    Did::Moved => drop(self.render()),
                    Did::Nothing => return false,
                }
            }
        }
        true
    }

    fn char(&self, unit: u16) {
        let finding = self.view.borrow().finding;
        if finding {
            if self.view.borrow_mut().find.typed(unit) {
                self.searched();
            }
        } else if let Some(c) = char::from_u32(unit as u32).filter(|c| !c.is_control()) {
            self.jump(c);
        }
    }

    fn press(self: &Rc<Self>, x: f32, y: f32) {
        let z = self.view.borrow().zone_at(x, y);
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        if self.view.borrow().finding && z != Some(Zone::Find) {
            self.view.borrow_mut().finding = false;
        }
        let mut p = Press { at: (x, y), ..Default::default() };
        {
            let v = &mut *self.view.borrow_mut();
            v.pressed = z;
            match z {
                Some(Zone::Item(i)) => {
                    let blank = v.mode == Mode::List && !v.on_item(i, x, y);
                    if v.items.get(i).is_some_and(|it| v.chosen.has(it)) && !ctrl && !shift {
                        p.item = Some(i);
                    } else {
                        v.chosen.click(&v.items, i, ctrl, shift);
                    }
                    p.band = blank;
                }
                Some(Zone::Blank) => {
                    if !ctrl && !shift {
                        v.chosen.clear();
                    }
                    p.band = true;
                }
                Some(Zone::Thumb) => p.thumb = Some(v.scroll),
                Some(Zone::Find) => {
                    let to = spot(&app().gfx, 12.5, &v.find, search_text(v), x);
                    v.finding = true;
                    v.find.go(to, shift);
                }
                _ => {}
            }
        }
        *self.press.borrow_mut() = Some(p);
        unsafe { SetCapture(self.hwnd()) };
        let _ = self.render();
    }

    /// The mouse moves with its button held down.
    fn drag(&self, x: f32, y: f32) {
        let Some(p) = self.press.borrow().clone() else { return };
        if let Some(from) = p.thumb {
            let mut v = self.view.borrow_mut();
            v.scroll = (from + v.drag_bar(y - p.at.1)).clamp(0.0, v.end());
            self.pace.set(false);
            self.goal.set(v.scroll);
            drop(v);
            let _ = self.render();
            return;
        }
        if !p.band || self.view.borrow().band.is_none() && (x - p.at.0).abs().max((y - p.at.1).abs()) < 4.0 {
            return;
        }
        {
            let v = &mut *self.view.borrow_mut();
            let a = v.area();
            // Beyond the edge the folder scrolls on.
            let over = (y - a.bottom).max(0.0) + (y - a.top).min(0.0);
            if over != 0.0 {
                v.scroll = (v.scroll + over.clamp(-40.0, 40.0) * 0.5).clamp(0.0, v.end());
                self.goal.set(v.scroll);
                self.timer(BAND, 30);
            } else {
                let _ = unsafe { KillTimer(Some(self.hwnd()), BAND) };
            }
            let to = v.inner(x.clamp(a.left, a.right), y.clamp(a.top, a.bottom));
            if v.band.is_none() {
                let more = down(VK_CONTROL) || down(VK_SHIFT);
                v.band = Some(Band { from: v.inner(p.at.0, p.at.1), to, before: more.then(|| v.chosen.clone()) });
            }
            if let Some(b) = &mut v.band {
                b.to = to;
            }
            let inside = v.banded();
            let before = v.band.as_ref().and_then(|b| b.before.clone());
            v.chosen.band(&v.items, &inside, before.as_ref());
        }
        let _ = self.render();
    }

    fn release(self: &Rc<Self>, x: f32, y: f32) {
        let Some(p) = self.press.borrow_mut().take() else { return };
        let _ = unsafe { (ReleaseCapture(), KillTimer(Some(self.hwnd()), BAND)) };
        let z = {
            let v = &mut *self.view.borrow_mut();
            let pressed = v.pressed.take();
            if v.band.take().is_none() {
                if let Some(i) = p.item.filter(|_| pressed == v.zone_at(x, y)) {
                    v.chosen.click(&v.items, i, false, false);
                }
            }
            pressed.filter(|z| v.zone_at(x, y) == Some(*z))
        };
        let _ = self.render();
        if let Some(z) = z {
            self.run(z);
        }
    }

    fn wheel(&self, x: f32, by: f32) {
        let side = {
            let v = &mut *self.view.borrow_mut();
            let side = x < 190.0;
            if side {
                v.side_scroll = (v.side_scroll - by * 60.0).clamp(0.0, v.side_end());
            }
            side
        };
        if side { drop(self.render()) } else { self.scroll_to(self.goal.get() - by * 96.0) }
    }

    /// What is shown and where everything is on the screen, for the tests. Names only when it is a test, with files of its own.
    fn describe(&self) -> String {
        let test = std::env::var_os("MAC_SHELL_CONFIG").is_some();
        let (s, p, v) = (app().scale, self.frame.corner(), self.view.borrow());
        let name = |i: usize| if test { v.items[i].name() } else { String::new() };
        let (n, bytes) = self.pics.size();
        let mut t = format!(
            "place={} items={} done={} trouble={:?} chosen={} view={:?} sort={:?} down={} hidden={} find={} edit={} note={} scroll={:.0} end={:.0} pictures={n} picture_bytes={bytes} active={}\n",
            v.place.as_ref().filter(|_| test).map_or(String::new(), Place::name),
            v.items.len(), v.done, v.trouble, v.chosen.len(), v.mode, v.sort.by, v.sort.down, v.hidden,
            if test { v.find.text() } else { v.find.len().to_string() },
            v.edit.is_some(),
            v.note.as_ref().filter(|_| test).map_or("", |n| n),
            v.scroll, v.end(), self.frame.active.get()
        );
        let mut line = |what: String, r: windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F| {
            let at = |v: f32| (v * s) as i32;
            t += &format!("{what} | {} {} {} {}\n", p.0 + at(r.left), p.1 + at(r.top), p.0 + at(r.right), p.1 + at(r.bottom));
        };
        v.buttons().into_iter().for_each(|(z, r)| line(format!("{z:?}"), r));
        for i in 0..v.side.len() {
            if let Some(r) = v.place_of(Zone::Side(i)).filter(|_| v.side[i].sign.is_some()) {
                line(format!("Side({i}) {}", if test && !v.side[i].own { &v.side[i].name } else { "" }), r);
            }
        }
        for i in v.seen() {
            if let Some(r) = v.place_of(Zone::Item(i)) {
                line(format!("Item({i}) {} {}", if v.chosen.has(&v.items[i]) { "chosen" } else { "-" }, name(i)), r);
            }
        }
        t
    }
}

/// Another window of Finder.
fn window(dir: Option<&Path>) {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    if let Ok(e) = std::env::current_exe() {
        let _ = std::process::Command::new(e).arg(FINDER.word).args(dir).spawn();
    }
}

struct Shell(Rc<Finder>);

impl Win for Shell {
    fn msg(&self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let me = &self.0;
        unsafe {
            if let Some(r) = own::msg(&**me, h, m, w, l) {
                if m == WM_SIZE && w.0 as u32 != SIZE_MINIMIZED && me.stale.get() {
                    me.again();
                }
                return r;
            }
            let s = app().scale;
            let at = |l: LPARAM| (lo(l) as f32 / s, hi(l) as f32 / s);
            match m {
                LIST => me.arrived(*Box::from_raw(l.0 as *mut List)),
                CHANGED => me.again(),
                IMAGE => {
                    me.pics.image(l);
                    let _ = me.render();
                }
                icons::LOADED => {
                    me.pics.icon(l);
                    let _ = me.render();
                }
                DRIVES => {
                    me.sidebar(&Box::from_raw(l.0 as *mut Vec<Drive>));
                    let _ = me.render();
                }
                TICK => me.tick(),
                WM_TIMER => {
                    let _ = KillTimer(Some(h), w.0);
                    match w.0 {
                        NOTE => {
                            me.view.borrow_mut().note = None;
                            let _ = me.render();
                        }
                        AGAIN => me.again(),
                        SEARCH => me.find_now(),
                        BAND => {
                            let (x, y) = at(LPARAM(me.mouse.get()));
                            me.drag(x, y);
                        }
                        _ => {}
                    }
                }
                WM_MOUSEMOVE if me.mouse.replace(l.0) == l.0 => {}
                WM_MOUSEMOVE => {
                    let (x, y) = at(l);
                    if me.press.borrow().is_some() {
                        me.drag(x, y);
                        return Some(LRESULT(0));
                    }
                    // A file under the mouse looks no different, so it needs no new picture.
                    let z = me.view.borrow().zone_at(x, y).filter(|z| !matches!(z, Zone::Item(_) | Zone::Blank));
                    let was = std::mem::replace(&mut me.view.borrow_mut().hover, z);
                    if was != z {
                        let _ = me.render();
                        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                    }
                }
                WM_MOUSELEAVE => {
                    if me.view.borrow_mut().hover.take().is_some() {
                        let _ = me.render();
                    }
                }
                WM_LBUTTONDOWN => {
                    let (x, y) = at(l);
                    me.press(x, y);
                }
                WM_LBUTTONDBLCLK => {
                    let (x, y) = at(l);
                    let z = me.view.borrow().zone_at(x, y);
                    if let (Some(Zone::Item(_)), false, false) = (z, down(VK_CONTROL), down(VK_SHIFT)) {
                        me.open();
                    } else {
                        me.press(x, y);
                    }
                }
                WM_LBUTTONUP => {
                    let (x, y) = at(l);
                    me.release(x, y);
                }
                WM_CAPTURECHANGED => {
                    if me.press.borrow_mut().take().is_some() {
                        let mut v = me.view.borrow_mut();
                        (v.band, v.pressed) = (None, None);
                        drop(v);
                        let _ = me.render();
                    }
                }
                WM_XBUTTONUP => {
                    me.back(w.0 >> 16 == 2);
                    return Some(LRESULT(1));
                }
                WM_MOUSEWHEEL => me.wheel((lo(l) - me.frame.corner().0) as f32 / s, (w.0 >> 16) as i16 as f32 / 120.0),
                WM_KEYDOWN => return me.key(VIRTUAL_KEY(w.0 as u16)).then_some(LRESULT(0)),
                WM_SYSKEYDOWN => return me.key(VIRTUAL_KEY(w.0 as u16)).then_some(LRESULT(0)),
                WM_CHAR => me.char(w.0 as u16),
                WM_DEVICECHANGE => {
                    me.look_at_drives(); // a stick came or went
                    return None;
                }
                WM_SETTINGCHANGE | WM_THEMECHANGED => {
                    let _ = me.show(); // light or dark
                    return None;
                }
                WM_CLOSE => {
                    me.keep_look();
                    PostQuitMessage(0);
                }
                crate::COMMAND if w.0 == 0 => drop(std::fs::write(cfg::dir().join("finder-list.txt"), me.describe())),
                crate::COMMAND => {}
                _ => return None,
            }
        }
        Some(LRESULT(0))
    }
}

/// The whole program behind "mac-shell finder [folder]". A file is shown in its folder.
pub fn run(what: Option<PathBuf>) -> Result<()> {
    let past = Past::read(&std::fs::read_to_string(past_file()).unwrap_or_default());
    let s = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() } as f32 / 96.0;
    let room = |i| unsafe { GetSystemMetrics(i) } as f32 / s;
    let size = (past.size.0.min(room(SM_CXSCREEN) - 40.0).max(LEAST.0), past.size.1.min(room(SM_CYSCREEN) - 120.0).max(LEAST.1));
    let frame = Frame::new(&FINDER, size.0, size.1, Some(LEAST))?;
    let h = frame.hwnd;
    let me = Rc::new(Finder {
        view: RefCell::new(View { size: frame.size(), mode: past.mode, sort: past.sort, hidden: past.hidden, usual: usual(), ..Default::default() }),
        pics: Pics::new(h, IMAGE),
        reader: Reader::new(h, LIST, CHANGED),
        watch: Default::default(),
        history: Default::default(),
        then: Default::default(),
        asked: Default::default(),
        stale: Default::default(),
        read: Cell::new(Instant::now()),
        looked: Default::default(),
        press: Default::default(),
        mouse: Cell::new(-1),
        goal: Default::default(),
        pace: Pace::new(h, TICK),
        typed: Default::default(),
        frame,
    });
    app().tint(&me.frame.glass)?;
    me.sidebar(&[]);
    let home = || known(&FOLDERID_Profile).unwrap_or_else(|| "C:\\".into());
    let what = what.and_then(|w| std::path::absolute(w).ok()).unwrap_or_else(home);
    if what.is_file() {
        me.enter(Place::Dir(what.parent().unwrap_or(&what).into()), what.file_name().map(Into::into).into_iter().collect(), None);
    } else {
        me.enter(Place::Dir(what), vec![], None);
    }
    me.look_at_drives();
    attach(h, Rc::new(Shell(me.clone())));
    me.frame.run();
    std::process::exit(0)
}
