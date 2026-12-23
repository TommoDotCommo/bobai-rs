//! Hero Powers: what their text means and when they may be used.
//!
//! As with every other card, a power is understood completely or not at all.
//! Lobbies only deal heroes whose power is understood.
use super::{engine::*, rules::Rules, script::*, state::*, timewarp::VISITS};
use regex::Regex;

/// When a power may be used, and what it changes without being used.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub per_turn: i32,
    /// Zero has no limit. Also ends a trigger that works once.
    pub per_game: i32,
    pub tier: i32,
    pub turn: i32,
    /// Extra cost after each use.
    pub dearer: i32,
    pub extra_health: i32,
    pub minion_cost: i32,
    pub refresh_cost: i32,
    pub upgrade_extra: i32,
    pub fewer_minions: usize,
    /// The shop freezes at the end of every turn.
    pub freezes: bool,
    /// Two copies make a golden minion, which gives a Tavern Coin.
    pub pairs: bool,
    /// Every third Tavern spell is free.
    pub third_free: bool,
    /// Copies the partner's power.
    pub copies: bool,
    pub arm: Option<Arm>,
    /// Turn and card tier of an extra visit to the Timewarped Tavern.
    pub visit: Option<(i32, i32)>,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            per_turn: 1,
            per_game: 0,
            tier: 0,
            turn: 0,
            dearer: 0,
            extra_health: 0,
            minion_cost: 3,
            refresh_cost: 1,
            upgrade_extra: 0,
            fewer_minions: 0,
            freezes: false,
            pairs: false,
            third_free: false,
            copies: false,
            arm: None,
            visit: None,
        }
    }
}
/// Powers that change the board as a fight starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arm {
    /// The left-most minion gains Windfury, Divine Shield and Taunt.
    Swatter,
    /// The outer minions gain +2/+1 and attack immediately.
    Wingmen,
    /// One minion of each type gains this much per improvement.
    EachType(i32, i32),
}
/// What a "buy" trigger counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bought {
    Cards,
    /// The tiers of all cards added up.
    Tiers,
    Minions(Filter),
}
/// Effects that only Hero Powers have.
#[derive(Clone, Debug, PartialEq)]
pub enum Trick {
    /// A random Golden minion after this many uses.
    Dig(i32),
    Die,
    ThirdCopy,
    Clone,
    StealAll,
    Steal,
    /// Takes a Tavern minion and sets its stats.
    StealAs(i32),
    /// A refresh that includes this many minions from the next tier.
    Higher(usize),
    Reroll,
    /// Grows by one for every turn that has passed.
    GoldByTurn(i32),
    /// Attack equal to the tier on odd turns and Health on even turns.
    Hymn,
    /// A copy of the left-most card in hand.
    CopyFirst,
    /// One more minion of this type in the shop.
    Offer(u16),
    CastRandom,
    /// Remembers the chosen Tier 7 minion, then hands it over.
    Promise,
    Deliver,
    /// The next use costs less.
    Cheaper(i32),
    FirstFree,
    Improve,
    NewType,
    /// Discovers from tier one plus the minions bought this turn.
    BoughtTier,
    /// Different random keywords for one Tavern minion.
    Enchant(usize),
}

