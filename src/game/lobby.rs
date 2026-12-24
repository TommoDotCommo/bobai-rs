//! Whole Duos games between eight computer players.
//!
//! Four teams of two share their Health and one pool of minions. Every turn all
//! players recruit with the engine, then the fight simulator settles the round.
//!
//! Not modeled: trinkets, and the heroes and Timewarped cards whose text the
//! engine cannot read. A few minions, such as Stalwart Kodo, fight without
//! their effect.
use super::{
    bots::{Brain, might},
    engine::*,
    play,
    power::Arm,
    rules::Rules,
    script::*,
    state::*,
};
use crate::{
    board_code::fresh,
    combat::{self, Spoils},
    log::Seen,
    model::{Card, Catalog, Deity},
};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};

pub const TEAMS: usize = 4;
pub const SEATS: usize = TEAMS * 2;
/// Copies of each minion by tier. Recorded shops fit these weights well, while
/// Tavern spells look evenly spread, so spells are not counted.
pub const COPIES: [i32; 8] = [0, 15, 15, 13, 11, 9, 7, 5];
/// Types in every recorded game.
pub const TYPES: usize = 5;
/// Average combined Armor in recorded games, for lobbies without heroes.
pub const ARMOR: i32 = 24;
/// A team starts with this much less than its two heroes print. Five of seven
/// recorded teams fit exactly, and the others are within two.
const SHARED: i32 = 4;
/// The cap ends in the fight that knocks out the first team.
pub const DAMAGE_CAP: i32 = 15;
/// Longer games are decided by the Health that is left.
const LAST_TURN: i32 = 40;
/// A player who does this much in one turn is stuck in a loop.
const ACTIONS: usize = 120;
const DEITIES: [i32; 3] = [130610, 132510, 132532];

/// Minions every player draws from.
#[derive(Clone)]
pub struct Pool<'a> {
    rules: &'a Rules,
    left: Vec<i32>,
    drawn: Vec<Id>,
    rng: StdRng,
}
impl<'a> Pool<'a> {
    pub fn new(rules: &'a Rules, seed: u64) -> Self {
        let mut left = vec![0; rules.len()];
        for (id, d) in rules.pool(true) {
            left[id as usize] = COPIES[d.tier.clamp(0, 7) as usize]
        }
        Self {
            rules,
            left,
            drawn: vec![],
            rng: StdRng::seed_from_u64(seed),
        }
    }
    /// Copies nobody holds. Effects that copy a minion can push this below zero.
    pub fn left(&self, id: Id) -> i32 {
        self.left[id as usize]
    }
    fn count(&mut self, u: &Unit, by: i32) {
        let d = self.rules.get(u.id);
        // Three copies make a golden minion, and all of them return when it goes.
        let (id, n) = match d.twin {
            Some(normal) if d.golden && !d.pool => (normal, 3),
            _ if u.golden && !d.golden => (u.id, 3),
            _ => (u.id, 1),
        };
        let mut add = |id: Id, n: i32| {
            let d = self.rules.get(id);
            if d.pool && d.minion() {
                self.left[id as usize] += n * by
            }
        };
        add(id, n);
        for part in &u.parts {
            add(*part, 1)
        }
    }
    fn hold(&mut self, p: &Player, by: i32) {
        for u in p.owned().chain(&p.shop).chain(&p.choices) {
            self.count(u, by)
        }
    }
    /// Lets a player act, then settles which copies left or returned.
    fn with<T>(
        &mut self,
        p: &mut Player,
        new_shop: bool,
        f: impl FnOnce(&mut Self, &mut Player) -> T,
    ) -> T {
        // A refresh returns the old shop before it draws the next one.
        let old = p.clone();
        if new_shop {
            for u in &old.shop {
                self.count(u, 1)
            }
        }
        let out = f(self, p);
        for id in std::mem::take(&mut self.drawn) {
            self.left[id as usize] += 1
        }
        if new_shop {
            for u in &old.shop {
                self.count(u, -1)
            }
        }
        self.hold(&old, 1);
        self.hold(p, -1);
        out
    }
}
impl Chance for Pool<'_> {
    fn pick(&mut self, n: usize) -> usize {
        if n < 2 { 0 } else { self.rng.gen_range(0..n) }
    }
    fn card(&mut self, options: &[Id], _: Place) -> Option<Id> {
        let counted = |id: Id| {
            let d = self.rules.get(id);
            d.pool && d.minion()
        };
        let weight = |id: Id| {
            if counted(id) {
                self.left[id as usize].max(0)
            } else {
                1
            }
        };
        let total: i32 = options.iter().map(|id| weight(*id)).sum();
        if total == 0 {
            return None;
        }
        let mut at = self.rng.gen_range(0..total);
        let id = *options.iter().find(|id| {
            at -= weight(**id);
            at < 0
        })?;
        if counted(id) {
            self.left[id as usize] -= 1;
            self.drawn.push(id)
        }
        Some(id)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Team {
    pub hp: i32,
    pub armor: i32,
    /// First is best. Zero while the team is still playing.
    pub place: usize,
    /// Index of the partner who fights first this turn.
    pub first: usize,
    /// Last turn this team met each other team, then the ghost.
    met: [i32; TEAMS + 1],
}
/// A player's numbers at the start of a fight.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub seat: usize,
    pub tier: i32,
    pub minions: usize,
    /// Attack plus Health of the whole board.
    pub stats: i64,
    /// Its cards, and which of them are golden.
    pub cards: Vec<(Id, bool)>,
    /// The logarithm of its rough fighting strength.
    pub might: f64,
}
/// What a team knows about the lobby as its turn begins, and more: `might` is
/// hidden in a real game, so only training may use it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub team: usize,
    /// Health and Armor of every team, zero once it is out.
    pub health: [i32; TEAMS],
    /// The team it fights next, unless that is a ghost.
    pub next: Option<usize>,
    pub tiers: [i32; SEATS],
    /// Logarithm of every board's rough strength.
    pub might: [f64; SEATS],
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Final place of each team.
    pub places: [usize; TEAMS],
    pub turns: i32,
    pub fights: usize,
    pub actions: usize,
    /// Illegal actions a player asked for. They change nothing.
    pub refused: usize,
    /// Index into `Rules::heroes` for every seat, if the lobby has heroes.
    pub heroes: Vec<usize>,
    /// Living players' boards by turn.
    pub shapes: Vec<Vec<Shape>>,
    /// Illegal positions and endless turns.
    pub faults: Vec<String>,
}

