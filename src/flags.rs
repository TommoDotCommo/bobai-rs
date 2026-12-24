//! Advice the player thinks is wrong, kept for a quiet moment.
//!
//! A shop leaves no time to explain. One key keeps the position, what MechaBob
//! said and what looking ahead said. After the game the player names the better
//! move. Flags hold cards and turns, never a player's name or a line of the log.
//!
//! The same file remembers what the player found out in the first games with a
//! new version.
use crate::{
    coach::{Step, Tape},
    drill::Move,
    log::Seen,
    model::{Card, Catalog, State},
    planner::{self, Action, Partner},
    second::Second,
    view::View,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

const FILE: &str = "flags.json";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The oldest go first. A position takes about ten kilobytes.
const MOST: usize = 200;
/// Room for a sentence or two.
pub const LONGEST: usize = 300;

/// One step of advice.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Said {
    pub kind: String,
    pub card: i32,
    pub aim: i32,
    pub text: String,
}
impl Said {
    fn of(a: &Action) -> Self {
        Self {
            kind: a.kind.into(),
            card: a.target_entity_id,
            aim: a.effect_target_entity_id,
            text: a.text.clone(),
        }
    }
    fn action(&self) -> Option<Action> {
        const KINDS: [&str; 11] = [
            "BUY", "PLAY", "SELL", "ROLL", "LEVEL", "FREEZE", "PICK", "POWER", "PASS", "ACTIVATE",
            "END_TURN",
        ];
        Some(Action {
            kind: KINDS.into_iter().find(|k| *k == self.kind)?,
            target_entity_id: self.card,
            effect_target_entity_id: self.aim,
            text: self.text.clone(),
            ..Default::default()
        })
    }
    fn is(&self, m: Move, s: &State) -> bool {
        Move::new(&self.kind, self.card).is_some_and(|own| own.like(m, s))
    }
}
/// What looking ahead made of the same position.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ahead {
    pub version: String,
    /// Another move, or nothing when it stays with MechaBob's.
    pub other: Option<Said>,
    pub gain: Option<i32>,
    /// A card the engine does not know. Then there is no opinion.
    pub unsure: String,
}
impl Ahead {
    pub fn of(second: &Second) -> Option<Self> {
        let mut out = Self {
            version: VERSION.into(),
            ..Default::default()
        };
        match second {
            Second::Thinking => return None,
            Second::Same | Second::Close => {}
            Second::Other { action, gain, .. } => {
                out.other = Some(Said::of(action));
                out.gain = *gain;
            }
            Second::Unsure(card) => out.unsure = card.clone(),
        }
        Some(out)
    }
    pub fn text(&self) -> String {
        match &self.other {
            _ if !self.unsure.is_empty() => format!("Does not know {}", self.unsure),
            Some(said) => said.text.clone(),
            None => "Stays with MechaBob".into(),
        }
    }
}
/// One position whose advice looked wrong.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Flag {
    /// Local time, as "2027-01-03 20:14".
    pub when: String,
    /// The version that gave the advice.
    pub version: String,
    pub state: State,
    pub ally: Vec<Card>,
    pub ally_turn: Option<i32>,
    pub plan: Vec<Said>,
    pub odds: Option<[i32; 3]>,
    pub ahead: Option<Ahead>,
    /// What the player did there, once the game is recorded.
    pub played: Option<(String, i32)>,
    /// The move the player would rather be told.
    pub better: Option<(String, i32)>,
    pub note: String,
    /// Set while a recorded game played again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rehearsal: bool,
}
/// The same table. Moving minions around does not make it another one.
fn same(a: &State, b: &State) -> bool {
    let cards = |s: &State| {
        [&s.choices, &s.shop, &s.board, &s.hand].map(|zone| {
            let mut ids: Vec<_> = zone.iter().map(|c| c.entity_id).collect();
            ids.sort_unstable();
            ids
        })
    };
    (a.turn, a.gold, a.tavern_tier) == (b.turn, b.gold, b.tavern_tier)
        && a.hero == b.hero
        && cards(a) == cards(b)
}
impl Flag {
    /// Stays the same whatever else is written on the flag.
    pub fn id(&self) -> String {
        let s = &self.state;
        let cards = s.owned().chain(&s.shop).chain(&s.choices);
        let sum: i64 = cards.map(|c| i64::from(c.entity_id)).sum();
        format!("{} {} {} {sum}", self.when, s.turn, s.gold)
    }
    /// The advice on screen, if there is any.
    pub fn of(v: &View, when: &str) -> Option<Self> {
        let state = v.build_state.as_ref().or(v.visit.as_ref())?;
        if v.plan.is_empty() {
            return None;
        }
        Some(Self {
            when: when.into(),
            version: VERSION.into(),
            ally_turn: (!v.ally.is_empty()).then_some(state.turn - 1),
            state: (**state).clone(),
            ally: v.ally.clone(),
            plan: v.plan.iter().map(Said::of).collect(),
            odds: v.odds.filter(|_| !v.stale_odds),
            ahead: v.second.as_ref().and_then(Ahead::of),
            ..Default::default()
        })
    }
    /// A decision from a recorded match.
    pub fn from_step(step: &Step, version: &str, when: &str) -> Self {
        let first = Said {
            kind: step.kind.clone(),
            card: step.recommended,
            aim: step.aim,
            text: step.suggested.clone(),
        };
        let later = step.plan.iter().skip(1).map(|text| Said {
            text: text.clone(),
            ..Default::default()
        });
        let mut flag = Self {
            when: when.into(),
            version: version.into(),
            state: step.state.clone(),
            ally: step.ally.clone(),
            ally_turn: step.ally_turn,
            plan: [first].into_iter().chain(later).collect(),
            ..Default::default()
        };
        flag.learn(step);
        flag
    }
    /// The recorded decision at this position: a game and a step in it.
    pub fn find(&self, records: &[(String, Tape)]) -> Option<(usize, usize)> {
        records.iter().enumerate().find_map(|(game, (_, tape))| {
            let step = tape.steps.iter().position(|x| same(&x.state, &self.state));
            Some((game, step?))
        })
    }
    /// Remembers what the player did there. True if that is news.
    pub fn learn(&mut self, step: &Step) -> bool {
        let played = Move::new(&step.action, step.played).map(|m| (m.kind.to_owned(), m.card));
        let news = played.is_some() && played != self.played;
        if news {
            self.played = played;
        }
        news
    }
    /// The better move: the one the player named, or else what they did
    /// instead of following the advice.
    pub fn answer(&self) -> Option<Move> {
        let read = |m: &Option<(String, i32)>| m.as_ref().and_then(|(k, id)| Move::new(k, *id));
        read(&self.better).or_else(|| read(&self.played).filter(|m| !self.said(*m)))
    }
    /// Did MechaBob want this move?
    fn said(&self, m: Move) -> bool {
        self.plan.first().is_some_and(|a| a.is(m, &self.state))
    }
    /// Did looking ahead find the better move? Empty while either is unknown.
    pub fn ahead_right(&self) -> Option<bool> {
        let ahead = self.ahead.as_ref().filter(|a| a.unsure.is_empty())?;
        let answer = self.answer()?;
        Some(match &ahead.other {
            Some(said) => said.is(answer, &self.state),
            None => self.said(answer),
        })
    }
    /// The plan as the planner writes it, to ask for a second opinion.
    pub fn actions(&self) -> Vec<Action> {
        self.plan.iter().filter_map(Said::action).collect()
    }
    /// What this version would say. Scouting and personal adjustments from the
    /// game are gone, so it can differ without any change in the planner.
    pub fn today(&self, cat: &Catalog) -> Vec<Action> {
        let ally = self.ally_turn.map(|turn| Seen {
            turn,
            board: self.ally.clone(),
            ..Default::default()
        });
        let partner = Partner::new(&self.state, cat, ally.as_ref(), None);
        planner::advise(&self.state, cat, None, &partner, &mut vec![])
    }
    /// Everything needed to look into it, as text to paste.
    pub fn report(&self) -> String {
        let s = &self.state;
        let place = if self.rehearsal {
            " in a rehearsal"
        } else {
            ""
        };
        let mut out = format!("MechaBob v{}, flagged {}{place}\n", self.version, self.when);
        let mode = if s.mode == "duos" { "Duos" } else { "Solo" };
        let hero = s.hero.as_deref().unwrap_or("no hero yet");
        out += &format!(
            "{mode}, turn {}, {hero}, Tier {}, {} gold, {} Health\n",
            s.turn,
            s.tavern_tier,
            s.gold,
            s.hp()
        );
        if let Some(price) = s.tavern_upgrade_cost {
            out += &format!("Upgrade costs {price}\n");
        }
        let zones = [
            ("Offers", &s.choices),
            ("Shop", &s.shop),
            ("Board", &s.board),
            ("Hand", &s.hand),
            ("Partner", &self.ally),
        ];
        for (name, cards) in zones.into_iter().filter(|(_, cards)| !cards.is_empty()) {
            let cards: Vec<_> = (cards.iter())
                .map(|c| match c.minion() {
                    true => format!("{} {}", c.name, c.stats()),
                    false => c.name.clone(),
                })
                .collect();
            out += &format!("{name}: {}\n", cards.join(", "));
        }
        let plan: Vec<_> = self.plan.iter().map(|a| a.text.as_str()).collect();
        out += &format!("MechaBob: {}\n", plan.join(", then "));
        if let Some(a) = &self.ahead {
            let gain = a
                .gain
                .map_or_else(String::new, |n| format!(" (board {n}% stronger)"));
            out += &format!("Looking ahead: {}{gain}\n", a.text());
        }
        if let Some(m) = self.answer() {
            out += &format!("Better: {}\n", m.text(s));
        }
        if !self.note.trim().is_empty() {
            out += &format!("Why: {}\n", self.note.trim());
        }
        out
    }
}