fn flat(text: &str) -> String {
    let t = text.replace("[x]", "").replace(['\n', '\u{a0}'], " ");
    let t = Regex::new(r"<[^>]+>").unwrap().replace_all(&t, "");
    let t = Regex::new(r"\s+").unwrap().replace_all(&t, " ");
    t.trim().replace(" .", ".").replace("- most", "-most")
}
/// Removes a note from the text and returns its first number, or zero.
fn note(text: &mut String, pattern: &str) -> Option<i32> {
    let re = Regex::new(pattern).unwrap();
    let c = re.captures(text)?;
    let n = c.get(1).and_then(|x| x.as_str().parse().ok()).unwrap_or(0);
    let range = c.get(0).unwrap().range();
    text.replace_range(range, "");
    *text = text.trim().to_owned();
    Some(n)
}
/// A trigger at the start of a sentence, and the rest of it.
fn lead(s: &str) -> Option<(When, &str)> {
    let cut = |p: &str| {
        let c = Regex::new(p).unwrap().captures(s)?;
        let n = c
            .get(1)
            .map_or(1, |x| count(x.as_str()).unwrap_or(0) as i32);
        let word = c.get(2).map(|x| x.as_str().to_owned());
        Some((n, word, &s[c[0].len()..]))
    };
    if let Some((n, _, rest)) = cut(r"^After you buy (\d+) cards, ") {
        return Some((When::HeroBuys(n, Bought::Cards), rest));
    }
    if let Some((n, _, rest)) = cut(r"^After you buy (\d+) Tiers' worth of cards, ") {
        return Some((When::HeroBuys(n, Bought::Tiers), rest));
    }
    if let Some((n, _, rest)) = cut(r"^After you buy (\d+) Battlecry minions, ") {
        let f = Filter {
            kw: BATTLECRY,
            ..Default::default()
        };
        return Some((When::HeroBuys(n, Bought::Minions(f)), rest));
    }
    if let Some((n, Some(word), rest)) = cut(r"^After you buy (an?|\d+) (\w+), ") {
        let f = Filter {
            tribe: tribe_word(&word)?,
            ..Default::default()
        };
        return Some((When::HeroBuys(n, Bought::Minions(f)), rest));
    }
    if let Some((n, Some(word), rest)) = cut(r"^After you play (\d+) (\w+), ") {
        return Some((When::Plays(n, tribe_word(&word)?), rest));
    }
    type Make = fn(i32) -> When;
    let simple: [(&str, Make); 11] = [
        (r"^After you spend (\d+) Gold, ", When::Spent),
        (r"^After you sell (\d+) minions, ", When::HeroSells),
        (r"^After you sell a minion, ", |_| When::AfterSell),
        (r"^After you upgrade the Tavern, ", |_| When::Levels),
        (r"^After the Tavern is Refreshed, ", |_| When::Refreshed),
        (r"^At the start of every (\d) turns, ", When::EveryStart),
        (r"^At the end of every (\d) turns, ", When::EveryEnd),
        (r"^At the start of your turn, ", |_| When::TurnStart),
        (r"^At the end of your turn, ", |_| When::TurnEnd),
        (r"^After (\d+) friendly minions die, ", When::Deaths),
        (r"^After (\d+) friendly minions attack, ", When::Attacks),
    ];
    simple
        .iter()
        .find_map(|(p, make)| cut(p).map(|(n, _, rest)| (make(n), rest)))
}
/// Sentences that belong to one power.
fn trick(t: &str) -> Option<Vec<Effect>> {
    let one = |t| Some(vec![Effect::Trick(t)]);
    let target = |a, h| Effect::Buff {
        who: Who::Target,
        a,
        h,
        kw: 0,
        until_next: false,
    };
    match t {
        "Dig for a Golden minion" => one(Trick::Dig(4)),
        "Roll a 6-sided die. Gain that much Gold" => one(Trick::Die),
        "If you have two copies of a minion, find the third" => one(Trick::ThirdCopy),
        "summon an exact copy of a friendly minion" => one(Trick::Clone),
        "make a friendly minion Golden" => Some(vec![Effect::Golden]),
        "Steal all cards from the Tavern" => one(Trick::StealAll),
        "Steal a card from the Tavern. Take 2 damage" => {
            Some(vec![Effect::Trick(Trick::Steal), Effect::Hurt(2)])
        }
        "Choose a minion in the Tavern. Set its stats to 2 and add it to your hand" => {
            one(Trick::StealAs(2))
        }
        "Refresh the Tavern. Include two minions from a Tier higher than yours" => {
            one(Trick::Higher(2))
        }
        "Replace a card with a random one of the same Tier" => one(Trick::Reroll),
        "give a minion Attack equal to your Tier" | "give a minion Health equal to your Tier" => {
            Some(vec![target(0, 0), Effect::Trick(Trick::Hymn)])
        }
        "get a plain copy of the left-most card in your hand" => one(Trick::CopyFirst),
        "cast a random Tavern spell" => one(Trick::CastRandom),
        "your next Hero Power costs (1) less" => one(Trick::Cheaper(1)),
        "the first minion you buy each turn is free" => one(Trick::FirstFree),
        "give a random minion in it a random Bonus Keyword, twice" => one(Trick::Enchant(2)),
        "Discover a minion from your Tier" => Some(vec![Effect::Discover(Draw::Minion {
            filter: Filter::default(),
            tier: Tier::Mine,
        })]),
        "Discover a Magnetic Mech" => Some(vec![Effect::Discover(Draw::Minion {
            filter: Filter {
                tribe: tribe_bit("MECHANICAL"),
                kw: MAGNETIC,
                ..Default::default()
            },
            tier: Tier::Any,
        })]),
        "reduce the Cost of upgrading the Tavern by (3)" => Some(vec![Effect::CheaperUpgrade(3)]),
        _ => {
            let c = Regex::new(r"^give your left and right-most minions \+(\d+)/\+(\d+)$")
                .unwrap()
                .captures(t)?;
            Some(vec![Effect::Buff {
                who: Who::Ends,
                a: c[1].parse().ok()?,
                h: c[2].parse().ok()?,
                kw: 0,
                until_next: false,
            }])
        }
    }
}
/// Powers whose whole text is one idea. Returns false when none matches.
fn whole(t: &str, s: &mut Script, find: Lookup) -> bool {
    let on = |when, e: Vec<Effect>| (when, e);
    let all = |a, h| Effect::Tavern {
        filter: Filter::default(),
        a,
        h,
        turn_only: false,
    };
    let l = &mut s.power;
    let re = |p: &str| Regex::new(p).unwrap().captures(t);
    let num = |c: &regex::Captures, n: usize| c[n].parse::<i32>().unwrap_or(0);
    match t {
        "Start the game with 30 extra Health." => l.extra_health = 30,
        "Start of Game: Copy your teammate's Hero Power." => l.copies = true,
        "Minions and Refreshes cost 2 Gold. Upgrading the Tavern costs (1) more." => {
            (l.minion_cost, l.refresh_cost, l.upgrade_extra) = (2, 2, 1)
        }
        "Minions cost (2). The Tavern offers one fewer minion and Freezes at the end of each turn." => {
            (l.minion_cost, l.fewer_minions, l.freezes) = (2, 1, true)
        }
        "You only need 2 copies to make minions Golden. They give Tavern Coins instead of Triple Rewards." => {
            l.pairs = true
        }
        "Every third Tavern spell you buy costs (0)." => l.third_free = true,
        "The first minion you buy each turn is free." => {
            s.on.push(on(When::GameStart, vec![Effect::Trick(Trick::FirstFree)]))
        }
        "Start of Combat: Give your left-most minion Windfury, Divine Shield, and Taunt." => {
            l.arm = Some(Arm::Swatter)
        }
        "Start of Combat: Your left- and right-most minions gain +2/+1 and attack immediately." => {
            l.arm = Some(Arm::Wingmen)
        }
        "Discover a minion of a specific minion type. Swaps type each turn." => {
            let new = vec![Effect::Trick(Trick::NewType)];
            s.on = vec![
                on(When::Play, vec![Effect::Discover(Draw::PowerType)]),
                on(When::GameStart, new.clone()),
                on(When::TurnStart, new),
            ]
        }
        "At the start of the game, Discover a Tier 7 minion to get after you spend 60 Gold." => {
            let seven = Draw::Minion {
                filter: Filter::default(),
                tier: Tier::Is(7),
            };
            l.per_game = 1;
            s.on = vec![
                on(
                    When::GameStart,
                    vec![Effect::Discover(seven), Effect::Trick(Trick::Promise)],
                ),
                on(When::Spent(60), vec![Effect::Trick(Trick::Deliver)]),
            ]
        }
        "Start the game with a 2/2 Amalgam with Venomous and all minion types." => {
            let Some(id) = find("@TB_BaconShop_HP_033t") else {
                return false;
            };
            s.on.push(on(When::GameStart, vec![Effect::Summon(id, 1)]))
        }
        "Discover a Tier 1 minion. (Improved by each minion you've bought this turn!)" => {
            s.on.push(on(When::Play, vec![Effect::Trick(Trick::BoughtTier)]))
        }
        _ => {
            if let Some(c) = re(
                r"^Start of Combat: Give a friendly minion of each type \+(\d+)/\+(\d+)\. \(Improves after you spend (\d+) Gold!\)$",
            ) {
                l.arm = Some(Arm::EachType(num(&c, 1), num(&c, 2)));
                s.on.push(on(
                    When::Spent(num(&c, 3)),
                    vec![Effect::Trick(Trick::Improve)],
                ))
            } else if let Some(c) = re(
                r"^Minions in the Tavern have \+(\d+)/\+(\d+)\. Improves after you buy (\d+) minions\.$",
            ) {
                let e = vec![all(num(&c, 1), num(&c, 2))];
                let any = Bought::Minions(Filter::default());
                s.on = vec![
                    on(When::GameStart, e.clone()),
                    on(When::HeroBuys(num(&c, 3), any), e),
                ]
            } else if let Some(c) = re(
                r"^Your Tavern spells give an extra \+(\d+)/\+(\d+)\. At the start of every (\d) turns, improve this\.$",
            ) {
                let e = vec![Effect::SpellPower(num(&c, 1), num(&c, 2))];
                s.on = vec![
                    on(When::GameStart, e.clone()),
                    on(When::EveryStart(num(&c, 3)), e),
                ]
            } else if let Some(c) = re(
                r"^At end of turn, give a friendly minion \+(\d+)/\+(\d+)\. Repeat \d+ times\. \(Improves each turn!\)$",
            ) {
                let hit = Effect::Buff {
                    who: Who::Random(1, Filter::default()),
                    a: num(&c, 1),
                    h: num(&c, 2),
                    kw: 0,
                    until_next: false,
                };
                s.on.push(on(
                    When::TurnEnd,
                    vec![Effect::Repeat(By::Turns, vec![hit])],
                ))
            } else if let Some(c) = re(r"^On Turn (\d+), visit the (Minor|Major) Timewarp\.$") {
                let tier = VISITS[usize::from(&c[2] == "Major")].1;
                l.visit = Some((num(&c, 1), tier))
            } else if let Some(c) = re(r"^Gain (\d+) Gold\. Increases by 1 each turn\.$") {
                s.on.push(on(
                    When::Play,
                    vec![Effect::Trick(Trick::GoldByTurn(num(&c, 1)))],
                ))
            } else if let Some(c) =
                re(r"^The Tavern offers an extra (\w+) whenever it is Refreshed\.$")
                && let Some(t) = tribe_word(&c[1])
            {
                s.on.push(on(When::Restocked, vec![Effect::Trick(Trick::Offer(t))]))
            } else {
                return false;
            }
        }
    }
    true
}
pub fn compile(text: &str, find: Lookup) -> Script {
    let mut s = Script::default();
    let mut t = flat(text);
    let l = &mut s.power;
    if let Some(n) = note(&mut t, r"\(Unlocks at Tier (\d)\.\)") {
        l.tier = n
    }
    if let Some(n) = note(&mut t, r"\(Unlocks on Turn (\d+)\.\)") {
        l.turn = n
    }
    if note(&mut t, r"\(Twice per turn\.\)|^Twice per turn, ").is_some() {
        l.per_turn = 2
    }
    if note(&mut t, r"\(Once per game\.\)|^Once per game, ").is_some() {
        l.per_game = 1
    }
    if let Some(n) = note(&mut t, r"\((\d+) Wishes left!\)") {
        l.per_game = n
    }
    if note(&mut t, r"Costs \(1\) more after each use\.").is_some() {
        l.dearer = 1
    }
    for p in [
        r"\((\d+) (?:turns |Digs )?left[.!]\)",
        r"\(Swaps to (?:Health|Attack) next turn!\)",
        r"\(Cannot be used again for that many turns!\)",
        r"^Passive\. ",
    ] {
        note(&mut t, p);
    }
    if note(
        &mut t,
        r"Each turn, your next Hero Power costs \(1\) less\.",
    )
    .is_some()
    {
        s.passive.cheaper_power = 1
    }
    if whole(&t, &mut s, find) {
        return s;
    }
    if t.contains("ombat") {
        s.fight_gaps.push(t.clone())
    }
    let body = t.trim_end_matches(['.', '!']);
    if let Some(e) = trick(body) {
        s.on.push((When::Play, e));
        return s;
    }
    if let Some((when, rest)) = lead(body)
        && let Some(e) = trick(rest).or_else(|| effects(rest, find)).or_else(|| {
            // "get Sulfuras" names a card without an article.
            let id = find(rest.strip_prefix("get ")?)?;
            Some(vec![Effect::Get(Draw::Card(id), 1)])
        })
    {
        s.on.push((when, e));
        return s;
    }
    // "Get a Pirate. After you buy a Pirate, your next Hero Power costs (1) less."
    if let Some((first, second)) = body.split_once(". ")
        && let Some((when, rest)) = lead(second)
        && let (Some(a), Some(b)) = (effects(first, find), trick(rest))
    {
        s.on = vec![(When::Play, a), (when, b)];
        return s;
    }
    let mut rest = script_only(&t, find);
    rest.power = s.power;
    rest.passive.cheaper_power = s.passive.cheaper_power;
    rest.fight_gaps.append(&mut s.fight_gaps);
    rest
}
fn script_only(t: &str, find: Lookup) -> Script {
    super::script::compile(t, true, find)
}