/// One card as the log would show it.
pub fn card(u: &Unit, place: usize, rules: &Rules, cat: &Catalog) -> Option<Card> {
    let d = rules.get(u.id);
    let mut c = fresh(cat.cards.get(&d.key)?, u.golden);
    c.entity_id = place as i32 + 1;
    c.zone_position = place as i32 + 1;
    (c.attack, c.health) = (u.a, u.h);
    c.taunt = u.kw & TAUNT != 0;
    c.divine_shield = u.kw & SHIELD != 0;
    c.reborn = u.kw & REBORN != 0;
    c.windfury = u.kw & WINDFURY != 0;
    let poison = u.kw & VENOMOUS != 0;
    c.venomous = poison && !c.poisonous;
    c.poisonous &= poison;
    c.resilient = (u.kw & RESILIENT != 0).then_some(true);
    c.script_stats = u.n.or(c.script_stats);
    // The simulator reads a missing number as "not known".
    c.rituals = (u.rituals > 0).then_some(u.rituals);
    Some(c)
}
/// A recruit board the way the fight simulator reads one.
pub fn seen(p: &Player, rules: &Rules, cat: &Catalog, deity: Option<i32>) -> Seen {
    let card = |(n, u): (usize, &Unit)| card(u, n, rules, cat);
    let mut board: Vec<Card> = p.board.iter().enumerate().filter_map(card).collect();
    let undead = p.auras[tribe_bit("UNDEAD").trailing_zeros() as usize].0;
    let beasts = p.auras[tribe_bit("BEAST").trailing_zeros() as usize];
    let hand: Vec<Card> = p
        .hand
        .iter()
        .filter(|u| !u.locked && rules.get(u.id).minion())
        .enumerate()
        .filter_map(card)
        .collect();
    for (c, u) in board.iter_mut().zip(&p.board) {
        // One minion is missing at most, or the mission would be complete.
        if c.name == "Patron Gatherer" && !u.done {
            c.script_stats = Some((1, 1))
        }
        if c.name == "Timewarped Converter" {
            let times = 1 + p.counts[Count::Discards as usize];
            c.script_stats = c.script_stats.map(|(a, h)| (a * times, h * times))
        }
        c.undead_bonus = Some(undead);
        c.combat.beast_aura = (beasts.0 == beasts.1).then_some(beasts.0);
        c.shredder_hand = Some(hand.clone());
        c.automaton_count = Some(p.counts[Count::Automata as usize])
    }
    arm(&mut board, p, rules);
    Seen {
        turn: p.turn,
        tier: p.tier,
        board,
        gems: p.gems,
        deity: deity.map(|dbid| Deity {
            dbid,
            remaining: 4,
            attack: 1 + p.deity.0,
            health: 1 + p.deity.1,
        }),
        ..Default::default()
    }
}

