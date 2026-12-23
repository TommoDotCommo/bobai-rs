//! A player whose judgement comes from a small neural network.
//!
//! `training/learn.py` trains the network on games that `Learner` plays against
//! itself. Nothing here needs a library or a graphics card: a trained network
//! is one file, and scoring every action takes a fraction of a millisecond.
use super::{
    bots::{Brain, Greedy, might, points, worth},
    engine::*,
    lobby::{self, Outcome, SEATS, TEAMS, Table, Twist},
    power,
    rules::{CardDef, Kind, Rules},
    script::*,
    state::*,
};
use crate::model::Catalog;
use anyhow::{Context, Result, ensure};
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::{cell::RefCell, collections::HashMap, io::Write, path::Path};

/// Numbers that describe one card, besides which card it is.
pub const CARD: usize = 47;
/// Numbers that describe the player and the lobby.
pub const PLACE: usize = 94;
/// Numbers only the training sees, such as the opponents' boards.
pub const SECRET: usize = TEAMS * 7;
/// Numbers that describe what an action changes at once.
pub const CHANGE: usize = 4;
/// Board, hand, shop, choices, partner's board, Hero Powers.
pub const ZONES: usize = 6;
pub const KINDS: usize = 12;
/// Actions compared at once.
const OPTIONS: usize = 64;
/// Actions in one turn before the player stops by itself.
const PATIENCE: usize = 60;
/// Stored numbers are whole multiples of one over this.
const STEP: f32 = 256.;
/// Keeps sums over a zone near one.
const POOL: f32 = 4.;
const MAGIC: &[u8] = b"BOBNET1\n";

/// One card in the player's view.
#[derive(Clone, Copy)]
struct Token {
    row: u16,
    zone: u8,
    uid: i32,
    x: [i16; CARD],
}
/// One legal action. Cards are named by their place in the list of tokens,
/// counted from one, and zero means none.
#[derive(Clone, Copy)]
struct Choice {
    act: Option<Act>,
    kind: u8,
    from: u8,
    to: u8,
    x: [i16; CHANGE],
}
struct View {
    cards: Vec<Token>,
    place: [i16; PLACE],
    choices: Vec<Choice>,
}

fn pack(x: f64) -> i16 {
    (x * f64::from(STEP)).round().clamp(-32000., 32000.) as i16
}
/// Grows slowly for large numbers and keeps the sign.
fn log(x: i32) -> f64 {
    let x = f64::from(x);
    x.signum() * x.abs().ln_1p() / 4.
}
fn flag(b: bool) -> f64 {
    f64::from(u8::from(b))
}

/// Fills a fixed row of numbers from the left.
struct Row<const N: usize>([i16; N], usize);
impl<const N: usize> Row<N> {
    fn new() -> Self {
        Self([0; N], 0)
    }
    fn add(&mut self, x: f64) {
        self.0[self.1] = pack(x);
        self.1 += 1
    }
    fn one_of(&mut self, n: usize, of: usize) {
        for i in 0..of {
            self.add(flag(i == n))
        }
    }
    fn done(self) -> [i16; N] {
        debug_assert_eq!(self.1, N);
        self.0
    }
}