/// How the two kinds of advice do on the flags with a better move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub answered: usize,
    /// Answered flags on which looking ahead has an opinion.
    pub judged: usize,
    pub ahead: usize,
}
impl Tally {
    pub fn of(flags: &[Flag]) -> Self {
        let judged = flags.iter().filter_map(Flag::ahead_right);
        Self {
            answered: flags.iter().filter(|f| f.answer().is_some()).count(),
            judged: judged.clone().count(),
            ahead: judged.filter(|right| *right).count(),
        }
    }
}

/// Something only a real game can show.
pub struct Item {
    pub id: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
}
const fn item(id: &'static str, title: &'static str, detail: &'static str) -> Item {
    Item { id, title, detail }
}
/// In the order a game brings them up.
pub const CHECKS: [Item; 9] = [
    item(
        "panel",
        "The panel is in a good place",
        "You can read it at a glance, and it covers no button and no countdown.",
    ),
    item(
        "marks",
        "Rings and arrows sit on the right cards",
        "Look at the shop, your board, your hand and a Discover.",
    ),
    item(
        "speed",
        "The next move comes quickly",
        "It is there about a second after the shop opens or you make a move.",
    ),
    item(
        "smooth",
        "Hearthstone stays smooth",
        "No stutter while MechaBob thinks, also with the second opinion on.",
    ),
    item(
        "upgrades",
        "Upgrades come at a sensible time",
        "MechaBob now recommends catching up when your Tier falls behind.",
    ),
    item(
        "call",
        "The last call helps",
        "It comes before the rope runs out and names what you would leave behind.",
    ),
    item(
        "odds",
        "Duos odds appear before the fight",
        "Both opponents have a board, and the odds match how the fight feels.",
    ),
    item(
        "second",
        "The second opinion is useful",
        "Turn it on under Overlay. It answers in time and names moves you can make.",
    ),
    item(
        "after",
        "The end of the game is covered",
        "The panel shows your place and a lesson, and Replay opens this match.",
    ),
];
/// What the player found out about one item.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Check {
    pub problem: bool,
    pub note: String,
    pub version: String,
}

