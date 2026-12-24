//! A Duos game with one seat for a person and seven for computer players.
//!
//! The person sees what a real player sees. Every earlier moment of the game can
//! be visited again, with the same luck, to try another line.
use super::{
    bots::{Brain, Greedy, Plan, Planner},
    engine::*,
    lobby::*,
    power,
    rules::{Kind, Rules},
    script::*,
    state::*,
};
use crate::{
    combat,
    model::{Card, Catalog, State},
};
use rand::{SeedableRng, rngs::StdRng, seq::SliceRandom};
use std::collections::HashMap;

/// Heroes to choose from.
const OFFERS: usize = 4;
/// Repeats of a fight for its odds.
const TRIALS: u64 = 300;
const ME: usize = 0;

/// How the computer players think.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Skill {
    /// Takes the best-looking move, one at a time.
    #[default]
    Quick,
    /// Plays this turn and the next in its head first. Slower to respond.
    Thoughtful,
}
/// What the person asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// With the chosen half of a Choose One card.
    Act(Act, Option<usize>),
    End,
    /// Takes back the last action of this turn.
    Undo,
    /// Returns to the start of a turn.
    Rewind(i32),
}
/// One way to use a card, and what it can be aimed at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Use {
    /// Only for Choose One cards.
    pub name: String,
    /// Empty when it needs no target.
    pub aims: Vec<i32>,
}
#[derive(Clone, Debug, Default)]
pub struct Rival {
    pub names: [String; 2],
    pub faces: [String; 2],
    pub tiers: [i32; 2],
    pub hp: i32,
    pub armor: i32,
    /// First is best. Zero while the team is still playing.
    pub place: usize,
    pub mine: bool,
    /// The team to fight next.
    pub next: bool,
}
/// How the last fight went.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub turn: i32,
    /// Nothing after a tie.
    pub won: Option<bool>,
    pub damage: i32,
    /// Win, tie and loss in percent for the same boards.
    pub odds: [i32; 3],
    /// The person's board and the partner's.
    pub mine: [Vec<Card>; 2],
    /// Did the person fight before the partner?
    pub first: bool,
    /// In fighting order.
    pub theirs: [Vec<Card>; 2],
    pub enemy: usize,
    pub ghost: bool,
}
/// One Hero Power, and what can be done with it now.
#[derive(Clone, Debug, Default)]
pub struct Ability {
    pub card: Card,
    /// What it can be aimed at. A single zero needs no target and nothing at
    /// all means that it cannot be used now.
    pub aims: Vec<i32>,
    /// Its price, or why it cannot be used.
    pub state: String,
}
/// Everything the person can see.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// Cards carry positive numbers that stay the same all game.
    pub state: State,
    pub partner: Vec<Card>,
    pub partner_hand: usize,
    pub rivals: Vec<Rival>,
    /// Ways to use a card from hand or on the board, by card.
    pub uses: HashMap<i32, Vec<Use>>,
    /// The hero's own power, then the one from the Timewarped Tavern.
    pub powers: Vec<Ability>,
    /// Gold to spend. During a visit `state.gold` is Chronum.
    pub wallet: i32,
    /// Parts of cards in sight that the engine does not play.
    pub gaps: HashMap<i32, String>,
    pub passes_free: bool,
    pub undo: usize,
    pub frozen: bool,
    pub last: Option<Report>,
    /// The fights so far.
    pub record: Vec<Report>,
    /// Final place of the team, once the game is over.
    pub place: Option<usize>,
    /// Why the last request did nothing.
    pub refused: Option<&'static str>,
}