/// The normal version of a card, because golden ones share their row.
fn normal(rules: &Rules, id: Id) -> Id {
    let d = rules.get(id);
    d.twin.filter(|_| d.golden).unwrap_or(id)
}
fn token(
    rules: &Rules,
    [me, partner]: [&Player; 2],
    total: [f64; 2],
    u: &Unit,
    zone: usize,
    at: usize,
) -> Token {
    let d = rules.get(u.id);
    let copies = |p: &Player| p.owned().filter(|o| o.id == u.id && !o.golden).count() as f64;
    let owner = if zone == 4 { partner } else { me };
    let friends = (owner.board.iter())
        .filter(|o| o.uid != u.uid && rules.get(o.id).tribes & d.tribes != 0)
        .count();
    let mut r = Row::<CARD>::new();
    r.one_of(zone, ZONES);
    r.add(log(u.a));
    r.add(log(u.h));
    r.add(flag(u.golden));
    for bit in 0..10 {
        r.add(flag(
            (u.kw | d.kw & (DEATHRATTLE | BATTLECRY)) & (1 << bit) != 0,
        ))
    }
    r.add(f64::from(d.tier) / 7.);
    for t in 0..TRIBES.len() {
        r.add(flag(d.tribes & (1 << t) != 0))
    }
    r.add(f64::from(u.cost) / 5.);
    r.add(flag(u.locked));
    r.add(copies(me) / 2.);
    r.add(copies(partner) / 2.);
    r.add(friends as f64 / 6.);
    r.add(flag(d.minion()));
    r.add(flag(d.kind == Kind::TavernSpell));
    r.add(f64::from(u.wait.clamp(0, 9)) / 5.);
    r.add(at as f64 / 7.);
    r.add(flag(u.used));
    r.add(flag(u.done));
    let n = u.n.unwrap_or((0, 0));
    r.add(log(n.0));
    r.add(log(n.1));
    r.add(u.parts.len() as f64 / 3.);
    r.add(if d.minion() {
        (worth(rules, owner, u) / total[usize::from(zone == 4)]).ln_1p()
    } else {
        0.
    });
    r.add(log(u.growth.0 + u.growth.1 + 2 * i32::from(u.rituals)));
    Token {
        row: normal(rules, u.id),
        zone: zone as u8,
        uid: u.uid,
        x: r.done(),
    }
}
fn place([me, partner]: [&Player; 2], total: [f64; 2], t: &Table) -> [i16; PLACE] {
    let mut r = Row::<PLACE>::new();
    r.add(f64::from(me.turn) / 10.);
    r.add(1. / f64::from(me.turn.max(1)));
    r.one_of(me.tier.clamp(1, 7) as usize - 1, 7);
    r.add(f64::from(me.wallet()) / 10.);
    r.add(f64::from(me.gold_next) / 5.);
    r.add(f64::from(me.gold_max) / 5.);
    r.add(flag(me.upgrade.is_none()));
    r.add(f64::from(me.upgrade.unwrap_or(0)) / 10.);
    r.add(f64::from(me.upgrade.unwrap_or(99) - me.wallet()).clamp(-10., 10.) / 5.);
    r.add(f64::from(me.refresh_cost));
    r.add(f64::from(me.free) / 3.);
    r.add(f64::from(me.discount) / 3.);
    r.add(me.board.len() as f64 / 7.);
    r.add(flag(me.board.len() >= BOARD));
    r.add(me.hand.len() as f64 / 10.);
    r.add(partner.hand.len() as f64 / 10.);
    r.add(partner.board.len() as f64 / 7.);
    r.add(f64::from(partner.tier) / 7.);
    r.add(total[0].ln() / 4.);
    r.add(total[1].ln() / 4.);
    for i in 0..TRIBES.len() {
        r.add(flag(me.tribes & (1 << i) != 0))
    }
    let sum = |v: (i32, i32)| v.0 + v.1;
    for v in [me.spell_power, me.gems, me.tavern_all, me.deity] {
        r.add(log(sum(v)))
    }
    for i in 0..TRIBES.len() {
        r.add(log(sum(me.auras[i])));
        r.add(log(sum(me.tavern_tribe[i])))
    }
    r.add(log(me.tavern.iter().map(|x| x.1 + x.2).sum()));
    r.add(log(me.gusts.iter().map(|x| sum(*x)).sum()));
    r.add(me.fodder.iter().sum::<i32>() as f64 / 5.);
    // A trained network keeps its inputs when new ones come last.
    let (first, more) = me.counts.split_at(4);
    let (more, last) = more.split_at(2);
    for n in first {
        r.add(log(*n))
    }
    r.add(me.later.len() as f64 / 3.);
    r.add(flag(me.pending == Pending::ToHand));
    r.add(flag(!matches!(me.pending, Pending::None | Pending::ToHand)));
    r.add(f64::from(me.powered) / 2.);
    r.add(f64::from(me.bought) / 3.);
    r.add(flag(me.fight == Fight::Win));
    r.add(flag(me.fight == Fight::Loss));
    // What the scoreboard shows about everyone else.
    r.add(f64::from(me.hp + me.armor) / 40.);
    let mut rest: Vec<usize> = (0..TEAMS).filter(|n| *n != t.team).collect();
    rest.sort_by_key(|n| -t.health[*n]);
    for n in &rest {
        r.add(f64::from(t.health[*n].max(0)) / 40.)
    }
    let tiers = |n: usize| f64::from(t.tiers[n * 2] + t.tiers[n * 2 + 1]) / 14.;
    for n in &rest {
        r.add(tiers(*n))
    }
    r.add(t.next.map_or(0., |n| f64::from(t.health[n].max(0)) / 40.));
    r.add(t.next.map_or(0., tiers));
    for n in more {
        r.add(log(*n))
    }
    r.add(flag(me.warp));
    r.add(f64::from(me.chronum()) / 2.);
    r.add(f64::from(me.saved) / 2.);
    r.add(f64::from(me.second_used) / 2.);
    for n in last {
        r.add(log(*n))
    }
    r.done()
}
/// The whole lobby as the training sees it, own team first.
fn secret(t: &Table) -> [i16; SECRET] {
    let mut r = Row::<SECRET>::new();
    let mut order: Vec<usize> = (0..TEAMS).collect();
    order.sort_by_key(|n| (*n != t.team, -t.health[*n]));
    for n in order {
        r.add(f64::from(t.health[n].max(0)) / 40.);
        r.add(flag(t.health[n] > 0));
        r.add(flag(t.next == Some(n)));
        for s in [n * 2, n * 2 + 1] {
            r.add(t.might[s] / 4.);
            r.add(f64::from(t.tiers[s]) / 7.)
        }
    }
    r.done()
}

