//! The settings window. It is a program of its own ("mac-shell settings"): closed it costs nothing, and for the dock and
//! Alt+Tab it is an app like any other. It changes the same text file that can be edited by hand.
use crate::{
    app::{App, app},
    apps,
    cfg::{self, Cfg},
    gfx::*,
    glass::{Compose, Glass},
    lock,
    menu::{At, Item, Menu},
    signs::{Sign, sign},
    walls::{self, Shots},
    win::*,
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
        System::{DataExchange::COPYDATASTRUCT, Ole::OleInitialize},
        UI::{Controls::WM_MOUSELEAVE, HiDpi::GetDpiForSystem, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};
use windows_numerics::Vector2;

/// How the dock and the list of apps know this window.
pub const ID: &str = "mac-shell:settings";
pub const NAME: &str = "Desktop Settings";
pub const TITLE: PCWSTR = w!("Desktop Settings");
const WALLPAPER: usize = 1;
pub const DOCK: usize = 2;
pub const ISLAND: usize = 4;

struct Slide {
    from: f32,
    to: f32,
    step: f32,
    usual: f32,
    ends: (&'static str, &'static str),
    say: fn(f32) -> String,
}

enum Kind {
    /// Three small pictures: like Windows, light, dark.
    Looks,
    Switch(bool),
    Slide(Slide),
    /// The usual value, then each value with its name.
    Pick(&'static str, &'static [(&'static str, &'static str)]),
    /// The picture on the desktop now, and a button for another one.
    Wall,
    /// All pictures to choose from.
    Grid,
}
use Kind::*;

struct Row {
    key: &'static str,
    label: &'static str,
    note: &'static str,
    kind: Kind,
    needs: &'static str, // a switch that has to be on for this to matter
}

const fn row(key: &'static str, label: &'static str, kind: Kind) -> Row {
    Row { key, label, note: "", kind, needs: "" }
}
const fn slide(from: f32, to: f32, step: f32, usual: f32, ends: (&'static str, &'static str), say: fn(f32) -> String) -> Kind {
    Slide(self::Slide { from, to, step, usual, ends, say })
}

struct Page {
    name: &'static str,
    sign: Sign,
    colour: [f32; 3],
    groups: &'static [&'static [Row]],
}

fn plain(v: f32) -> String {
    format!("{v:.0}")
}
fn share(v: f32) -> String {
    match (v * 100.0).round() as i32 {
        0 => "Clear".into(),
        100 => "Tinted".into(),
        p => format!("{p}%"),
    }
}
fn growth(v: f32) -> String {
    if v < 1.01 { "Off".into() } else { format!("{:.0}%", v * 100.0) }
}
fn wait(v: f32) -> String {
    if v < 1.0 { "At once".into() } else { format!("{:.2} seconds", v / 1000.0) }
}

const LOOKS: [(&str, &str); 3] = [("auto", "Like Windows"), ("light", "Light"), ("dark", "Dark")];

static PAGES: [Page; 8] = [
    Page {
        name: "Appearance",
        sign: Sign::Halves,
        colour: [0.13, 0.13, 0.15],
        groups: &[
            &[row("look.theme", "Appearance", Looks)],
            &[
                row("look.glass", "Glass", slide(0.0, 1.0, 0.01, 0.35, ("Clear", "Tinted"), share)),
                row("look.corner", "Corners", slide(0.0, 40.0, 1.0, 20.0, ("Square", "Round"), plain)),
            ],
        ],
    },
    Page { name: "Wallpaper", sign: Sign::Picture, colour: [0.20, 0.60, 0.95], groups: &[&[row("", "", Wall)], &[row("", "", Grid)]] },
    Page {
        name: "Dock",
        sign: Sign::Dock,
        colour: [0.13, 0.13, 0.15],
        groups: &[
            &[
                row("dock.size", "Size", slide(24.0, 96.0, 1.0, 40.0, ("Small", "Large"), plain)),
                row("dock.magnify", "Magnification", slide(1.0, 2.2, 0.05, 1.5, ("Off", "Large"), growth)),
                row("dock.gap", "Space below", slide(0.0, 40.0, 1.0, 6.0, ("None", "Large"), plain)),
            ],
            &[
                row("dock.minimize", "Minimize windows using", Pick("genie", &[("genie", "Genie Effect"), ("scale", "Scale Effect")])),
                row("dock.autohide", "Automatically hide and show the Dock", Switch(false)),
                Row { key: "dock.autohide_delay", label: "Wait before showing", note: "", kind: slide(0.0, 1000.0, 50.0, 100.0, ("At once", "1 second"), wait), needs: "dock.autohide" },
            ],
            &[
                row("dock.icon_plates", "Same tile behind every icon", Switch(true)),
                row("dock.hide_windows_taskbar", "Hide the Windows taskbar", Switch(true)),
            ],
        ],
    },
    Page {
        name: "Menu Bar",
        sign: Sign::Control,
        colour: [0.45, 0.46, 0.50],
        groups: &[
            &[
                row("bar.height", "Height", slide(22.0, 44.0, 1.0, 28.0, ("Low", "High"), plain)),
                row("bar.text", "Text colour", Pick("auto", &[("auto", "Automatic"), ("white", "White"), ("black", "Black")])),
            ],
            &[
                row("bar.clock_date", "Date", Pick("ddd MMM d", &[("ddd MMM d", "Sat Dec 26"), ("ddd d MMM", "Sat 26 Dec"), ("d MMM", "26 Dec"), ("dddd d MMMM", "Saturday 26 December")])),
                row("bar.clock_time", "Time", Pick("h:mm tt", &[("h:mm tt", "9:41 PM"), ("h:mm", "9:41"), ("HH:mm", "21:41")])),
            ],
            &[
                row("bar.show_battery_percent", "Battery percentage", Switch(true)),
                row("bar.show_cpu", "Processor use", Switch(false)),
                row("bar.show_ram", "Memory use", Switch(false)),
            ],
        ],
    },
    Page {
        name: "Dynamic Island",
        sign: Sign::Island,
        colour: [0.13, 0.13, 0.15],
        groups: &[
            &[
                row("island.enabled", "Dynamic Island", Switch(true)),
                Row { key: "island.idle", label: "Show it when nothing happens", note: "", kind: Switch(true), needs: "island.enabled" },
            ],
            &[
                Row { key: "island.music", label: "What is playing", note: "Click it for the player, move away to close it", kind: Switch(true), needs: "island.enabled" },
                Row { key: "island.volume", label: "Volume changes", note: "", kind: Switch(true), needs: "island.enabled" },
                Row { key: "island.power", label: "Charger and low battery", note: "", kind: Switch(true), needs: "island.enabled" },
            ],
            &[
                Row {
                    key: "island.timers",
                    label: "Quick timers",
                    note: "Click the empty island for them",
                    kind: Pick("5 10 25", &[("5 10 25", "5, 10, 25 minutes"), ("1 5 15", "1, 5, 15 minutes"), ("15 30 60", "15, 30, 60 minutes"), ("", "None")]),
                    needs: "island.enabled",
                },
                Row { key: "island.sound", label: "Ring when a timer ends", note: "", kind: Switch(true), needs: "island.enabled" },
            ],
        ],
    },
    Page {
        name: "Search",
        sign: Sign::Search,
        colour: [0.45, 0.46, 0.50],
        groups: &[
            &[
                row("search.hotkey", "Open search", Pick("alt+space", &[("alt+space", "Alt + Space"), ("ctrl+space", "Ctrl + Space"), ("ctrl+alt+space", "Ctrl + Alt + Space")])),
                row("search.apps_hotkey", "Show all apps", Pick("alt+a", &[("alt+a", "Alt + A"), ("ctrl+alt+a", "Ctrl + Alt + A"), ("", "None")])),
            ],
            &[
                Row { key: "search.files", label: "Find files", note: "Uses the index that Windows already keeps", kind: Switch(true), needs: "" },
                Row { key: "search.web", label: "Ask the web", note: "Nothing is sent until you choose it", kind: Switch(true), needs: "" },
            ],
        ],
    },
    Page {
        name: "Keyboard",
        sign: Sign::Windows,
        colour: [0.35, 0.34, 0.84],
        groups: &[
            &[
                Row { key: "switcher.enabled", label: "Alt + Tab switches apps as on a Mac", note: "Hold Alt to see them all", kind: Switch(true), needs: "" },
                Row { key: "overview.enabled", label: "Windows + Tab shows all windows", note: "Like Mission Control, with your desktops at the top", kind: Switch(true), needs: "" },
                row("search.windows_key", "The Windows key opens", Pick("apps", &[("apps", "All apps"), ("search", "Search"), ("start", "Windows' Start menu")])),
            ],
            &[Row { key: "switcher.fullscreen", label: "In full-screen apps and games too", note: "Anti-cheat programs may not like the keyboard hook it needs", kind: Switch(false), needs: "" }],
        ],
    },
    Page {
        name: "Lock Screen",
        sign: Sign::Lock,
        colour: [0.13, 0.13, 0.15],
        groups: &[
            &[
                Row { key: "lock.mac_style", label: "Lock screen as on a Mac", note: "For Lock Screen in the menu and the shortcut", kind: Switch(true), needs: "" },
                row("lock.hotkey", "Shortcut", Pick("ctrl+alt+q", &[("ctrl+alt+q", "Ctrl + Alt + Q"), ("ctrl+alt+l", "Ctrl + Alt + L"), ("", "None")])),
                Row {
                    key: "lock.display_off",
                    label: "Turn the display off after",
                    note: "",
                    kind: Pick("60", &[("30", "30 seconds"), ("60", "1 minute"), ("120", "2 minutes"), ("300", "5 minutes"), ("0", "Never")]),
                    needs: "lock.mac_style",
                },
            ],
            &[row("lock.wallpaper", "Wallpaper on Windows' lock screen", Switch(true))],
        ],
    },
];

