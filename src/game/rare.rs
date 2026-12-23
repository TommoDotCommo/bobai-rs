//! Cards of the normal Tavern whose effects need something of their own.
use super::{engine::*, script::*, state::*, timewarp::Extra};

/// What only one or two cards do.
#[derive(Clone, Debug, PartialEq)]
pub enum Rare {
    /// Half the stats of the healthiest Tavern minion for the target.
    HalfBest,
    /// The target's end of turn effects.
    TurnEnd,
    /// Discards what lay next to the card just discarded.
    Neighbors,
    /// Lowers prices in this Tavern, of some cards or of all.
    Cheaper(i32, Option<usize>),
    /// Stats for the next minion bought this turn, which are then multiplied.
    NextBuy(i32, i32, i32),
    /// Sells the target and hands its stats to a random minion.
    Inherit(i32),
    /// Casts the first Tavern spell in hand, on this minion if it can.
    CastFirst(usize),
    /// One of these keywords until next turn.
    OneOf(u16),
    GetGolden(Draw, usize),
    /// The target eats random Tavern minions, for their stats only.
    Devour(usize),
    /// The partner gets the options that are not chosen.
    Share(Draw),
    NewPower,
}
/// What multiplies the numbers of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Per {
    Count(Count),
    /// Tavern spells cast this turn.
    Spells,
    /// Gold spent this turn.
    Spent,
}