/// Whether anything this script does needs a chosen card.
fn aims(s: &Script) -> bool {
    let text = format!("{:?}{:?}", s.on, s.choose);
    [
        "Target",
        "IfTribe",
        "Toggle",
        "DoubleSt",
        "SameType",
        "ShareT",
        "Battlecry",
        "Remove",
        "Absorb",
        "Imprison",
        "TurnInto",
        "SetStats",
        "WinBuff",
        "FixStats",
        "TransformUp",
        "Golden",
        "Consume",
        "BoostSpell",
        "HurtByTier",
        "Clone",
        "Devour",
        "Feast",
        "GiveStats",
        "HalfBest",
        "TurnEnd",
        "Inherit",
        "CastDrawn",
    ]
    .iter()
    .any(|w| text.contains(w))
}

/// Whether a card may be aimed at this minion. Both halves of a Choose One
/// card have to agree on what is forbidden.
fn takes(rules: &Rules, s: &Script, t: &Unit) -> bool {
    let d = rules.get(t.id);
    if s.choose.is_empty() {
        s.aim.fits(d)
    } else {
        s.halves.iter().any(|a| a.fits(d))
    }
}

/// A trained network and everything it needs to read this card table.
pub struct Net {
    /// Row of every card. Cards the training never met share an empty row.
    rows: Vec<usize>,
    embed: Matrix,
    card: Layer,
    one: Layer,
    two: Layer,
    state: Matrix,
    action: Layer,
    out: Layer,
}
/// One row per input, so inputs that are zero cost nothing.
#[derive(Default)]
struct Matrix {
    wide: usize,
    w: Vec<f32>,
}
#[derive(Default)]
struct Layer {
    m: Matrix,
    b: Vec<f32>,
}
impl Matrix {
    fn row(&self, n: usize) -> &[f32] {
        &self.w[n * self.wide..(n + 1) * self.wide]
    }
    fn add(&self, first: usize, x: &[f32], out: &mut [f32]) {
        for (n, v) in x.iter().enumerate() {
            if *v != 0. {
                for (o, w) in out.iter_mut().zip(self.row(first + n)) {
                    *o += v * w
                }
            }
        }
    }
}
fn relu(x: &mut [f32]) {
    for v in x {
        *v = v.max(0.)
    }
}
#[derive(serde::Deserialize)]
struct Header {
    cards: Vec<String>,
    /// Name, inputs and outputs of every table, in file order.
    tables: Vec<(String, usize, usize)>,
}
impl Net {
    pub fn load(path: &Path, rules: &Rules) -> Result<Self> {
        let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
        Self::read(&bytes, rules)
    }
    pub fn read(bytes: &[u8], rules: &Rules) -> Result<Self> {
        let rest = bytes.strip_prefix(MAGIC).context("Not a network file")?;
        let (size, rest) = rest.split_first_chunk().context("Short file")?;
        let size = u32::from_le_bytes(*size) as usize;
        ensure!(rest.len() >= size, "Short file");
        let (head, mut body) = rest.split_at(size);
        let head: Header = serde_json::from_slice(head)?;
        let mut tables: HashMap<String, Matrix> = HashMap::new();
        for (name, inputs, wide) in head.tables {
            let n = inputs.saturating_mul(wide).saturating_mul(4);
            ensure!(wide > 0 && body.len() >= n, "Short file");
            let (now, rest) = body.split_at(n);
            body = rest;
            let (numbers, _) = now.as_chunks::<4>();
            let w: Vec<f32> = numbers.iter().map(|b| f32::from_le_bytes(*b)).collect();
            ensure!(w.iter().all(|v| v.is_finite()), "{name} is damaged");
            tables.insert(name, Matrix { wide, w });
        }
        let mut take = |name: &str, inputs: usize| -> Result<Matrix> {
            let m = tables
                .remove(name)
                .with_context(|| format!("No table {name}"))?;
            ensure!(m.w.len() == inputs * m.wide, "{name} has the wrong size");
            Ok(m)
        };
        let mut layer = |name: &str, inputs: usize| -> Result<Layer> {
            let m = take(&format!("{name}.w"), inputs)?;
            let b = take(&format!("{name}.b"), 1)?.w;
            ensure!(b.len() == m.wide, "{name} has the wrong size");
            Ok(Layer { m, b })
        };
        let cards = head.cards.len();
        let mut embed = layer("embed", cards)?.m;
        let card = layer("card", embed.wide + CARD)?;
        let one = layer("one", ZONES * card.b.len() + PLACE)?;
        let two = layer("two", one.b.len())?;
        let state = layer("state", two.b.len())?.m;
        let action = layer("action", KINDS + CHANGE + 2 * card.b.len())?;
        let out = layer("out", action.b.len())?;
        ensure!(
            state.wide == action.b.len() && out.b.len() == 1,
            "Bad shape"
        );
        // Cards the training never met.
        embed.w.extend(vec![0.; embed.wide]);
        let known: HashMap<&str, usize> = (head.cards.iter().enumerate())
            .map(|(n, k)| (k.as_str(), n))
            .collect();
        let row = |d: &CardDef| known.get(d.key.as_str()).copied().unwrap_or(cards);
        Ok(Self {
            rows: rules.cards.iter().map(row).collect(),
            embed,
            card,
            one,
            two,
            state,
            action,
            out,
        })
    }
    /// One score per choice. Higher is better.
    fn scores(&self, v: &View) -> Vec<f32> {
        let real = |x: &[i16]| -> Vec<f32> { x.iter().map(|v| f32::from(*v) / STEP).collect() };
        let wide = self.card.b.len();
        let mut pools = vec![0.; ZONES * wide];
        let cards: Vec<Vec<f32>> = (v.cards.iter())
            .map(|c| {
                let mut h = self.card.b.clone();
                let e = self.embed.row(self.rows[usize::from(c.row)]);
                self.card.m.add(0, e, &mut h);
                self.card.m.add(e.len(), &real(&c.x), &mut h);
                relu(&mut h);
                let zone = usize::from(c.zone) * wide;
                for (p, h) in pools[zone..].iter_mut().zip(&h) {
                    *p += h / POOL
                }
                h
            })
            .collect();
        let mut one = self.one.b.clone();
        self.one.m.add(0, &pools, &mut one);
        self.one.m.add(pools.len(), &real(&v.place), &mut one);
        relu(&mut one);
        let mut two = self.two.b.clone();
        self.two.m.add(0, &one, &mut two);
        relu(&mut two);
        let mut base = self.action.b.clone();
        self.state.add(0, &two, &mut base);
        (v.choices.iter())
            .map(|c| {
                let mut h = base.clone();
                self.action.m.add(usize::from(c.kind), &[1.], &mut h);
                self.action.m.add(KINDS, &real(&c.x), &mut h);
                for (n, at) in [c.from, c.to].into_iter().enumerate() {
                    if let Some(card) = usize::from(at).checked_sub(1) {
                        let first = KINDS + CHANGE + n * wide;
                        self.action.m.add(first, &cards[card], &mut h)
                    }
                }
                relu(&mut h);
                let mut y = self.out.b.clone();
                self.out.m.add(0, &h, &mut y);
                y[0]
            })
            .collect()
    }
}