const W: f32 = 690.0;
const H: f32 = 506.0;
const SIDE: f32 = 196.0;
const M: f32 = 20.0;
const TOP: f32 = 52.0;
const BETWEEN: f32 = 12.0;
const TRACK: f32 = 224.0;
const KNOB: f32 = 22.0;
const CORNER: f32 = 22.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Zone {
    Close,
    Mini,
    Page(usize),
    File,
    Look(usize),
    Row(usize),
    Add,
    /// A picture, counted from the first one in the list.
    Shot(usize),
}

const COLS: usize = 4;
const LINES: usize = 4;
const SHOT: (f32, f32) = (99.0, 62.0); // and the space to the next one:
const APART: (f32, f32) = (10.0, 12.0);

/// The place of a picture, counted from the first one that can be seen.
fn shot(r: &D2D_RECT_F, i: usize) -> D2D_RECT_F {
    let (l, t) = (r.left + 14.0 + (i % COLS) as f32 * (SHOT.0 + APART.0), r.top + 14.0 + (i / COLS) as f32 * (SHOT.1 + APART.1));
    rect(l, t, l + SHOT.0, t + SHOT.1)
}

impl Row {
    fn height(&self) -> f32 {
        match self.kind {
            Looks => 106.0,
            Slide(_) => 57.0,
            Wall => 98.0,
            Grid => 28.0 + LINES as f32 * (SHOT.1 + APART.1) - APART.1,
            _ if self.note.is_empty() => 42.0,
            _ => 54.0,
        }
    }
}

/// Every row of a page with its place, and the boxes behind them. All before scaling.
fn rows(page: usize) -> (Vec<(&'static Row, D2D_RECT_F)>, Vec<D2D_RECT_F>) {
    let (l, r) = (SIDE + M, W - M);
    let (mut v, mut boxes, mut y) = (vec![], vec![], TOP);
    for g in PAGES[page].groups {
        let top = y;
        for row in *g {
            v.push((row, rect(l, y, r, y + row.height())));
            y += row.height();
        }
        boxes.push(rect(l, top, r, y));
        y += BETWEEN;
    }
    (v, boxes)
}

/// The part of a row that takes the mouse.
fn control(row: &Row, r: &D2D_RECT_F) -> D2D_RECT_F {
    let y = (r.top + r.bottom) / 2.0;
    match row.kind {
        Switch(_) => rect(r.right - 60.0, y - 17.0, r.right - 6.0, y + 17.0),
        Slide(_) => rect(r.right - 14.0 - TRACK - 6.0, r.top + 6.0, r.right - 8.0, r.top + 36.0),
        Wall => rect(r.right - 14.0 - 108.0, r.bottom - 14.0 - 27.0, r.right - 14.0, r.bottom - 14.0),
        _ => rect(r.right - 214.0, r.top + 5.0, r.right - 6.0, r.bottom - 5.0),
    }
}

fn look(r: &D2D_RECT_F, i: usize) -> D2D_RECT_F {
    let l = r.right - 14.0 - 3.0 * 82.0 - 2.0 * 14.0 + 96.0 * i as f32;
    rect(l, r.top + 14.0, l + 82.0, r.top + 66.0)
}

/// The value for a mouse position on a slider, in its own steps.
fn value(s: &Slide, x: f32, r: &D2D_RECT_F) -> f32 {
    let (l, w) = (r.right - 14.0 - TRACK + KNOB / 2.0, TRACK - KNOB);
    let v = s.from + (s.to - s.from) * ((x - l) / w).clamp(0.0, 1.0);
    snap(s, v)
}

fn snap(s: &Slide, v: f32) -> f32 {
    (s.from + ((v - s.from) / s.step).round() * s.step).clamp(s.from, s.to)
}

/// A number as it is written to the file, without needless zeros.
fn number(v: f32) -> String {
    let t = format!("{v:.2}");
    t.trim_end_matches('0').trim_end_matches('.').into()
}

/// A value as it stands in the file: text in quotes, numbers and switches without.
fn written(v: &str) -> String {
    if matches!(v, "true" | "false") || v.parse::<f32>().is_ok() { v.into() } else { format!("\"{v}\"") }
}

/// Opens the window at one of its pages, or brings it to the front.
pub fn open(page: usize) {
    if already(page) {
        return;
    }
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    if let Ok(e) = std::env::current_exe() {
        let _ = std::process::Command::new(e).args(["settings", &page.to_string()]).spawn();
    }
}

/// Brings the window to the front if it is open.
fn already(page: usize) -> bool {
    let Ok(h) = (unsafe { FindWindowW(w!("MacShellWindow"), TITLE) }) else { return false };
    let _ = unsafe { PostMessageW(Some(h), crate::COMMAND, WPARAM(1), LPARAM(page as isize)) };
    if !hand(26, h) {
        apps::activate(h);
    }
    true
}

/// Lets the desktop bring this window to the front (26) or minimise it (27), because the dock and its animation are there.
fn hand(what: usize, h: HWND) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        FindWindowW(w!("MacShellWindow"), crate::MAIN).is_ok_and(|m| PostMessageW(Some(m), crate::COMMAND, WPARAM(what), LPARAM(h.0 as isize)).is_ok())
    }
}

