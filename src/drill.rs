//! Practice on decisions from the player's own games.
//!
//! A question is the table as it was. The answer is compared with what today's
//! planner would do and with what the player did then. MechaBob's move is a yardstick
//! and not the truth, so a player can keep their own answer and retire a question.
//! Questions come back after a growing number of days, but only once the answer
//! was both in line and quick: the shop does not wait either.
use crate::{
    coach::{Step, Tape},
    model::*,
    planner::Action,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

const FILE: &str = "drills.json";
/// Days until a question returns, by the number of good answers in a row.
const WAIT: [i64; 7] = [1, 1, 3, 7, 16, 35, 70];
/// An answer slower than this was worked out rather than known.
pub const QUICK: f32 = 12.;
/// Questions in one sitting.
pub const ROUND: usize = 10;

/// One move, without the finer choice of targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub kind: &'static str,
    /// Zero for moves that need no card.
    pub card: i32,
}
/// Moves a drill can ask for.
const KINDS: [&str; 8] = [
    "BUY", "PLAY", "SELL", "ROLL", "LEVEL", "FREEZE", "PICK", "POWER",
];
impl Move {
    pub fn new(kind: &str, card: i32) -> Option<Self> {
        let kind = KINDS
            .into_iter()
            .chain(["PASS", "END_TURN"])
            .find(|k| *k == kind)?;
        // Freezing keeps the whole shop, whatever card it is for.
        let whole = matches!(kind, "ROLL" | "LEVEL" | "FREEZE" | "END_TURN" | "POWER");
        Some(Self {
            kind,
            card: if whole { 0 } else { card },
        })
    }
    fn of(a: &Action) -> Option<Self> {
        Self::new(a.kind, a.target_entity_id)
    }
    /// Two copies of a card are the same choice.
    pub(crate) fn like(self, other: Self, s: &State) -> bool {
        self.kind == other.kind
            && (self.card == other.card
                || s.get(self.card)
                    .zip(s.get(other.card))
                    .is_some_and(|(a, b)| {
                        a.name == b.name && a.golden == b.golden && a.stats() == b.stats()
                    }))
    }
    pub fn text(self, s: &State) -> String {
        let name = s.get(self.card).map_or("", |c| c.name.as_str());
        let verb = match self.kind {
            "ROLL" => return "Refresh".into(),
            "LEVEL" => return format!("Upgrade to Tier {}", s.tavern_tier + 1),
            "FREEZE" => return "Freeze".into(),
            "END_TURN" => return "End turn".into(),
            "POWER" => return "Hero Power".into(),
            "BUY" => "Buy",
            "PLAY" => "Play",
            "SELL" => "Sell",
            "PASS" => "Pass",
            _ => "Pick",
        };
        format!("{verb} {name}").trim().into()
    }
}
/// Every move the player could make here with a click.
pub fn options(s: &State) -> Vec<Move> {
    let mut out = vec![];
    let mut add = |kind, card| out.extend(Move::new(kind, card));
    if !s.choices.is_empty() {
        for c in &s.choices {
            add("PICK", c.entity_id)
        }
        return out;
    }
    for c in &s.shop {
        if c.cost <= s.gold && s.hand.len() < 10 {
            add("BUY", c.entity_id)
        }
    }
    for c in &s.board {
        add("SELL", c.entity_id)
    }
    for c in &s.hand {
        // Mechs can still attach to a full board.
        if c.safe_to_play() && (!c.minion() || s.board.len() < 7 || c.is("MECHANICAL")) {
            add("PLAY", c.entity_id)
        }
    }
    if crate::planner::refresh_price(s) <= s.gold {
        add("ROLL", 0)
    }
    if s.tavern_upgrade_cost.is_some_and(|n| n <= s.gold) {
        add("LEVEL", 0)
    }
    if s.hero_power
        .as_ref()
        .is_some_and(|p| !s.hero_power_used && (0..=s.gold).contains(&p.cost))
    {
        add("POWER", 0)
    }
    if !s.shop.is_empty() {
        add("FREEZE", 0)
    }
    add("END_TURN", 0);
    out
}