/// Every flag, newest first, and the file they live in.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub flags: Vec<Flag>,
    pub checks: BTreeMap<String, Check>,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    stamp: Option<SystemTime>,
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
        match fs::read(&self.path).map(|b| serde_json::from_slice::<Self>(&b)) {
            Ok(Ok(disk)) => (self.flags, self.checks) = (disk.flags, disk.checks),
            // Damaged. Keep it out of the way of the next save.
            Ok(Err(_)) => {
                let _ = fs::copy(&self.path, self.path.with_extension("damaged.json"));
            }
            Err(_) => {
                self.flags.clear();
                self.checks.clear()
            }
        }
        self.stamp = stamp;
        true
    }
    pub fn save(&mut self) -> Result<()> {
        let tmp = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(&tmp, &self.path)?;
        self.stamp = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        Ok(())
    }
    pub fn at(&self, s: &State) -> Option<usize> {
        self.flags.iter().position(|f| same(&f.state, s))
    }
    /// Adds a flag, or takes it back when the position already has one.
    /// Returns whether it is there now.
    pub fn toggle(&mut self, flag: Flag) -> Result<bool> {
        self.refresh();
        let on = match self.at(&flag.state) {
            Some(i) => {
                self.flags.remove(i);
                false
            }
            None => {
                self.flags.insert(0, flag);
                self.flags.truncate(MOST);
                true
            }
        };
        self.save()?;
        Ok(on)
    }
    /// Flags that still need the player to name the better move.
    pub fn open_flags(&self) -> usize {
        self.flags.iter().filter(|f| f.answer().is_none()).count()
    }
    /// The first games in words, to paste into a report.
    pub fn findings(&self) -> String {
        let mut out = format!("MechaBob v{VERSION}, first games\n");
        for item in &CHECKS {
            let state = match self.checks.get(item.id) {
                None => "not checked".into(),
                Some(c) if c.problem && !c.note.trim().is_empty() => {
                    format!("problem. {}", c.note.trim())
                }
                Some(c) if c.problem => "problem".into(),
                Some(_) => "works".into(),
            };
            out += &format!("{}: {state}\n", item.title);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: i32, name: &str) -> Card {
        Card {
            entity_id: id,
            card_id: name.to_uppercase(),
            name: name.into(),
            card_type: "MINION".into(),
            attack: id,
            health: 2,
            ..Default::default()
        }
    }
    fn table() -> State {
        State {
            phase: "recruit".into(),
            mode: "duos".into(),
            turn: 6,
            gold: 7,
            tavern_tier: 3,
            health: 30,
            hero: Some("Patches".into()),
            shop: vec![card(1, "Pup"), card(2, "Cub"), card(3, "Pup")],
            board: vec![card(4, "Imp"), card(5, "Rat")],
            ..Default::default()
        }
    }
    fn buy(id: i32) -> Action {
        planner::action("BUY", table().get(id).unwrap(), 3)
    }
    fn view(plan: Vec<Action>) -> View {
        View {
            build_state: Some(Box::new(table())),
            plan,
            ..Default::default()
        }
    }
    fn flag() -> Flag {
        Flag::of(&view(vec![buy(1)]), "2027-01-03 20:14").unwrap()
    }
    fn step(action: &str, played: i32) -> Step {
        Step {
            state: table(),
            action: action.into(),
            played,
            kind: "BUY".into(),
            recommended: 1,
            suggested: "Buy Pup".into(),
            plan: vec!["Buy Pup".into(), "Play Pup".into()],
            ..Default::default()
        }
    }
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mechabob-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_advice_can_be_flagged() {
        assert!(Flag::of(&View::default(), "").is_none());
        assert!(Flag::of(&view(vec![]), "").is_none());
        let mut v = view(vec![buy(1)]);
        v.odds = Some([50, 10, 40]);
        assert_eq!(Flag::of(&v, "").unwrap().odds, v.odds);
        // Odds the panel hides are not what it said.
        v.stale_odds = true;
        assert_eq!(Flag::of(&v, "").unwrap().odds, None);
        // The Timewarped Tavern counts too.
        v.visit = v.build_state.take();
        assert_eq!(Flag::of(&v, "").unwrap().plan[0].text, "Buy Pup");
    }
    #[test]
    fn a_flag_from_a_rehearsal_says_so() {
        let mut f = flag();
        assert!(!f.report().contains("rehearsal"));
        assert!(!serde_json::to_string(&f).unwrap().contains("rehearsal"));
        f.rehearsal = true;
        assert!(
            f.report()
                .lines()
                .next()
                .unwrap()
                .ends_with("in a rehearsal")
        );
        let kept: Flag = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert!(kept.rehearsal);
    }
    #[test]
    fn a_second_press_takes_the_flag_back() {
        let dir = folder("flag-toggle");
        let mut book = Book::open(&dir);
        assert!(book.toggle(flag()).unwrap());
        assert_eq!(book.at(&table()), Some(0));
        // Another window sees it.
        let mut other = Book::open(&dir);
        assert_eq!(other.flags.len(), 1);
        // Moving a minion leaves the position the same, buying one does not.
        let mut moved = flag();
        moved.state.board.reverse();
        let mut later = flag();
        later.state.gold = 4;
        later.state.shop.remove(0);
        assert!(other.toggle(later).unwrap());
        assert!(!other.toggle(moved).unwrap());
        assert_eq!(other.flags.len(), 1);
        assert_eq!(other.flags[0].state.gold, 4);
        // The first window had not looked in between.
        assert!(book.toggle(flag()).unwrap());
        assert_eq!(book.flags.len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_damaged_file_is_kept() {
        let dir = folder("flag-damage");
        fs::write(dir.join(FILE), "{\"flags\": [").unwrap();
        let mut book = Book::open(&dir);
        assert!(book.flags.is_empty());
        book.toggle(flag()).unwrap();
        assert_eq!(Book::open(&dir).flags.len(), 1);
        let kept = fs::read_to_string(dir.join("flags.damaged.json")).unwrap();
        assert_eq!(kept, "{\"flags\": [");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn the_oldest_flags_make_room() {
        let dir = folder("flag-room");
        let mut book = Book::open(&dir);
        book.flags = vec![flag(); MOST];
        for (i, f) in book.flags.iter_mut().enumerate() {
            f.state.turn = 100 + i as i32;
        }
        book.save().unwrap();
        assert!(book.toggle(flag()).unwrap());
        assert_eq!(book.flags.len(), MOST);
        assert_eq!(book.flags[0].state.turn, 6);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn the_recording_tells_what_the_player_did() {
        let mut other = step("SELL", 4);
        other.state.gold = 2;
        let tape = |steps| Tape {
            steps,
            ..Default::default()
        };
        let records = [
            ("new".to_owned(), tape(vec![other.clone()])),
            ("old".to_owned(), tape(vec![other, step("BUY", 2)])),
        ];
        let mut f = flag();
        assert_eq!(f.find(&records), Some((1, 1)));
        assert_eq!(f.answer(), None);
        assert!(f.learn(&records[1].1.steps[1]));
        assert!(!f.learn(&records[1].1.steps[1]));
        assert_eq!(f.answer().unwrap().text(&f.state), "Buy Cub");
        // The player's own word counts more.
        f.better = Some(("ROLL".into(), 0));
        assert_eq!(f.answer().unwrap().text(&f.state), "Refresh");
        // Following the advice does not make it right.
        f.better = None;
        f.learn(&step("BUY", 1));
        assert_eq!(f.answer(), None);
        // Neither does taking the other copy of the same card. It has other stats here.
        f.learn(&step("BUY", 3));
        assert!(f.answer().is_some());
    }
    #[test]
    fn looking_ahead_is_right_when_it_names_the_better_move() {
        let other = |a: Action| {
            Ahead::of(&Second::Other {
                action: Box::new(a),
                art: String::new(),
                gain: Some(12),
            })
        };
        assert_eq!(Ahead::of(&Second::Thinking), None);
        let mut f = flag();
        f.ahead = other(buy(2));
        assert_eq!(f.ahead_right(), None);
        f.better = Some(("BUY".into(), 2));
        assert_eq!(f.ahead_right(), Some(true));
        f.better = Some(("LEVEL".into(), 0));
        assert_eq!(f.ahead_right(), Some(false));
        // Agreeing with the flagged advice is wrong too.
        let mut same = f.clone();
        same.ahead = Ahead::of(&Second::Same);
        assert_eq!(same.ahead_right(), Some(false));
        let mut unsure = f.clone();
        unsure.ahead = Ahead::of(&Second::Unsure("Imp".into()));
        assert_eq!(unsure.ahead_right(), None);
        let mut right = f.clone();
        right.better = Some(("BUY".into(), 2));
        let tally = Tally::of(&[f, same, unsure, right, flag()]);
        assert_eq!((tally.answered, tally.judged, tally.ahead), (4, 3, 1));
    }
    #[test]
    fn a_report_names_the_position_and_both_moves() {
        let mut f = Flag::from_step(&step("BUY", 2), "0.46.0", "2027-01-03 20:14");
        f.note = " Too slow here. ".into();
        f.ahead = Ahead::of(&Second::Same);
        let text = f.report();
        for line in [
            "MechaBob v0.46.0, flagged 2027-01-03 20:14",
            "Duos, turn 6, Patches, Tier 3, 7 gold, 30 Health",
            "Shop: Pup 1/2, Cub 2/2, Pup 3/2",
            "MechaBob: Buy Pup, then Play Pup",
            "Looking ahead: Stays with MechaBob",
            "Better: Buy Cub",
            "Why: Too slow here.",
        ] {
            assert!(text.lines().any(|l| l == line), "{line} missing in\n{text}");
        }
        assert_eq!(f.actions().len(), 1);
    }
    #[test]
    fn findings_list_every_check_once() {
        let mut book = Book::default();
        let mut check = Check {
            problem: true,
            note: "Too small ".into(),
            ..Default::default()
        };
        book.checks.insert("panel".into(), check.clone());
        check.problem = false;
        book.checks.insert("marks".into(), check);
        let text = book.findings();
        assert!(text.contains("The panel is in a good place: problem. Too small\n"));
        assert!(text.contains("Rings and arrows sit on the right cards: works\n"));
        assert_eq!(text.matches("not checked").count(), CHECKS.len() - 2);
        let ids: std::collections::BTreeSet<_> = CHECKS.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), CHECKS.len());
    }
}