/// Is this our settings window? It wants to be asked before it is minimised.
pub fn is(h: HWND) -> bool {
    unsafe { FindWindowW(w!("MacShellWindow"), TITLE) }.is_ok_and(|s| s == h)
}

/// Closes the window, when the desktop is quit.
pub fn close() {
    unsafe {
        if let Ok(h) = FindWindowW(w!("MacShellWindow"), TITLE) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Tells the desktop about a value that is being tried out ("dock.size=44"), or with "" that the file has changed.
fn tell(what: &str) {
    unsafe {
        let Ok(h) = FindWindowW(w!("MacShellWindow"), crate::MAIN) else { return };
        let d = COPYDATASTRUCT { dwData: 0, cbData: what.len() as u32, lpData: what.as_ptr() as *mut _ };
        let _ = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 300, None);
    }
}

/// The desktop's side of `tell`.
pub fn heard(l: LPARAM) {
    let d = unsafe { &*(l.0 as *const COPYDATASTRUCT) };
    let text = if d.cbData == 0 || d.lpData.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData.min(200) as usize) } };
    let a = app();
    let Some((key, v)) = std::str::from_utf8(text).ok().and_then(|t| t.split_once('=')) else {
        a.trying.set(false);
        crate::apply_settings();
        if let Some(d) = a.dock.get() {
            d.edge(false);
        }
        return;
    };
    let mut c = (*a.cfg()).clone();
    c.put(key, v);
    *a.cfg.borrow_mut() = Rc::new(c);
    a.trying.set(true);
    if let Some(d) = a.dock.get() {
        if key == "look.glass" {
            d.retint();
        } else if key.starts_with("dock.") || key == "look.corner" {
            let _ = d.layout();
        }
        if !key.starts_with("bar.") {
            d.edge(true); // a hidden dock comes out, so one sees what changes
        }
    }
    if let (Some(b), true) = (a.bar.get(), key.starts_with("bar.")) {
        let _ = b.layout();
    }
}

struct Settings {
    hwnd: HWND,
    glass: Glass,
    surf: Surface,
    page: Cell<usize>,
    hover: Cell<Option<Zone>>,
    pressed: Cell<Option<Zone>>,
    mouse: Cell<isize>, // where it was last
    focus: Cell<Option<Zone>>,
    tried: Cell<Option<(usize, f32)>>, // a slider that is being moved: its row and value
    active: Cell<bool>,
    solid: Cell<bool>, // the list is drawn without glass, on its way into the dock and back
    shots: Shots,
    walls: RefCell<Vec<PathBuf>>, // read when that page is first shown
    wall: RefCell<PathBuf>,       // the one on the desktop
    first: Cell<usize>,           // the first line of pictures that can be seen
}

impl Settings {
    /// The glass is a window of its own and stays behind, so the picture for the animation has a solid list.
    fn minimise(&self) {
        self.solid.set(true);
        let _ = self.render();
        if !hand(27, self.hwnd) {
            let _ = unsafe { ShowWindow(self.hwnd, SW_MINIMIZE) };
        }
    }

    fn zones(&self) -> Vec<(Zone, D2D_RECT_F)> {
        let c = app().cfg();
        let mut v = vec![(Zone::Close, rect(13.0, 13.0, 31.0, 31.0)), (Zone::Mini, rect(33.0, 13.0, 51.0, 31.0))];
        v.extend((0..PAGES.len()).map(|i| (Zone::Page(i), rect(10.0, TOP + 34.0 * i as f32, SIDE - 10.0, TOP + 32.0 + 34.0 * i as f32))));
        for (i, (row, r)) in rows(self.page.get()).0.iter().enumerate() {
            if matches!(row.kind, Looks) {
                v.extend((0..3).map(|n| (Zone::Look(n), look(r, n))));
            } else if matches!(row.kind, Wall) {
                v.push((Zone::Add, control(row, r)));
            } else if matches!(row.kind, Grid) {
                let from = self.first.get() * COLS;
                v.extend((from..self.walls.borrow().len().min(from + LINES * COLS)).map(|n| (Zone::Shot(n), shot(r, n - from))));
            } else if on(&c, row.needs) {
                v.push((Zone::Row(i), control(row, r)));
            }
        }
        v.push((Zone::File, rect(10.0, H - 42.0, SIDE - 10.0, H - 12.0)));
        v
    }

