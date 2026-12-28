//! One line of text that can be edited: the text, the caret and what is marked. How it looks is up to the window.
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Field {
    text: Vec<char>,
    caret: usize,
    from: usize, // the other end of what is marked
    half: Option<u16>, // Windows sends some characters in two parts
}

/// What a key did.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Did {
    Nothing,
    Moved,
    Changed,
}

impl Field {
    /// A name to be changed. Its ending is not marked, so that it stays.
    pub fn name(s: &str, dir: bool) -> Self {
        let text: Vec<char> = s.chars().collect();
        let end = text.iter().rposition(|c| *c == '.').filter(|i| !dir && *i > 0).unwrap_or(text.len());
        Self { text, caret: end, from: 0, half: None }
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    pub fn len(&self) -> usize {
        self.text.len()
    }
    pub fn caret(&self) -> usize {
        self.caret
    }
    /// The text up to a place in it.
    pub fn until(&self, i: usize) -> String {
        self.text[..i.min(self.text.len())].iter().collect()
    }
    /// Where the marked part begins and ends.
    pub fn marked(&self) -> (usize, usize) {
        (self.caret.min(self.from), self.caret.max(self.from))
    }
    pub fn cut_out(&self) -> String {
        let (a, b) = self.marked();
        self.text[a..b].iter().collect()
    }

    pub fn go(&mut self, to: usize, keep: bool) {
        self.caret = to.min(self.text.len());
        if !keep {
            self.from = self.caret;
        }
    }

    pub fn all(&mut self) {
        (self.from, self.caret) = (0, self.text.len());
    }

    /// Writes in place of what is marked.
    pub fn put(&mut self, s: &str) {
        let (a, b) = self.marked();
        let new: Vec<char> = s.chars().filter(|c| !c.is_control()).collect();
        let n = new.len();
        self.text.splice(a..b, new);
        self.go(a + n, false);
    }

    /// One WM_CHAR. False for keys that are no text.
    pub fn typed(&mut self, unit: u16) -> bool {
        if unit < 32 || unit == 127 {
            return false;
        }
        if let 0xd800..0xdc00 = unit {
            self.half = Some(unit);
            return true;
        }
        let two = [self.half.take().unwrap_or(0), unit];
        let s = String::from_utf16_lossy(if two[0] == 0 { &two[1..] } else { &two });
        self.put(&s);
        true
    }

    /// The place one word further on, or back.
    fn word(&self, back: bool) -> usize {
        let is = |i: usize| self.text[i].is_alphanumeric();
        let mut i = self.caret;
        if back {
            while i > 0 && !is(i - 1) { i -= 1 }
            while i > 0 && is(i - 1) { i -= 1 }
        } else {
            while i < self.text.len() && is(i) { i += 1 }
            while i < self.text.len() && !is(i) { i += 1 }
        }
        i
    }

    pub fn key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> Did {
        let (a, b) = self.marked();
        let next = |me: &Self, back: bool| if ctrl { me.word(back) } else if back { me.caret.saturating_sub(1) } else { me.caret + 1 };
        match k {
            VK_LEFT if a != b && !shift => self.go(a, false),
            VK_RIGHT if a != b && !shift => self.go(b, false),
            VK_LEFT => self.go(next(self, true), shift),
            VK_RIGHT => self.go(next(self, false), shift),
            VK_HOME | VK_UP => self.go(0, shift),
            VK_END | VK_DOWN => self.go(self.text.len(), shift),
            VK_BACK | VK_DELETE => {
                if a == b {
                    self.go(next(self, k == VK_BACK), true);
                }
                if self.caret == self.from {
                    return Did::Nothing;
                }
                self.put("");
                return Did::Changed;
            }
            VK_A if ctrl => self.all(),
            _ => return Did::Nothing,
        }
        Did::Moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_marked_without_its_ending() {
        let cut = |s: &str, dir| Field::name(s, dir).cut_out();
        assert_eq!((cut("report.final.txt", false), cut("notes", false), cut(".gitignore", false), cut("v1.2", true)), ("report.final".into(), "notes".into(), ".gitignore".into(), "v1.2".into()));
        let mut f = Field::name("report.txt", false);
        "letter".encode_utf16().for_each(|c| assert!(f.typed(c)));
        assert_eq!(f.text(), "letter.txt");
        assert!(!f.typed(13) && !f.typed(8));
    }

    #[test]
    fn keys_move_mark_and_delete() {
        let mut f = Field::default();
        f.put("one two  three");
        let k = |f: &mut Field, k, ctrl, shift| f.key(k, ctrl, shift);
        k(&mut f, VK_LEFT, true, false);
        assert_eq!(f.until(f.caret()), "one two  ");
        k(&mut f, VK_LEFT, true, true);
        assert_eq!(f.cut_out(), "two  ");
        k(&mut f, VK_LEFT, false, false);
        assert_eq!((f.caret(), f.marked()), (4, (4, 4)), "an arrow goes to the end of what is marked");
        assert_eq!(k(&mut f, VK_DELETE, true, false), Did::Changed);
        assert_eq!(f.text(), "one three");
        k(&mut f, VK_HOME, false, true);
        k(&mut f, VK_BACK, false, false);
        assert_eq!((f.text(), k(&mut f, VK_BACK, false, false)), ("three".into(), Did::Nothing));
        k(&mut f, VK_A, true, false);
        f.put("a\tb\n");
        assert_eq!((f.text(), k(&mut f, VK_F5, false, false)), ("ab".into(), Did::Nothing));
        k(&mut f, VK_RIGHT, false, false);
        assert_eq!(f.caret(), 2);
    }

    #[test]
    fn a_character_in_two_parts_is_one() {
        let mut f = Field::default();
        "a\u{1F600}".encode_utf16().for_each(|c| { f.typed(c); });
        assert_eq!((f.text(), f.len()), ("a\u{1F600}".into(), 2));
        f.key(VK_BACK, false, false);
        assert_eq!(f.text(), "a");
    }
}
