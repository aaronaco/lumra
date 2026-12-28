//! A note: its text while one types, and the file it is kept in.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const MOST: usize = 4000; // letters that can be typed
const STEPS: usize = 40; // that can be taken back

pub fn file(no: u32) -> PathBuf {
    crate::cfg::dir().join(if no < 2 { "note.txt".into() } else { format!("note-{no}.txt") })
}

/// The text, and whether we can write it back without losing anything of the file.
pub fn load(p: &Path) -> (String, bool) {
    match fs::read(p) {
        Ok(b) => match String::from_utf8(b) {
            Ok(t) => (t.trim_start_matches('\u{feff}').replace("\r\n", "\n"), true),
            Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), false),
        },
        Err(e) => (String::new(), e.kind() == io::ErrorKind::NotFound),
    }
}

/// Never leaves half a file behind.
pub fn save(p: &Path, text: &str) -> io::Result<()> {
    if text.is_empty() && !p.exists() {
        return Ok(());
    }
    let new = p.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(new, p)
}

/// Text with a caret, counted in the 16-bit units that Windows uses.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Text {
    all: Vec<u16>,
    pub at: usize,   // the caret
    pub from: usize, // the other end of what is selected
    past: Vec<(Vec<u16>, usize)>,
    typing: bool, // letters typed one after the other are taken back together
}

impl Text {
    pub fn new(t: &str) -> Self {
        let all: Vec<u16> = t.encode_utf16().collect();
        Self { at: all.len(), from: all.len(), all, ..Default::default() }
    }
    pub fn units(&self) -> &[u16] {
        &self.all
    }
    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.all)
    }
    pub fn selected(&self) -> (usize, usize) {
        (self.at.min(self.from), self.at.max(self.from))
    }
    pub fn picked(&self) -> String {
        let (a, b) = self.selected();
        String::from_utf16_lossy(&self.all[a..b])
    }

    /// Puts the caret somewhere. With `keep` it selects everything on the way.
    pub fn go(&mut self, to: usize, keep: bool) {
        self.at = to.min(self.all.len());
        if self.at > 0 && self.at < self.all.len() && low(self.all[self.at]) {
            self.at -= 1; // not into the middle of a letter
        }
        if !keep {
            self.from = self.at;
        }
        self.typing = false;
    }
    pub fn all(&mut self) {
        (self.from, self.at, self.typing) = (0, self.all.len(), false);
    }

    fn remember(&mut self) {
        if self.past.len() == STEPS {
            self.past.remove(0);
        }
        self.past.push((self.all.clone(), self.at));
    }
    fn swap(&mut self, new: &[u16]) {
        let (a, b) = self.selected();
        let room = (MOST + (b - a)).saturating_sub(self.all.len());
        let new = &new[..new.len().min(room)];
        self.all.splice(a..b, new.iter().copied());
        (self.at, self.from) = (a + new.len(), a + new.len());
    }

    /// One unit from the keyboard. A letter outside the usual ones comes as two of them.
    pub fn key(&mut self, u: u16) {
        if !self.typing || self.at != self.from || u == 10 {
            self.remember();
        }
        self.swap(&[u]);
        self.typing = u != 10;
    }
    pub fn paste(&mut self, t: &str) {
        let t: Vec<u16> = t.replace("\r\n", "\n").chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).collect::<String>().encode_utf16().collect();
        if !t.is_empty() {
            self.remember();
            self.swap(&t);
            self.typing = false;
        }
    }
    /// Removes what is selected, or else one letter or word before or after the caret.
    pub fn cut(&mut self, forward: bool, word: bool) {
        if self.at == self.from {
            self.from = self.beside(forward, word);
        }
        if self.at != self.from {
            self.remember();
            self.swap(&[]);
        }
        self.typing = false;
    }
    pub fn step(&mut self, forward: bool, word: bool, keep: bool) {
        let (a, b) = self.selected();
        let to = if a != b && !keep && !word { if forward { b } else { a } } else { self.beside(forward, word) };
        self.go(to, keep);
    }
    pub fn undo(&mut self) {
        if let Some((all, at)) = self.past.pop() {
            (self.all, self.at, self.from, self.typing) = (all, at, at, false);
        }
    }

    /// The place one letter or word further.
    fn beside(&self, forward: bool, word: bool) -> usize {
        let (t, mut i) = (&self.all, self.at);
        let space = |u: u16| matches!(u, 9 | 10 | 32);
        if forward {
            if i < t.len() {
                i += if t.get(i + 1).is_some_and(|u| low(*u)) { 2 } else { 1 };
            }
            while word && i < t.len() && !(space(t[i - 1]) && !space(t[i])) {
                i += 1;
            }
        } else {
            if i > 0 {
                i -= if low(t[i - 1]) && i > 1 { 2 } else { 1 };
            }
            while word && i > 0 && !(space(t[i - 1]) && !space(t[i])) {
                i -= 1;
            }
        }
        i
    }
}