    fn zone_at(&self, x: f32, y: f32) -> Option<Zone> {
        self.zones().into_iter().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|z| z.0)
    }

    fn row(&self, i: usize) -> (&'static Row, D2D_RECT_F) {
        rows(self.page.get()).0[i]
    }

    /// The number a slider shows: the one being tried, or the one in the file.
    fn number(&self, i: usize, row: &Row, s: &Slide) -> f32 {
        match self.tried.get() {
            Some((n, v)) if n == i => v,
            _ => app().cfg().n(row.key, s.usual, s.from, s.to),
        }
    }

    fn save(&self, key: &str, v: &str) {
        let (section, name) = key.split_once('.').expect("every key has a section");
        let _ = cfg::set(section, name, &written(v));
        self.read();
        tell("");
    }

    /// Takes the settings from the file again and shows them.
    fn read(&self) {
        let a = app();
        *a.cfg.borrow_mut() = Rc::new(Cfg::load());
        a.gfx.use_font(&a.cfg().s("look.font", "Inter"));
        let _ = self.show();
    }

    fn show(&self) -> Result<()> {
        app().tint(&self.glass)?;
        self.render()
    }

    fn slide(&self, i: usize, v: f32) {
        let (row, _) = self.row(i);
        if self.tried.replace(Some((i, v))) != Some((i, v)) {
            let a = app();
            let mut c = (*a.cfg()).clone();
            c.put(row.key, &number(v));
            *a.cfg.borrow_mut() = Rc::new(c);
            let _ = self.show();
            tell(&format!("{}={}", row.key, number(v)));
        }
    }

    /// The slider rests: now its value goes into the file.
    fn rest(&self) {
        if let Some((i, v)) = self.tried.take() {
            self.save(self.row(i).0.key, &number(v));
        }
    }

    fn turn(&self, page: usize) {
        if page < PAGES.len() && self.page.replace(page) != page {
            self.focus.set(None);
            self.find_walls();
            let _ = self.render();
        }
    }

    /// Looks which pictures there are, when they are about to be shown.
    fn find_walls(&self) {
        if self.page.get() == WALLPAPER {
            let mut all = walls::list();
            let now = lock::wallpaper().unwrap_or_default();
            if now.is_file() && !all.iter().any(|p| walls::same(p, &now)) {
                all.insert(0, now.clone());
            }
            (*self.walls.borrow_mut(), *self.wall.borrow_mut()) = (all, now);
            self.scroll(0);
        }
    }

    fn scroll(&self, by: i32) {
        let most = self.walls.borrow().len().div_ceil(COLS).saturating_sub(LINES);
        let to = (self.first.get() as i32 + by).clamp(0, most as i32) as usize;
        if self.first.replace(to) != to {
            let _ = self.render();
        }
    }

    fn choose(&self, p: &Path) {
        self.shots.choose(p);
        *self.wall.borrow_mut() = p.into();
        let _ = self.render();
    }

    fn run(self: &Rc<Self>, z: Zone) {
        match z {
            Zone::Close => unsafe { PostQuitMessage(0) },
            Zone::Mini => self.minimise(),
            Zone::Page(i) => self.turn(i),
            Zone::File => apps::run("notepad.exe", &format!("\"{}\"", cfg::file().display())),
            Zone::Look(i) => self.save("look.theme", LOOKS[i].0),
            Zone::Add => {
                if let Some(p) = walls::ask(self.hwnd) {
                    walls::remember(&p);
                    self.find_walls();
                    self.first.set(0);
                    self.choose(&p);
                }
            }
            Zone::Shot(i) => {
                let p = self.walls.borrow().get(i).cloned();
                if let Some(p) = p {
                    self.choose(&p);
                }
            }
            Zone::Row(i) => {
                let (row, r) = self.row(i);
                match row.kind {
                    Switch(usual) => {
                        let now = app().cfg().b(row.key, usual);
                        self.save(row.key, if now { "false" } else { "true" });
                    }
                    Pick(usual, all) => {
                        let now = app().cfg().s(row.key, usual);
                        let mut list: Vec<Item> = all
                            .iter()
                            .map(|(v, name)| {
                                let me = self.clone();
                                Item::new(name, move || me.save(row.key, v)).check(*v == now)
                            })
                            .collect();
                        if !all.iter().any(|a| a.0 == now) {
                            list.push(Item::new(&now, || ()).check(true)); // written by hand
                        }
                        let (s, p) = (app().scale, self.corner());
                        let _ = app().menu().show(At::Below(p.0 + ((r.right - 196.0) * s) as i32, p.1 + ((r.bottom - 6.0) * s) as i32), list);
                    }
                    _ => {}
                }
            }
        }
    }

    fn corner(&self) -> (i32, i32) {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        (r.left, r.top)
    }

    fn key(self: &Rc<Self>, k: VIRTUAL_KEY) -> bool {
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        match (k, self.focus.get()) {
            (VK_W, _) if down(VK_CONTROL) => unsafe { PostQuitMessage(0) },
            (VK_LEFT | VK_RIGHT, Some(Zone::Row(i))) if matches!(self.row(i).0.kind, Slide(_)) => {
                let (row, _) = self.row(i);
                if let Slide(s) = &row.kind {
                    let by = s.step * if (s.to - s.from) / s.step > 50.0 { 5.0 } else { 1.0 };
                    self.slide(i, snap(s, self.number(i, row, s) + if k == VK_LEFT { -by } else { by }));
                    self.rest();
                }
            }
            (VK_SPACE | VK_RETURN, Some(z)) => self.run(z),
            (VK_PRIOR, _) => self.scroll(-(LINES as i32)),
            (VK_NEXT, _) => self.scroll(LINES as i32),
            (VK_UP, None | Some(Zone::Page(_))) => self.turn(self.page.get().wrapping_sub(1)),
            (VK_DOWN, None | Some(Zone::Page(_))) => self.turn(self.page.get() + 1),
            (VK_TAB | VK_UP | VK_DOWN, _) => {
                let v: Vec<Zone> = self.zones().into_iter().map(|z| z.0).filter(|z| matches!(z, Zone::Row(_) | Zone::Look(_) | Zone::Add | Zone::Shot(_) | Zone::File)).collect();
                let back = k == VK_UP || k == VK_TAB && down(VK_SHIFT);
                let i = v.iter().position(|z| Some(*z) == self.focus.get());
                let i = match i {
                    Some(i) => (i + if back { v.len() - 1 } else { 1 }) % v.len(),
                    None if back => v.len() - 1,
                    None => 0,
                };
                self.focus.set(Some(v[i]));
                let _ = self.render();
            }
            _ => return false,
        }
        true
    }

    fn render(&self) -> Result<()> {
        let a = app();
        let (s, light, c) = (a.scale, a.light(), a.cfg());
        let big = |r: D2D_RECT_F| rect(r.left * s, r.top * s, r.right * s, r.bottom * s);
        let round = |r: D2D_RECT_F, k: f32| D2D1_ROUNDED_RECT { rect: big(r), radiusX: k * s, radiusY: k * s };
        let dot = |x: f32, y: f32, r: f32| D2D1_ELLIPSE { point: Vector2 { X: x * s, Y: y * s }, radiusX: r * s, radiusY: r * s };
        let page = self.page.get();
        let (list, boxes) = rows(page);
        let zones = self.zones();
        let hot = |z: Zone| self.hover.get() == Some(z) || self.pressed.get() == Some(z);
        self.surf.draw(|rt| unsafe {
            let ink = brush(rt, a.ink(1.0))?;
            let soft = brush(rt, a.ink(0.55))?;
            let faint = brush(rt, a.ink(0.045))?;
            let line = brush(rt, a.ink(0.09))?;
            let off = brush(rt, a.ink(0.16))?;
            let warm = brush(rt, a.ink(0.07))?;
            let white = brush(rt, rgba(1.0, 1.0, 1.0, 1.0))?;
            let accent = brush(rt, rgba(0.0, 0.48, 1.0, 1.0))?;
            let dark = |v: f32| brush(rt, rgba(0.0, 0.0, 0.0, v));
            let font = |n: f32, w: i32| a.gfx.font_cut(n * s, w);
            let (name, small) = (font(13.0, 400)?, font(11.0, 400)?);
            // the page is solid, the list at the side is glass
            let (all, thick) = (rect(0.0, 0.0, W, H), if self.solid.get() { 1.0 } else { 0.45 });
            rt.PushAxisAlignedClip(&big(rect(SIDE, 0.0, W, H)), D2D1_ANTIALIAS_MODE_ALIASED);
            rt.FillRoundedRectangle(&round(all, CORNER), &brush(rt, if light { rgba(0.975, 0.975, 0.985, 1.0) } else { rgba(0.118, 0.118, 0.128, 1.0) })?);
            rt.PopAxisAlignedClip();
            rt.PushAxisAlignedClip(&big(rect(0.0, 0.0, SIDE, H)), D2D1_ANTIALIAS_MODE_ALIASED);
            rt.FillRoundedRectangle(&round(all, CORNER), &brush(rt, if light { rgba(0.93, 0.93, 0.95, thick) } else { rgba(0.16, 0.16, 0.18, thick) })?);
            rt.PopAxisAlignedClip();
            rt.FillRectangle(&big(rect(SIDE - 0.4, 0.0, SIDE + 0.4, H)), &line);
            panel_edge(rt, W * s, H * s, CORNER * s, light)?;
            // the three buttons of a window, grey while another window is in front
            let over = matches!(self.hover.get(), Some(Zone::Close | Zone::Mini));
            for (i, col) in [[1.0, 0.37, 0.34], [1.0, 0.74, 0.18]].into_iter().enumerate() {
                let x = 22.0 + 20.0 * i as f32;
                if self.active.get() || over {
                    rt.FillEllipse(&dot(x, 22.0, 6.5), &brush(rt, rgba(col[0], col[1], col[2], 1.0))?);
                    rt.DrawEllipse(&dot(x, 22.0, 6.2), &dark(0.14)?, 0.7 * s, None);
                } else {
                    rt.FillEllipse(&dot(x, 22.0, 6.5), &off);
                }
                if over {
                    let p = |dx: f32, dy: f32| Vector2 { X: (x + dx) * s, Y: (22.0 + dy) * s };
                    let b = dark(0.55)?;
                    if i == 0 {
                        rt.DrawLine(p(-2.4, -2.4), p(2.4, 2.4), &b, 1.2 * s, None);
                        rt.DrawLine(p(2.4, -2.4), p(-2.4, 2.4), &b, 1.2 * s, None);
                    } else {
                        rt.DrawLine(p(-3.2, 0.0), p(3.2, 0.0), &b, 1.3 * s, None);
                    }
                }
            }
            rt.FillEllipse(&dot(62.0, 22.0, 6.5), &off);
            // the list of pages
            for (z, r) in &zones {
                match z {
                    Zone::Page(i) => {
                        let (p, here) = (&PAGES[*i], *i == page);
                        if here {
                            rt.FillRoundedRectangle(&round(*r, 9.0), if self.active.get() { &accent } else { &off });
                        } else if hot(*z) {
                            rt.FillRoundedRectangle(&round(*r, 9.0), &warm);
                        }
                        let y = (r.top + r.bottom) / 2.0;
                        let t = rect(r.left + 8.0, y - 10.5, r.left + 29.0, y + 10.5);
                        let k = p.colour;
                        rt.FillRoundedRectangle(&round(t, 5.6), &brush(rt, rgba(k[0], k[1], k[2], 1.0))?);
                        rt.DrawRoundedRectangle(&round(rect(t.left + 0.4, t.top + 0.4, t.right - 0.4, t.bottom - 0.4), 5.2), &brush(rt, rgba(1.0, 1.0, 1.0, 0.22))?, 0.8 * s, None);
                        sign(rt, p.sign, big(t), 13.0 * s, &white)?;
                        text(rt, &name, p.name, big(rect(r.left + 37.0, r.top, r.right - 6.0, r.bottom)), if here && self.active.get() { &white } else { &ink }, Align::Left);
                    }
                    Zone::File => {
                        if hot(*z) {
                            rt.FillRoundedRectangle(&round(*r, 9.0), &warm);
                        }
                        text(rt, &name, "Settings File...", big(rect(r.left + 10.0, r.top, r.right, r.bottom)), &soft, Align::Left);
                    }
                    _ => {}
                }
            }
            text(rt, &font(15.0, 700)?, PAGES[page].name, big(rect(SIDE + M + 2.0, 10.0, W - M, 42.0)), &ink, Align::Left);
            for b in &boxes {
                rt.FillRoundedRectangle(&round(*b, 12.0), &faint);
            }
            for (i, (row, r)) in list.iter().enumerate() {
                if !boxes.iter().any(|b| b.top == r.top) {
                    rt.FillRectangle(&big(rect(r.left + 14.0, r.top - 0.4, r.right - 14.0, r.top + 0.4)), &line);
                }
                let live = on(&c, row.needs);
                let (ink, soft) = (if live { &ink } else { &off }, if live { &soft } else { &off });
                let y = (r.top + r.bottom) / 2.0;
                let (l, end) = (r.left + 14.0, r.right - 14.0);
                let mut under = row.note.to_string();
                // A picture with round corners, or an empty tile until it is there.
                let tile = |p: &Path, t: D2D_RECT_F, radius: f32| -> Result<()> {
                    rt.FillRoundedRectangle(&round(t, radius), &warm);
                    let (w, h) = (((t.right - t.left) * s).round() as u32, ((t.bottom - t.top) * s).round() as u32);
                    self.shots.with(p, w, h, |px| {
                        let format = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
                        let b = rt.CreateBitmapBrush(&rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr().cast()), w * 4, &format)?, None, None)?;
                        let at = Vector2 { X: (t.left * s).round(), Y: (t.top * s).round() };
                        b.SetTransform(&windows_numerics::Matrix3x2::translation(at.X, at.Y));
                        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(at.X, at.Y, at.X + w as f32, at.Y + h as f32), radiusX: radius * s, radiusY: radius * s }, &b);
                        Ok(())
                    })?;
                    rt.DrawRoundedRectangle(&round(rect(t.left + 0.4, t.top + 0.4, t.right - 0.4, t.bottom - 0.4), radius - 0.4), &dark(0.18)?, 0.8 * s, None);
                    Ok(())
                };
                match &row.kind {
                    Wall => {
                        let now = self.wall.borrow();
                        let t = rect(l, r.top + 14.0, l + 112.0, r.top + 84.0);
                        tile(&now, t, 9.0)?;
                        let b = control(row, r);
                        let room = b.right - t.right - 14.0;
                        let name = if now.as_os_str().is_empty() { "A plain colour".into() } else { walls::name(&now) };
                        text(rt, &font(13.0, 600)?, &name, big(rect(t.right + 14.0, r.top + 14.0, t.right + 14.0 + room, r.top + 34.0)), ink, Align::Left);
                        let note = if c.b("lock.wallpaper", true) { "On this desktop and on the lock screen" } else { "On this desktop" };
                        text(rt, &small, note, big(rect(t.right + 14.0, r.top + 33.0, t.right + 14.0 + room, r.top + 49.0)), soft, Align::Left);
                        rt.FillRoundedRectangle(&round(b, 7.0), if hot(Zone::Add) { &off } else { &warm });
                        text(rt, &font(12.0, 500)?, "Add Photo...", big(b), ink, Align::Center);
                        continue;
                    }
                    Grid => {
                        let (all, now, from) = (self.walls.borrow(), self.wall.borrow(), self.first.get() * COLS);
                        for (n, p) in all.iter().enumerate().skip(from).take(LINES * COLS) {
                            let t = shot(r, n - from);
                            tile(p, t, 8.0)?;
                            let ring = |o: f32, b: &ID2D1SolidColorBrush, w: f32| rt.DrawRoundedRectangle(&round(rect(t.left - o, t.top - o, t.right + o, t.bottom + o), 8.0 + o), b, w * s, None);
                            if walls::same(p, &now) {
                                ring(2.6, &accent, 2.6);
                            } else if hot(Zone::Shot(n)) {
                                ring(2.0, &off, 1.6);
                            }
                        }
                        // How far down the list one is.
                        let lines = all.len().div_ceil(COLS);
                        if lines > LINES {
                            let (top, high) = (r.top + 10.0, r.bottom - r.top - 20.0);
                            let (a, b) = (self.first.get() as f32 / lines as f32, (self.first.get() + LINES) as f32 / lines as f32);
                            rt.FillRoundedRectangle(&round(rect(r.right - 7.0, top + high * a, r.right - 3.5, top + high * b), 1.75), &off);
                        }
                        continue;
                    }
                    Looks => {
                        let now = c.s(row.key, "auto");
                        for (n, (v, label)) in LOOKS.iter().enumerate() {
                            let t = look(r, n);
                            small_screen(rt, &t, s, n)?;
                            if *v == now {
                                rt.DrawRoundedRectangle(&round(rect(t.left - 2.6, t.top - 2.6, t.right + 2.6, t.bottom + 2.6), 10.0), &accent, 2.6 * s, None);
                            } else if hot(Zone::Look(n)) {
                                rt.DrawRoundedRectangle(&round(rect(t.left - 2.0, t.top - 2.0, t.right + 2.0, t.bottom + 2.0), 9.6), &off, 1.6 * s, None);
                            }
                            text(rt, &font(11.0, if *v == now { 600 } else { 400 })?, label, big(rect(t.left - 8.0, t.bottom + 5.0, t.right + 8.0, t.bottom + 25.0)), ink, Align::Center);
                        }
                    }
                    Switch(usual) => {
                        let (yes, t) = (c.b(row.key, *usual), rect(end - 38.0, y - 9.5, end, y + 9.5));
                        rt.FillRoundedRectangle(&round(t, 9.5), if yes && live { &accent } else { &off });
                        let k = if yes { t.right - 25.0 } else { t.left + 2.0 };
                        let knob = |o: f32, d: f32| round(rect(k - o, t.top + 2.0 - o + d, k + 23.0 + o, t.bottom - 2.0 + o + d), 7.5 + o);
                        rt.FillRoundedRectangle(&knob(0.6, 0.6), &dark(0.14)?);
                        rt.FillRoundedRectangle(&knob(0.0, 0.0), &white);
                    }
                    Slide(q) => {
                        let v = self.number(i, row, q);
                        under = (q.say)(v);
                        let (x0, ty) = (end - TRACK, r.top + 21.0);
                        let part = (v - q.from) / (q.to - q.from);
                        let x = x0 + KNOB / 2.0 + (TRACK - KNOB) * part;
                        rt.FillRoundedRectangle(&round(rect(x0, ty - 2.2, end, ty + 2.2), 2.2), &off);
                        rt.FillRoundedRectangle(&round(rect(x0, ty - 2.2, x, ty + 2.2), 2.2), if live { &accent } else { &off });
                        let knob = |o: f32, d: f32| round(rect(x - KNOB / 2.0 - o, ty - 7.0 - o + d, x + KNOB / 2.0 + o, ty + 7.0 + o + d), 7.0 + o);
                        rt.FillRoundedRectangle(&knob(1.0, 1.0), &dark(0.10)?);
                        rt.FillRoundedRectangle(&knob(0.4, 0.4), &dark(0.18)?);
                        rt.FillRoundedRectangle(&knob(0.0, 0.0), &white);
                        text(rt, &small, q.ends.0, big(rect(x0, ty + 10.0, end, ty + 28.0)), soft, Align::Left);
                        text(rt, &small, q.ends.1, big(rect(x0, ty + 10.0, end, ty + 28.0)), soft, Align::Right);
                    }
                    Pick(usual, all) => {
                        let now = c.s(row.key, usual);
                        let shown = all.iter().find(|p| p.0 == now).map_or(now.as_str(), |p| p.1);
                        let b = rect(end - 17.0, y - 8.5, end, y + 8.5);
                        rt.FillRoundedRectangle(&round(b, 5.5), if hot(Zone::Row(i)) { &off } else { &warm });
                        for d in [-1.0, 1.0] {
                            let p = |dx: f32, dy: f32| Vector2 { X: (end - 8.5 + dx) * s, Y: (y + d * dy) * s };
                            rt.DrawLine(p(-2.8, 2.0), p(0.0, 4.8), ink, 1.3 * s, None);
                            rt.DrawLine(p(0.0, 4.8), p(2.8, 2.0), ink, 1.3 * s, None);
                        }
                        text(rt, &name, shown, big(rect(l + 150.0, r.top, end - 25.0, r.bottom)), soft, Align::Right);
                    }
                }
                let top = if matches!(row.kind, Looks) { r.top + 14.0 } else if under.is_empty() { y - 10.0 } else { y - 18.0 };
                text(rt, &name, row.label, big(rect(l, top, end - 44.0, top + 20.0)), ink, Align::Left);
                text(rt, &small, &under, big(rect(l, top + 19.0, end - 44.0, top + 35.0)), soft, Align::Left);
            }
            if let Some((_, f)) = self.focus.get().and_then(|f| zones.iter().find(|z| z.0 == f)) {
                rt.DrawRoundedRectangle(&round(rect(f.left + 1.0, f.top + 1.0, f.right - 1.0, f.bottom - 1.0), 9.0), &accent, 2.0 * s, None);
            }
            Ok(())
        })?;
        let (x, y) = self.corner();
        self.surf.present(x, y, 255)
    }

    /// The page, the settings on it and where everything is on the screen, for the tests.
    fn describe(&self) -> String {
        let (s, c, p) = (app().scale, app().cfg(), self.corner());
        let mut t = format!("page={} active={} focus={:?}\n", PAGES[self.page.get()].name, self.active.get(), self.focus.get());
        let list = rows(self.page.get()).0;
        for (z, r) in self.zones() {
            let what = match z {
                Zone::Row(i) => match &list[i].0.kind {
                    Switch(u) => format!("{}={}", list[i].0.key, c.b(list[i].0.key, *u)),
                    Slide(q) => format!("{}={}", list[i].0.key, number(self.number(i, list[i].0, q))),
                    Pick(u, _) => format!("{}={}", list[i].0.key, c.s(list[i].0.key, u)),
                    _ => String::new(),
                },
                Zone::Shot(n) => {
                    let p = &self.walls.borrow()[n];
                    format!("shot={}{}", p.display(), if walls::same(p, &self.wall.borrow()) { " now" } else { "" })
                }
                Zone::Look(n) => format!("look={}", LOOKS[n].0),
                Zone::Page(n) => format!("page={}", PAGES[n].name),
                z => format!("{z:?}"),
            };
            let at = |v: f32| (v * s) as i32;
            t += &format!("{what} | {} {} {} {}\n", p.0 + at(r.left), p.1 + at(r.top), p.0 + at(r.right), p.1 + at(r.bottom));
        }
        t
    }
}

