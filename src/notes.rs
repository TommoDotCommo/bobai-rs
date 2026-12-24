//! Reminders the player writes for later, shown again when their moment comes.
//!
//! A note names the moment it is about: a card, a turn, a hero or a build. One
//! without a moment comes back as a game begins. Notes that stay up all game stop
//! being read, so each one shows for one turn. Only a card can bring its note
//! back, and a range of turns means every turn in it.
use crate::model::State;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

const FILE: &str = "notes.json";
/// Longer notes do not fit beside a running game.
pub const LONGEST: usize = 160;
/// More than this at once is a wall of text.
const AT_ONCE: usize = 2;
/// Games rarely go further.
pub const LAST_TURN: i32 = 15;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub text: String,
    /// Empty fields mean "any".
    pub hero: String,
    pub build: String,
    pub card: String,
    /// First and last turn, or nothing.
    pub turns: Option<(i32, i32)>,
    pub off: bool,
}
fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}
impl Note {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Default::default()
        }
    }
    /// Text on one line, without spare spaces and not too long.
    pub fn tidy(&mut self) {
        let words = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        self.text = words.chars().take(LONGEST).collect();
        if let Some((a, b)) = &mut self.turns {
            *a = (*a).clamp(1, LAST_TURN);
            *b = (*b).clamp(*a, LAST_TURN);
        }
    }
    /// The moment as the end of "Shows …".
    pub fn moment(&self) -> String {
        let mut out = match (self.card.is_empty(), self.turns) {
            (false, None) => format!("whenever {} is on offer", self.card),
            (false, Some((a, b))) if a == b => {
                format!("when {} is on offer on turn {a}", self.card)
            }
            (false, Some((a, b))) => {
                format!("when {} is on offer on turns {a} to {b}", self.card)
            }
            (true, Some((a, b))) if a == b => format!("on turn {a}"),
            (true, Some((a, b))) => format!("on turns {a} to {b}"),
            (true, None) if !self.build.is_empty() => {
                format!("once your board becomes {}", self.build)
            }
            (true, None) => "as a game begins".into(),
        };
        if !self.build.is_empty() && !out.contains(&self.build) {
            out += &format!(" with {}", self.build);
        }
        if !self.hero.is_empty() {
            out += &format!(" as {}", self.hero);
        }
        out
    }
    /// Narrower notes win when several fit.
    fn weight(&self) -> usize {
        8 * usize::from(!self.card.is_empty())
            + 4 * usize::from(self.turns.is_some())
            + 2 * usize::from(!self.hero.is_empty())
            + usize::from(!self.build.is_empty())
    }
    fn fits(&self, s: &State, build: Option<&str>) -> bool {
        if self.off || self.text.trim().is_empty() {
            return false;
        }
        let offered = |name: &str| s.choices.iter().any(|c| same(&c.name, name));
        let hero = self.hero.is_empty()
            || s.hero.as_deref().is_some_and(|h| same(h, &self.hero))
            // A note about a hero helps most while choosing one.
            || self.weight() == 2 && offered(&self.hero);
        hero && (self.build.is_empty() || build.is_some_and(|b| same(b, &self.build)))
            && self.turns.is_none_or(|(a, b)| (a..=b).contains(&s.turn))
            && (self.card.is_empty()
                || offered(&self.card)
                || s.shop.iter().any(|c| same(&c.name, &self.card)))
    }
}

/// Every note, and the file they live in.
#[derive(Default)]
pub struct Book {
    path: PathBuf,
    stamp: Option<SystemTime>,
    pub notes: Vec<Note>,
}
impl Book {
    pub fn open(root: &Path) -> Self {
        let mut book = Self {
            path: root.join(FILE),
            ..Default::default()
        };
        book.refresh();
        book
    }
    /// Reads the file again if another window changed it.
    pub fn refresh(&mut self) -> bool {
        let stamp = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if stamp == self.stamp {
            return false;
        }
        match fs::read(&self.path).map(|b| serde_json::from_slice(&b)) {
            Ok(Ok(notes)) => self.notes = notes,
            // Half-written. The next look finds the rest.
            Ok(Err(_)) => return false,
            Err(_) => self.notes.clear(),
        }
        self.stamp = stamp;
        true
    }
    pub fn save(&mut self) -> Result<()> {
        let tmp = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(&self.notes)?)?;
        fs::rename(&tmp, &self.path)?;
        self.stamp = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        Ok(())
    }
}