/// Games written down for training, one list per column.
#[derive(Default)]
pub struct Tape {
    row: Vec<u16>,
    card: Vec<i16>,
    cards: Vec<u8>,
    place: Vec<i16>,
    secret: Vec<i16>,
    kind: Vec<u8>,
    from: Vec<u8>,
    to: Vec<u8>,
    change: Vec<i16>,
    choices: Vec<u8>,
    pick: Vec<u8>,
    chance: Vec<f32>,
    /// Decisions of each player, and how the game ended for them.
    steps: Vec<u16>,
    result: Vec<f32>,
}
impl Tape {
    pub fn decisions(&self) -> usize {
        self.pick.len()
    }
    fn note(&mut self, v: &View, t: &Table, pick: usize, chance: f32) {
        for c in &v.cards {
            self.row.push(c.row);
            self.card.extend(c.x)
        }
        self.cards.push(v.cards.len() as u8);
        self.place.extend(v.place);
        self.secret.extend(secret(t));
        for c in &v.choices {
            self.kind.push(c.kind);
            self.from.push(c.from);
            self.to.push(c.to);
            self.change.extend(c.x)
        }
        self.choices.push(v.choices.len() as u8);
        self.pick.push(pick as u8);
        self.chance.push(chance)
    }
    fn join(mut self, mut o: Self) -> Self {
        self.row.append(&mut o.row);
        self.card.append(&mut o.card);
        self.cards.append(&mut o.cards);
        self.place.append(&mut o.place);
        self.secret.append(&mut o.secret);
        self.kind.append(&mut o.kind);
        self.from.append(&mut o.from);
        self.to.append(&mut o.to);
        self.change.append(&mut o.change);
        self.choices.append(&mut o.choices);
        self.pick.append(&mut o.pick);
        self.chance.append(&mut o.chance);
        self.steps.append(&mut o.steps);
        self.result.append(&mut o.result);
        self
    }
    /// The number of players and decisions, then every column.
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
        for n in [
            self.steps.len(),
            self.pick.len(),
            self.row.len(),
            self.kind.len(),
        ] {
            f.write_all(&(n as u64).to_le_bytes())?
        }
        let two = |v: &[i16]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
        let small = |v: &[u16]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
        let four = |v: &[f32]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
        f.write_all(&small(&self.steps))?;
        f.write_all(&four(&self.result))?;
        for v in [&self.cards, &self.choices, &self.pick] {
            f.write_all(v)?
        }
        f.write_all(&four(&self.chance))?;
        f.write_all(&two(&self.place))?;
        f.write_all(&two(&self.secret))?;
        f.write_all(&small(&self.row))?;
        f.write_all(&two(&self.card))?;
        for v in [&self.kind, &self.from, &self.to] {
            f.write_all(v)?
        }
        f.write_all(&two(&self.change))?;
        Ok(f.flush()?)
    }
}