#[derive(Clone)]
struct Moment<'a> {
    lobby: Lobby<'a>,
    round: Round,
    record: Vec<Report>,
}
/// The person's side of the table, and everyone else's.
pub struct Practice<'a> {
    rules: &'a Rules,
    cat: &'a Catalog,
    now: Moment<'a>,
    brains: Vec<Box<dyn Brain + 'a>>,
    /// The start of every turn so far.
    starts: Vec<Moment<'a>>,
    undo: Vec<Lobby<'a>>,
    over: bool,
    refused: Option<&'static str>,
}
/// Heroes this lobby offers, as positions in `Rules::heroes`.
pub fn offers(rules: &Rules, cat: &Catalog, seed: u64) -> Vec<usize> {
    let lobby = Lobby::new(rules, cat, seed);
    let taken = &lobby.out.heroes;
    let Some(&own) = taken.first() else {
        return vec![];
    };
    let tribes = lobby.players[ME].tribes;
    let mut rest: Vec<usize> = (0..rules.heroes.len())
        .filter(|n| rules.heroes[*n].tribes & !tribes == 0 && !taken.contains(n))
        .collect();
    rest.shuffle(&mut StdRng::seed_from_u64(seed ^ 0x6f66));
    rest.truncate(OFFERS - 1);
    rest.push(own);
    rest.sort();
    rest
}
/// The advisor's move as something this table can do.
pub fn follow(a: &crate::planner::Action, s: &Scene) -> Option<Act> {
    let id = a.target_entity_id;
    let aims = |id: i32| {
        let aims = s.uses.get(&id).and_then(|u| u.first()).map(|u| &u.aims);
        let any = aims.and_then(|a| a.first()).copied().unwrap_or(0);
        match a.effect_target_entity_id {
            0 => any,
            t => t,
        }
    };
    Some(match a.kind {
        "BUY" => Act::Buy(id),
        "PLAY" => Act::Play(id, aims(id), s.state.board.len() + 1),
        "SELL" => Act::Sell(id),
        "PASS" => Act::Pass(id),
        "PICK" => Act::Pick(id),
        "ROLL" => Act::Roll,
        "LEVEL" => Act::Level,
        "FREEZE" if !s.frozen => Act::Freeze,
        "ACTIVATE" => Act::Activate(id, aims(id)),
        "POWER" => {
            let t = a.effect_target_entity_id;
            let aims = &s.powers.first()?.aims;
            Act::Power(if aims.contains(&t) { t } else { *aims.first()? })
        }
        _ => return None,
    })
}
/// Dice that always land the same way, to compare two outcomes.
struct Still;
impl Chance for Still {
    fn pick(&mut self, _: usize) -> usize {
        0
    }
    fn card(&mut self, options: &[Id], _: Place) -> Option<Id> {
        options.first().copied()
    }
}
/// Numbers inside a lobby are negative. Everything outside expects them positive.
fn outside(uid: i32) -> i32 {
    -uid
}