/// What a use of this power can be aimed at. Empty when it cannot be used, and
/// a single zero when it needs no target.
pub fn targets(rules: &Rules, p: &Player) -> Vec<i32> {
    aims(rules, p, p.power.as_ref(), p.powered)
}
/// The same for the Hero Power bought in the Timewarped Tavern.
pub fn second_targets(rules: &Rules, p: &Player) -> Vec<i32> {
    aims(rules, p, p.second.as_ref(), p.second_used)
}
fn aims(rules: &Rules, p: &Player, power: Option<&Unit>, used: i32) -> Vec<i32> {
    let Some(u) = power else { return vec![] };
    let script = &rules.get(u.id).script;
    let l = &script.power;
    let ready = p.turn >= l.turn
        && p.tier >= l.tier
        && p.turn >= u.wait
        && used < l.per_turn
        && (l.per_game == 0 || u.mission < l.per_game)
        && p.gold >= u.cost
        && p.choices.is_empty();
    let mut on = script.effects(When::Play).peekable();
    if !ready || on.peek().is_none() {
        return vec![];
    }
    let ids = |row: &[Unit], ok: &dyn Fn(&Unit) -> bool| -> Vec<i32> {
        row.iter().filter(|u| ok(u)).map(|u| u.uid).collect()
    };
    let minion = |u: &Unit| rules.get(u.id).minion();
    let room = p.hand.len() < HAND;
    if script.discards {
        return ids(&p.hand, &|u| !u.locked);
    }
    for e in on {
        let found = match e {
            Effect::Buff { who, .. } if *who == Who::Target => ids(&p.board, &|_| true),
            Effect::Remove => ids(&p.board, &|_| true),
            Effect::Golden => ids(&p.board, &|u| !u.golden && rules.get(u.id).twin.is_some()),
            Effect::Battlecry => ids(&p.board, &|u| rules.get(u.id).kw & BATTLECRY != 0),
            Effect::Imprison | Effect::Trick(Trick::Steal) if room => ids(&p.shop, &|_| true),
            Effect::Trick(Trick::StealAs(_)) if room => ids(&p.shop, &minion),
            Effect::Imprison | Effect::Trick(Trick::Steal | Trick::StealAs(_)) => vec![],
            Effect::StealRandom | Effect::Trick(Trick::StealAll) => {
                if room && p.shop.iter().any(minion) {
                    vec![0]
                } else {
                    vec![]
                }
            }
            Effect::Trick(Trick::Clone) if p.board.len() < BOARD => ids(&p.board, &|_| true),
            Effect::Trick(Trick::Clone) => vec![],
            Effect::Trick(Trick::Reroll) => {
                [ids(&p.shop, &|_| true), ids(&p.board, &|_| true)].concat()
            }
            Effect::Trick(Trick::ThirdCopy) => {
                if room && !pairs(rules, p).is_empty() {
                    vec![0]
                } else {
                    vec![]
                }
            }
            Effect::Get(Draw::LastSpell, _) if p.last_spell.is_none() => vec![],
            Effect::Get(..) if !room => vec![],
            _ => continue,
        };
        return found;
    }
    vec![0]
}
/// Minions this player owns exactly two normal copies of.
fn pairs(rules: &Rules, p: &Player) -> Vec<Id> {
    let mut out: Vec<Id> = p
        .owned()
        .filter(|u| {
            rules.get(u.id).minion()
                && !u.golden
                && rules.get(u.id).twin.is_some()
                && p.owned().filter(|x| x.id == u.id && !x.golden).count() == 2
        })
        .map(|u| u.id)
        .collect();
    out.sort();
    out.dedup();
    out
}