/// Hero Powers that change the board as the fight starts.
fn arm(board: &mut [Card], p: &Player, rules: &Rules) {
    for u in p.power.iter().chain(&p.second) {
        arm_with(board, p, u, rules)
    }
}
fn arm_with(board: &mut [Card], p: &Player, u: &Unit, rules: &Rules) {
    let ends = [0, board.len().saturating_sub(1)];
    match rules.get(u.id).script.power.arm {
        Some(Arm::Swatter) => {
            if let Some(c) = board.first_mut() {
                (c.windfury, c.divine_shield, c.taunt) = (true, true, true)
            }
        }
        Some(Arm::Wingmen) => {
            for (n, c) in board.iter_mut().enumerate() {
                if ends.contains(&n) {
                    c.combat.wingmen = true;
                    c.attack += 2;
                    c.health += 1
                }
            }
        }
        Some(Arm::EachType(a, h)) => {
            let times = 1 + u.n.map_or(0, |n| n.1);
            let mut used = vec![];
            for t in 0..TRIBES.len() {
                let fits = |n: &usize| {
                    rules.get(p.board[*n].id).tribes & (1 << t) != 0 && !used.contains(n)
                };
                if let Some(n) = (0..board.len().min(p.board.len())).find(fits) {
                    used.push(n);
                    board[n].attack += a * times;
                    board[n].health += h * times
                }
            }
        }
        None => {}
    }
}