/// Plays with a network, or copies `Greedy` to give a new network a start.
pub struct Learner<'a> {
    net: Option<&'a Net>,
    /// Picks by chance in proportion to the scores instead of the best one.
    explore: bool,
    rng: StdRng,
    guess: Greedy,
    table: Table,
    acted: usize,
    stop: bool,
    /// The turn from which each tier is left without asking the network. A
    /// player that levels late never learns what the higher tiers are good for.
    rise: Option<[i32; 8]>,
    tape: Option<&'a RefCell<Tape>>,
}
impl<'a> Learner<'a> {
    pub fn new(net: &'a Net, seed: u64) -> Self {
        Self::with(Some(net), false, seed, None)
    }
    fn with(
        net: Option<&'a Net>,
        explore: bool,
        seed: u64,
        tape: Option<&'a RefCell<Tape>>,
    ) -> Self {
        Self {
            net,
            explore,
            rng: StdRng::seed_from_u64(seed),
            guess: Greedy::new(!seed),
            table: Table::default(),
            acted: 0,
            stop: false,
            rise: None,
            tape,
        }
    }
    /// Levels at a pace of its own, one to four turns per tier.
    fn rising(mut self) -> Self {
        let (mut turn, mut from) = (1, [i32::MAX; 8]);
        for t in &mut from[1..6] {
            turn += self.rng.gen_range(1..=4);
            *t = turn
        }
        self.rise = Some(from);
        self
    }
    fn rises(&self, me: &Player) -> bool {
        let due = |from: &[i32; 8]| me.turn >= from[me.tier.clamp(0, 7) as usize];
        me.choices.is_empty()
            && self.rise.as_ref().is_some_and(due)
            && me.upgrade.is_some_and(|cost| cost <= me.gold)
    }
    fn view(&mut self, rules: &Rules, me: &Player, partner: &Player) -> View {
        let mut cards = vec![];
        let powers: Vec<Unit> = me.power.iter().chain(&me.second).cloned().collect();
        let zones: [&[Unit]; ZONES] = [
            &me.board,
            &me.hand,
            &me.shop,
            &me.choices,
            &partner.board,
            &powers,
        ];
        let total = [might(rules, me), might(rules, partner)];
        for (zone, row) in zones.into_iter().enumerate() {
            for (n, u) in row.iter().enumerate() {
                cards.push(token(rules, [me, partner], total, u, zone, n))
            }
        }
        let place = place([me, partner], total, &self.table);
        let choices = self.choices(rules, me, partner, &cards);
        View {
            cards,
            place,
            choices,
        }
    }
    fn choices(
        &mut self,
        rules: &Rules,
        me: &Player,
        partner: &Player,
        cards: &[Token],
    ) -> Vec<Choice> {
        let at = |uid: i32| -> u8 {
            let own = |c: &Token| c.uid == uid && usize::from(c.zone) != 4;
            let n = (uid != 0).then(|| cards.iter().position(own)).flatten();
            n.map_or(0, |n| n as u8 + 1)
        };
        let mut from: Vec<(u8, Act, i32, i32)> = vec![];
        let mut out = vec![];
        if me.choices.is_empty() {
            let still = |act, kind| Choice {
                act,
                kind,
                from: 0,
                to: 0,
                x: [0; CHANGE],
            };
            out.push(still(None, 0));
            if !me.frozen && !me.shop.is_empty() {
                out.push(still(Some(Act::Freeze), 1))
            }
            from.push((2, Act::Roll, 0, 0));
            from.push((3, Act::Level, 0, 0));
            from.extend(me.shop.iter().map(|u| (4, Act::Buy(u.uid), u.uid, 0)));
            from.extend(me.board.iter().map(|u| (5, Act::Sell(u.uid), u.uid, 0)));
            for uid in power::targets(rules, me) {
                let own = me.power.as_ref().map_or(0, |u| u.uid);
                from.push((7, Act::Power(uid), own, uid))
            }
            for uid in power::second_targets(rules, me) {
                let own = me.second.as_ref().map_or(0, |u| u.uid);
                from.push((11, Act::Second(uid), own, uid))
            }
            for u in &me.board {
                let d = rules.get(u.id);
                if d.script.activation().is_none() || u.used {
                    continue;
                }
                let row = if d.script.discards {
                    &me.hand
                } else if d.script.eats() {
                    &me.shop
                } else {
                    &me.board
                };
                let fits = |t: &&Unit| d.script.discards || takes(rules, &d.script, t);
                let to = row.iter().filter(fits).map(|t| t.uid);
                let to = to.filter(|t| *t != u.uid);
                let all: Vec<i32> = if d.script.discards || aims(&d.script) {
                    to.collect()
                } else {
                    vec![0]
                };
                from.extend(
                    all.into_iter()
                        .map(|t| (8, Act::Activate(u.uid, t), u.uid, t)),
                )
            }
            for (n, u) in me.hand.iter().enumerate().filter(|x| !x.1.locked) {
                let d = rules.get(u.id);
                // Equal cards in hand need only one look.
                if me.hand[..n].iter().any(|o| same(o, u)) {
                    continue;
                }
                let end = me.board.len() + 1;
                let mut play =
                    |to: i32, at: usize| from.push((6, Act::Play(u.uid, to, at), u.uid, to));
                play(0, end);
                if aims(&d.script) {
                    let shop = me
                        .shop
                        .iter()
                        .filter(|_| !d.minion() && !d.script.aim.friendly);
                    let all = me.board.iter().chain(shop);
                    for t in all.filter(|t| takes(rules, &d.script, t)) {
                        play(t.uid, end)
                    }
                }
                if u.kw & MAGNETIC != 0 {
                    for (n, t) in me.board.iter().enumerate() {
                        if rules.get(t.id).tribes & tribe_bit("MECHANICAL") != 0 {
                            play(t.uid, n + 1)
                        }
                    }
                }
                if partner.hand.len() < HAND {
                    from.push((9, Act::Pass(u.uid), u.uid, 0))
                }
            }
        } else {
            from.extend(me.choices.iter().map(|u| (10, Act::Pick(u.uid), u.uid, 0)))
        }
        let now = (points(rules, me), might(rules, me).ln());
        for (kind, act, a, b) in from {
            if out.len() >= OPTIONS {
                break;
            }
            let Some(next) = self.guess.after(rules, me, act) else {
                continue;
            };
            let gain = points(rules, &next) - now.0;
            let mut r = Row::<CHANGE>::new();
            r.add(gain.signum() * gain.abs().ln_1p() / 2.);
            r.add(might(rules, &next).ln() - now.1);
            r.add(f64::from(next.wallet() - me.wallet()) / 5.);
            r.add((next.hand.len() as f64 - me.hand.len() as f64) / 3.);
            out.push(Choice {
                act: Some(act),
                kind,
                from: at(a),
                to: at(b),
                x: r.done(),
            })
        }
        out
    }
    /// The choice `Greedy` makes, if it is among these.
    fn copy(&mut self, rules: &Rules, me: &Player, partner: &Player, v: &View) -> Option<usize> {
        let act = self.guess.act(rules, me, partner);
        let exact = v.choices.iter().position(|c| c.act == act);
        exact.or_else(|| {
            let Some(Act::Play(uid, ..)) = act else {
                return None;
            };
            (v.choices.iter()).position(|c| matches!(c.act, Some(Act::Play(id, 0, _)) if id == uid))
        })
    }
}
/// Two cards in hand that do the same.
fn same(a: &Unit, b: &Unit) -> bool {
    let key = |u: &Unit| {
        (
            u.id, u.a, u.h, u.kw, u.golden, u.locked, u.n, u.bonus, u.tier,
        )
    };
    key(a) == key(b) && (a.growth, a.rituals, &a.parts) == (b.growth, b.rituals, &b.parts)
}
impl Brain for Learner<'_> {
    fn table(&mut self, table: &Table) {
        self.table = table.clone();
        (self.acted, self.stop) = (0, false)
    }
    fn act(&mut self, rules: &Rules, me: &Player, partner: &Player) -> Option<Act> {
        if self.stop || self.acted >= PATIENCE && me.choices.is_empty() {
            return None;
        }
        if self.rises(me) {
            return Some(Act::Level);
        }
        self.acted += 1;
        let v = self.view(rules, me, partner);
        if v.choices.is_empty() {
            return None;
        }
        let (n, chance) = match self.net {
            None => (self.copy(rules, me, partner, &v)?, 0.),
            Some(net) => {
                let s = net.scores(&v);
                let top = s.iter().copied().fold(f32::MIN, f32::max);
                let odds: Vec<f32> = s.iter().map(|x| (x - top).exp()).collect();
                let sum: f32 = odds.iter().sum();
                let mut n = s.iter().position(|x| *x == top).unwrap_or(0);
                if self.explore {
                    let mut at = self.rng.gen_range(0. ..sum);
                    n = (odds.iter())
                        .position(|o| {
                            at -= o;
                            at < 0.
                        })
                        .unwrap_or(n)
                }
                (n, (odds[n] / sum).ln())
            }
        };
        if let Some(tape) = self.tape {
            tape.borrow_mut().note(&v, &self.table, n, chance)
        }
        let act = v.choices[n].act;
        self.stop = act == Some(Act::Freeze);
        act
    }
}