/// How an answer compares with today's advice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The move MechaBob would start with, or one it makes just after.
    Match,
    /// Another move that MechaBob rates about the same.
    Close,
    /// An upgrade MechaBob would not make, at a time when good players often do.
    Normal,
    Other,
}
impl Verdict {
    pub fn good(self) -> bool {
        self != Self::Other
    }
}
pub fn judge(
    s: &State,
    answer: Move,
    plan: &[Action],
    others: &[Action],
    cat: &Catalog,
) -> Verdict {
    // Buying, selling and playing can swap places. A refresh or an upgrade
    // changes what comes after it, so the order counts from there on.
    let mut free = true;
    for (i, a) in plan.iter().enumerate() {
        let Some(m) = Move::of(a) else { break };
        let settles = matches!(m.kind, "ROLL" | "LEVEL" | "FREEZE" | "END_TURN");
        if (i == 0 || free && !settles) && m.like(answer, s) {
            return Verdict::Match;
        }
        free &= !settles;
    }
    let close = plan
        .first()
        .is_some_and(|a| a.comparison.confidence == "Close call");
    if close
        && others
            .iter()
            .filter_map(Move::of)
            .any(|m| m.like(answer, s))
    {
        return Verdict::Close;
    }
    // MechaBob stays on low Tiers longer than people do, so its word alone is not
    // enough to call an upgrade a miss.
    if answer.kind == "LEVEL" && crate::pace::upgrade_is_normal(s, cat) {
        return Verdict::Normal;
    }
    Verdict::Other
}
/// Planner points between MechaBob's move and this one, if it scored both.
pub fn behind(s: &State, answer: Move, plan: &[Action]) -> Option<f64> {
    let text = answer.text(s);
    let choices = &plan.first()?.comparison.choices;
    choices
        .iter()
        .find(|c| c.text == text || c.text.split(" → ").next() == Some(&text))
        .map(|c| -c.points)
}