/// The second half of a letter that takes two units.
fn low(u: u16) -> bool {
    (0xdc00..0xe000).contains(&u)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(t: &mut Text, s: &str) {
        s.encode_utf16().for_each(|u| t.key(u));
    }

    #[test]
    fn typing_and_taking_back() {
        let mut t = Text::default();
        typed(&mut t, "Buy tea");
        t.key(10);
        typed(&mut t, "Call hme");
        t.step(false, false, false);
        t.step(false, false, false);
        t.key(b'o' as u16);
        assert_eq!((t.text().as_str(), t.at), ("Buy tea\nCall home", 15));
        for want in ["Buy tea\nCall hme", "Buy tea\n", "Buy tea", ""] {
            t.undo();
            assert_eq!(t.text(), want);
        }
        t.undo();
        assert_eq!((t.text().as_str(), t.at), ("", 0));
    }

    #[test]
    fn letters_are_never_cut_in_half() {
        let mut t = Text::default();
        typed(&mut t, "a😀b");
        assert_eq!(t.at, 4);
        t.step(false, false, false);
        t.step(false, false, false);
        assert_eq!(t.at, 1);
        t.go(2, false);
        assert_eq!(t.at, 1);
        t.cut(true, false);
        assert_eq!(t.text(), "ab");
        t.undo();
        t.go(3, true);
        t.cut(false, false);
        assert_eq!(t.text(), "ab");
    }

    #[test]
    fn selecting_and_words() {
        let mut t = Text::new("one two  three\nfour");
        t.step(false, true, false);
        assert_eq!(t.at, 15);
        t.step(false, true, true);
        assert_eq!(t.picked(), "three\n");
        t.paste("3\r\n\u{7}4");
        assert_eq!(t.text(), "one two  3\n4four");
        t.undo();
        t.go(0, false);
        t.step(true, true, false);
        t.cut(true, true);
        assert_eq!(t.text(), "one three\nfour");
        t.cut(false, true);
        assert_eq!(t.text(), "three\nfour");
        t.all();
        t.step(true, false, false);
        assert_eq!((t.at, t.from), (10, 10), "a selection ends where the arrow points");
        t.all();
        t.key(b'x' as u16);
        assert_eq!(t.text(), "x");
        t.cut(false, false);
        t.cut(false, false);
        t.cut(true, true);
        assert_eq!((t.text().as_str(), t.at), ("", 0));
        t.paste(&"ab".repeat(MOST));
        assert_eq!(t.units().len(), MOST);
        t.key(b'x' as u16);
        assert_eq!((t.units().len(), t.at), (MOST, MOST), "a full note takes no more");
    }

    #[test]
    fn a_note_is_kept_in_a_file() {
        let dir = std::env::temp_dir().join(format!("mac-shell-note-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("note.txt");
        assert_eq!(load(&p), (String::new(), true));
        save(&p, "").unwrap();
        assert!(!p.exists(), "an empty note needs no file");
        save(&p, "Tea\nប៊ិច 😀").unwrap();
        assert_eq!(load(&p), ("Tea\nប៊ិច 😀".into(), true));
        save(&p, "").unwrap();
        assert_eq!(load(&p), (String::new(), true));
        fs::write(&p, "\u{feff}a\r\nb").unwrap();
        assert_eq!(load(&p), ("a\nb".into(), true));
        fs::write(&p, [b'a', 0xe9, b'b']).unwrap();
        assert!(!load(&p).1, "what we cannot read is not written over");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