impl Engine<'_> {
    pub(super) fn limits(&self) -> Option<&Limits> {
        let u = self.p.power.as_ref()?;
        Some(&self.rules.get(u.id).script.power)
    }
    /// Whether either Hero Power changes a rule.
    pub(super) fn limit(&self, f: impl Fn(&Limits) -> bool) -> bool {
        let both = self.p.power.iter().chain(&self.p.second);
        both.into_iter()
            .any(|u| f(&self.rules.get(u.id).script.power))
    }
    /// Gives the player a Hero Power at the start of the game.
    pub fn take_power(&mut self, id: Id) {
        self.p.power = Some(Unit {
            id,
            cost: self.rules.get(id).cost,
            ..Default::default()
        });
        let l = self.rules.get(id).script.power.clone();
        self.p.refresh_cost = l.refresh_cost;
        self.p.upgrade = self.p.upgrade.map(|n| n + l.upgrade_extra);
        if l.fewer_minions > 0
            && let Some(n) = (self.p.shop.iter()).position(|u| self.rules.get(u.id).minion())
        {
            self.p.shop.remove(n);
        }
        self.hero(1, |w| (w == When::GameStart).then_some(1));
        // The first shop was there before the power.
        self.hero(1, |w| (w == When::Restocked).then_some(1));
        self.reprice();
        self.triples()
    }
    /// Trades the Hero Power for a new one during the game.
    pub(super) fn swap_power(&mut self, u: Unit) {
        let l = &self.rules.get(u.id).script.power;
        self.p.refresh_cost = l.refresh_cost;
        self.p.powered = 0;
        self.p.power = Some(u)
    }
    /// Tells the Hero Power that something happened. `hears` returns how many
    /// of these events a trigger needs.
    pub(super) fn hero(&mut self, by: i32, hears: impl Fn(When) -> Option<i32>) {
        self.hear(by, &hears);
        if self.p.second.is_some() {
            self.swap_powers();
            self.hear(by, &hears);
            self.swap_powers()
        }
    }
    fn hear(&mut self, by: i32, hears: &impl Fn(When) -> Option<i32>) {
        let Some(id) = self.p.power.as_ref().map(|u| u.id) else {
            return;
        };
        let rules = self.rules;
        let script = &rules.get(id).script;
        let l = &script.power;
        if self.p.turn < l.turn || self.p.tier < l.tier {
            return;
        }
        for (w, e) in &script.on {
            let Some(every) = hears(*w) else { continue };
            // A recording does not show how far a counter is.
            if every > 1 && !self.p.counting {
                continue;
            }
            let Some(u) = &mut self.p.power else { return };
            let mut left = if every > 1 {
                u.n.map_or(every, |n| n.0)
            } else {
                1
            } - by;
            while left <= 0 {
                let Some(u) = self.p.power.as_mut().filter(|u| u.id == id) else {
                    return;
                };
                if every > 1 && l.per_game > 0 {
                    if u.mission >= l.per_game {
                        return;
                    }
                    u.mission += 1
                }
                left += every;
                self.run(e, 0, None, 0, false)
            }
            if every > 1
                && let Some(u) = self.p.power.as_mut().filter(|u| u.id == id)
            {
                u.n = Some((left, u.n.map_or(0, |n| n.1)))
            }
        }
    }
    /// Settles limits and cost after a use.
    pub(super) fn used_power(&mut self) {
        self.p.powered += 1;
        let rules = self.rules;
        let Some(u) = &mut self.p.power else { return };
        let d = rules.get(u.id);
        let falls = d.script.passive.cheaper_power > 0
            || d.script
                .on
                .iter()
                .flat_map(|x| &x.1)
                .any(|e| matches!(e, Effect::Trick(Trick::Cheaper(_))));
        u.mission += 1;
        u.cost += d.script.power.dearer;
        if falls {
            u.cost = d.cost
        }
    }
    pub(super) fn minion_price(&self) -> i32 {
        if self.p.first_free && self.p.bought == 0 {
            0
        } else {
            self.limits().map_or(3, |l| l.minion_cost)
        }
    }
    /// Prices that depend on what this player already bought.
    pub(super) fn reprice(&mut self) {
        let third = self.limits().is_some_and(|l| l.third_free);
        let rules = self.rules;
        let own = |u: &Unit| rules.get(u.id).script.passive;
        let sum = |f: fn(&Passive) -> i32| self.p.board.iter().map(|u| f(&own(u))).sum::<i32>();
        let (stats, cries) = (sum(|p| p.cheap_stats), sum(|p| p.cheap_battlecries));
        let bought = self.p.spells_bought;
        let some = (self.p.board.iter().map(|u| own(u).cheap_spells))
            .filter(|x| x.0 > bought)
            .map(|x| x.1)
            .sum::<i32>();
        let sale = sum(|p| p.cheap_spells.1) + stats + cries > 0;
        let before = std::mem::replace(&mut self.p.priced, sale);
        let price = self.minion_price();
        if !third && !self.p.first_free && price == 3 && !sale && !before {
            return;
        }
        let free = third
            && (self.p.power.as_ref())
                .and_then(|u| u.n)
                .is_some_and(|n| n.0 == 0);
        let off = self.p.discount + some;
        for u in &mut self.p.shop {
            let d = rules.get(u.id);
            if d.minion() {
                let cry = if d.kw & BATTLECRY != 0 { cries } else { 0 };
                u.cost = (price - cry - u.off).max(0)
            } else if free {
                u.cost = 0
            } else {
                let kind = d.spell_stats().map_or(0, |_| stats);
                u.cost = (d.cost - off - kind - u.off).max(0)
            }
        }
    }
    /// Counts one bought card for the powers that care.
    pub(super) fn purchased(&mut self, id: Id, kw: u16) {
        let d = self.rules.get(id);
        self.p.spells_bought += i32::from(!d.minion());
        if d.minion() {
            self.p.bought += 1
        } else if self.limits().is_some_and(|l| l.third_free)
            && let Some(u) = &mut self.p.power
        {
            let left = u.n.map_or(2, |n| n.0);
            u.n = Some((if left == 0 { 2 } else { left - 1 }, 0))
        }
        for what in [Some(Bought::Cards), None] {
            self.hero(1, |w| match w {
                When::HeroBuys(n, b) if Some(b) == what => Some(n),
                When::HeroBuys(n, Bought::Minions(f))
                    if what.is_none() && d.minion() && accepts(&f, d.tribes, kw, d.tier) =>
                {
                    Some(n)
                }
                _ => None,
            })
        }
        self.hero(d.tier, |w| match w {
            When::HeroBuys(n, Bought::Tiers) => Some(n),
            _ => None,
        });
        self.reprice()
    }
    pub(super) fn trick(&mut self, t: &Trick, about: Option<i32>) {
        let rules = self.rules;
        let any = |tier| Draw::Minion {
            filter: Filter::default(),
            tier,
        };
        let in_shop = |e: &Self| e.p.shop.iter().position(|u| Some(u.uid) == about);
        match t {
            Trick::Dig(n) => {
                let Some(u) = &mut self.p.power else { return };
                let left = u.n.map_or(*n, |x| x.0) - 1;
                u.n = Some((if left <= 0 { *n } else { left }, 0));
                if left <= 0 {
                    let options = self.options(any(Tier::Any), None, 0);
                    if let Some(id) = self.draw(&options, Place::Hand) {
                        self.give(rules.get(id).twin.unwrap_or(id))
                    }
                }
            }
            Trick::Die => {
                let n = self.chance.pick(6) as i32 + 1;
                self.p.gold += n;
                let turn = self.p.turn;
                if let Some(u) = &mut self.p.power {
                    u.wait = turn + n + 1
                }
            }
            Trick::ThirdCopy => {
                let from = pairs(rules, self.p);
                if !from.is_empty() {
                    let id = from[self.chance.pick(from.len())];
                    self.give(id)
                }
            }
            Trick::Clone => {
                if let Some(n) = self.p.board.iter().position(|u| Some(u.uid) == about)
                    && self.p.board.len() < BOARD
                {
                    let mut u = self.p.board[n].clone();
                    u.uid = self.fresh_uid();
                    let (uid, tribes) = (u.uid, rules.get(u.id).tribes);
                    self.p.board.insert(n + 1, u);
                    self.filled();
                    self.arrived(uid, tribes);
                    self.triples()
                }
            }
            Trick::StealAll => {
                while self.p.hand.len() < HAND && !self.p.shop.is_empty() {
                    let u = self.p.shop.remove(0);
                    self.receive(u)
                }
            }
            Trick::Steal => {
                if let Some(n) = in_shop(self) {
                    let u = self.p.shop.remove(n);
                    self.receive(u)
                }
            }
            Trick::StealAs(v) => {
                if let Some(n) = in_shop(self) {
                    let mut u = self.p.shop.remove(n);
                    (u.a, u.h) = (*v, *v);
                    self.receive(u)
                }
            }
            Trick::Higher(n) => {
                self.restock();
                let up = self.options(any(Tier::Is((self.p.tier + 1).min(6))), None, 0);
                for slot in (0..self.p.shop.len())
                    .filter(|k| rules.get(self.p.shop[*k].id).minion())
                    .take(*n)
                    .collect::<Vec<_>>()
                {
                    if let Some(id) = self.chance.card(&up, Place::Shop) {
                        self.p.shop[slot] = self.make(id, Place::Shop)
                    }
                }
                self.serve()
            }
            Trick::Reroll => {
                let Some(id) = about.and_then(|t| self.unit(t)).map(|u| u.id) else {
                    return;
                };
                let d = rules.get(id);
                let draw = if d.minion() {
                    any(Tier::Is(d.tier))
                } else {
                    Draw::Spell {
                        tier: Tier::Is(d.tier),
                        cost: None,
                    }
                };
                let mut options = self.options(draw, None, 0);
                options.retain(|x| *x != id);
                if let Some(n) = in_shop(self) {
                    if let Some(new) = self.chance.card(&options, Place::Shop) {
                        self.p.shop[n] = self.make(new, Place::Shop)
                    }
                } else if let Some(n) = about.and_then(|t| self.at(t))
                    && let Some(new) = self.chance.card(&options, Place::Board)
                {
                    self.p.board[n] = self.make(new, Place::Board);
                    self.triples()
                }
            }
            Trick::GoldByTurn(n) => self.p.gold += n + self.p.turn - 1,
            Trick::Hymn => {
                let n = self.p.tier;
                let (a, h) = if self.p.turn % 2 == 1 { (n, 0) } else { (0, n) };
                if let Some(t) = about {
                    self.buff(t, a, h, 0, false)
                }
            }
            Trick::CopyFirst => {
                if let Some(u) = self.p.hand.first() {
                    self.give(u.id)
                }
            }
            Trick::Offer(tribe) => {
                let draw = Draw::Minion {
                    filter: Filter {
                        tribe: *tribe,
                        ..Default::default()
                    },
                    tier: Tier::Any,
                };
                let options = self.options(draw, None, 0);
                self.offer(&options)
            }
            Trick::CastRandom => {
                let spells = Draw::Spell {
                    tier: Tier::Any,
                    cost: None,
                };
                let options = self.options(spells, None, 0);
                if let Some(id) = self.draw(&options, Place::Hand) {
                    let aim = match self.p.board.len() {
                        0 => 0,
                        n => self.p.board[self.chance.pick(n)].uid,
                    };
                    self.effect(&Effect::Cast(id, Who::Target, 1), 0, Some(aim), 0, 0, false)
                }
            }
            Trick::Promise => self.p.pending = Pending::Promise,
            Trick::Deliver => {
                if let Some(id) = self.p.promised.take() {
                    self.give(id)
                }
            }
            Trick::Cheaper(n) => {
                if let Some(u) = &mut self.p.power {
                    u.cost = (u.cost - n).max(0)
                }
            }
            Trick::FirstFree => {
                self.p.first_free = true;
                self.reprice()
            }
            Trick::Improve => {
                if let Some(u) = &mut self.p.power {
                    let n = u.n.unwrap_or_default();
                    u.n = Some((n.0, n.1 + 1))
                }
            }
            Trick::NewType => {
                let now = self.p.power.as_ref().and_then(|u| u.n).map(|n| n.0);
                let types: Vec<i32> = (0..TRIBES.len() as i32)
                    .filter(|n| self.p.tribes & (1 << n) != 0 && Some(*n) != now)
                    .collect();
                if !types.is_empty() {
                    let new = types[self.chance.pick(types.len())];
                    if let Some(u) = &mut self.p.power {
                        u.n = Some((new, 0))
                    }
                }
            }
            Trick::BoughtTier => {
                let tier = Tier::Is((1 + self.p.bought).min(6));
                self.effect(&Effect::Discover(any(tier)), 0, None, 0, 0, false)
            }
            Trick::Enchant(n) => {
                let from: Vec<i32> = (self.p.shop.iter())
                    .filter(|u| rules.get(u.id).minion())
                    .map(|u| u.uid)
                    .collect();
                if !from.is_empty() {
                    let t = from[self.chance.pick(from.len())];
                    let e = Effect::RandomKeyword {
                        who: Who::Target,
                        n: *n,
                        until_next: false,
                    };
                    self.effect(&e, 0, Some(t), 0, 0, false)
                }
            }
        }
    }
}