/// Remembered per question. Holds no cards and no names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// Good answers in a row.
    pub level: usize,
    /// Day of the next visit, counted from 1970.
    pub due: i64,
    pub tries: u32,
    pub good: u32,
    /// The player disagrees and does not want to see it again.
    pub settled: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deck {
    pub cards: BTreeMap<String, Memory>,
    /// Days with at least one answer.
    pub days: Vec<i64>,
    #[serde(skip)]
    path: PathBuf,
}
/// Where a question lives in the recordings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub game: usize,
    pub step: usize,
    pub key: String,
}
/// The same table always gives the same key, in any version and on any day.
fn key(x: &Step) -> String {
    let s = &x.state;
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |bytes: &[u8]| {
        for b in bytes.iter().chain(&[0]) {
            hash = (hash ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
        }
    };
    add(x.action.as_bytes());
    for n in [s.turn, s.gold, s.tavern_tier, x.played] {
        add(&n.to_le_bytes())
    }
    for c in s.owned().chain(&s.shop).chain(&s.choices) {
        add(c.card_id.as_bytes());
        add(&c.entity_id.to_le_bytes())
    }
    format!("{hash:016x}")
}
/// How much there is to learn from a decision, or nothing.
fn worth(tape: &Tape, i: usize, mistakes: &[usize], apart: &[usize]) -> Option<i32> {
    let x = &tape.steps[i];
    let s = &x.state;
    let known = KINDS.contains(&x.action.as_str()) && Move::new(&x.kind, 0).is_some();
    let plain = matches!(s.phase.as_str(), "recruit" | "pick") && !s.alternate;
    // Emptying the hand is not a decision.
    let obvious = x.action == "PLAY" && x.kind == "PLAY";
    let named = |c: &Card| !c.name.is_empty();
    let whole = s.shop.iter().chain(&s.choices).chain(&s.board).all(named);
    if !known || !plain || obvious || !whole || options(s).len() < 3 {
        return None;
    }
    let lost = tape.fights.get(&s.turn).is_some_and(|f| f == "Loss");
    Some(if mistakes.contains(&i) {
        3
    } else if apart.contains(&i) {
        1 + i32::from(lost)
    } else {
        0
    })
}
/// Every decision worth asking about, newest game first.
fn bank(records: &[(String, Tape)]) -> Vec<(i32, Question)> {
    let mut seen = HashSet::new();
    let mut out = vec![];
    for (game, (_, tape)) in records.iter().enumerate() {
        let (mistakes, apart) = (tape.mistakes(), tape.disagreements());
        for step in 0..tape.steps.len() {
            let Some(w) = worth(tape, step, &mistakes, &apart) else {
                continue;
            };
            let key = key(&tape.steps[step]);
            if seen.insert(key.clone()) {
                out.push((w, Question { game, step, key }))
            }
        }
    }
    out
}
/// Today as a day number. Midnight in UTC is close enough for days of waiting.
pub fn today() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64 / 86_400)
}
impl Deck {
    pub fn open(root: &Path) -> Self {
        let path = root.join(FILE);
        let deck = fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok());
        Self {
            path,
            ..deck.unwrap_or_default()
        }
    }
    pub fn save(&self) -> Result<()> {
        let tmp = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
    /// Questions waiting for another visit, and ones never asked.
    pub fn counts(&self, records: &[(String, Tape)], today: i64) -> (usize, usize) {
        let all = bank(records);
        let due = all.iter().filter(|(_, q)| self.due(&q.key, today)).count();
        let new = all
            .iter()
            .filter(|(_, q)| !self.cards.contains_key(&q.key))
            .count();
        (due, new)
    }
    fn due(&self, key: &str, today: i64) -> bool {
        self.cards
            .get(key)
            .is_some_and(|m| !m.settled && m.due <= today)
    }
    /// The next round: what is due, then new decisions. Moments that cost a
    /// fight come first, and a few the player got right keep it honest.
    pub fn round(&self, records: &[(String, Tape)], today: i64) -> Vec<Question> {
        let all = bank(records);
        let mut due: Vec<&(i32, Question)> = all
            .iter()
            .filter(|(_, q)| self.due(&q.key, today))
            .collect();
        due.sort_by_key(|(_, q)| self.cards[&q.key].due);
        let mut fresh: Vec<&(i32, Question)> = all
            .iter()
            .filter(|(_, q)| !self.cards.contains_key(&q.key))
            .collect();
        fresh.sort_by_key(|(w, _)| -w);
        let (hard, easy): (Vec<_>, Vec<_>) = fresh.into_iter().partition(|(w, _)| *w > 0);
        let mut out: Vec<&(i32, Question)> = due.into_iter().take(ROUND).collect();
        let mut used = HashSet::new();
        used.extend(out.iter().map(|(_, q)| turn(records, q)));
        let (mut hard, mut easy) = (hard.into_iter(), easy.into_iter());
        while out.len() < ROUND {
            // Every fourth new question is one where both agreed.
            let easy_turn = out.len() % 4 == 3;
            let next = if easy_turn {
                easy.next().or_else(|| hard.next())
            } else {
                hard.next().or_else(|| easy.next())
            };
            let Some(next) = next else { break };
            // Two questions from one turn give each other away.
            if used.insert(turn(records, &next.1)) {
                out.push(next)
            }
        }
        // Mix them, the same way every time today.
        out.sort_by_key(|(_, q)| {
            let n = u64::from_str_radix(&q.key, 16).unwrap_or(0);
            n.wrapping_mul(2 * today as u64 + 1)
        });
        out.into_iter().map(|(_, q)| q.clone()).collect()
    }
    /// Takes in one answer.
    pub fn answer(&mut self, key: &str, good: bool, seconds: f32, today: i64) {
        let m = self.cards.entry(key.into()).or_default();
        m.tries += 1;
        if good {
            m.good += 1;
            // Slow answers stay where they are.
            if seconds <= QUICK {
                m.level += 1
            }
        } else {
            m.level = 0
        }
        m.due = today + WAIT[m.level.min(WAIT.len() - 1)];
        if self.days.last() != Some(&today) {
            self.days.push(today)
        }
    }
    /// The player stands by their own move.
    pub fn settle(&mut self, key: &str) {
        self.cards.entry(key.into()).or_default().settled = true
    }
    /// Days in a row with practice, up to today or yesterday.
    pub fn streak(&self, today: i64) -> usize {
        let mut want = match self.days.last() {
            Some(d) if *d == today || *d == today - 1 => *d,
            _ => return 0,
        };
        let mut n = 0;
        for d in self.days.iter().rev() {
            if *d != want {
                break;
            }
            n += 1;
            want -= 1
        }
        n
    }
    /// Questions answered well often enough to stay away for weeks.
    pub fn known(&self) -> usize {
        self.cards
            .values()
            .filter(|m| m.level >= 4 && !m.settled)
            .count()
    }
}
fn turn(records: &[(String, Tape)], q: &Question) -> (usize, i32) {
    (q.game, records[q.game].1.steps[q.step].state.turn)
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
            cost: 3,
            ..Default::default()
        }
    }
    fn state(turn: i32) -> State {
        State {
            phase: "recruit".into(),
            turn,
            gold: 6,
            tavern_tier: 2,
            tavern_upgrade_cost: Some(5),
            board: vec![card(1, "Cub")],
            shop: vec![
                card(10 + turn, "Murloc"),
                card(30 + turn, "Drake"),
                card(50 + turn, "Drake"),
            ],
            ..Default::default()
        }
    }
    fn act(kind: &'static str, id: i32) -> Action {
        Action {
            kind,
            target_entity_id: id,
            ..Default::default()
        }
    }
    fn records(turns: i32) -> Vec<(String, Tape)> {
        let steps = (1..=turns)
            .map(|t| Step {
                action: "ROLL".into(),
                kind: if t % 4 == 0 { "ROLL" } else { "BUY" }.into(),
                recommended: if t % 4 == 0 { 0 } else { 10 + t },
                state: state(t),
                ..Default::default()
            })
            .collect();
        let fights = (1..=turns)
            .map(|t| (t, if t % 2 == 0 { "Win" } else { "Loss" }.to_owned()))
            .collect();
        vec![(
            "A game".into(),
            Tape {
                steps,
                fights,
                ..Default::default()
            },
        )]
    }

    #[test]
    fn options_are_what_gold_and_space_allow() {
        let mut s = state(3);
        let all = options(&s);
        assert_eq!(all.iter().filter(|m| m.kind == "BUY").count(), 3);
        assert!(all.iter().any(|m| m.kind == "LEVEL"));
        s.gold = 0;
        let kinds: Vec<_> = options(&s).iter().map(|m| m.kind).collect();
        assert_eq!(kinds, ["SELL", "FREEZE", "END_TURN"]);
        s.choices = vec![card(90, "A"), card(91, "B")];
        assert!(options(&s).iter().all(|m| m.kind == "PICK"));
    }
    #[test]
    fn order_counts_only_after_a_refresh() {
        let (s, cat) = (state(3), Catalog::default());
        let m = |k, id| Move::new(k, id).unwrap();
        let plan = [
            act("SELL", 1),
            act("BUY", 33),
            act("ROLL", 0),
            act("BUY", 13),
        ];
        assert_eq!(judge(&s, m("SELL", 1), &plan, &[], &cat), Verdict::Match);
        assert_eq!(judge(&s, m("BUY", 33), &plan, &[], &cat), Verdict::Match);
        // The other copy of the same card.
        assert_eq!(judge(&s, m("BUY", 53), &plan, &[], &cat), Verdict::Match);
        assert_eq!(judge(&s, m("ROLL", 0), &plan, &[], &cat), Verdict::Other);
        assert_eq!(judge(&s, m("BUY", 13), &plan, &[], &cat), Verdict::Other);
    }
    #[test]
    fn close_calls_accept_the_runner_up() {
        let (s, cat) = (state(3), Catalog::default());
        let mut plan = [act("BUY", 13)];
        let others = [act("LEVEL", 0)];
        let level = Move::new("LEVEL", 0).unwrap();
        assert_eq!(judge(&s, level, &plan, &others, &cat), Verdict::Other);
        plan[0].comparison.confidence = "Close call".into();
        plan[0].comparison.choices = vec![
            crate::decision::OptionScore {
                text: "Buy Murloc".into(),
                ..Default::default()
            },
            crate::decision::OptionScore {
                text: "Upgrade to Tier 3".into(),
                points: -0.5,
                ..Default::default()
            },
        ];
        assert_eq!(judge(&s, level, &plan, &others, &cat), Verdict::Close);
        assert_eq!(behind(&s, level, &plan), Some(0.5));
        assert_eq!(behind(&s, Move::new("ROLL", 0).unwrap(), &plan), None);
    }
    #[test]
    fn an_upgrade_at_a_normal_time_is_no_miss() {
        let (mut s, mut cat) = (state(4), Catalog::default());
        s.health = 30;
        let plan = [act("BUY", 13)];
        let m = |k| Move::new(k, 0).unwrap();
        assert_eq!(judge(&s, m("LEVEL"), &plan, &[], &cat), Verdict::Other);
        cat.tiers.insert(4, f64::from(s.tavern_tier) + 0.48);
        assert_eq!(judge(&s, m("LEVEL"), &plan, &[], &cat), Verdict::Normal);
        assert!(Verdict::Normal.good());
        assert_eq!(judge(&s, m("ROLL"), &plan, &[], &cat), Verdict::Other);
        s.tavern_tier += 1;
        assert_eq!(judge(&s, m("LEVEL"), &plan, &[], &cat), Verdict::Other);
    }
    #[test]
    fn rounds_start_with_costly_moments_and_never_repeat_a_turn() {
        let games = records(24);
        let deck = Deck::default();
        let round = deck.round(&games, 100);
        assert_eq!(round.len(), ROUND);
        let turns: HashSet<i32> = round.iter().map(|q| turn(&games, q).1).collect();
        assert_eq!(turns.len(), ROUND);
        assert_eq!(round, deck.round(&games, 100));
        let agreed = |q: &&Question| games[0].1.steps[q.step].kind == "ROLL";
        assert_eq!(round.iter().filter(agreed).count(), 2);
    }
    #[test]
    fn quick_good_answers_wait_longer_each_time() {
        let games = records(3);
        let mut deck = Deck::default();
        let q = deck.round(&games, 100)[0].clone();
        deck.answer(&q.key, true, 4., 100);
        assert_eq!(deck.cards[&q.key].due, 101);
        assert!(!deck.round(&games, 100).contains(&q));
        assert!(deck.round(&games, 101).contains(&q));
        deck.answer(&q.key, true, 4., 101);
        assert_eq!(deck.cards[&q.key].due, 104);
        // Right but slow: the same wait again.
        deck.answer(&q.key, true, 40., 104);
        assert_eq!(deck.cards[&q.key].due, 107);
        deck.answer(&q.key, false, 4., 107);
        assert_eq!(deck.cards[&q.key].due, 108);
        deck.settle(&q.key);
        assert!(!deck.round(&games, 200).contains(&q));
    }
    #[test]
    fn streaks_survive_until_the_end_of_tomorrow() {
        let mut deck = Deck::default();
        for day in [90, 97, 98, 99] {
            deck.answer("x", true, 1., day)
        }
        assert_eq!(deck.streak(99), 3);
        assert_eq!(deck.streak(100), 3);
        assert_eq!(deck.streak(101), 0);
    }
    #[test]
    fn keys_do_not_change_between_versions() {
        let games = records(1);
        assert_eq!(key(&games[0].1.steps[0]), "f7b191da93b023b7");
    }
}