/// True when this switch is on, or there is none.
fn on(c: &Cfg, key: &str) -> bool {
    key.is_empty()
        || PAGES.iter().flat_map(|p| p.groups).flat_map(|g| g.iter()).any(|r| match r.kind {
            Switch(usual) => r.key == key && c.b(key, usual),
            _ => false,
        })
}

/// A desktop as small as a stamp: menu bar, a window and the dock. 0 is half light and half dark.
fn small_screen(rt: &ID2D1RenderTarget, t: &D2D_RECT_F, s: f32, which: usize) -> Result<()> {
    let big = |r: D2D_RECT_F| rect(r.left * s, r.top * s, r.right * s, r.bottom * s);
    let half = (t.left + t.right) / 2.0;
    for (light, l, r) in [(true, t.left, if which == 0 { half } else { t.right }), (false, if which == 0 { half } else { t.left }, t.right)] {
        if which == 1 && !light || which == 2 && light {
            continue;
        }
        let part = |l: f32, u: f32, r: f32, b: f32, k: f32| D2D1_ROUNDED_RECT { rect: big(rect(t.left + l, t.top + u, t.left + r, t.top + b)), radiusX: k * s, radiusY: k * s };
        let stop = |p: f32, c: [f32; 3]| D2D1_GRADIENT_STOP { position: p, color: rgba(c[0], c[1], c[2], 1.0) };
        let (up, down) = if light { ([0.93, 0.80, 0.70], [0.62, 0.70, 0.92]) } else { ([0.36, 0.20, 0.24], [0.13, 0.16, 0.36]) };
        let (sheet, bar, dock) = if light { (1.0, 0.55, 0.62) } else { (0.17, 0.10, 0.22) };
        unsafe {
            rt.PushAxisAlignedClip(&big(rect(l, t.top, r, t.bottom)), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let ground = gradient(rt, &[stop(0.0, up), stop(1.0, down)], (t.left * s, t.top * s), (t.right * s, t.bottom * s))?;
            rt.FillRoundedRectangle(&part(0.0, 0.0, 82.0, 52.0, 8.0), &ground);
            rt.FillRoundedRectangle(&part(0.0, 0.0, 82.0, 5.0, 2.0), &brush(rt, rgba(1.0, 1.0, 1.0, if light { bar } else { bar }))?);
            rt.FillRoundedRectangle(&part(13.0, 11.0, 69.0, 38.0, 4.0), &brush(rt, rgba(sheet, sheet, sheet + if light { 0.0 } else { 0.01 }, 1.0))?);
            rt.FillRoundedRectangle(&part(13.0, 11.0, 30.0, 38.0, 4.0), &brush(rt, rgba(0.5, 0.5, 0.55, 0.28))?);
            for (i, c) in [[1.0, 0.37, 0.34], [1.0, 0.74, 0.18], [0.16, 0.79, 0.26]].into_iter().enumerate() {
                let x = 17.0 + 4.0 * i as f32;
                rt.FillRoundedRectangle(&part(x - 1.2, 13.8, x + 1.2, 16.2, 1.2), &brush(rt, rgba(c[0], c[1], c[2], 1.0))?);
            }
            rt.FillRoundedRectangle(&part(22.0, 42.0, 60.0, 49.0, 3.0), &brush(rt, rgba(1.0, 1.0, 1.0, dock))?);
            rt.PopAxisAlignedClip();
        }
    }
    unsafe { rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: big(rect(t.left + 0.4, t.top + 0.4, t.right - 0.4, t.bottom - 0.4)), radiusX: 7.6 * s, radiusY: 7.6 * s }, &brush(rt, rgba(0.0, 0.0, 0.0, 0.18))?, 0.8 * s, None) };
    Ok(())
}