impl<'a> Practice<'a> {
    pub fn new(
        rules: &'a Rules,
        cat: &'a Catalog,
        seed: u64,
        hero: Option<usize>,
        skill: Skill,
    ) -> Self {
        let mut lobby = Lobby::with_hero(rules, cat, seed, hero);
        lobby.watched = true;
        let brains = (0..SEATS as u64)
            .map(|n| -> Box<dyn Brain + 'a> {
                let seed = seed.wrapping_mul(31).wrapping_add(n);
                match skill {
                    Skill::Quick => Box::new(Greedy::new(seed)),
                    Skill::Thoughtful => {
                        // Seven of them think after every turn, so none may take long.
                        let plan = Plan {
                            tries: 3,
                            width: 5,
                            aims: 1,
                            ..Default::default()
                        };
                        Box::new(Planner::new(cat, plan, seed))
                    }
                }
            })
            .collect();
        let round = lobby.open();
        let mut out = Self {
            rules,
            cat,
            now: Moment {
                lobby,
                round,
                record: vec![],
            },
            brains,
            starts: vec![],
            undo: vec![],
            over: false,
            refused: None,
        };
        out.begin();
        out
    }
    /// The partner moves first, so there is a board to help and gifts to use.
    fn begin(&mut self) {
        let partner = self.brains[ME ^ 1].as_mut();
        self.now.lobby.turn(ME ^ 1, partner);
        self.undo.clear();
        self.starts.push(self.now.clone())
    }
    pub fn obey(&mut self, order: Order) {
        self.refused = None;
        match order {
            Order::Act(act, choice) if !self.over => {
                let before = self.now.lobby.clone();
                self.now.lobby.choice = choice;
                match self.now.lobby.act(ME, inside(act)) {
                    Ok(()) => self.undo.push(before),
                    Err(why) => {
                        self.now.lobby = before;
                        self.refused = Some(why)
                    }
                }
            }
            Order::Act(..) => {}
            Order::End if !self.over => self.end(),
            Order::End => {}
            Order::Undo => {
                if let Some(before) = self.undo.pop() {
                    self.now.lobby = before
                }
            }
            Order::Rewind(turn) => {
                if let Some(n) = self.starts.iter().position(|m| m.round.turn == turn) {
                    self.now = self.starts[n].clone();
                    self.starts.truncate(n + 1);
                    self.undo.clear();
                    self.over = false
                }
            }
        }
    }
    fn end(&mut self) {
        let lobby = &mut self.now.lobby;
        lobby.settle(ME);
        // The partner may have been passed something.
        lobby.turn(ME ^ 1, self.brains[ME ^ 1].as_mut());
        lobby.others(&self.now.round, Some(ME / 2), &mut self.brains);
        let round = std::mem::take(&mut self.now.round);
        let turn = round.turn;
        let first = lobby.teams[ME / 2].first == ME % 2;
        let more = lobby.close(round);
        self.now.record.extend(report(lobby, self.cat, turn, first));
        if more && self.now.lobby.teams[ME / 2].place == 0 {
            self.now.round = self.now.lobby.open();
            self.begin()
        } else {
            self.over = true;
            self.undo.clear()
        }
    }
    pub fn scene(&self) -> Scene {
        let Moment {
            lobby,
            round,
            record,
        } = &self.now;
        let team = ME / 2;
        let place = self.over.then(|| match lobby.teams[team].place {
            // The game stops here for the team, even if others still play.
            0 => lobby.out.places[team].max(1),
            n => n,
        });
        let mut s = Scene {
            rivals: self.rivals(),
            undo: self.undo.len(),
            last: record.last().cloned(),
            record: record.clone(),
            place,
            refused: self.refused,
            ..Default::default()
        };
        if self.over {
            s.state.turn = record.last().map_or(0, |r| r.turn);
            return s;
        }
        let p = &lobby.players[ME];
        let partner = &lobby.players[ME ^ 1];
        s.state = self.state(p, round);
        s.partner = row(&partner.board, self.rules, self.cat);
        s.partner_hand = partner.hand.len();
        s.frozen = p.frozen;
        s.passes_free = p.board.iter().any(|u| {
            let free = self.rules.get(u.id).script.passive.free_passes;
            free > p.passes
        });
        s.wallet = p.wallet();
        let own = (p.power.as_ref()).map(|u| (u, p.powered, power::targets(self.rules, p)));
        let second =
            (p.second.as_ref()).map(|u| (u, p.second_used, power::second_targets(self.rules, p)));
        s.powers = (own.into_iter().chain(second))
            .filter_map(|(u, used, aims)| self.ability(p, u, used, aims))
            .collect();
        for u in &p.hand {
            s.uses.insert(outside(u.uid), self.uses(p, u, When::Play));
        }
        for u in &p.board {
            let script = &self.rules.get(u.id).script;
            if let Some(cost) = script.activation().filter(|n| *n <= p.gold && !u.used) {
                let uses = self.uses(p, u, When::Activate(cost));
                // The log marks these as well, and the advisor looks for it.
                let id = outside(u.uid);
                if let Some(c) = s.state.board.iter_mut().find(|c| c.entity_id == id) {
                    c.active = true;
                    c.cost = cost;
                    c.targets = uses.first().map_or_else(Vec::new, |u| u.aims.clone())
                }
                s.uses.insert(id, uses);
            }
        }
        for u in p.owned().chain(&p.shop).chain(&p.choices) {
            let script = &self.rules.get(u.id).script;
            let missing: Vec<&str> = script.gaps.iter().map(String::as_str).collect();
            if !missing.is_empty() {
                s.gaps.insert(outside(u.uid), missing.join(" "));
            }
        }
        s
    }
    fn ability(&self, p: &Player, u: &Unit, used: i32, aims: Vec<i32>) -> Option<Ability> {
        let script = &self.rules.get(u.id).script;
        let l = &script.power;
        let state = if script.effects(When::Play).next().is_none() {
            "Passive".into()
        } else if p.turn < l.turn {
            format!("From turn {}", l.turn)
        } else if p.tier < l.tier {
            format!("From Tier {}", l.tier)
        } else if used >= l.per_turn || p.turn < u.wait || l.per_game > 0 && u.mission >= l.per_game
        {
            "Used".into()
        } else {
            format!("{}g", u.cost)
        };
        Some(Ability {
            card: self.power_card(u)?,
            aims: aims.into_iter().map(outside).collect(),
            state,
        })
    }
    fn power_card(&self, u: &Unit) -> Option<Card> {
        let d = self.rules.get(u.id);
        Some(Card {
            entity_id: outside(u.uid),
            card_id: d.key.clone(),
            name: self.cat.cards.get(&d.key)?.name.clone(),
            card_type: "HERO_POWER".into(),
            cost: u.cost,
            ..Default::default()
        })
    }
    fn rivals(&self) -> Vec<Rival> {
        let lobby = &self.now.lobby;
        let next = self.now.round.against(ME / 2);
        let hero = |seat: usize| {
            let n = lobby.out.heroes.get(seat)?;
            Some(&self.rules.heroes[*n])
        };
        (0..TEAMS)
            .map(|t| {
                let seats = [t * 2, t * 2 + 1];
                Rival {
                    names: seats.map(|s| hero(s).map_or_else(String::new, |h| h.name.clone())),
                    faces: seats.map(|s| hero(s).map_or_else(String::new, |h| h.key.clone())),
                    tiers: seats.map(|s| lobby.players[s].tier),
                    hp: lobby.teams[t].hp,
                    armor: lobby.teams[t].armor,
                    place: lobby.teams[t].place,
                    mine: t == ME / 2,
                    next: next == Some(t),
                }
            })
            .collect()
    }
    /// The position as the planner knows it from the game's own log.
    fn state(&self, p: &Player, round: &Round) -> State {
        let (rules, cat) = (self.rules, self.cat);
        let lobby = &self.now.lobby;
        let hero = lobby.out.heroes.get(ME).map(|n| &rules.heroes[*n]);
        let mut s = State {
            phase: "recruit".into(),
            mode: "duos".into(),
            turn: round.turn,
            gold: p.gold,
            health: lobby.teams[ME / 2].hp,
            armor: lobby.teams[ME / 2].armor,
            tavern_tier: p.tier,
            tavern_upgrade_cost: p.upgrade,
            available_tribes: TRIBES
                .iter()
                .enumerate()
                .filter(|(n, _)| p.tribes & (1 << n) != 0)
                .map(|(_, t)| t.0.to_owned())
                .collect(),
            free_refreshes: p.free,
            refresh_cost: Some(p.refresh_cost),
            hero: hero.map(|h| h.name.clone()),
            hero_card_id: hero.map(|h| h.key.clone()),
            hero_power: p.power.as_ref().and_then(|u| self.power_card(u)),
            hero_power_used: power::targets(rules, p).is_empty(),
            alternate: p.warp,
            board: row(&p.board, rules, cat),
            hand: row(&p.hand, rules, cat),
            shop: row(&p.shop, rules, cat),
            choices: row(&p.choices, rules, cat),
            slots: if p.warp { &p.choices } else { &p.shop }.len(),
            damage_cap: DAMAGE_CAP,
            gems: p.gems,
            deity: seen(p, rules, cat, lobby.deity()).deity,
            ..Default::default()
        };
        s.sync_shredder();
        s
    }
    /// The ways to use one card right now.
    fn uses(&self, p: &Player, u: &Unit, when: When) -> Vec<Use> {
        let d = self.rules.get(u.id);
        let text = self.cat.cards.get(&d.key).map_or("", |d| d.text.as_str());
        if d.script.discards && when != When::Play {
            let hand = p.hand.iter().filter(|c| !c.locked);
            return vec![Use {
                aims: hand.map(|c| outside(c.uid)).collect(),
                ..Default::default()
            }];
        }
        let halves = halves(text);
        if d.script.choose.len() == halves.len() && halves.len() > 1 {
            return halves
                .into_iter()
                .zip(d.script.choose.iter().zip(&d.script.halves))
                .map(|(name, (e, aim))| Use {
                    aims: self.aims(p, u, e, aim),
                    name,
                })
                .collect();
        }
        let effects: Vec<Effect> = d.script.effects(when).cloned().collect();
        vec![Use {
            name: String::new(),
            aims: self.aims(p, u, &effects, &d.script.aim),
        }]
    }
    /// Cards that change what these effects do when they are aimed at.
    fn aims(&self, p: &Player, u: &Unit, effects: &[Effect], aim: &Aim) -> Vec<i32> {
        let rules = self.rules;
        let d = rules.get(u.id);
        let mut start = p.clone();
        if d.minion() && start.board.iter().all(|x| x.uid != u.uid) {
            if start.board.len() >= BOARD {
                return vec![];
            }
            start.hand.retain(|x| x.uid != u.uid);
            start.board.push(u.clone())
        }
        let after = |target: i32| {
            let mut q = start.clone();
            Engine::new(rules, &mut q, &mut Still).run(effects, u.uid, Some(target), u.tier, true);
            q
        };
        let nothing = after(0);
        let eats = d.script.eats();
        let shop = (p.shop.iter()).filter(|_| eats || !aim.friendly && !d.minion());
        let hand = p.hand.iter().filter(|_| aim.in_hand);
        p.board
            .iter()
            .chain(shop)
            .chain(hand)
            .filter(|x| x.uid != u.uid)
            .filter(|x| aim.in_hand || aim.fits(rules.get(x.id)))
            .filter(|x| after(x.uid) != nothing)
            .map(|x| outside(x.uid))
            .collect()
    }
}
fn inside(act: Act) -> Act {
    let f = |n: i32| -n;
    match act {
        Act::Buy(n) => Act::Buy(f(n)),
        Act::Play(n, t, at) => Act::Play(f(n), f(t), at),
        Act::Sell(n) => Act::Sell(f(n)),
        Act::Power(t) => Act::Power(f(t)),
        Act::Activate(n, t) => Act::Activate(f(n), f(t)),
        Act::Move(n, at) => Act::Move(f(n), at),
        Act::Pass(n) => Act::Pass(f(n)),
        Act::Pick(n) => Act::Pick(f(n)),
        Act::Second(t) => Act::Second(f(t)),
        Act::Roll | Act::Level | Act::Freeze => act,
    }
}
fn row(units: &[Unit], rules: &Rules, cat: &Catalog) -> Vec<Card> {
    units
        .iter()
        .enumerate()
        .filter_map(|(n, u)| {
            let mut c = card(u, n, rules, cat)?;
            c.entity_id = outside(u.uid);
            c.cost = u.cost;
            c.frozen = u.frozen;
            if u.locked {
                c.hand_restriction = Some(crate::model::HandRestriction::Locked)
            }
            if rules.get(u.id).kind != Kind::Minion {
                (c.attack, c.health) = (0, 0)
            }
            Some(c)
        })
        .collect()
}
/// The fight of the person's own team, seen from their side.
fn report(lobby: &Lobby, cat: &Catalog, turn: i32, first: bool) -> Option<Report> {
    let team = ME / 2;
    let b = lobby.bouts.iter().find(|b| b.teams.contains(&team))?;
    let side = usize::from(b.teams[1] == team);
    let mut n = [0; 3];
    for i in 0..TRIALS {
        let mut rng = StdRng::seed_from_u64(i);
        let [a, z] = &b.boards;
        let end = combat::clash([[&a[0], &a[1]], [&z[0], &z[1]]], cat, &mut rng);
        n[match end.winner {
            Some(w) if w == side => 0,
            None => 1,
            Some(_) => 2,
        }] += 1
    }
    let win = (n[0] * 100 + TRIALS as i32 / 2) / TRIALS as i32;
    let loss = (n[2] * 100 + TRIALS as i32 / 2) / TRIALS as i32;
    let boards = |n: usize| [0, 1].map(|i| b.boards[n][i].board.clone());
    let mut mine = boards(side);
    if !first {
        mine.swap(0, 1)
    }
    Some(Report {
        turn,
        won: b.winner.map(|w| w == side),
        damage: b.damage,
        odds: [win, (100 - win - loss).max(0), loss],
        mine,
        first,
        theirs: boards(1 - side),
        enemy: b.teams[1 - side],
        ghost: b.teams[1 - side] == TEAMS,
    })
}

/// Both halves of a Choose One card, in words.
fn halves(text: &str) -> Vec<String> {
    let text = text.replace("[x]", "").replace('\n', " ");
    let Some((_, both)) = text.split_once("Choose One") else {
        return vec![];
    };
    both.trim_start_matches([' ', '-', '–', '—'])
        .split("; or ")
        .map(|t| t.trim().trim_end_matches('.').to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_one_cards_split_into_two_sentences() {
        let text = "[x]Choose One - Give a Beast +1/+1\nand Reborn; or +4 Attack\nand Windfury.";
        assert_eq!(
            halves(text),
            ["Give a Beast +1/+1 and Reborn", "+4 Attack and Windfury"]
        );
        assert!(halves("Battlecry: Gain 1 Gold.").is_empty());
    }
}