/// The Pirate spells. The Druid one only shares their name.
pub(super) fn bounty(name: &str) -> bool {
    name.ends_with(" Bounty") && name != "Forest's Bounty"
}
/// Notes in parentheses that change what a card does.
pub(super) fn note(text: &str, s: &mut Script) -> bool {
    s.per = Some(match text {
        "Improved by each Orc-estra your team has played this game" => {
            Per::Count(Count::Orchestras)
        }
        "Improved by Golden minions you played this game!" => Per::Count(Count::Goldens),
        "Improved by each card you've discarded this game!" => Per::Count(Count::Discards),
        "Improved by Tavern spells you've cast this turn!" => Per::Spells,
        "Improved by each Gold you spent this turn!" => Per::Spent,
        // A copy cast by a minion aims at that minion anyway.
        "targets this if possible" => return true,
        _ => return false,
    });
    true
}
/// Rules that hold while this minion is on the board.
pub(super) fn passive(t: &str, p: &mut Passive) -> bool {
    let times = |w: &str| if w == "twice" { 2 } else { 3 };
    if let Some(c) = re!(r"^Your Bounties cast (twice|three times)$").captures(t) {
        p.bounties = times(&c[1])
    } else if let Some(c) =
        re!(r"^Whenever you Magnetize to a different minion, it also Magnetizes to this( twice)?$")
            .captures(t)
    {
        p.also_magnetic = if c.get(1).is_some() { 2 } else { 1 }
    } else {
        return false;
    }
    true
}
/// Rewrites sentences whose meaning is spread over several places.
pub(super) fn tidy(text: &str) -> String {
    let t = text
        .replace("highest- Health", "highest-Health")
        .replace(", wherever they are.", ".")
        .replace(
            "Discard a card and its neighbors.",
            "Discard a card to discard its neighbors.",
        )
        .replace(
            "Your teammate gets the other options.",
            "Your teammate gets the rest.",
        );
    let t = re!(r"Sell a friendly minion\. Give (double )?its stats to a random friendly minion\.")
        .replace(&t, "Sell a friendly minion to pass on ${1}its stats.");
    let t = re!(r"Whenever you summon an (Undead), ([^.]+)\. \((\+\d+/\+\d+) if it doesn't fit!\)")
        .replace(
            &t,
            "Whenever you summon an $1, $2. Whenever an $1 doesn't fit, gain $3.",
        );
    re!(r"Discover an? ([\w ]+)\. Your teammate gets the rest\.")
        .replace(&t, "Discover and share a $1.")
        .into_owned()
}
pub(super) fn lead(s: &str) -> Option<(When, &str)> {
    if let Some(rest) = s.strip_prefix("After you Magnetize, ") {
        return Some((When::AfterMagnetize, rest));
    }
    if let Some(rest) = s.strip_prefix("Whenever an Undead doesn't fit, ") {
        return Some((When::ExcessOf(tribe_word("Undead")?), rest));
    }
    if let Some(c) = re!(r"^Whenever you summon an? (Beast), ").captures(s) {
        return Some((When::Summoned(tribe_word(&c[1])?), &s[c[0].len()..]));
    }
    type Make = fn(i32) -> When;
    let missions: [(&regex::Regex, Make); 3] = [
        (
            re!(r"^Mission: Once friendly minions gain Bonus Keywords (\d+) times, "),
            When::Keywords,
        ),
        (
            re!(r"^Mission: Once (\d+) spells are cast on this, "),
            When::SpellsOnMe,
        ),
        (
            re!(r"^Mission: Once this reaches (\d+) Attack, "),
            When::Reaches,
        ),
    ];
    for (p, make) in missions {
        if let Some(c) = p.captures(s) {
            return Some((make(c[1].parse().ok()?), &s[c[0].len()..]));
        }
    }
    None
}
pub(super) fn repeat(t: &str) -> Option<By> {
    if t == "Repeat for each different friendly minion type." {
        return Some(By::Types);
    }
    let c = re!(r"^If it's an? (\w+), repeat this\.$").captures(t)?;
    tribe_word(&c[1]).map(By::Target)
}
pub(super) fn draw(t: &str) -> Option<Draw> {
    let number = |c: &regex::Captures| c[1].parse().ok();
    if let Some(c) = re!(r"^random Tier (\d) Tavern spells?$").captures(t) {
        return Some(Draw::Spell {
            tier: Tier::Is(number(&c)?),
            cost: None,
        });
    }
    if let Some(c) = re!(r"^random Tier (\d) cards?$").captures(t) {
        return Some(Draw::Whatever(number(&c)?));
    }
    if re!(r"^random Deathrattle minions?$").is_match(t) {
        return Some(Draw::Minion {
            filter: Filter {
                kw: DEATHRATTLE,
                ..Default::default()
            },
            tier: Tier::Any,
        });
    }
    re!(r"^random minions? of their most common type$")
        .is_match(t)
        .then_some(Draw::CommonType)
}
/// One sentence without its trigger.
pub(super) fn effect(t: &str, find: Lookup) -> Option<Vec<Effect>> {
    let x = |e| Some(vec![Effect::Rare(e)]);
    let num = |c: &regex::Captures, n: usize| c[n].parse::<i32>().ok();
    match t {
        "Give a friendly Elemental half the stats of the highest-Health minion in the Tavern" => {
            return x(Rare::HalfBest);
        }
        "gain the stats of the highest-Health minion in the Tavern" => {
            return Some(vec![Effect::Extra(Extra::GainBest(1))]);
        }
        "discard its neighbors" => return x(Rare::Neighbors),
        "improve this permanently" => return Some(vec![Effect::Improve]),
        "Discover a new Hero Power" => return x(Rare::NewPower),
        "Sell a friendly minion to pass on its stats" => return x(Rare::Inherit(1)),
        "Sell a friendly minion to pass on double its stats" => return x(Rare::Inherit(2)),
        "randomly gain Venomous, Taunt, or Divine Shield until next turn" => {
            return x(Rare::OneOf(VENOMOUS | TAUNT | SHIELD));
        }
        _ => {}
    }
    if let Some(c) = re!(r"^[Gg]ain (.+) permanently$").captures(t) {
        return effects(&format!("gain {}", &c[1]), find);
    }
    if let Some(c) = re!(r"^Give Golden ones another (\S+)$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return Some(vec![Effect::Buff {
            who: Who::Golden,
            a,
            h,
            kw: 0,
            until_next: false,
        }]);
    }
    if let Some(c) = re!(r"^Give (all your \w+) another (\S+)$").captures(t) {
        return effects(&format!("Give {} {}", &c[1], &c[2]), find);
    }
    if let Some(c) = re!(r"^Get an? ([\w ]+?) and an? ([\w ]+)$").captures(t) {
        let one = |n: usize| Some(Effect::Get(Draw::Card(named(&c[n], find)?), 1));
        return Some(vec![one(1)?, one(2)?]);
    }
    if let Some(c) =
        re!(r"^Trigger another friendly minion's end of turn effects( twice)?$").captures(t)
    {
        let times = 1 + usize::from(c.get(1).is_some());
        return Some(vec![Effect::Rare(Rare::TurnEnd); times]);
    }
    if let Some(c) = re!(r"^Gain (\d+) Gold for each discarded$").captures(t) {
        return Some(vec![Effect::PerDiscard(vec![Effect::Gold(num(&c, 1)?)])]);
    }
    if let Some(c) =
        re!(r"^[Rr]educe the [Cc]ost of (?:(\w+) random )?cards in the Tavern by \((\d)\)$")
            .captures(t)
    {
        let some = match c.get(1) {
            Some(w) => Some(count(w.as_str())?),
            None => None,
        };
        return x(Rare::Cheaper(num(&c, 2)?, some));
    }
    if let Some(c) =
        re!(r"^Give the next minion you buy this turn (\S+) and (double|triple) its stats$")
            .captures(t)
    {
        let (a, h) = stats(&c[1])?;
        return x(Rare::NextBuy(a, h, if &c[2] == "double" { 2 } else { 3 }));
    }
    if let Some(c) =
        re!(r"^cast (a|\d) cop(?:y|ies) of the left-most Tavern spell in your hand$").captures(t)
    {
        return x(Rare::CastFirst(count(&c[1])?));
    }
    if let Some(c) = re!(r"^Cast (\d) random Tavern spells$").captures(t) {
        let any = Draw::Spell {
            tier: Tier::Any,
            cost: None,
        };
        return Some(vec![Effect::Extra(Extra::CastDrawn(any)); count(&c[1])?]);
    }
    if let Some(c) = re!(r"^get (a|\d) random Golden (\w+?)s?$").captures(t) {
        let from = super::script::draw(&format!("random {}", &c[2]), find)?;
        return x(Rare::GetGolden(from, count(&c[1])?));
    }
    if let Some(c) =
        re!(r"^It consumes (\d) random minions in the Tavern to gain their stats$").captures(t)
    {
        return x(Rare::Devour(count(&c[1])?));
    }
    let c = re!(r"^Discover and share an? ([\w ]+)$").captures(t)?;
    x(Rare::Share(super::script::draw(&c[1], find)?))
}