/// Handles the messages, with a handle on the window that its menu entries can keep.
struct Shell(Rc<Settings>);

impl Win for Shell {
    fn msg(&self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let me = &self.0;
        let s = app().scale;
        let spot = |l: LPARAM| (lo(l) as f32 / s, hi(l) as f32 / s);
        unsafe {
            match m {
                WM_NCHITTEST => {
                    let p = me.corner();
                    let (x, y) = ((lo(l) - p.0) as f32 / s, (hi(l) - p.1) as f32 / s);
                    // Free space at the top and in the list moves the window.
                    let grip = me.zone_at(x, y).is_none() && (y < TOP - 6.0 || x < SIDE);
                    return Some(LRESULT(if grip { HTCAPTION } else { HTCLIENT } as isize));
                }
                WM_WINDOWPOSCHANGED => {
                    let p = me.corner();
                    if !IsIconic(h).as_bool() {
                        let _ = me.glass.go(p.0, p.1);
                    }
                    return None;
                }
                WM_SYSCOMMAND if w.0 as u32 & 0xfff0 == SC_MINIMIZE => me.minimise(),
                WM_SIZE => {
                    me.glass.show(w.0 as u32 != SIZE_MINIMIZED);
                    if w.0 as u32 != SIZE_MINIMIZED {
                        me.solid.set(false);
                        let _ = me.render();
                    }
                    return None;
                }
                WM_ACTIVATE => {
                    let now = w.0 & 0xffff != 0;
                    if now {
                        let _ = SetWindowPos(me.glass.hwnd, Some(h), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                    }
                    // Our own list of choices does not count as another window.
                    if (now || HWND(l.0 as *mut _) != app().menu().hwnd) && me.active.replace(now) != now {
                        if now { me.read() } else { drop(me.render()) }
                    }
                    return None;
                }
                // Windows also tells about a mouse that rests, after windows around it changed. That must not end the use of the keys.
                WM_MOUSEMOVE if w.0 & 1 == 0 && me.mouse.replace(l.0) == l.0 => {}
                WM_MOUSEMOVE => {
                    let (x, y) = spot(l);
                    if let (Some(Zone::Row(i)), Some(_)) = (me.pressed.get(), me.tried.get()) {
                        let (row, r) = me.row(i);
                        // Windows also sends moves when windows change below the mouse, as the dock does here. Those have no button.
                        if let (Slide(q), true) = (&row.kind, w.0 & 1 != 0) {
                            me.slide(i, value(q, x, &r));
                        }
                    } else if me.hover.replace(me.zone_at(x, y)) != me.hover.get() || me.focus.take().is_some() {
                        let _ = me.render();
                        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                    }
                }
                WM_MOUSELEAVE => {
                    if me.hover.take().is_some() {
                        let _ = me.render();
                    }
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    let (x, y) = spot(l);
                    let z = me.zone_at(x, y);
                    me.pressed.set(z);
                    if let Some(Zone::Row(i)) = z {
                        let (row, r) = me.row(i);
                        if let Slide(q) = &row.kind {
                            SetCapture(h);
                            me.tried.set(Some((i, f32::NAN)));
                            me.slide(i, value(q, x, &r));
                        }
                    }
                }
                WM_LBUTTONUP => {
                    let (x, y) = spot(l);
                    let z = me.pressed.take();
                    if me.tried.get().is_some() {
                        let _ = ReleaseCapture();
                        me.rest();
                    } else if let Some(z) = z.filter(|z| me.zone_at(x, y) == Some(*z)) {
                        me.run(z);
                    }
                }
                WM_CAPTURECHANGED => me.rest(),
                WM_MOUSEWHEEL if me.page.get() == WALLPAPER => me.scroll(if (w.0 >> 16) as i16 > 0 { -1 } else { 1 }),
                walls::READY => {
                    if me.shots.ready(l) {
                        let _ = me.render();
                    }
                }
                WM_KEYDOWN => return me.key(VIRTUAL_KEY(w.0 as u16)).then_some(LRESULT(0)),
                WM_SETTINGCHANGE | WM_THEMECHANGED => {
                    let _ = me.show(); // light or dark
                    return None;
                }
                WM_CLOSE => PostQuitMessage(0),
                crate::COMMAND if w.0 == 1 => me.turn(l.0 as usize),
                crate::COMMAND => {
                    let _ = std::fs::write(cfg::dir().join("settings.txt"), me.describe());
                }
                _ => return None,
            }
        }
        Some(LRESULT(0))
    }
}

/// The whole program behind "mac-shell settings".
pub fn run(page: usize) -> Result<()> {
    if already(page) {
        return Ok(());
    }
    unsafe {
        OleInitialize(None)?;
        let compose = Compose::new()?;
        let gfx = Gfx::new()?;
        let scale = GetDpiForSystem() as f32 / 96.0;
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let glass = Glass::new(&compose)?;
        let _ = SetWindowPos(glass.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let (w, h) = ((W * scale).ceil() as i32, (H * scale).ceil() as i32);
        let (x, y) = ((sw - w) / 2, ((sh - h) as f32 * 0.42) as i32);
        // The glass owns the window, so the two always stay together, the window in front.
        let hwnd = create_app(TITLE, glass.hwnd, x, y)?;
        let a = app_install(gfx, compose, scale, sw, sh, hwnd);
        a.gfx.use_font(&a.cfg().s("look.font", "Inter"));
        let _ = a.menu.set(Menu::new(&a.compose)?);
        glass.place(x, y, w, h, CORNER * scale)?;
        let surf = Surface::new(&a.gfx, hwnd, w, h)?;
        let me = Rc::new(Settings {
            hwnd,
            glass,
            surf,
            page: Cell::new(page.min(PAGES.len() - 1)),
            hover: Default::default(),
            pressed: Default::default(),
            focus: Default::default(),
            tried: Default::default(),
            active: Cell::new(true),
            solid: Default::default(),
            mouse: Cell::new(-1),
            shots: Shots::new(hwnd),
            walls: Default::default(),
            wall: Default::default(),
            first: Default::default(),
        });
        me.find_walls();
        me.show()?;
        attach(hwnd, Rc::new(Shell(me.clone())));
        me.glass.show(true);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        me.rest();
        std::process::exit(0)
    }
}

/// The shared state with only what this window needs.
fn app_install(gfx: Gfx, compose: Compose, scale: f32, sw: i32, sh: i32, main: HWND) -> &'static App {
    crate::app::install(App {
        gfx,
        compose,
        cfg: RefCell::new(Rc::new(Cfg::load())),
        scale,
        sw,
        sh,
        main,
        active: Default::default(),
        catalog: Default::default(),
        cpu: Default::default(),
        sliding: Default::default(),
        trying: Default::default(),
        look: Default::default(),
        power_drops: Default::default(),
        menu: Default::default(),
        bar: Default::default(),
        dock: Default::default(),
        search: Default::default(),
        control: Default::default(),
        center: Default::default(),
        ask: Default::default(),
        island: Default::default(),
        genie: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = &'static Row> {
        PAGES.iter().flat_map(|p| p.groups).flat_map(|g| g.iter()).filter(|r| !matches!(r.kind, Wall | Grid))
    }

    #[test]
    fn pages_are_where_others_look_for_them() {
        assert_eq!([PAGES[WALLPAPER].name, PAGES[DOCK].name, PAGES[ISLAND].name], ["Wallpaper", "Dock", "Dynamic Island"]);
        let r = rect(SIDE + M, 0.0, W - M, 400.0);
        assert!(shot(&r, COLS - 1).right <= r.right - 13.0 && shot(&r, COLS).left == r.left + 14.0);
    }

    #[test]
    fn every_setting_exists_with_the_same_usual_value() {
        let c = Cfg::parse(cfg::DEFAULT);
        for r in all() {
            assert_ne!(c.s(r.key, "missing"), "missing", "{}", r.key);
            match &r.kind {
                Switch(u) => assert_eq!(c.b(r.key, !u), *u, "{}", r.key),
                Slide(s) => {
                    assert_eq!(c.n(r.key, -1.0, -1.0, 1e6), s.usual, "{}", r.key);
                    assert!((snap(s, s.usual) - s.usual).abs() < 0.001 && s.usual >= s.from && s.usual <= s.to, "{}", r.key);
                }
                Pick(u, v) => {
                    assert_eq!(c.s(r.key, ""), *u, "{}", r.key);
                    assert!(v.iter().any(|p| p.0 == *u), "{}", r.key);
                }
                Looks => assert!(LOOKS.iter().any(|l| l.0 == c.s(r.key, ""))),
                Wall | Grid => {}
            }
        }
        let mut keys: Vec<_> = all().map(|r| r.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all().count(), "no setting is there twice");
        assert!(all().filter(|r| !r.needs.is_empty()).all(|r| all().any(|o| o.key == r.needs && matches!(o.kind, Switch(_)))));
    }

    #[test]
    fn every_page_fits_and_nothing_overlaps() {
        for p in 0..PAGES.len() {
            let (list, boxes) = rows(p);
            assert!(boxes.last().unwrap().bottom <= H - 12.0, "{} ends at {}", PAGES[p].name, boxes.last().unwrap().bottom);
            for (row, r) in &list {
                let c = control(row, r);
                assert!(matches!(row.kind, Looks) || c.left > r.left && c.right <= r.right && c.top >= r.top && c.bottom <= r.bottom, "{}", row.key);
            }
        }
        let r = rect(SIDE + M, 0.0, W - M, 106.0);
        assert!(look(&r, 0).left > r.left + 80.0 && look(&r, 0).right < look(&r, 1).left && look(&r, 2).right <= r.right);
    }

    #[test]
    fn sliders_reach_both_ends_in_steps() {
        let r = rect(SIDE + M, 0.0, W - M, 57.0);
        for row in all() {
            if let Slide(s) = &row.kind {
                assert_eq!((value(s, 0.0, &r), value(s, W, &r)), (s.from, s.to), "{}", row.key);
                let mut last = s.from;
                for x in 0..(2.0 * W) as i32 {
                    let v = value(s, x as f32 / 2.0, &r);
                    assert!(v >= last && (((v - s.from) / s.step).round() * s.step + s.from - v).abs() < 0.001, "{} {v}", row.key);
                    last = v;
                }
            }
        }
    }

    #[test]
    fn values_are_written_as_the_file_has_them() {
        assert_eq!((number(40.0), number(1.5), number(0.35), number(0.0)), ("40".into(), "1.5".into(), "0.35".into(), "0".into()));
        assert_eq!((written("true"), written("60"), written("alt+space"), written("")), ("true".into(), "60".into(), "\"alt+space\"".into(), "\"\"".into()));
        assert_eq!((share(0.0), share(0.35), growth(1.0), growth(1.5), wait(0.0), wait(100.0)), ("Clear".into(), "35%".into(), "Off".into(), "150%".into(), "At once".into(), "0.10 seconds".into()));
    }
}
