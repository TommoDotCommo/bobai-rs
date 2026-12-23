//! Local replay data. Never persist raw log strings or player identifiers.
use crate::{
    log::Parser,
    model::*,
    planner::{self, Partner},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Extra observations only. Never feed the opening marker into the
/// post-opening simulator or infer a missing partner from a different stage.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CombatStages {
    pub recruit: Option<RecruitEnd>,
    pub opening: Option<crate::log::Wave>,
    pub finish: Option<crate::log::Wave>,
    pub damage_taken: Option<i32>,
    // Named checkpoints and numbered waves share the same attachment format.
    pub effects: BTreeMap<String, Vec<Attachment>>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct RecruitEnd {
    pub board: Vec<Card>,
    pub hand: Vec<Card>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Attachment {
    pub host: i32,
    pub card: String,
    pub values: [Option<i32>; 2],
}

impl CombatStages {
    /// A full board and a new one-health Reborn body in the target's slot
    /// distinguish a waiting Rapid Reanimation from an already returned copy.
    pub(crate) fn pending_copy(&self, b: &mut crate::log::Seen, left: bool) {
        let Some(open) = &self.opening else { return };
        let old = if left { &open.left } else { &open.right };
        if old.hero != b.hero
            || b.turn != old.turn
            || b.board.len() != 7
            || old.board.len() != 7
            || b.reanimation.is_some()
        {
            return;
        }
        let Some(effects) = self.effects.get("opening") else {
            return;
        };
        let Some(mark) = effects.iter().find(|e| {
            e.card == "BG25_HERO_103pe" && old.board.iter().any(|c| c.entity_id == e.host)
        }) else {
            return;
        };
        let Some(c) = old
            .board
            .iter()
            .find(|c| c.entity_id == mark.host && c.reborn && c.health > 1)
        else {
            return;
        };
        if !b.board.iter().any(|u| {
            u.entity_id != c.entity_id
                && u.zone_position == c.zone_position
                && u.card_id == c.card_id
                && !u.reborn
                && u.health == 1
        }) {
            return;
        }
        let mut target = c.clone();
        target.after_opening = true;
        b.reanimation = Some(Box::new(target));
    }

    /// Match by entity within one fighter only. Replacements can occupy the
    /// same slot and identical minions can have different effects.
    pub fn opening_changes(&self, first: &crate::log::Wave) -> Vec<String> {
        let Some(start) = &self.opening else {
            return vec![];
        };
        if start.left.turn != first.left.turn || start.right.turn != first.right.turn {
            return vec![];
        }
        let mut changes = Vec::new();
        for (friendly, old, new) in [
            (true, &start.left, &first.left),
            (false, &start.right, &first.right),
        ] {
            let role = if friendly {
                if first.ours { "You" } else { "Partner" }
            } else {
                "Enemy"
            };
            if old.hero != new.hero || (friendly && start.ours != first.ours) {
                changes.push(format!("{role} · {} → {}", old.hero, new.hero));
                continue;
            }
            for a in &old.board {
                let Some(b) = new.board.iter().find(|b| a.entity_id == b.entity_id) else {
                    changes.push(format!("{role} · {} left the board", a.name));
                    continue;
                };
                if a.card_id != b.card_id {
                    changes.push(format!("{role} · {} → {}", a.name, b.name));
                } else if a.stats() != b.stats() {
                    changes.push(format!(
                        "{role} {} · {}   {} → {}",
                        b.zone_position,
                        b.name,
                        a.stats(),
                        b.stats()
                    ));
                }
            }
            for b in new
                .board
                .iter()
                .filter(|b| !old.board.iter().any(|a| a.entity_id == b.entity_id))
            {
                changes.push(format!(
                    "{role} {} · {} joined   {}",
                    b.zone_position,
                    b.name,
                    b.stats()
                ));
            }
        }
        changes
    }
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Tape {
    pub engine: String,
    pub waves: Vec<crate::log::Wave>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stages: BTreeMap<i32, CombatStages>,
    #[serde(default)]
    pub attacks: Vec<crate::log::Attack>,
    pub teams: BTreeMap<i32, [crate::log::Seen; 4]>,
    pub steps: Vec<Step>,
    pub fights: BTreeMap<i32, String>,
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Step {
    pub time: String,
    pub position: i32,
    pub plan: Vec<String>,
    pub ally_turn: Option<i32>,
    pub state: State,
    pub action: String,
    pub played: i32,
    pub target: i32,
    pub comparison: crate::decision::Comparison,
    pub suggested: String,
    pub detail: String,
    pub recommended: i32,
    pub kind: String,
    pub aim: i32,
    pub ally: Vec<Card>,
}
impl Step {
    pub fn new(
        s: State,
        p: &Parser,
        cat: &Catalog,
        action: &str,
        played: i32,
        target: i32,
    ) -> Self {
        // The same boards as in the live view.
        let ally = p.partner(&s, cat);
        let [seen, other] = [s.next, s.next_partner].map(|id| p.rival(&s, id, cat));
        let mut partner = Partner::new(&s, cat, ally.as_ref(), None);
        if s.next_partner != s.next {
            partner.rival = other.as_ref()
        }
        let seen = seen
            .as_ref()
            .filter(|x| (1..=crate::drift::OLDEST).contains(&(s.turn - x.turn)));
        let moves = planner::advise(&s, cat, seen, &partner, &mut vec![]);
        let plan = moves.iter().map(|a| a.text.clone()).collect();
        let suggestion = moves.into_iter().next().unwrap_or_default();
        Self {
            plan,
            time: String::new(),
            position: 0,
            ally_turn: partner.seen.map(|a| a.turn),
            state: s,
            action: action.into(),
            played,
            target,
            comparison: suggestion.comparison,
            suggested: suggestion.text,
            detail: suggestion.detail,
            recommended: suggestion.target_entity_id,
            kind: suggestion.kind.into(),
            aim: suggestion.effect_target_entity_id,
            ally: partner.seen.map(|x| x.board.clone()).unwrap_or_default(),
        }
    }
    pub fn reconsider(&self, cat: &Catalog) -> Vec<crate::planner::Action> {
        let ally = self.ally_turn.map(|turn| crate::log::Seen {
            turn,
            board: self.ally.clone(),
            ..Default::default()
        });
        let partner = Partner::new(&self.state, cat, ally.as_ref(), None);
        planner::advise(&self.state, cat, None, &partner, &mut vec![])
    }
    pub fn matched_refresh(&self) -> bool {
        self.action == "ROLL" && self.agrees() == Some(true)
    }
    pub fn actual(&self) -> String {
        if self.action == "ROLL" {
            return "Refresh".into();
        }
        let name = |id| self.state.get(id).map_or("", |c| &c.name);
        let mut text = format!("{} {}", self.action, name(self.played));
        if !name(self.target).is_empty() && self.target > 0 {
            text += &format!(" → {}", name(self.target))
        }
        text
    }
    /// The played action in the planner's wording.
    pub fn spoken(&self) -> String {
        let name = |id| self.state.get(id).map_or("", |c| c.name.as_str());
        let verb = match self.action.as_str() {
            "ROLL" => return "Refresh".into(),
            "LEVEL" => return format!("Upgrade to Tier {}", self.state.tavern_tier + 1),
            "FREEZE" => return "Freeze the shop".into(),
            "POWER" if name(self.played).is_empty() => return "Use Hero Power".into(),
            "BUY" => "Buy",
            "PLAY" => "Play",
            "SELL" => "Sell",
            "PICK" => "Pick",
            "PASS" => "Pass",
            "POWER" | "BOARD" => "Use",
            _ => return "Action not recognized".into(),
        };
        let mut text = format!("{verb} {}", name(self.played)).trim().to_owned();
        if self.target > 0 && !name(self.target).is_empty() {
            text += &format!(" on {}", name(self.target));
        }
        text
    }
    pub fn agrees(&self) -> Option<bool> {
        if matches!(self.action.as_str(), "UNKNOWN" | "BOARD") || self.kind.is_empty() {
            return None;
        }
        Some(
            self.action == self.kind
                && (self.recommended == 0
                    || self.kind == "FREEZE"
                    || self.recommended == self.played)
                && (self.aim == 0 || self.aim == self.target),
        )
    }
}
impl Tape {
    /// Rehydrate older recordings without changing their stored data. A later
    /// wave may have consumed an attachment, even on the same surviving entity.
    pub(crate) fn restore_effects(&mut self) {
        let mut indices = BTreeMap::new();
        let mut observed = std::collections::HashSet::new();
        for wave in &mut self.waves {
            let turn = wave.left.turn;
            let index = indices.entry(turn).or_insert(0);
            *index += 1;
            let effects = self
                .stages
                .get(&turn)
                .and_then(|s| s.effects.get(&format!("wave{index}")));
            for (side, board) in [(0, &mut wave.left), (1, &mut wave.right)] {
                if *index == 1
                    && let Some(stage) = self.stages.get(&turn)
                {
                    stage.pending_copy(board, side == 0);
                    if let Some(team) = self.teams.get_mut(&turn) {
                        for b in team.iter_mut().filter(|b| b.hero == board.hero) {
                            stage.pending_copy(b, side == 0);
                        }
                    }
                }
                let first = observed.insert((turn, side, board.hero.clone()));
                let Some(effects) = effects else { continue };
                for card in &mut board.board {
                    if card.entity_id <= 0 {
                        continue;
                    }
                    let mut attached = [0u8; 2];
                    for effect in effects.iter().filter(|e| e.host == card.entity_id) {
                        match effect.card.as_str() {
                            "BG34_Giant_362e2" => card.combat.observe_beasts(effect.values),
                            "TB_BaconShop_HP_069e" if first => card.combat.wingmen = true,
                            "BG20_HERO_282e2" => card.combat.sacrifice = true,
                            "BG22_HERO_001p_t1e" => card.combat.earth = card.combat.earth.max(1),
                            "BG31_HERO_801ptje" => card.combat.rebuilt = true,
                            "BG32_172e" | "BG32_172_Ge" => {
                                let n = &mut attached[usize::from(effect.card == "BG32_172_Ge")];
                                *n = n.saturating_add(1);
                            }
                            _ => {}
                        }
                    }
                    if attached != [0, 0] && card.combat.assemblers == [0, 0] {
                        card.combat.assemblers = attached;
                    }
                    if first && let Some(team) = self.teams.get_mut(&turn) {
                        for c in team
                            .iter_mut()
                            .filter(|b| b.hero == board.hero)
                            .flat_map(|b| &mut b.board)
                            .filter(|c| c.entity_id == card.entity_id && c.card_id == card.card_id)
                        {
                            c.combat.sacrifice |= card.combat.sacrifice;
                            c.combat.earth = c.combat.earth.max(card.combat.earth);
                            c.combat.rebuilt |= card.combat.rebuilt;
                            c.combat.wingmen |= card.combat.wingmen;
                            c.combat.beast_aura = c.combat.beast_aura.or(card.combat.beast_aura);
                            if c.combat.assemblers == [0, 0] {
                                c.combat.assemblers = card.combat.assemblers;
                            }
                        }
                    }
                }
            }
        }
    }
}
impl Tape {
    pub fn report(&self) -> Vec<String> {
        let checks = self
            .steps
            .iter()
            .filter_map(Step::agrees)
            .collect::<Vec<_>>();
        let passes = self.steps.iter().filter(|s| s.action == "PASS").count();
        let mut notes = vec![format!(
            "{} decisions · {} passes · {} of {} matched reconstructed advice",
            self.steps.len(),
            passes,
            checks.iter().filter(|b| **b).count(),
            checks.len()
        )];
        notes.push(self.scorecard(&[]).heading());
        for h in self.highlights() {
            notes.push(format!(
                "{} · Decision {} · {}",
                h.title,
                h.index + 1,
                h.detail
            ));
        }
        let turns = self.economy();
        if let Some(t) = turns.iter().max_by_key(|t| t.gold).filter(|t| t.gold >= 3) {
            notes.push(format!("T{} · {} refreshes ({} free), estimated {}g. Compare the first shop with the final board.",t.turn,t.rolls,t.free,t.gold));
        }
        for t in &turns {
            for (i, name) in &t.triples {
                notes.push(format!("T{} · Decision {} · Refreshed with two copies of {name} owned and an affordable third in the shop.",t.turn,i+1));
            }
        }
        for kind in ["PASS", "LEVEL", "FREEZE", "BUY"] {
            if let Some(step) = self.steps.iter().find(|s| {
                s.kind == kind
                    && s.agrees() == Some(false)
                    && !self.steps.iter().any(|x| {
                        x.state.turn == s.state.turn && x.kind == kind && x.agrees() == Some(true)
                    })
            }) {
                notes.push(format!(
                    "T{} · You chose {}. Alternative at {}g · {}. {}",
                    step.state.turn,
                    step.actual(),
                    step.state.gold,
                    step.suggested,
                    step.detail
                ));
            }
        }
        notes
    }
}

// Predict whether a turn produces a recorded win. Fit on earlier games only for validation.
const N: usize = 7;
fn features(s: &State) -> [f64; N] {
    let stats = s
        .board
        .iter()
        .map(|c| (c.attack.max(0) as f64 + c.health.max(0) as f64).ln_1p())
        .sum::<f64>();
    [
        1.,
        s.turn as f64 / 10.,
        s.tavern_tier as f64 / 6.,
        s.hp() as f64 / 40.,
        s.board.len() as f64 / 7.,
        stats / 25.,
        s.board
            .iter()
            .filter(|c| c.divine_shield || c.reborn || c.venomous)
            .count() as f64
            / 4.,
    ]
}
type Row = ([f64; N], f64);
fn prob(w: &[f64; N], x: &[f64; N]) -> f64 {
    1. / (1. + (-w.iter().zip(x).map(|(a, b)| a * b).sum::<f64>()).exp())
}
fn train(rows: &[Row]) -> [f64; N] {
    let mut w = [0.; N];
    for _ in 0..180 {
        let mut g = [0.; N];
        for (x, y) in rows {
            let residual = y - prob(&w, x);
            for i in 0..N {
                g[i] += x[i] * residual
            }
        }
        for i in 0..N {
            w[i] += 0.7 * (g[i] / rows.len().max(1) as f64 - 0.01 * w[i]);
        }
    }
    w
}
#[derive(Default, Clone)]
pub struct Model {
    pub n: usize,
    pub tested: usize,
    pub error: f64,
    pub baseline: f64,
    w: [f64; N],
}
impl Model {
    pub fn fit(newest_first: &[(String, Tape)], mode: &str) -> Self {
        let mut rows: Vec<Row> = vec![];
        let mut m = Self::default();
        for (_, tape) in newest_first.iter().rev() {
            let batch = tape
                .fights
                .iter()
                .filter_map(|(&turn, outcome)| {
                    let s = &tape
                        .steps
                        .iter()
                        .rev()
                        .find(|x| {
                            x.state.mode == mode
                                && x.state.turn == turn
                                && x.state.phase == "recruit"
                        })?
                        .state;
                    let y = match outcome.as_str() {
                        "Win" => 1.,
                        "Loss" | "Tie" => 0.,
                        _ => return None,
                    };
                    Some((features(s), y))
                })
                .collect::<Vec<_>>();
            if rows.len() >= 20 && !batch.is_empty() {
                let w = train(&rows);
                let base = rows.iter().map(|r| r.1).sum::<f64>() / rows.len() as f64;
                for (x, y) in &batch {
                    m.tested += 1;
                    m.error += (prob(&w, x) - y).powi(2);
                    m.baseline += (base - y).powi(2);
                }
            }
            rows.extend(batch);
        }
        m.n = rows.len();
        m.error /= m.tested.max(1) as f64;
        m.baseline /= m.tested.max(1) as f64;
        m.w = train(&rows);
        m
    }
    pub fn estimate(&self, s: &State) -> Option<f64> {
        (self.tested >= 60 && self.error < self.baseline && s.phase == "recruit")
            .then(|| prob(&self.w, &features(s)))
    }
}

/// Compare with the last logged recruit decision on the same turn of earlier matches.
pub fn pace(s: &State, earlier: &[(String, Tape)]) -> Option<String> {
    if s.phase != "recruit" || s.turn < 1 || s.alternate || !s.choices.is_empty() {
        return None;
    }
    let stats = |state: &State| {
        state
            .board
            .iter()
            .map(|c| i64::from(c.attack) + i64::from(c.health))
            .sum::<i64>()
    };
    let mut totals = vec![];
    let mut tiers = vec![];
    for (_, tape) in earlier {
        if let Some(step) = tape.steps.iter().rev().find(|x| {
            x.state.turn == s.turn
                && x.state.mode == s.mode
                && x.state.phase == "recruit"
                && !x.state.alternate
                && x.state.choices.is_empty()
                && x.state.tavern_tier > 0
        }) {
            totals.push(stats(&step.state));
            tiers.push(i64::from(step.state.tavern_tier));
        }
    }
    let n = totals.len();
    if n < 3 {
        return None;
    }
    let median = |mut v: Vec<i64>| {
        v.sort_unstable();
        (v[(n - 1) / 2] + v[n / 2]) as f64 / 2.
    };
    let typical = median(totals);
    let tier = median(tiers);
    let current = stats(s);
    let tip = if s.gold <= 3
        && typical > 0.
        && (current as f64) < typical * 0.75
        && s.tavern_tier as f64 >= tier
    {
        " · Check your board before leveling again"
    } else {
        ""
    };
    Some(format!(
        "T{} · Attack + health {current} vs {typical:.1} median · Tier {} vs {tier:.1} · {n} prior {} games{tip}",
        s.turn, s.tavern_tier, s.mode
    ))
}

#[derive(Serialize)]
pub struct Review {
    pub index: usize,
    pub title: String,
    pub detail: String,
}

impl Tape {
    /// The three clearest alternatives. No causal score.
    pub fn highlights(&self) -> Vec<Review> {
        let mut all = self.missed_buys();
        all.truncate(3);
        all
    }
    /// Every flagged decision in the order it was played.
    pub fn mistakes(&self) -> Vec<usize> {
        let mut all = self
            .missed_buys()
            .iter()
            .map(|r| r.index)
            .collect::<Vec<_>>();
        all.sort_unstable();
        all
    }
    /// Concrete alternatives, most notable first and at most one per lost turn.
    fn missed_buys(&self) -> Vec<Review> {
        let mut candidates = Vec::new();
        for (index, step) in self.steps.iter().enumerate() {
            let s = &step.state;
            if step.kind != "BUY"
                || !matches!(step.action.as_str(), "ROLL" | "LEVEL")
                || step.recommended <= 0
                || !self.fights.get(&s.turn).is_some_and(|v| v == "Loss")
                || s.hand.len() >= 10
            {
                continue;
            }
            let Some(c) = s.shop.iter().find(|c| {
                c.entity_id == step.recommended
                    && !c.name.is_empty()
                    && (0..100).contains(&c.cost)
                    && c.cost <= s.gold
            }) else {
                continue;
            };
            if self.steps[index + 1..]
                .iter()
                .take_while(|x| x.state.turn == s.turn)
                .any(|x| {
                    x.action == "BUY"
                        && (x.played == c.entity_id
                            || x.state.get(x.played).is_some_and(|b| b.name == c.name))
                })
            {
                continue;
            }
            let level = step.action == "LEVEL";
            let copies = s.copies(c);
            let crossed = !level && crate::economy::Budget::new(s).crosses_reserve;
            let priority = if copies >= 2 {
                5
            } else if level {
                4
            } else if crossed {
                3
            } else if copies == 1 {
                2
            } else {
                1
            };
            let focus = if copies >= 2 {
                "A third copy was available."
            } else if level {
                "Compare leveling with buying for this fight."
            } else if crossed {
                "This roll dipped below the standard buy price."
            } else if copies == 1 {
                "You already held one copy."
            } else {
                "Compare the visible buy with another search."
            };
            let action = if level { "Leveled" } else { "Refreshed" };
            let title = format!("T{} · {action} with {} available · Loss", s.turn, c.name);
            let detail = format!(
                "{}g available · Shop {} · {}g. {focus}",
                s.gold, c.zone_position, c.cost
            );
            candidates.push((
                priority,
                s.turn,
                Review {
                    index,
                    title,
                    detail,
                },
            ));
        }
        candidates.sort_by_key(|(rank, t, _)| std::cmp::Reverse((*rank, *t)));
        let mut used = std::collections::BTreeSet::new();
        candidates
            .into_iter()
            .filter(|(_, t, _)| used.insert(*t))
            .map(|(_, _, r)| r)
            .collect()
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct PositionReview {
    pub turn: i32,
    pub step: usize,
    pub side: usize,
    pub from: usize,
    pub to: usize,
    pub odds: [[i32; 3]; 2],
    pub label: String,
}
impl Tape {
    /// Only compare the local player's opening board, holding all leads fixed.
    pub fn position_reviews(&self, cat: &Catalog) -> Vec<PositionReview> {
        let mut rows = vec![];
        for (&turn, board) in &self.teams {
            if !self.fights.get(&turn).is_some_and(|r| r == "Loss")
                || board.iter().any(|b| b.turn != turn || b.board.is_empty())
            {
                continue;
            }
            let Some(ours) = self.waves.iter().find(|w| w.ours && w.left.turn == turn) else {
                continue;
            };
            let mut matching = (0..2).filter(|&i| {
                board[i].hero == ours.left.hero
                    && board[i]
                        .board
                        .iter()
                        .map(|c| (c.entity_id, &c.name))
                        .eq(ours.left.board.iter().map(|c| (c.entity_id, &c.name)))
            });
            let Some(side) = matching.next() else {
                continue;
            };
            if matching.next().is_some() {
                continue;
            }
            let Some(step) = self
                .steps
                .iter()
                .rposition(|s| s.state.turn == turn && s.state.phase == "recruit")
            else {
                continue;
            };
            let Some((from, to, _)) = crate::combat::recorded_placement(board, side, cat) else {
                continue;
            };
            let Some(odds) = crate::combat::compare_slots(board, side, from, to, cat) else {
                continue;
            };
            let [before, after] = odds;
            if after[2] > before[2] || after[0] - before[0] < 8 {
                continue;
            }
            let label = format!(
                "T{turn} · {} B{} to B{} · estimated team win {}% to {}%",
                board[side].board[from].name,
                from + 1,
                to + 1,
                before[0],
                after[0]
            );
            rows.push(PositionReview {
                turn,
                step,
                side,
                from,
                to,
                odds,
                label,
            });
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.odds[1][0] - r.odds[0][0]));
        rows
    }
}