/// A turn that has begun: who meets whom, and the order the teams recruit in.
#[derive(Clone, Debug, Default)]
pub struct Round {
    /// The ghost is number `TEAMS`.
    pub pairs: Vec<(usize, usize)>,
    order: Vec<usize>,
    pub turn: i32,
    table: Table,
}
impl Round {
    /// Who a team fights this turn.
    pub fn against(&self, team: usize) -> Option<usize> {
        let x = self.pairs.iter().find(|x| x.0 == team || x.1 == team)?;
        Some(if x.0 == team { x.1 } else { x.0 })
    }
}
/// A settled fight, kept for someone who wants to look at it.
#[derive(Clone, Debug)]
pub struct Bout {
    /// The ghost is number `TEAMS`.
    pub teams: [usize; 2],
    /// Every team's boards in fighting order.
    pub boards: [[Seen; 2]; 2],
    pub winner: Option<usize>,
    /// Damage to the losing team after the cap.
    pub damage: i32,
}
#[derive(Clone)]
pub struct Lobby<'a> {
    rules: &'a Rules,
    cat: &'a Catalog,
    pub pool: Pool<'a>,
    pub players: Vec<Player>,
    pub teams: [Team; TEAMS],
    /// Boards of the team that fell last.
    ghost: Option<[Seen; 2]>,
    /// One Deity serves the whole lobby when Aberrations are in it.
    deity: Option<i32>,
    capped: bool,
    /// What each player brings home from the last fight.
    spoils: Vec<Option<Spoils>>,
    /// Keep the fights of the last turn in `bouts`.
    pub watched: bool,
    pub bouts: Vec<Bout>,
    /// Which half of a Choose One card the next action uses.
    pub choice: Option<usize>,
    pub out: Outcome,
}
impl<'a> Lobby<'a> {
    pub fn new(rules: &'a Rules, cat: &'a Catalog, seed: u64) -> Self {
        Self::with_hero(rules, cat, seed, None)
    }
    /// The same lobby, with a chosen hero for the first seat.
    pub fn with_hero(rules: &'a Rules, cat: &'a Catalog, seed: u64, mine: Option<usize>) -> Self {
        let mut pool = Pool::new(rules, seed);
        let mut types: Vec<u16> = (0..TRIBES.len()).map(|n| 1 << n).collect();
        types.shuffle(&mut pool.rng);
        let tribes: u16 = types[..TYPES].iter().sum();
        let deity = (tribes & tribe_bit("ABERRATION") != 0)
            .then(|| DEITIES[pool.rng.gen_range(0..DEITIES.len())]);
        let players = (0..SEATS)
            .map(|_| {
                let mut p = Player::default();
                pool.with(&mut p, true, |c, p| *p = play::start(rules, tribes, c));
                p.counting = true;
                p
            })
            .collect();
        let teams = std::array::from_fn(|_| Team {
            hp: 30,
            armor: ARMOR,
            first: pool.rng.gen_range(0..2),
            ..Default::default()
        });
        let mut lobby = Self {
            rules,
            cat,
            pool,
            players,
            teams,
            ghost: None,
            deity,
            capped: true,
            spoils: vec![None; SEATS],
            watched: false,
            bouts: vec![],
            choice: None,
            out: Outcome::default(),
        };
        lobby.deal(tribes, mine);
        lobby
    }
    /// Changes a game that has not started yet.
    pub fn twist(&mut self, t: Twist) {
        for team in &mut self.teams {
            team.armor += t.health
        }
        for p in &mut self.players {
            p.rebate = t.rebate;
            p.upgrade = p.upgrade.map(|n| (n - t.rebate).max(0))
        }
    }
    /// Gives everyone a different hero that the engine understands.
    fn deal(&mut self, tribes: u16, mine: Option<usize>) {
        let rules = self.rules;
        let mut from: Vec<usize> = (0..rules.heroes.len())
            .filter(|n| rules.heroes[*n].tribes & !tribes == 0)
            .collect();
        if from.len() < SEATS {
            return;
        }
        from.shuffle(&mut self.pool.rng);
        if let Some(n) = mine.and_then(|m| from.iter().position(|n| *n == m)) {
            from.swap(0, n)
        }
        from.truncate(SEATS);
        for t in 0..TEAMS {
            let armor = [from[t * 2], from[t * 2 + 1]].map(|n| rules.heroes[n].armor);
            self.teams[t].armor = (armor[0] + armor[1] - SHARED).max(0)
        }
        for (seat, n) in from.iter().enumerate() {
            let own = &rules.get(rules.heroes[*n].power).script.power;
            let id = if own.copies {
                rules.heroes[from[seat ^ 1]].power
            } else {
                rules.heroes[*n].power
            };
            self.teams[seat / 2].hp += own.extra_health;
            self.engine(seat, false, |e| e.take_power(id))
        }
        self.out.heroes = from
    }
    fn alive(&self) -> Vec<usize> {
        (0..TEAMS).filter(|t| self.teams[*t].place == 0).collect()
    }
    fn fault(&mut self, seat: usize, what: String) {
        let turn = self.players[seat].turn;
        self.out
            .faults
            .push(format!("Turn {turn} player {}: {what}", seat + 1))
    }
    /// Runs engine code for one player, who shares Health with the partner.
    fn engine<T>(&mut self, seat: usize, new_shop: bool, f: impl FnOnce(&mut Engine) -> T) -> T {
        let rules = self.rules;
        let team = &mut self.teams[seat / 2];
        let p = &mut self.players[seat];
        (p.hp, p.armor) = (team.hp, team.armor);
        let out = self
            .pool
            .with(p, new_shop, |c, p| f(&mut Engine::new(rules, p, c)));
        (team.hp, team.armor) = (p.hp, p.armor);
        out
    }
    /// Hands over what cards gave the partner, who may send something back.
    fn deliver(&mut self, seat: usize) {
        let mut from = seat;
        for _ in 0..8 {
            let gifts = std::mem::take(&mut self.players[from].gifts);
            if gifts.is_empty() {
                return;
            }
            from ^= 1;
            self.engine(from, false, |e| e.accept(&gifts))
        }
        self.players[from].gifts.clear()
    }
    /// One action. A refused action changes nothing.
    pub fn act(&mut self, seat: usize, act: Act) -> Result<(), &'static str> {
        let before = (self.players[seat].clone(), self.teams[seat / 2].clone());
        let passed = match act {
            Act::Pass(id) => {
                if self.players[seat ^ 1].hand.len() >= HAND {
                    return Err("Partner's hand is full");
                }
                self.players[seat]
                    .hand
                    .iter()
                    .find(|u| u.uid == id)
                    .cloned()
            }
            _ => None,
        };
        let choice = self.choice.take();
        let done = self.engine(seat, act == Act::Roll, |e| {
            e.choice = choice;
            e.apply(act)
        });
        if done.is_err() {
            let now = std::mem::replace(&mut self.players[seat], before.0);
            self.pool.hold(&now, 1);
            self.pool.hold(&self.players[seat], -1);
            self.teams[seat / 2] = before.1;
            return done;
        }
        if let Some(mut u) = passed {
            self.engine(seat ^ 1, false, |e| {
                u.uid = e.fresh_uid();
                e.receive(u)
            });
            self.deliver(seat ^ 1)
        }
        self.deliver(seat);
        self.out.actions += 1;
        Ok(())
    }
    /// Both partners take turns until neither wants to do more.
    fn recruit(&mut self, team: usize, brains: &mut [Box<dyn Brain + '_>]) {
        let order = [
            team * 2 + self.teams[team].first,
            team * 2 + (self.teams[team].first ^ 1),
        ];
        for seat in order {
            self.turn(seat, brains[seat].as_mut())
        }
    }
    /// One player acts until there is nothing left to do.
    pub fn turn(&mut self, seat: usize, brain: &mut (dyn Brain + '_)) {
        let team = seat / 2;
        let (mut n, mut refused) = (0, 0);
        // A random player is refused often. That ends the turn, not the game.
        while refused < ACTIONS {
            let me = &mut self.players[seat];
            (me.hp, me.armor) = (self.teams[team].hp, self.teams[team].armor);
            let (me, partner) = (&self.players[seat], &self.players[seat ^ 1]);
            let Some(act) = brain.act(self.rules, me, partner) else {
                break;
            };
            if self.act(seat, act).is_err() {
                refused += 1;
                self.out.refused += 1;
                continue;
            }
            n += 1;
            for s in [seat, seat ^ 1] {
                if let Some(why) = play::broken(self.rules, &self.players[s]) {
                    self.fault(s, format!("{why} after {act:?}"))
                }
            }
            if n > ACTIONS {
                self.fault(seat, format!("More than {ACTIONS} actions"));
                break;
            }
        }
        self.settle(seat)
    }
    /// The turn ends with a choice open. The game picks one by itself.
    pub fn settle(&mut self, seat: usize) {
        while let Some(id) = self.players[seat].choices.first().map(|u| u.uid) {
            if self.act(seat, Act::Pick(id)).is_err() {
                self.pool.hold(&self.players[seat], 1);
                self.players[seat].shut();
                self.pool.hold(&self.players[seat], -1)
            }
        }
    }
    /// Pairs the teams that have waited longest. The ghost is number `TEAMS`.
    fn pairs(&mut self) -> Vec<(usize, usize)> {
        let alive = self.alive();
        let mut all: Vec<Vec<(usize, usize)>> = match alive[..] {
            [a, b, c, d] => vec![
                vec![(a, b), (c, d)],
                vec![(a, c), (b, d)],
                vec![(a, d), (b, c)],
            ],
            [a, b, c] => vec![
                vec![(a, b), (c, TEAMS)],
                vec![(a, c), (b, TEAMS)],
                vec![(b, c), (a, TEAMS)],
            ],
            [a, b] => vec![vec![(a, b)]],
            _ => return vec![],
        };
        all.shuffle(&mut self.pool.rng);
        all.into_iter()
            .min_by_key(|p| p.iter().map(|(a, b)| self.teams[*a].met[*b]).max())
            .unwrap_or_default()
    }
    fn boards(&self, team: usize) -> [Seen; 2] {
        let first = self.teams[team].first;
        [first, first ^ 1].map(|n| {
            seen(
                &self.players[team * 2 + n],
                self.rules,
                self.cat,
                self.deity,
            )
        })
    }
    fn fight(&mut self, a: usize, b: usize, turn: i32) {
        let ours = self.boards(a);
        let theirs = if b == TEAMS {
            match &self.ghost {
                Some(g) => g.clone(),
                None => return,
            }
        } else {
            self.boards(b)
        };
        self.out.fights += 1;
        let end = combat::clash(
            [[&ours[0], &ours[1]], [&theirs[0], &theirs[1]]],
            self.cat,
            &mut self.pool.rng,
        );
        let mut spoils = end.spoils;
        if self.watched {
            self.bouts.push(Bout {
                teams: [a, b],
                boards: [ours, theirs],
                winner: end.winner,
                damage: if self.capped {
                    end.damage.min(DAMAGE_CAP)
                } else {
                    end.damage
                },
            })
        }
        for (n, team) in [a, b].into_iter().enumerate() {
            let other = [b, a][n];
            if team == TEAMS {
                continue;
            }
            self.teams[team].met[other] = turn;
            let result = match end.winner {
                None => Fight::Tie,
                Some(w) if w == n => Fight::Win,
                _ => Fight::Loss,
            };
            if result == Fight::Loss {
                let hit = if self.capped {
                    end.damage.min(DAMAGE_CAP)
                } else {
                    end.damage
                };
                let t = &mut self.teams[team];
                let armor = t.armor.min(hit);
                t.armor -= armor;
                t.hp -= hit - armor;
                for seat in [team * 2, team * 2 + 1] {
                    self.engine(seat, false, |e| e.tally(Count::Damage, hit, 0))
                }
            }
            let first = self.teams[team].first;
            for (k, s) in std::mem::take(&mut spoils[n]).into_iter().enumerate() {
                let seat = team * 2 + (first ^ k);
                self.players[seat].fight = result;
                self.spoils[seat] = Some(s)
            }
        }
    }
    /// Gives places to the teams without Health and returns their minions.
    fn bury(&mut self) {
        let alive = self.alive();
        let mut dead: Vec<usize> = alive
            .iter()
            .copied()
            .filter(|t| self.teams[*t].hp <= 0)
            .collect();
        dead.sort_by_key(|t| self.teams[*t].hp);
        let mut place = alive.len();
        for (n, t) in dead.iter().enumerate() {
            // Equal Health shares the better place.
            let tied = dead[n..]
                .iter()
                .filter(|o| self.teams[**o].hp == self.teams[*t].hp);
            self.teams[*t].place = if n > 0 && self.teams[dead[n - 1]].hp == self.teams[*t].hp {
                self.teams[dead[n - 1]].place
            } else {
                place + 1 - tied.count()
            };
            place -= 1;
            self.ghost = Some(self.boards(*t));
            self.capped = false;
            for seat in [t * 2, t * 2 + 1] {
                let p = std::mem::take(&mut self.players[seat]);
                self.pool.hold(&p, 1)
            }
        }
    }
    /// One full turn. Returns false when the game is over.
    pub fn round(&mut self, brains: &mut [Box<dyn Brain + '_>]) -> bool {
        let r = self.open();
        self.others(&r, None, brains);
        self.close(r)
    }
    /// Opponents are known before anyone recruits.
    pub fn open(&mut self) -> Round {
        let pairs = self.pairs();
        let mut order = self.alive();
        let turn = self.players[order[0] * 2].turn;
        order.shuffle(&mut self.pool.rng);
        Round {
            pairs,
            order,
            turn,
            table: self.table(),
        }
    }
    /// Every team but one recruits.
    pub fn others(&mut self, r: &Round, but: Option<usize>, brains: &mut [Box<dyn Brain + '_>]) {
        let mut table = r.table.clone();
        for t in r.order.iter().filter(|t| Some(**t) != but) {
            table.team = *t;
            table.next = r.against(*t).filter(|n| *n < TEAMS);
            brains[t * 2].table(&table);
            brains[t * 2 + 1].table(&table);
            self.recruit(*t, brains)
        }
    }
    /// The shops close and the teams fight. Returns false when the game is over.
    pub fn close(&mut self, r: Round) -> bool {
        let Round {
            pairs, order, turn, ..
        } = r;
        self.bouts.clear();
        let mut shapes = vec![];
        for seat in order.iter().flat_map(|t| [t * 2, t * 2 + 1]) {
            self.engine(seat, false, |e| e.end_turn());
            self.deliver(seat);
            let p = &self.players[seat];
            shapes.push(Shape {
                seat,
                tier: p.tier,
                minions: p.board.len(),
                stats: p
                    .board
                    .iter()
                    .map(|u| i64::from(u.a) + i64::from(u.h))
                    .sum(),
                cards: p.board.iter().map(|u| (u.id, u.golden)).collect(),
                might: might(self.rules, p).ln(),
            })
        }
        self.out.shapes.push(shapes);
        self.out.turns = turn;
        for (a, b) in pairs {
            self.fight(a, b, turn)
        }
        self.bury();
        let alive = self.alive();
        if alive.len() < 2 || turn >= LAST_TURN {
            for t in &alive {
                let ahead = alive
                    .iter()
                    .filter(|o| self.total(**o) > self.total(*t))
                    .count();
                self.out.places[*t] = ahead + 1
            }
            for (place, t) in self.out.places.iter_mut().zip(&self.teams) {
                if t.place > 0 {
                    *place = t.place
                }
            }
            return false;
        }
        for t in alive {
            self.teams[t].first ^= 1;
            for seat in [t * 2, t * 2 + 1] {
                if let Some(s) = self.spoils[seat].take() {
                    self.engine(seat, false, |e| e.bring_home(&s));
                    self.deliver(seat)
                }
            }
            for seat in [t * 2, t * 2 + 1] {
                let new_shop = !self.players[seat].frozen;
                self.engine(seat, new_shop, |e| e.begin_turn());
                self.deliver(seat);
                if let Some(why) = play::broken(self.rules, &self.players[seat]) {
                    self.fault(seat, why)
                }
            }
        }
        true
    }
    fn table(&self) -> Table {
        let living = |t: usize| self.teams[t].place == 0;
        Table {
            health: std::array::from_fn(|t| if living(t) { self.total(t).max(0) } else { 0 }),
            tiers: std::array::from_fn(|s| self.players[s].tier),
            might: std::array::from_fn(|s| might(self.rules, &self.players[s]).ln()),
            ..Default::default()
        }
    }
    pub fn deity(&self) -> Option<i32> {
        self.deity
    }
    pub fn total(&self, team: usize) -> i32 {
        self.teams[team].hp + self.teams[team].armor
    }
    /// Copies counted from what everyone holds now. Must equal the running count.
    pub fn recount(&self) -> Vec<i32> {
        let mut fresh = Pool::new(self.rules, 0);
        for p in &self.players {
            fresh.hold(p, -1)
        }
        fresh.left
    }
    pub fn counted(&self) -> &[i32] {
        &self.pool.left
    }
}
/// What sets a training game apart from a normal one, the same for every team.
/// Players see both in their Health and in the price of the next upgrade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Twist {
    /// Extra Armor at the start.
    pub health: i32,
    /// Gold off every upgrade.
    pub rebate: i32,
}
/// Plays one game to the end. Seats 1 and 2 are the first team, and so on.
pub fn play(
    rules: &Rules,
    cat: &Catalog,
    brains: &mut [Box<dyn Brain + '_>],
    seed: u64,
    twist: Twist,
) -> Outcome {
    let mut lobby = Lobby::new(rules, cat, seed);
    lobby.twist(twist);
    while lobby.round(brains) {}
    lobby.out
}

/// Plays many games at once. `make` gets a seat and a seed of its own.
pub fn series<'b>(
    rules: &Rules,
    cat: &Catalog,
    games: usize,
    seed: u64,
    make: impl Fn(usize, u64) -> Box<dyn Brain + 'b> + Sync,
) -> Vec<Outcome> {
    use rayon::prelude::*;
    (0..games as u64)
        .into_par_iter()
        .map(|g| {
            let seed = seed.wrapping_add(g.wrapping_mul(1_000_003));
            let mut brains: Vec<_> = (0..SEATS)
                .map(|s| make(s, seed.wrapping_mul(31).wrapping_add(s as u64 + 1)))
                .collect();
            play(rules, cat, &mut brains, seed, Twist::default())
        })
        .collect()
}