/// Remembers which notes had their turn in this game.
#[derive(Default)]
pub struct Recall {
    /// The first turn each note fit.
    shown: HashMap<String, i32>,
    turn: i32,
}
impl Recall {
    /// The notes for this moment, the most specific first.
    pub fn now(&mut self, notes: &[Note], s: &State, build: Option<&str>) -> Vec<String> {
        // Choosing a hero belongs to the first turn.
        let turn = s.turn.max(1);
        if turn < self.turn {
            self.shown.clear()
        }
        self.turn = turn;
        if !matches!(s.phase.as_str(), "recruit" | "pick") {
            return vec![];
        }
        let mut now: Vec<&Note> = notes
            .iter()
            .filter(|n| n.fits(s, build))
            .filter(|n| {
                let key = format!("{} {}", n.text, n.moment());
                let first = *self.shown.entry(key).or_insert(turn);
                n.turns.is_some() || !n.card.is_empty() || first == turn
            })
            .collect();
        now.sort_by_key(|n| std::cmp::Reverse(n.weight()));
        now.truncate(AT_ONCE);
        now.into_iter().map(|n| n.text.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Card;

    fn at(turn: i32) -> State {
        State {
            phase: "recruit".into(),
            turn,
            hero: Some("Sylvanas Windrunner".into()),
            shop: vec![Card {
                name: "Wrath Weaver".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    fn note(text: &str, f: impl FnOnce(&mut Note)) -> Note {
        let mut n = Note::new(text);
        f(&mut n);
        n
    }

    #[test]
    fn a_note_without_a_moment_opens_the_game_and_then_leaves() {
        let notes = [Note::new("Breathe")];
        let mut r = Recall::default();
        assert_eq!(r.now(&notes, &at(1), None), ["Breathe"]);
        assert_eq!(r.now(&notes, &at(1), None), ["Breathe"]);
        assert!(r.now(&notes, &at(2), None).is_empty());
        // A new game starts over.
        assert_eq!(r.now(&notes, &at(1), None), ["Breathe"]);
    }
    #[test]
    fn turns_heroes_builds_and_cards_have_to_match() {
        let notes = [
            note("turn", |n| n.turns = Some((5, 6))),
            note("hero", |n| n.hero = "sylvanas windrunner".into()),
            note("other hero", |n| n.hero = "Patches".into()),
            note("build", |n| n.build = "Dragons".into()),
            note("card", |n| n.card = "Wrath Weaver".into()),
            note("off", |n| n.off = true),
        ];
        let mut r = Recall::default();
        assert_eq!(r.now(&notes, &at(3), None), ["card", "hero"]);
        assert_eq!(r.now(&notes, &at(4), None), ["card"]);
        assert_eq!(r.now(&notes, &at(5), Some("Dragons")), ["card", "turn"]);
        assert_eq!(r.now(&notes, &at(6), Some("Dragons")), ["card", "turn"]);
        let mut empty = at(7);
        empty.shop.clear();
        assert!(r.now(&notes, &empty, Some("Dragons")).is_empty());
    }
    #[test]
    fn hero_notes_show_while_choosing_that_hero() {
        let notes = [note("Level on three", |n| n.hero = "Patches".into())];
        let mut s = State {
            phase: "pick".into(),
            ..Default::default()
        };
        assert!(Recall::default().now(&notes, &s, None).is_empty());
        s.choices.push(Card {
            name: "Patches".into(),
            ..Default::default()
        });
        assert_eq!(Recall::default().now(&notes, &s, None), ["Level on three"]);
        s.phase = "combat".into();
        assert!(Recall::default().now(&notes, &s, None).is_empty());
    }
    #[test]
    fn moments_read_as_sentences() {
        assert_eq!(Note::new("x").moment(), "as a game begins");
        let n = note("x", |n| {
            n.turns = Some((5, 5));
            n.hero = "Patches".into();
        });
        assert_eq!(n.moment(), "on turn 5 as Patches");
        let n = note("x", |n| n.build = "Dragons".into());
        assert_eq!(n.moment(), "once your board becomes Dragons");
        let n = note("x", |n| {
            n.card = "Brann".into();
            n.build = "Dragons".into();
        });
        assert_eq!(n.moment(), "whenever Brann is on offer with Dragons");
    }
    #[test]
    fn notes_survive_the_file_and_other_windows() {
        let dir = std::env::temp_dir().join(format!("mechabob-notes-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut a = Book::open(&dir);
        assert!(a.notes.is_empty());
        let mut n = Note::new("  Sell   the\nbig one ");
        n.turns = Some((9, 2));
        n.tidy();
        assert_eq!(
            (n.text.as_str(), n.turns),
            ("Sell the big one", Some((9, 9)))
        );
        a.notes.push(n);
        a.save().unwrap();
        assert!(!a.refresh());
        let mut b = Book::open(&dir);
        assert_eq!(b.notes, a.notes);
        fs::write(dir.join(FILE), "[{").unwrap();
        b.stamp = None;
        assert!(!b.refresh());
        assert_eq!(b.notes.len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