/// Who plays the recorded games.
pub struct Match<'a> {
    /// The network that learns. Without one, `Greedy` shows how it is done.
    pub net: Option<&'a Net>,
    /// An earlier network, or `Greedy`, for two of the teams in some games.
    pub rival: Option<&'a Net>,
    /// How many of a hundred games have rivals in them.
    pub share: u64,
    /// How many of a hundred learning teams level by themselves. With `vary`,
    /// only in the varied games.
    pub rise: u64,
    /// How many of a hundred games start with extra Health and cheaper
    /// upgrades. Normal games end before high tiers pay off for a player who
    /// does not know how to use them, so nobody would learn it there.
    pub vary: u64,
}
/// The most that a varied game changes.
const TWIST: Twist = Twist {
    health: 80,
    rebate: 5,
};
/// Plays games at once and writes down what the learning teams did.
pub fn record(rules: &Rules, cat: &Catalog, m: &Match, games: usize, seed: u64) -> Tape {
    use rayon::prelude::*;
    let game = |g: u64| -> Tape {
        let seed = seed.wrapping_add(g.wrapping_mul(1_000_003));
        let mixed = g % 100 < m.share;
        let varied = (g * 61 + 7) % 100 < m.vary;
        let mut twist = Twist::default();
        if varied {
            let mut rng = StdRng::seed_from_u64(seed ^ 0x7157);
            twist.health = rng.gen_range(0..=TWIST.health);
            twist.rebate = rng.gen_range(0..=TWIST.rebate)
        }
        let tapes: Vec<RefCell<Tape>> = (0..SEATS).map(|_| RefCell::default()).collect();
        let mut brains: Vec<Box<dyn Brain + '_>> = (0..SEATS)
            .map(|s| -> Box<dyn Brain + '_> {
                let own = seed.wrapping_mul(31).wrapping_add(s as u64 + 1);
                match (mixed && s >= SEATS / 2, m.rival) {
                    (true, None) => Box::new(Greedy::new(own)),
                    (true, rival) => Box::new(Learner::with(rival, true, own, None)),
                    _ => {
                        let one = Learner::with(m.net, true, own, Some(&tapes[s]));
                        // Neighboring games give the turn to another team.
                        let rises =
                            (varied || m.vary == 0) && (g * 37 + s as u64 / 2 * 25) % 100 < m.rise;
                        Box::new(if rises { one.rising() } else { one })
                    }
                }
            })
            .collect();
        let out: Outcome = lobby::play(rules, cat, &mut brains, seed, twist);
        drop(brains);
        let mut all = Tape::default();
        for (s, t) in tapes.into_iter().enumerate() {
            let mut t = t.into_inner();
            if t.pick.is_empty() {
                continue;
            }
            t.steps.push(t.pick.len() as u16);
            t.result
                .push(1. - (out.places[s / 2] as f32 - 1.) * 2. / 3.);
            all = all.join(t)
        }
        all
    };
    (0..games as u64)
        .into_par_iter()
        .map(game)
        .reduce(Tape::default, Tape::join)
}
/// Plays games for `training/learn.py`, which asks for them line by line:
/// the network, the rival, the rival's share, the share of teams that level by
/// themselves, the share of varied games, the number of games, the seed and the
/// file to write. "greedy" stands for the simple player.
pub fn serve(rules: &Rules, cat: &Catalog) -> Result<()> {
    let keys: Vec<&str> = rules.cards.iter().map(|d| d.key.as_str()).collect();
    let sizes = serde_json::json!({
        "cards": keys, "card": CARD, "place": PLACE, "secret": SECRET, "change": CHANGE,
        "zones": ZONES, "kinds": KINDS, "options": OPTIONS, "step": STEP, "pool": POOL,
    });
    println!("{sizes}");
    let load = |name: &str| -> Result<Option<Net>> {
        (name != "greedy")
            .then(|| Net::load(Path::new(name), rules))
            .transpose()
    };
    for line in std::io::stdin().lines() {
        let line = line?;
        let words: Vec<&str> = line.split('\t').collect();
        let [net, rival, share, rise, vary, games, seed, out] = words[..] else {
            anyhow::bail!("Eight words per line")
        };
        let (net, rival) = (load(net)?, load(rival)?);
        let m = Match {
            net: net.as_ref(),
            rival: rival.as_ref(),
            share: share.parse()?,
            rise: rise.parse()?,
            vary: vary.parse()?,
        };
        let tape = record(rules, cat, &m, games.parse()?, seed.parse()?);
        tape.save(Path::new(out))?;
        println!("{}", tape.decisions())
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rising_players_level_once_it_is_time_and_paid_for() {
        for seed in 0..50 {
            let one = Learner::with(None, true, seed, None);
            let mut p = Player {
                tier: 1,
                gold: 5,
                upgrade: Some(5),
                turn: 20,
                ..Default::default()
            };
            assert!(!one.rises(&p));
            let one = one.rising();
            let from = one.rise.unwrap();
            assert!(
                from[1..6]
                    .windows(2)
                    .all(|w| (1..=4).contains(&(w[1] - w[0])))
            );
            assert!(one.rises(&p));
            p.turn = from[1] - 1;
            assert!(!one.rises(&p));
            p.turn = from[1];
            assert!(one.rises(&p));
            p.gold = 4;
            assert!(!one.rises(&p));
            // Nobody leaves the last tier.
            (p.tier, p.gold, p.upgrade, p.turn) = (6, 10, None, 40);
            assert!(!one.rises(&p))
        }
    }
}
