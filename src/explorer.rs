//! Files on their way to other programs and back by dragging them, and Windows' own menu for a file.
use crate::{
    deeds::{only_told, unpack},
    files::{inside, same},
};
use std::{
    cell::{Cell, RefCell},
    path::{Component, Path, PathBuf},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Ole::*, SystemServices::*},
        UI::{
            Shell::{Common::ITEMIDLIST, *},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

/// Windows' own names for files.
struct Ids(Vec<*const ITEMIDLIST>);

impl Ids {
    fn of(paths: &[PathBuf]) -> Result<Self> {
        let mut v = Self(vec![]);
        for p in paths {
            let mut id = std::ptr::null_mut();
            unsafe { SHParseDisplayName(&HSTRING::from(p.as_path()), None, &mut id, 0, None)? };
            v.0.push(id);
        }
        Ok(v)
    }
}

impl Drop for Ids {
    fn drop(&mut self) {
        self.0.iter().for_each(|i| unsafe { ILFree(Some(*i)) });
    }
}

fn package(paths: &[PathBuf]) -> Result<IDataObject> {
    unsafe { SHCreateShellItemArrayFromIDLists(&Ids::of(paths)?.0)?.BindToHandler(None, &BHID_DataObject) }
}

/// Lets the user drag these files to any program, and comes back when they were let go. Whoever takes them moves or copies
/// them. We never delete anything afterwards, also when the other side would leave that to us.
pub fn drag(owner: HWND, paths: &[PathBuf]) -> Result<()> {
    unsafe { SHDoDragDrop(Some(owner), &package(paths)?, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK).map(|_| ()) }
}

/// Where files would go that are let go here.
#[derive(Clone, PartialEq, Debug)]
pub enum Goal {
    Dir(PathBuf),
    Bin,
    Sidebar, // folders are only remembered there
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    Nothing,
    Move,
    Copy,
    Keep, // in the sidebar
}

/// What letting go would do, by the usual rules: on the same drive files are moved, to another one they are copied. Ctrl
/// always copies and Shift always moves. `may` is what the other side allows.
pub fn how(files: &[PathBuf], to: &Goal, ctrl: bool, shift: bool, may: DROPEFFECT) -> How {
    let can = |e: DROPEFFECT| may.0 & e.0 != 0;
    let drive = |p: &Path| match p.components().next() {
        Some(Component::Prefix(d)) => d.as_os_str().to_string_lossy().to_lowercase(),
        _ => String::new(),
    };
    if files.is_empty() {
        return How::Nothing;
    }
    let want = match to {
        Goal::Sidebar => return How::Keep,
        Goal::Bin => return if can(DROPEFFECT_MOVE) { How::Move } else { How::Nothing },
        Goal::Dir(d) if files.iter().any(|f| same(f, d) || inside(d, f)) => return How::Nothing,
        _ if ctrl => How::Copy,
        _ if shift => How::Move,
        Goal::Dir(d) if files.iter().all(|f| drive(f) == drive(d)) => How::Move,
        _ => How::Copy,
    };
    // Where they are already, there is nothing to move.
    let here = |d: &Path| files.iter().all(|f| f.parent().is_some_and(|p| same(p, d)));
    match want {
        How::Move if matches!(to, Goal::Dir(d) if here(d)) => How::Nothing,
        How::Move if can(DROPEFFECT_MOVE) => How::Move,
        _ if can(DROPEFFECT_COPY) => How::Copy,
        _ => How::Nothing,
    }
}

/// What the window does with files that are dragged over it. Places are those of the screen.
pub trait Drops {
    fn over(&self, files: &[PathBuf], x: i32, y: i32) -> Option<Goal>;
    fn left(&self);
    /// `ask`: they were dragged with the right button, so the user wants to say here what happens. Not all may be moved.
    fn dropped(&self, files: Vec<PathBuf>, to: Goal, how: How, ask: Option<(i32, i32, bool)>);
}

#[implement(IDropTarget)]
struct Target {
    hwnd: HWND,
    to: Rc<dyn Drops>,
    files: RefCell<Vec<PathBuf>>,
    right: Cell<bool>,
    picture: Option<IDropTargetHelper>, // draws what is dragged below the mouse
}

/// The files in a package from another program.
fn files_in(d: &IDataObject) -> Vec<PathBuf> {
    let f = FORMATETC { cfFormat: CF_HDROP.0, dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32, ..Default::default() };
    unsafe {
        let Ok(mut m) = d.GetData(&f) else { return vec![] };
        let v = unpack(HDROP(m.u.hGlobal.0));
        ReleaseStgMedium(&mut m);
        v
    }
}

impl Target {
    /// What would happen here, written into `e`, which says before what is allowed.
    fn look(&self, keys: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Option<(Goal, How)> {
        let files = self.files.borrow();
        let may = unsafe { *e };
        let goal = if files.is_empty() { None } else { self.to.over(&files, p.x, p.y) };
        let r = goal.map(|g| (how(&files, &g, keys.0 & MK_CONTROL.0 != 0, keys.0 & MK_SHIFT.0 != 0, may), g)).filter(|r| r.0 != How::Nothing);
        if r.is_none() {
            self.to.left(); // or it would be marked as if it could take them
        }
        let show = r.as_ref().map_or(DROPEFFECT_NONE, |r| match r.0 {
            How::Move => DROPEFFECT_MOVE,
            How::Keep if may.0 & DROPEFFECT_LINK.0 != 0 => DROPEFFECT_LINK,
            _ => DROPEFFECT_COPY,
        });
        unsafe { *e = show };
        r.map(|(h, g)| (g, h))
    }
}

fn at(p: &POINTL) -> POINT {
    POINT { x: p.x, y: p.y }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        *self.files.borrow_mut() = d.as_ref().map(files_in).unwrap_or_default();
        self.right.set(keys.0 & MK_RBUTTON.0 != 0);
        self.look(keys, p, e);
        if let Some(h) = &self.picture {
            let _ = unsafe { h.DragEnter(self.hwnd, d.as_ref(), &at(p), *e) };
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        self.look(keys, p, e);
        if let Some(h) = &self.picture {
            let _ = unsafe { h.DragOver(&at(p), *e) };
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.files.borrow_mut().clear();
        self.to.left();
        if let Some(h) = &self.picture {
            let _ = unsafe { h.DragLeave() };
        }
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        // Programs for archives only now unpack what was dragged, and say where it is.
        *self.files.borrow_mut() = d.as_ref().map(files_in).unwrap_or_default();
        let move_too = unsafe { *e }.0 & DROPEFFECT_MOVE.0 != 0;
        let r = self.look(keys, p, e);
        if let Some(h) = &self.picture {
            let _ = unsafe { h.Drop(d.as_ref(), &at(p), *e) };
        }
        self.to.left();
        let files = self.files.take();
        if let Some((g, h)) = r {
            // Windows moves the files for us. If the other side heard of it, it could delete them once more.
            if h == How::Move || self.right.get() {
                unsafe { *e = DROPEFFECT_NONE };
            }
            self.to.dropped(files, g, h, self.right.get().then_some((p.x, p.y, move_too)));
        }
        Ok(())
    }
}

/// From now on files can be dragged into the window.
pub fn accept(hwnd: HWND, to: Rc<dyn Drops>) -> Result<()> {
    unsafe {
        let picture = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t: IDropTarget = Target { hwnd, to, files: Default::default(), right: Default::default(), picture }.into();
        RegisterDragDrop(hwnd, &t)
    }
}

/// Windows' own menu. Parts of other programs run in it, so it is only made when somebody asks for it.
pub struct More {
    menu: IContextMenu,
    paths: Vec<PathBuf>,
}

impl More {
    pub fn new(paths: Vec<PathBuf>) -> Result<Self> {
        let ids = Ids::of(&paths)?;
        let menu = unsafe { SHCreateShellItemArrayFromIDLists(&ids.0)?.BindToHandler(None, &BHID_SFUIObject)? };
        Ok(Self { menu, paths })
    }

    /// Shows it, and waits for a choice. Gives back its number and the word that Windows has for it.
    pub fn choose(&self, owner: HWND, x: i32, y: i32, all: bool) -> Option<(u32, String)> {
        unsafe {
            let m = CreatePopupMenu().ok()?;
            let r = self.menu.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL | CMF_ITEMMENU | if all { CMF_EXTENDEDVERBS } else { 0 });
            let n = if r.is_ok() { TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, owner, None).0 as u32 } else { 0 };
            let _ = DestroyMenu(m);
            (n > 0).then(|| {
                let mut b = [0u16; 128];
                let _ = self.menu.GetCommandString(n as usize - 1, GCS_VERBW, None, PSTR(b.as_mut_ptr().cast()), b.len() as u32 - 1);
                (n, String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]).to_lowercase())
            })
        }
    }

    pub fn run(&self, owner: HWND, (n, word): (u32, &str), x: i32, y: i32) {
        if only_told(&format!("Menu {n} {word} {:?}", self.paths)) {
            return;
        }
        // Windows takes a number where it otherwise wants a word.
        let i = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
            hwnd: owner,
            lpVerb: PCSTR((n as usize - 1) as *const u8),
            lpVerbW: PCWSTR((n as usize - 1) as *const u16),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: POINT { x, y },
            ..Default::default()
        };
        let _ = unsafe { self.menu.InvokeCommand((&raw const i).cast()) };
    }

    /// Some entries draw themselves, and get these messages of the window for it.
    pub fn msg(&self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let mut r = LRESULT(0);
        unsafe {
            if let Ok(c) = self.menu.cast::<IContextMenu3>() {
                c.HandleMenuMsg2(m, w, l, Some(&mut r)).ok()?;
            } else {
                self.menu.cast::<IContextMenu2>().ok()?.HandleMenuMsg(m, w, l).ok()?;
            }
        }
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Temp;

    const ALL: DROPEFFECT = DROPEFFECT(7);

    #[test]
    fn moved_or_copied() {
        let f = |p: &[&str]| p.iter().map(PathBuf::from).collect::<Vec<_>>();
        let dir = |p: &str| Goal::Dir(p.into());
        let (a, b) = (f(&["C:\\t\\a.txt"]), f(&["C:\\t\\in", "C:\\t\\a.txt"]));
        assert_eq!(how(&a, &dir("C:\\x"), false, false, ALL), How::Move, "the same drive");
        assert_eq!(how(&a, &dir("c:\\x"), true, false, ALL), How::Copy);
        assert_eq!((how(&a, &dir("D:\\x"), false, false, ALL), how(&a, &dir("D:\\x"), false, true, ALL)), (How::Copy, How::Move));
        assert_eq!(how(&f(&["\\\\one\\s\\a"]), &dir("\\\\two\\s\\b"), false, false, ALL), How::Copy, "two places in the network");
        assert_eq!((how(&a, &dir("C:\\T"), false, false, ALL), how(&a, &dir("C:\\t"), true, false, ALL)), (How::Nothing, How::Copy), "it is there already");
        assert_eq!((how(&b, &dir("C:\\t\\in"), false, false, ALL), how(&b, &dir("C:\\t\\in\\deep"), true, false, ALL)), (How::Nothing, How::Nothing), "not into itself");
        assert_eq!(how(&a, &dir("C:\\x"), false, false, DROPEFFECT_COPY), How::Copy, "the other side keeps its files");
        assert_eq!((how(&a, &Goal::Bin, false, false, ALL), how(&a, &Goal::Bin, false, false, DROPEFFECT_COPY)), (How::Move, How::Nothing));
        assert_eq!((how(&a, &Goal::Sidebar, false, false, DROPEFFECT_COPY), how(&[], &dir("C:\\x"), false, false, ALL)), (How::Keep, How::Nothing));
    }

    /// A window that takes files into one folder, on its right half.
    struct Fake(PathBuf, RefCell<Vec<(Vec<PathBuf>, How, bool)>>);
    impl Drops for Fake {
        fn over(&self, _: &[PathBuf], x: i32, _: i32) -> Option<Goal> {
            (x > 100).then(|| Goal::Dir(self.0.clone()))
        }
        fn left(&self) {}
        fn dropped(&self, files: Vec<PathBuf>, _: Goal, how: How, ask: Option<(i32, i32, bool)>) {
            self.1.borrow_mut().push((files, how, ask.is_some_and(|a| a.2)));
        }
    }

    #[test]
    fn files_are_dragged_in() {
        let _ = unsafe { OleInitialize(None) };
        let t = Temp::new("drop");
        let (a, b) = (t.file("ä b.txt"), t.file("in\\c.txt"));
        let d = package(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(files_in(&d), [a.clone(), b.clone()], "Windows packs them, and we read them");
        let fake = Rc::new(Fake(t.0.join("other"), Default::default()));
        let target: IDropTarget = Target { hwnd: HWND::default(), to: fake.clone(), files: Default::default(), right: Default::default(), picture: None }.into();
        unsafe {
            let mut e = ALL;
            target.DragEnter(&d, MK_LBUTTON, POINTL { x: 5, y: 5 }, &mut e).unwrap();
            assert_eq!(e, DROPEFFECT_NONE, "nothing takes them here");
            e = ALL;
            target.DragOver(MK_LBUTTON, POINTL { x: 200, y: 5 }, &mut e).unwrap();
            assert_eq!(e, DROPEFFECT_MOVE);
            e = ALL;
            target.DragOver(MK_LBUTTON | MK_CONTROL, POINTL { x: 200, y: 5 }, &mut e).unwrap();
            assert_eq!(e, DROPEFFECT_COPY);
            e = ALL;
            target.Drop(&d, MODIFIERKEYS_FLAGS(0), POINTL { x: 200, y: 5 }, &mut e).unwrap();
            assert_eq!(e, DROPEFFECT_NONE, "the other side must not delete what was moved");
            e = ALL;
            target.DragEnter(&d, MK_RBUTTON, POINTL { x: 200, y: 5 }, &mut e).unwrap();
            target.Drop(&d, MODIFIERKEYS_FLAGS(0), POINTL { x: 5, y: 5 }, &mut e).unwrap();
            for may in [ALL, DROPEFFECT_COPY] {
                e = may;
                target.DragEnter(&d, MK_RBUTTON, POINTL { x: 200, y: 5 }, &mut e).unwrap();
                e = may;
                target.Drop(&d, MODIFIERKEYS_FLAGS(0), POINTL { x: 200, y: 5 }, &mut e).unwrap();
            }
        }
        let all = vec![a, b];
        assert_eq!(*fake.1.borrow(), [(all.clone(), How::Move, false), (all.clone(), How::Move, true), (all, How::Copy, false)], "and only what was let go on the right");
    }
}