impl Engine<'_> {
    pub(super) fn scale(&self, per: Per) -> i32 {
        1 + match per {
            Per::Count(c) => self.p.counts[c as usize],
            Per::Spells => self.p.spells_now,
            Per::Spent => self.p.spent,
        }
    }
    pub(super) fn friendly_types(&self) -> usize {
        let tribes = self.p.board.iter().map(|u| self.rules.get(u.id).tribes);
        // A minion of every type counts as one more.
        let (all, some): (Vec<u16>, Vec<u16>) = tribes.partition(|t| *t == tribe_bit("ALL"));
        let named = some.iter().fold(0, |m, t| m | t).count_ones() as usize;
        (named + all.len()).min(TRIBES.len())
    }
    /// Once, as soon as this minion is strong enough.
    pub(super) fn reached(&mut self, uid: i32) {
        let rules = self.rules;
        let Some(u) = self.unit(uid).filter(|u| !u.done) else {
            return;
        };
        let now = u.a;
        let goal = rules.get(u.id).script.on.iter().find_map(|x| match x.0 {
            When::Reaches(n) if now >= n => Some(x.0),
            _ => None,
        });
        if let Some(when) = goal {
            u.done = true;
            self.trigger(uid, when, None)
        }
    }
    pub(super) fn rare(&mut self, x: &Rare, me: i32, about: Option<i32>, tier: i32) {
        let rules = self.rules;
        let target = about.filter(|t| self.at(*t).is_some());
        match x {
            Rare::HalfBest => {
                let row = self.p.shop.iter().filter(|u| rules.get(u.id).minion());
                let best = row.max_by_key(|u| u.h).map(|u| (u.a, u.h));
                if let (Some(t), Some((a, h))) = (target, best) {
                    self.buff(t, (a + 1) / 2, (h + 1) / 2, 0, false)
                }
            }
            Rare::TurnEnd => {
                if let Some(t) = target.filter(|t| *t != me) {
                    self.minion_ends(t)
                }
            }
            Rare::Neighbors => {
                let at = self.spot;
                for n in [Some(at), at.checked_sub(1)].into_iter().flatten() {
                    if let Some(uid) = self.p.hand.get(n).map(|u| u.uid) {
                        let _ = self.discard(uid);
                    }
                }
            }
            Rare::Cheaper(n, some) => {
                let mut row: Vec<usize> = (0..self.p.shop.len()).collect();
                while some.is_some_and(|k| row.len() > k) {
                    row.remove(self.chance.pick(row.len()));
                }
                for i in row {
                    let u = &mut self.p.shop[i];
                    u.off += n;
                    u.cost = (u.cost - n).max(0)
                }
            }
            Rare::NextBuy(a, h, by) => self.p.next_buy.push((*a, *h, *by)),
            Rare::Inherit(by) => {
                let sold = target.and_then(|t| self.unit(t).cloned());
                if let Some(u) = sold {
                    let _ = self.sell(u.uid);
                    let any = Who::Random(1, Filter::default());
                    for uid in self.targets(any, me, None) {
                        self.buff(uid, u.a * by, u.h * by, 0, false)
                    }
                }
            }
            Rare::CastFirst(times) => {
                let spell = |u: &&Unit| rules.get(u.id).kind == super::rules::Kind::TavernSpell;
                let first = self.p.hand.iter().find(spell).cloned();
                if let Some(u) = first {
                    self.note_gaps(u.id);
                    for _ in 0..*times {
                        self.cast(&u, me)
                    }
                }
            }
            Rare::OneOf(from) => {
                let all: Vec<u16> = (0..16).map(|n| 1 << n).filter(|k| from & k != 0).collect();
                let kw = all[self.chance.pick(all.len())];
                self.buff(me, 0, 0, kw, true)
            }
            Rare::GetGolden(draw, n) => {
                let options = self.options(*draw, None, tier);
                for _ in 0..*n {
                    let id = self.draw(&options, Place::Hand);
                    if let Some(id) = id.and_then(|id| rules.get(id).twin) {
                        self.give(id)
                    }
                }
            }
            Rare::Devour(n) => {
                let Some(t) = target else { return };
                for _ in 0..*n {
                    let shop = 0..self.p.shop.len();
                    let from: Vec<usize> = shop
                        .filter(|n| rules.get(self.p.shop[*n].id).minion())
                        .collect();
                    if !from.is_empty() {
                        let mut food = self.p.shop.remove(from[self.chance.pick(from.len())]);
                        food.kw = 0;
                        self.fed(t, &food)
                    }
                }
            }
            Rare::Share(draw) => {
                self.run(&[Effect::Discover(*draw)], me, None, tier, false);
                self.p.pending = Pending::Share
            }
            Rare::NewPower => {
                let own = self.p.power.as_ref().map(|u| u.id);
                let mut from: Vec<Id> = (rules.heroes.iter())
                    .filter(|h| h.tribes & !self.p.tribes == 0 && Some(h.power) != own)
                    .map(|h| h.power)
                    .collect();
                self.p.choices.clear();
                while self.p.choices.len() < 3 {
                    let Some(id) = self.draw(&from, Place::Choices) else {
                        self.gaps.push("A Hero Power without rules".into());
                        break;
                    };
                    from.retain(|x| *x != id);
                    let mut u = self.make(id, Place::Choices);
                    u.cost = rules.get(id).cost;
                    self.p.choices.push(u)
                }
                self.p.pending = Pending::ToHand
            }
        }
    }
}
