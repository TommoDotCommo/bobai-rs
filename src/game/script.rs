//! Turns printed card text into recruit-phase effects.
//!
//! Compilation is strict. Every sentence must be understood completely, or it is
//! kept as a gap. A card with gaps never counts as modeled.
use super::{
    power::{Bought, Limits, Trick},
    rare::{self, Per, Rare},
    timewarp::{self, Extra},
};
use crate::combat::Cue;
use regex::Regex;
use std::sync::OnceLock;

pub type Id = u16;

macro_rules! bits {
    ($($name:ident = $bit:expr;)*) => { $(pub const $name: u16 = 1 << $bit;)* };
}
bits! {
    TAUNT = 0; SHIELD = 1; REBORN = 2; WINDFURY = 3; VENOMOUS = 4; STEALTH = 5;
    MAGNETIC = 6; RESILIENT = 7; DEATHRATTLE = 8; BATTLECRY = 9;
}
/// The keywords an effect can hand out and a recording can show.
pub const BONUS: u16 = TAUNT | SHIELD | REBORN | WINDFURY | VENOMOUS;

pub const TRIBES: [(&str, &str); 11] = [
    ("BEAST", "Beast"),
    ("DEMON", "Demon"),
    ("DRAGON", "Dragon"),
    ("ELEMENTAL", "Elemental"),
    ("MECHANICAL", "Mech"),
    ("MURLOC", "Murloc"),
    ("NAGA", "Naga"),
    ("PIRATE", "Pirate"),
    ("QUILBOAR", "Quilboar"),
    ("UNDEAD", "Undead"),
    ("ABERRATION", "Aberration"),
];
pub const ANY: u16 = 0;
pub fn tribe_bit(key: &str) -> u16 {
    if key == "ALL" {
        return (1 << TRIBES.len()) - 1;
    }
    TRIBES.iter().position(|t| t.0 == key).map_or(0, |n| 1 << n)
}
/// "Dragon", "Dragons", "minion" and "minions" as a tribe mask.
pub(super) fn tribe_word(word: &str) -> Option<u16> {
    let w = word.trim();
    if matches!(w, "minion" | "minions") {
        return Some(ANY);
    }
    let one = w.strip_suffix('s').unwrap_or(w);
    TRIBES
        .iter()
        .position(|t| t.1 == one || t.1 == w)
        .map(|n| 1 << n)
}
fn keyword(word: &str) -> Option<u16> {
    Some(match word.trim() {
        "Taunt" => TAUNT,
        "Divine Shield" => SHIELD,
        "Reborn" => REBORN,
        "Windfury" => WINDFURY,
        "Venomous" => VENOMOUS,
        "Stealth" => STEALTH,
        "Magnetic" => MAGNETIC,
        "Resilient" => RESILIENT,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    /// Any of these tribes. Zero accepts every minion.
    pub tribe: u16,
    pub kw: u16,
    pub tiers: (i32, i32),
}
impl Default for Filter {
    fn default() -> Self {
        Self {
            tribe: ANY,
            kw: 0,
            tiers: (0, 9),
        }
    }
}
impl Filter {
    fn tribe(tribe: u16) -> Self {
        Self {
            tribe,
            ..Self::default()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// The chosen minion.
    Target,
    Me,
    /// The minion that set off the trigger.
    It,
    All(Filter),
    Others(Filter),
    Adjacent(Filter),
    Random(usize, Filter),
    RandomOther(usize, Filter),
    Leftmost(usize, Filter),
    /// The left-most and the right-most minion.
    Ends,
    Healthiest,
    /// Minions of this type on the board and in hand.
    Everywhere(Filter),
    /// The first minion in hand.
    FirstInHand,
    /// A random minion in hand.
    InHand,
    Golden,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Any,
    Is(i32),
    /// This one or higher.
    From(i32),
    Mine,
    /// Stored on the card when it was created, such as a Triple Reward.
    Card,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    Card(Id),
    Minion {
        filter: Filter,
        tier: Tier,
    },
    Spell {
        tier: Tier,
        cost: Option<i32>,
    },
    /// A minion that shares a type with the target, optionally excluding the same card.
    SameType {
        other: bool,
        tiers: (i32, i32),
    },
    LastSpell,
    /// A Blood Gem that also gives a random keyword.
    KeywordGem,
    /// One tier below the minion that was just removed.
    LowerTier,
    CommonType,
    NewType,
    /// The type a Hero Power shows this turn.
    PowerType,
    /// One of a fixed set of cards whose names end in this word.
    Named(&'static str),
    /// A Tavern spell that raises stats.
    StatSpell,
    /// A Tavern spell of at least this price.
    DearSpell(i32),
    /// Any card of this tier.
    Whatever(i32),
    Timewarped {
        tier: i32,
        cost: i32,
        minion: bool,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Buff {
        who: Who,
        a: i32,
        h: i32,
        kw: u16,
        until_next: bool,
    },
    /// "If it's a Quilboar, also give it Taunt."
    IfTribe {
        tribe: u16,
        kw: u16,
        until_next: bool,
    },
    /// "If it already has Taunt, remove it."
    Toggle(u16),
    DoubleStats,
    Get(Draw, usize),
    Discover(Draw),
    Gold(i32),
    GoldNext(i32),
    MaxGold(i32),
    FreeRefresh(i32),
    SpellPower(i32, i32),
    GemPower(i32, i32),
    /// "Your Beasts have +2/+2 this game (wherever they are)."
    Aura(u16, i32, i32),
    Tavern {
        filter: Filter,
        a: i32,
        h: i32,
        turn_only: bool,
    },
    /// "Give minions of its type in the Tavern +3/+3 this game."
    TavernSameType(i32, i32),
    ShareType(i32, i32),
    Armor(i32),
    Hurt(i32),
    SpellDiscount(i32),
    Gems(Who, usize),
    Cast(Id, Who, usize),
    Summon(Id, usize),
    /// Runs the inner effects again for every match.
    Repeat(By, Vec<Effect>),
    /// "Give your Dragons 'At the end of your turn, gain +2/+2.'"
    Growth(Who, i32, i32),
    /// Attaches a Deathrattle that summons a 1/1 Skeleton to the target.
    Ritual,
    Battlecry,
    Remove,
    /// Sells the target for a multiple of its stats.
    SellAbsorb(i32),
    DiscardAll,
    PerDiscard(Vec<Effect>),
    Rewind,
    /// Gains the stats of the minion that was just eaten.
    Absorb,
    /// Raises this card's own numbers by their printed amount.
    Improve,
    ConsumeBest,
    OtherConsumes,
    BoostSpell(i32, i32),
    Imprison,
    LockIn(i32),
    HurtByTier,
    MagnetizeTo,
    /// Offers minions of a tier. The chosen one replaces the target.
    TurnInto(i32),
    SetStats(i32, i32),
    SecondPower(Id),
    DoubleStolenHealth,
    /// More stats for the target at the next turn start after a win.
    WinBuff(i32, i32),
    /// The rest of this turn follows rules that are not modeled.
    Strange,
    GetTwice(Draw),
    /// Gold next turn after a win, and after a tie.
    Bet(i32, i32),
    /// "End your turn with this at 6 Attack or higher to …"
    IfAttack(i32, Vec<Effect>),
    PassCopies(usize),
    /// "Improve future Growing Oozes."
    ImproveFuture,
    /// The card can be activated again.
    Ready,
    /// Magnetic Satellites with this minion's stats and keywords.
    Satellites(usize, bool),
    GetAndTrigger(Draw, usize),
    EachType(i32, i32),
    /// Happens in the next fight only.
    Combat,
    Refill(Draw),
    RefillHigher,
    StealRandom,
    StealStrongest,
    /// Fodders per refresh, and for how many refreshes.
    Fodder(i32, i32),
    Golden,
    Consume(usize),
    Deity(i32, i32),
    TransformUp,
    /// The partner gets these effects.
    Mate(Vec<Effect>),
    /// "Reduce the Cost of upgrading your Tavern by (1)."
    CheaperUpgrade(i32),
    /// "After the Tavern is Refreshed this game, give a random minion in it +6/+6."
    Gust(i32, i32),
    /// A Lockbox, or this many turns less to wait for the one in hand.
    Lockbox(i32),
    /// Random Bonus Keywords the target does not have yet.
    RandomKeyword {
        who: Who,
        n: usize,
        until_next: bool,
    },
    /// Triggers the Battlecries of these minions.
    Battlecries(Who),
    /// Gives this minion's stats to another one.
    ShareStats(Who),
    GoldenInTavern,
    FixStats(i32, i32),
    /// Only if another minion of this type is on the board.
    IfAnother(u16, Vec<Effect>),
    /// Waits for the start of the next turn.
    NextTurn(Vec<Effect>),
    Tally(Count, i32),
    Trick(Trick),
    Extra(Extra),
    Rare(Rare),
}
/// A number that grows during a game and feeds the stats of some cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    Automata,
    Scribes,
    Damage,
    Passes,
    Discards,
    Battlecries,
    /// Orc-estra Conductors the team has played.
    Orchestras,
    /// Golden minions played.
    Goldens,
}
pub const COUNTS: usize = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    OwnKeywords,
    WarbandKeywords,
    Friendly(Filter),
    Golden,
    /// Once for every turn so far.
    Turns,
    /// Different types on the board.
    Types,
    /// Once more if the target has this type. Repeats the whole card.
    Target(u16),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// A Battlecry, or casting a spell.
    Play,
    Sold,
    TurnEnd,
    TurnStart,
    Activate(i32),
    AfterPlay(u16),
    AfterSell,
    AfterSpell,
    /// "Whenever you cast a spell on this", which comes before the spell.
    SpellOnMe,
    AfterSpellOnMe,
    AfterDiscard,
    CardAdded,
    PlayOrMagnetize(u16),
    /// This card itself was discarded.
    Discarded,
    HeroHurt,
    BoardFull,
    GainKeyword,
    GemOnMe,
    Excess,
    /// The same, for tokens of this type.
    ExcessOf(u16),
    Spent(i32),
    AfterPass,
    FirstPass,
    Consumed,
    Bought(i32),
    AfterBattlecry,
    AfterMagnetize,
    AfterDiscover,
    /// After playing this many minions of a type.
    Plays(i32, u16),
    /// After playing a card up to this tier.
    PlayedLow(i32),
    /// After buying a card up to this price.
    BoughtCheap(i32),
    /// A spell is cast on a friendly minion of this type.
    SpellOn(u16),
    Summoned(u16),
    /// While in hand, after a minion of this type is played.
    PlayedInHand(u16),
    // Only Timewarped cards listen for these.
    PlayedPlain,
    PlayedCard,
    /// After playing a card of at least this tier.
    PlayedHigh(i32),
    AfterAnySpell,
    /// After selling this many minions of a type.
    Sells(i32, u16),
    SoldTier(i32),
    Buys(u16),
    Refreshes(i32),
    Spells(i32),
    /// Once, after this many cards came to hand.
    Collected(i32),
    /// Once, after friendly minions gained this many Bonus Keywords.
    Keywords(i32),
    /// Once, after this many spells were cast on this minion.
    SpellsOnMe(i32),
    /// Once, as soon as this minion has this much Attack.
    Reaches(i32),
    /// This gained stats, or only Attack.
    Gains,
    GainsAttack,
    FriendGainsAttack,
    /// While in hand, after a minion of this type gained stats.
    GainsInHand(u16),
    /// This was Magnetized to another minion.
    Attached,
    // The rest is only for Hero Powers.
    GameStart,
    HeroBuys(i32, Bought),
    HeroSells(i32),
    Levels,
    /// After a refresh the player paid for or got for free.
    Refreshed,
    /// Any new shop, also the one at the start of a turn.
    Restocked,
    EveryStart(i32),
    EveryEnd(i32),
    Deaths(i32),
    Attacks(i32),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Passive {
    pub battlecries: i32,
    pub turn_ends: i32,
    pub spells: i32,
    pub spell_power: (i32, i32),
    pub extra_spells: usize,
    pub sell_after_loss: i32,
    pub costs_health: bool,
    pub cast_when_bought: bool,
    pub no_triple: bool,
    pub always_golden: bool,
    pub free_passes: i32,
    pub magnetic_undead: bool,
    pub cheaper_power: i32,
    pub health_refreshes: i32,
    /// How much less Tavern spells cost that give stats.
    pub cheap_stats: i32,
    pub cheap_battlecries: i32,
    /// How often Bounties cast.
    pub bounties: i32,
    /// Copies of a minion Magnetized elsewhere that this one gets.
    pub also_magnetic: usize,
    /// This many Tavern spells each turn cost this much less.
    pub cheap_spells: (i32, i32),
    /// "Has +4/+2 for each …", which depends on more than the board.
    pub scales: Option<(Count, i32, i32)>,
}
/// Something a card does in a fight that still matters afterwards.
#[derive(Clone, Debug, PartialEq)]
pub struct Aftermath {
    pub cue: Cue,
    /// A mission that needs this many cues and then ends. Zero always works.
    pub mission: i32,
    pub effects: Vec<Effect>,
}
/// Which minions a card may be aimed at, as its text says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aim {
    pub tribes: u16,
    /// The highest tier allowed.
    pub tier: Option<i32>,
    pub friendly: bool,
    pub in_hand: bool,
}
impl Aim {
    /// Nothing if the text names no kind of minion.
    pub fn read(text: &str) -> Option<Self> {
        let kind = |word: &str| TRIBES.iter().find(|t| t.1 == word).map(|t| tribe_bit(t.0));
        let c = re!(
            r"\b(?:[Aa]n?|[Aa]nother)( friendly)? (minion|[A-Z][a-z]+)\b(?: from Tier (\d) or below)?"
        )
        .captures_iter(text)
        .find(|c| &c[2] == "minion" || kind(&c[2]).is_some())?;
        Some(Self {
            tribes: kind(&c[2]).unwrap_or(ANY),
            tier: c.get(3).and_then(|t| t.as_str().parse().ok()),
            friendly: c.get(1).is_some(),
            in_hand: text.contains("in your hand"),
        })
    }
    pub fn fits(&self, d: &super::rules::CardDef) -> bool {
        d.minion()
            && (self.tribes == ANY || d.tribes & self.tribes != 0)
            && self.tier.is_none_or(|t| d.tier <= t)
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub on: Vec<(When, Vec<Effect>)>,
    pub fight: Vec<Aftermath>,
    /// Fight sentences whose lasting part, if any, is unknown.
    pub fight_gaps: Vec<String>,
    /// Alternatives of a Choose One card.
    pub choose: Vec<Vec<Effect>>,
    /// Which minions this may be aimed at.
    pub aim: Aim,
    /// The same for every option of `choose`.
    pub halves: Vec<Aim>,
    /// "Discard a card to …"
    pub discards: bool,
    /// "(Improved by each different Bonus Keyword in your warband!)"
    pub per_keyword: bool,
    /// Its numbers change during the game, so the card's own counters count.
    pub improves: bool,
    /// The first numbers on a card that improves but only acts in fights.
    pub printed: Option<(i32, i32)>,
    /// Its numbers grow by themselves every turn.
    pub ripens: bool,
    /// Its trigger works this often each turn. Zero has no limit.
    pub per_turn: i32,
    /// Its stats are multiplied by one more than this count.
    pub per: Option<Per>,
    pub passive: Passive,
    pub keywords: u16,
    /// Only for Hero Powers.
    pub power: Limits,
    /// Sentences nobody has taught the engine yet.
    pub gaps: Vec<String>,
}
impl Script {
    pub fn effects(&self, when: When) -> impl Iterator<Item = &Effect> {
        self.on
            .iter()
            .filter(move |x| x.0 == when)
            .flat_map(|x| &x.1)
    }
    pub fn activation(&self) -> Option<i32> {
        self.on.iter().find_map(|x| match x.0 {
            When::Activate(n) => Some(n),
            _ => None,
        })
    }
}

pub(super) fn cached(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}
/// A pattern that is compiled once.
macro_rules! re {
    ($p:expr) => {{
        static CELL: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        $crate::game::script::cached(&CELL, $p)
    }};
}
pub(super) use re;
/// Plain text without markup, plus the parenthesized notes that change behavior.
pub fn clean(text: &str) -> (String, Vec<String>) {
    let t = text.replace("[x]", "").replace(['\n', '\u{a0}'], " ");
    let t = re!(r"<[^>]+>").replace_all(&t, "");
    let t = re!(r"\s+").replace_all(&t, " ");
    let mut notes = vec![];
    let t = re!(r"\s*\(([^()]*[^()\d][^()]*)\)\.?").replace_all(&t, |c: &regex::Captures| {
        let note = c[1].trim().to_owned();
        let kept = if c[0].ends_with('.') { "." } else { "" };
        if !harmless(&note) {
            notes.push(note)
        }
        kept.to_owned()
    });
    (t.trim().replace(" .", ".").replace(" ,", ","), notes)
}
fn harmless(note: &str) -> bool {
    note.starts_with("wherever")
        || note.ends_with("left!")
        || note.starts_with("Unlocks on")
        || note.starts_with("targeting it")
        || note == "Once per turn."
        || note.contains("tripled")
        || note == "except this minion's"
        || note.starts_with("Improved by each different Bonus Keyword")
}
pub(super) fn count(word: &str) -> Option<usize> {
    Some(match word.to_lowercase().as_str() {
        "a" | "an" | "one" | "another" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "ten" => 10,
        w => w.parse().ok()?,
    })
}
/// "+2/+1", "+4 Attack", "+3 Health".
pub(super) fn stats(text: &str) -> Option<(i32, i32)> {
    if let Some(c) = re!(r"^\+(\d+)/\+(\d+)$").captures(text) {
        return Some((c[1].parse().ok()?, c[2].parse().ok()?));
    }
    let c = re!(r"^\+(\d+) (Attack|Health)$").captures(text)?;
    let n = c[1].parse().ok()?;
    Some(if &c[2] == "Attack" { (n, 0) } else { (0, n) })
}
/// Stats and keywords such as "+7/+7 and Taunt", "+1/+1 and Reborn" or "Taunt".
fn grant(text: &str) -> Option<(i32, i32, u16)> {
    let mut out = (0, 0, 0);
    for part in text.split(" and ").flat_map(|x| x.split(", ")) {
        if let Some((a, h)) = stats(part.trim()) {
            out.0 += a;
            out.1 += h
        } else {
            out.2 |= keyword(part)? & BONUS
        }
    }
    (out != (0, 0, 0)).then_some(out)
}
fn who(text: &str) -> Option<Who> {
    let t = text.trim();
    let tribe = |w: &str| tribe_word(w).map(Filter::tribe);
    if matches!(t, "this" | "this minion") {
        return Some(Who::Me);
    }
    if t == "it" {
        return Some(Who::It);
    }
    if t == "your left-most minion" {
        return Some(Who::Leftmost(1, Filter::default()));
    }
    if t == "the left-most minion in your hand" {
        return Some(Who::FirstInHand);
    }
    if t == "a minion in your hand" {
        return Some(Who::InHand);
    }
    if let Some(c) = re!(r"^(\w+) in your hand and board$").captures(t) {
        return Some(Who::Everywhere(tribe(&c[1])?));
    }
    if t == "your highest-Health minion" {
        return Some(Who::Healthiest);
    }
    if t == "all friendly minions" {
        return Some(Who::All(Filter::default()));
    }
    if t == "adjacent minions" {
        return Some(Who::Adjacent(Filter::default()));
    }
    if let Some(w) = t.strip_prefix("adjacent ") {
        return Some(Who::Adjacent(tribe(w)?));
    }
    if let Some(w) = t.strip_prefix("your minions with ") {
        return Some(Who::All(Filter {
            kw: keyword(w)?,
            ..Default::default()
        }));
    }
    if let Some(w) = t
        .strip_prefix("your other ")
        .or_else(|| t.strip_prefix("all your other "))
    {
        return Some(Who::Others(tribe(w)?));
    }
    if t == "your left-most Aberration" {
        return Some(Who::Leftmost(1, tribe("Aberration")?));
    }
    if let Some(c) = re!(r"^your (\d+) left-most (\w+)$").captures(t) {
        return Some(Who::Leftmost(c[1].parse().ok()?, tribe(&c[2])?));
    }
    if let Some(w) = t
        .strip_prefix("all your ")
        .or_else(|| t.strip_prefix("your "))
    {
        return Some(Who::All(tribe(w)?));
    }
    if let Some(c) = re!(r"^(\w+) (?:random )?friendly minions$").captures(t) {
        return Some(Who::Random(count(&c[1])?, Filter::default()));
    }
    if let Some(c) = re!(r"^a random friendly (\w+)$").captures(t) {
        return Some(Who::Random(1, tribe(&c[1])?));
    }
    if let Some(c) = re!(r"^a different friendly (\w+)$").captures(t) {
        return Some(Who::RandomOther(1, tribe(&c[1])?));
    }
    let c = re!(r"^(?:an?|another)(?: friendly)? (\w+)$").captures(t)?;
    tribe_word(&c[1]).map(|_| Who::Target)
}
/// Singular forms of a card name written in the plural.
fn names(text: &str) -> Vec<String> {
    let mut out = vec![text.to_owned()];
    if let Some(x) = text.strip_suffix("ies") {
        out.push(format!("{x}y"))
    }
    if let Some(x) = text.strip_suffix("es") {
        out.push(x.into())
    }
    if let Some(x) = text.strip_suffix('s') {
        out.push(x.into())
    }
    out
}
pub type Lookup<'a> = &'a dyn Fn(&str) -> Option<Id>;

pub(super) fn named(text: &str, find: Lookup) -> Option<Id> {
    names(text.trim()).iter().find_map(|n| find(n))
}
fn gem(text: &str, find: Lookup) -> Option<Id> {
    let c = re!(r"^Blood Gems? that (?:also )?gives? (?:a )?Quilboar (.+)$").captures(text)?;
    find(match &c[1] {
        "Taunt" => "@BG20_GEM_Taunt",
        "Reborn" => "@BG20_GEM_Reborn",
        "Divine Shield" => "@BG20_GEM_DivineShield",
        _ => return None,
    })
}
pub(super) fn draw(text: &str, find: Lookup) -> Option<Draw> {
    common_draw(text, find)
        .or_else(|| timewarp::draw(text.trim(), find))
        .or_else(|| rare::draw(text.trim()))
}
fn common_draw(text: &str, find: Lookup) -> Option<Draw> {
    let t = text.trim();
    let minion = |tribe: &str, tier| {
        Some(Draw::Minion {
            filter: Filter::tribe(tribe_word(tribe)?),
            tier,
        })
    };
    if let Some(c) = re!(r"^random (\d)-Cost Tavern spells?$").captures(t) {
        return Some(Draw::Spell {
            tier: Tier::Any,
            cost: Some(c[1].parse().ok()?),
        });
    }
    if matches!(
        t,
        "random Tavern spell" | "random Tavern spells" | "Tavern spell"
    ) {
        return Some(Draw::Spell {
            tier: Tier::Any,
            cost: None,
        });
    }
    if t == "Tavern spell of your Tier" {
        return Some(Draw::Spell {
            tier: Tier::Mine,
            cost: None,
        });
    }
    if re!(r"^random Chromadrakes?$").is_match(t) {
        return Some(Draw::Named("Chromadrake"));
    }
    if re!(r"^random Elemental Invocations?$").is_match(t) {
        return Some(Draw::Named("Invocation"));
    }
    if re!(r"^random Magnetic Mechs?$").is_match(t) {
        return Some(Draw::Minion {
            filter: Filter {
                tribe: tribe_word("Mech")?,
                kw: MAGNETIC,
                ..Default::default()
            },
            tier: Tier::Any,
        });
    }
    if re!(r"^random Bount(?:y|ies)$").is_match(t) {
        return Some(Draw::Named("Bounty"));
    }
    if let Some(c) = re!(r"^(Deathrattle|Battlecry) minion$").captures(t) {
        let kw = if &c[1] == "Battlecry" {
            BATTLECRY
        } else {
            DEATHRATTLE
        };
        return Some(Draw::Minion {
            filter: Filter {
                kw,
                ..Default::default()
            },
            tier: Tier::Any,
        });
    }
    if matches!(
        t,
        "minion of your most common type" | "random minion of your most common type"
    ) {
        return Some(Draw::CommonType);
    }
    if t == "minion of a type you don't control" {
        return Some(Draw::NewType);
    }
    if matches!(
        t,
        "different minion of the same type" | "minion of the same type"
    ) {
        return Some(Draw::SameType {
            other: t.starts_with("different"),
            tiers: (0, 0),
        });
    }
    if t == "random minion of the same type from Tiers 4, 5, and 6" {
        return Some(Draw::SameType {
            other: false,
            tiers: (4, 6),
        });
    }
    if t == "copy of the last Tavern spell you cast" {
        return Some(Draw::LastSpell);
    }
    if t == "minion from Tier 0" {
        return minion("minion", Tier::Card);
    }
    if t == "minion of your Tier" || t == "random minion of your Tier" {
        return minion("minion", Tier::Mine);
    }
    if re!(r"^Blood Gems? that gives? a Quilboar Taunt, Divine Shield, or Reborn$").is_match(t) {
        return Some(Draw::KeywordGem);
    }
    if let Some(c) = re!(r"^(?:random )?Tier (\d) (\w+)$").captures(t) {
        return minion(&c[2], Tier::Is(c[1].parse().ok()?));
    }
    if let Some(c) = re!(r"^(?:random )?(\w+)$").captures(t)
        && let Some(d) = minion(&c[1], Tier::Any)
    {
        return Some(d);
    }
    gem(t, find).or_else(|| named(t, find)).map(Draw::Card)
}
/// One sentence without its trigger.
fn effect(text: &str, find: Lookup) -> Option<Vec<Effect>> {
    let t = text.trim().trim_end_matches('.').trim();
    common(t, find)
        .or_else(|| timewarp::effect(t, find))
        .or_else(|| rare::effect(t, find))
}
fn common(text: &str, find: Lookup) -> Option<Vec<Effect>> {
    let t = text.trim().trim_end_matches('.').trim();
    let one = |e| Some(vec![e]);
    let num = |s: &str| s.parse::<i32>().ok();
    if let Some(e) = team(t, find) {
        return Some(e);
    }
    if let Some(e) = growth(t, find) {
        return Some(e);
    }
    // "Get X. Get Y" style pairs joined by "and".
    if let Some(c) = re!(r"^[Gg]ain (\d+) Gold$").captures(t) {
        return one(Effect::Gold(num(&c[1])?));
    }
    if let Some(c) = re!(r"^[Gg]ain (\d+) Gold next turn$").captures(t) {
        return one(Effect::GoldNext(num(&c[1])?));
    }
    if let Some(c) = re!(r"^[Ii]ncrease your (?:team's )?maximum Gold by \(?(\d+)\)?$").captures(t)
    {
        return one(Effect::MaxGold(num(&c[1])?));
    }
    if let Some(c) = re!(r"^[Gg]ain (\w+) free Refresh(?:es)?$").captures(t) {
        return one(Effect::FreeRefresh(count(&c[1])? as i32));
    }
    if let Some(c) = re!(r"^Set your Armor to (\d+)$").captures(t) {
        return one(Effect::Armor(num(&c[1])?));
    }
    if let Some(c) = re!(r"^[Dd]eal (\d+) damage to your hero$").captures(t) {
        return one(Effect::Hurt(num(&c[1])?));
    }
    if let Some(c) = re!(r"^[Tt]he next Tavern spell you buy costs \((\d+)\) less$").captures(t) {
        return one(Effect::SpellDiscount(num(&c[1])?));
    }
    if let Some(c) = re!(r"^[Yy]our Tavern spells give an extra (.+) this game$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return one(Effect::SpellPower(a, h));
    }
    if let Some(c) = re!(r"^[Yy]our Blood Gems give an extra (.+) this game$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return one(Effect::GemPower(a, h));
    }
    if let Some(c) = re!(r"^[Yy]our (\w+) have (.+) this game$").captures(t) {
        let (a, h) = stats(&c[2])?;
        return one(Effect::Aura(tribe_word(&c[1])?, a, h));
    }
    if let Some(c) = re!(r"^[Gg]ive your (\w+) (.+) this game$").captures(t) {
        let (a, h) = stats(&c[2])?;
        return one(Effect::Aura(tribe_word(&c[1])?, a, h));
    }
    if let Some(c) = re!(
        r"^[Gg]ive (\w+) in the Tavern(?: from Tier (\d) and below)? (\S+)(?: this (game|turn))?$"
    )
    .captures(t)
    {
        let (a, h) = stats(&c[3])?;
        let mut filter = Filter::tribe(tribe_word(&c[1])?);
        if let Some(n) = c.get(2) {
            filter.tiers.1 = num(n.as_str())?
        }
        return one(Effect::Tavern {
            filter,
            a,
            h,
            turn_only: c.get(4).is_none_or(|x| x.as_str() == "turn"),
        });
    }
    if let Some(c) = re!(r"^Minions in your (?:team's )?Taverns? have (\S+) this game$").captures(t)
    {
        let (a, h) = stats(&c[1])?;
        return one(Effect::Tavern {
            filter: Filter::default(),
            a,
            h,
            turn_only: false,
        });
    }
    if let Some(c) = re!(r"^[Gg]ive minions of its type in the Tavern (\S+) this game$").captures(t)
    {
        let (a, h) = stats(&c[1])?;
        return one(Effect::TavernSameType(a, h));
    }
    if let Some(c) = re!(r"^Give all minions that share a type with it (\S+)$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return one(Effect::ShareType(a, h));
    }
    if let Some(c) = re!(r"^[Gg]ive your Deity (\S+)$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return one(Effect::Deity(a, h));
    }
    if let Some(c) = re!(r"^[Gg]ive your minions and Deity (\S+)$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return Some(vec![
            Effect::Buff {
                who: Who::All(Filter::default()),
                a,
                h,
                kw: 0,
                until_next: false,
            },
            Effect::Deity(a, h),
        ]);
    }
    if let Some(c) = re!(r"^[Gg]ive this and your Deity (\S+)$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return Some(vec![
            Effect::Buff {
                who: Who::Me,
                a,
                h,
                kw: 0,
                until_next: false,
            },
            Effect::Deity(a, h),
        ]);
    }
    if let Some(c) = re!(r"^Give a minion (\S+), then double its stats$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return Some(vec![
            Effect::Buff {
                who: Who::Target,
                a,
                h,
                kw: 0,
                until_next: false,
            },
            Effect::DoubleStats,
        ]);
    }
    if let Some(c) = re!(r"^If it's an? (\w+), also give it (.+?)( until next turn)?$").captures(t)
    {
        return one(Effect::IfTribe {
            tribe: tribe_word(&c[1])?,
            kw: keyword(&c[2])?,
            until_next: c.get(3).is_some(),
        });
    }
    if let Some(c) = re!(r"^If it already has (.+), remove it$").captures(t) {
        return one(Effect::Toggle(keyword(&c[1])?));
    }
    if let Some(c) = re!(r"^[Tt]his plays (an?|two|\d+) Blood Gems? on (.+)$").captures(t) {
        let target = match &c[2] {
            "itself" => Who::Me,
            "a minion" | "another minion" => Who::Target,
            w => who(w)?,
        };
        return one(Effect::Gems(target, count(&c[1])?));
    }
    if let Some(c) =
        re!(r"^[Aa]dd (an?|two|\d+) Fodders? to your next (?:(\d+) )?Refresh(?:es)?$").captures(t)
    {
        let turns = c.get(2).map_or(Some(1), |x| num(x.as_str()))?;
        return one(Effect::Fodder(count(&c[1])? as i32, turns));
    }
    if let Some(c) = re!(r"^[Cc]ast (.+?)(?: on (.+?))?( twice)?$").captures(t) {
        let target = match c.get(2) {
            None => Who::Me,
            Some(w) if w.as_str() == "a friendly minion" => Who::Target,
            Some(w) => who(w.as_str())?,
        };
        let times = 1 + usize::from(c.get(3).is_some());
        return one(Effect::Cast(named(&c[1], find)?, target, times));
    }
    if let Some(c) =
        re!(r"^([Ss]ummon|[Gg]et) (an?|\w+) (\d+)/(\d+) (?:Golden )?([A-Z][\w' -]*?)$").captures(t)
    {
        let n = count(&c[2])?;
        let id = names(c[5].split_whitespace().last()?)
            .iter()
            .find_map(|w| find(&format!("#{}/{} {w}", &c[3], &c[4])))?;
        return one(if c[1].eq_ignore_ascii_case("summon") {
            Effect::Summon(id, n)
        } else {
            Effect::Get(Draw::Card(id), n)
        });
    }
    if let Some(e) = special(t, find) {
        return Some(e);
    }
    if t == "Get all 4 Elemental Invocations" {
        return ["Air", "Water", "Earth", "Fire"]
            .iter()
            .map(|n| find(&format!("Invocation of {n}")).map(|id| Effect::Get(Draw::Card(id), 1)))
            .collect();
    }
    if let Some(c) = re!(r"^[Gg]et (an?|two|three|\d+) (?:copies of )?(.+)$").captures(t) {
        return one(Effect::Get(draw(&c[2], find)?, count(&c[1])?));
    }
    if let Some(w) = ["Discover a ", "Discover an ", "discover a ", "discover an "]
        .iter()
        .find_map(|p| t.strip_prefix(p))
    {
        return one(Effect::Discover(draw(w, find)?));
    }
    if t == "Steal a random minion from the Tavern" {
        return one(Effect::StealRandom);
    }
    if t == "Steal the highest-Attack minion in the Tavern" {
        return one(Effect::StealStrongest);
    }
    if t == "Refresh the Tavern with minions of its type" {
        return one(Effect::Refill(Draw::SameType {
            other: false,
            tiers: (0, 0),
        }));
    }
    if t == "Refresh the Tavern with Tavern spells" {
        return one(Effect::Refill(Draw::Spell {
            tier: Tier::Any,
            cost: None,
        }));
    }
    if t == "Replace all cards in the Tavern with ones of a Tier higher" {
        return one(Effect::RefillHigher);
    }
    if t == "Make it Golden" {
        return one(Effect::Golden);
    }
    if let Some(c) =
        re!(r"^It consumes (\d+) random Tavern minions? to gain their stats and Bonus Keywords$")
            .captures(t)
    {
        return one(Effect::Consume(c[1].parse().ok()?));
    }
    if t == "Transform it into a random minion of a higher Tier" {
        return one(Effect::TransformUp);
    }
    if matches!(
        t,
        "Choose a minion"
            | "Choose a friendly Demon"
            | "It keeps its stats"
            | "Choose a friendly minion"
            | "Choose another friendly minion"
            | "Choose a friendly Mech"
            | "Choose a Tavern spell in your hand that gives stats"
    ) || re!(r"^Choose a friendly minion from Tier \d or below$").is_match(t)
    {
        return Some(vec![]);
    }
    if let Some(c) = re!(r"^[Gg]ain (.+)$").captures(t) {
        let (a, h, kw) = grant(&c[1])?;
        return one(Effect::Buff {
            who: Who::Me,
            a,
            h,
            kw,
            until_next: false,
        });
    }
    // The split between target and stats is the first "+" or keyword.
    let c = re!(
        r"^[Gg]ive (.+?) ((?:\+\d|Taunt|Reborn|Windfury|Divine Shield|Venomous).*?)( until next turn| permanently)?$"
    )
    .captures(t)?;
    let target = who(&c[1])?;
    let (a, h, kw) = grant(&c[2])?;
    one(Effect::Buff {
        who: target,
        a,
        h,
        kw,
        until_next: c.get(3).is_some_and(|x| x.as_str().contains("until")),
    })
}
/// Effects that reach the partner.
fn team(t: &str, find: Lookup) -> Option<Vec<Effect>> {
    if let Some(r) = re!(r"^[Yy]ou and your teammate each (.+)$").captures(t) {
        let e = effect(&r[1], find)?;
        return Some([e.clone(), vec![Effect::Mate(e)]].concat());
    }
    if let Some(c) = re!(r"^[Yy]our teammate (get|gain)s (.+)$").captures(t) {
        return Some(vec![Effect::Mate(effect(
            &format!("{} {}", &c[1], &c[2]),
            find,
        )?)]);
    }
    if let Some(c) = re!(r"^[Gg]ive your teammate's minions (.+)$").captures(t) {
        return Some(vec![Effect::Mate(effect(
            &format!("give your minions {}", &c[1]),
            find,
        )?)]);
    }
    if let Some(c) = re!(r"^[Gg]ive a minion in your teammate's warband (.+)$").captures(t) {
        let e = effect(&format!("give a random friendly minion {}", &c[1]), find)?;
        return Some(vec![Effect::Mate(e)]);
    }
    if t == "this plays a Blood Gem on all your teammate's minions" {
        let all = Who::All(Filter::default());
        return Some(vec![Effect::Mate(vec![Effect::Gems(all, 1)])]);
    }
    if let Some(c) =
        re!(r"^[Rr]educe the Cost of upgrading your team's Taverns by \((\d)\)$").captures(t)
    {
        let e = Effect::CheaperUpgrade(c[1].parse().ok()?);
        return Some(vec![e.clone(), Effect::Mate(vec![e])]);
    }
    if let Some(c) = re!(r"^[Gg]ive your team's Deities (\S+)$").captures(t) {
        let (a, h) = stats(&c[1])?;
        let e = Effect::Deity(a, h);
        return Some(vec![e.clone(), Effect::Mate(vec![e])]);
    }
    let c = re!(r"^Minions in your team's Taverns have (\S+) this game$").captures(t)?;
    let (a, h) = stats(&c[1])?;
    let e = Effect::Tavern {
        filter: Filter::default(),
        a,
        h,
        turn_only: false,
    };
    Some(vec![e.clone(), Effect::Mate(vec![e])])
}
/// Effects that make a warband grow over many turns.
fn growth(t: &str, find: Lookup) -> Option<Vec<Effect>> {
    let one = |e| Some(vec![e]);
    if let Some(c) =
        re!(r"^After the Tavern is Refreshed this game, give a random minion in it (\S+)$")
            .captures(t)
    {
        let (a, h) = stats(&c[1])?;
        return one(Effect::Gust(a, h));
    }
    if t == "Get a Lockbox" {
        return one(Effect::Lockbox(1));
    }
    if let Some(c) = re!(r"^[Gg]ive a friendly minion of each type (\+\d+/\+\d+)(?: permanently)?( and improve this)?$").captures(t) {
        let (a, h) = stats(&c[1])?;
        let mut e = vec![Effect::EachType(a, h)];
        if c.get(2).is_some() {
            e.push(Effect::Improve)
        }
        return Some(e);
    }
    if let Some(c) =
        re!(r"^[Gg]ain (?:(\+\d+/\+\d+) and )?a random Bonus Keyword( until next turn)?$")
            .captures(t)
    {
        let mut e = vec![];
        if let Some(v) = c.get(1) {
            let (a, h) = stats(v.as_str())?;
            e.push(Effect::Buff {
                who: Who::Me,
                a,
                h,
                kw: 0,
                until_next: false,
            })
        }
        e.push(Effect::RandomKeyword {
            who: Who::Me,
            n: 1,
            until_next: c.get(2).is_some(),
        });
        return Some(e);
    }
    if let Some(c) =
        re!(r"^Give another minion (\d) random Bonus Keywords until next turn$").captures(t)
    {
        return one(Effect::RandomKeyword {
            who: Who::Target,
            n: c[1].parse().ok()?,
            until_next: true,
        });
    }
    if t == "trigger the Battlecries of adjacent minions" {
        return one(Effect::Battlecries(Who::Adjacent(Filter::default())));
    }
    if t == "give this minion's stats to the left-most minion in your hand" {
        return one(Effect::ShareStats(Who::FirstInHand));
    }
    if re!(r"^Make a friendly minion from Tier \d or below Golden$").is_match(t) {
        return one(Effect::Golden);
    }
    if t == "Make a random minion in the Tavern Golden" {
        return one(Effect::GoldenInTavern);
    }
    if let Some(c) = re!(r"^Set a minion's stats to (\d+)/(\d+)$").captures(t) {
        return one(Effect::FixStats(c[1].parse().ok()?, c[2].parse().ok()?));
    }
    if let Some(c) = re!(r"^If you control another (\w+), (.+)$").captures(t) {
        return one(Effect::IfAnother(tribe_word(&c[1])?, effect(&c[2], find)?));
    }
    if let Some(c) = re!(r"^At the start of your next turn, (.+)$").captures(t) {
        return one(Effect::NextTurn(effects(&c[1], find)?));
    }
    None
}
/// Sentences that only a few cards use.
fn special(t: &str, find: Lookup) -> Option<Vec<Effect>> {
    let num = |s: &str| s.parse::<i32>().ok();
    let e = match t {
        "Trigger a friendly minion's Battlecry" => Effect::Battlecry,
        "Remove a friendly minion" => Effect::Remove,
        "Discover one from a Tier lower to get" => Effect::Discover(Draw::LowerTier),
        "Sell a friendly minion to gain its Bonus Keywords and stats" => Effect::SellAbsorb(1),
        "Discard all cards in your hand" => Effect::DiscardAll,
        "rewind it" => Effect::Rewind,
        "improve this" | "Improve this" => Effect::Improve,
        "Improve future Growing Oozes" | "Improve your future Ballers" => Effect::ImproveFuture,
        "refresh this" => Effect::Ready,
        "this gains its stats" => Effect::Absorb,
        "it casts Misplaced Tea Set" => Effect::Cast(find("Misplaced Tea Set")?, Who::Me, 1),
        "Give a friendly minion of each type +3/+3" => Effect::EachType(3, 3),
        "get 2 Magnetic Satellites with this minion's Bonus Keywords and stats" => {
            Effect::Satellites(2, false)
        }
        "get 2 Golden Magnetic Satellites with this minion's Bonus Keywords and stats" => {
            Effect::Satellites(2, true)
        }
        "get a random Chromadrake and trigger its Battlecry" => {
            Effect::GetAndTrigger(Draw::Named("Chromadrake"), 1)
        }
        "get 2 random Chromadrakes and trigger their Battlecries" => {
            Effect::GetAndTrigger(Draw::Named("Chromadrake"), 2)
        }
        "consume the highest-Health minion in the Tavern to gain its stats" => Effect::ConsumeBest,
        "another friendly Demon consumes a minion in the Tavern to gain its stats" => {
            Effect::OtherConsumes
        }
        "Choose a card in the Tavern to lock in your hand" => Effect::Imprison,
        "After 2 turns, unlock it" => Effect::LockIn(2),
        "Double its Health" => Effect::DoubleStolenHealth,
        "Your Refreshes this turn will occasionally be helpful" => Effect::Strange,
        "Get a random minion each from Tiers 1, 2, and 3" => {
            return (1..=3)
                .map(|n| draw(&format!("random Tier {n} minion"), find).map(|d| Effect::Get(d, 1)))
                .collect();
        }
        "Lock it in your hand for 1 turn" => Effect::LockIn(1),
        "Deal damage to your hero equal to its Tier" => Effect::HurtByTier,
        "Discover a Mech to Magnetize to it" => Effect::MagnetizeTo,
        "Get a random Murloc and a copy of it" => Effect::GetTwice(draw("random Murloc", find)?),
        "get an extra copy and Pass it" => Effect::PassCopies(1),
        "get 2 extra copies and Pass them" => Effect::PassCopies(2),
        "If you win your next combat, gain 3 Gold" => Effect::Bet(3, 0),
        "If you tie, gain 1" => Effect::Bet(0, 1),
        _ => {
            if let Some(c) = re!(r"^Give your minions with (.+?) (\+\S+)$").captures(t) {
                let (a, h) = stats(&c[2])?;
                Effect::Buff {
                    who: who(&format!("your minions with {}", &c[1]))?,
                    a,
                    h,
                    kw: 0,
                    until_next: false,
                }
            } else if let Some(c) =
                re!(r"^Give (.+?) .At the end of your turn, gain (\+\d+/\+\d+)\..$").captures(t)
            {
                let (a, h) = stats(&c[2])?;
                Effect::Growth(who(&c[1])?, a, h)
            } else if re!(r"^Give an? \w+ .Deathrattle: Summon one 1/1 Skeleton\..$").is_match(t) {
                Effect::Ritual
            } else if let Some(c) = re!(r"^It gives an extra (\S+)$").captures(t) {
                let (a, h) = stats(&c[1])?;
                Effect::BoostSpell(a, h)
            } else if let Some(c) = re!(r"^Give your minions (\S+) for each discarded$").captures(t)
            {
                let (a, h) = stats(&c[1])?;
                Effect::PerDiscard(vec![Effect::Buff {
                    who: Who::All(Filter::default()),
                    a,
                    h,
                    kw: 0,
                    until_next: false,
                }])
            } else if let Some(c) =
                re!(r"^End your turn with this at (\d+) Attack or higher to (.+)$").captures(t)
            {
                Effect::IfAttack(num(&c[1])?, effect(&c[2], find)?)
            } else if let Some(c) =
                re!(r"^Discover a Tier (\d) minion to transform it into$").captures(t)
            {
                Effect::TurnInto(num(&c[1])?)
            } else if let Some(c) = re!(r"^Set its stats to (\d+)/(\d+)$").captures(t) {
                Effect::SetStats(num(&c[1])?, num(&c[2])?)
            } else if let Some(c) = re!(r"^Make '(.+)' your second Hero Power$").captures(t) {
                Effect::SecondPower(find(&format!("!{}", c[1].to_lowercase()))?)
            } else {
                let c = re!(
            r"^If you win your next combat, give it another (\S+) at the start of your next turn$"
        )
        .captures(t)?;
                let (a, h) = stats(&c[1])?;
                Effect::WinBuff(a, h)
            }
        }
    };
    Some(vec![e])
}
/// An effect, or two joined by "and".
pub(super) fn effects(t: &str, find: Lookup) -> Option<Vec<Effect>> {
    if let Some(e) = effect(t, find) {
        return Some(e);
    }
    let t = t.trim_end_matches('.');
    if let Some(r) = t
        .strip_suffix(", twice")
        .or_else(|| t.strip_suffix(" twice"))
    {
        let e = effects(r, find)?;
        return Some([e.clone(), e].concat());
    }
    let (a, b) = t.split_once(" and ")?;
    Some([effect(a, find)?, effect(b, find)?].concat())
}
fn repeat(t: &str) -> Option<By> {
    if let Some(by) = rare::repeat(t) {
        return Some(by);
    }
    let w = t.trim_end_matches('.').strip_prefix("Repeat for each ")?;
    Some(match w {
        "Bonus Keyword this has" => By::OwnKeywords,
        "different Bonus Keyword in your warband" => By::WarbandKeywords,
        "friendly Golden minion" => By::Golden,
        _ => {
            let c = re!(r"^friendly minion with (.+)$").captures(w)?;
            By::Friendly(Filter {
                kw: keyword(&c[1])?,
                ..Default::default()
            })
        }
    })
}
enum Lead {
    On(When),
    Combat,
}
/// Splits a leading trigger from a sentence.
fn lead(s: &str) -> Option<(Lead, &str)> {
    if let Some((when, rest)) = rare::lead(s) {
        return Some((Lead::On(when), rest));
    }
    common_lead(s).or_else(|| {
        let (when, rest) = timewarp::lead(s)?;
        Some((when.map_or(Lead::Combat, Lead::On), rest))
    })
}
fn common_lead(s: &str) -> Option<(Lead, &str)> {
    for (p, w) in [
        ("Battlecry: ", When::Play),
        ("Battlecry and Deathrattle: ", When::Play),
        ("Battlecry and Start of Combat: ", When::Play),
        ("Battlecry, Deathrattle, and Rally: ", When::Play),
        ("When you sell this, ", When::Sold),
        ("At the end of your turn, ", When::TurnEnd),
        ("At the start of your turn, ", When::TurnStart),
        ("After you sell a minion, ", When::AfterSell),
        ("After you cast a Tavern spell, ", When::AfterSpell),
        ("Whenever you cast a Tavern spell, ", When::AfterSpell),
        ("Whenever you cast a spell on this, ", When::SpellOnMe),
        ("After you cast a spell on this, ", When::AfterSpellOnMe),
        ("Whenever you discard a card, ", When::AfterDiscard),
        ("Whenever a card is added to your hand, ", When::CardAdded),
        ("If you discard this, ", When::Discarded),
        ("After your team Passes, ", When::AfterPass),
        (
            "The first time your team Passes each turn, ",
            When::FirstPass,
        ),
        ("Whenever a minion is consumed, ", When::Consumed),
        ("After your hero takes damage, ", When::HeroHurt),
        ("Mission: Fill your warband to ", When::BoardFull),
        ("Mission: End ", When::TurnEnd),
        (
            "Whenever a friendly minion gains a Bonus Keyword, ",
            When::GainKeyword,
        ),
        ("After you trigger a Battlecry, ", When::AfterBattlecry),
        ("After you Magnetize a minion, ", When::AfterMagnetize),
        ("After you Discover a card, ", When::AfterDiscover),
        ("Whenever a Blood Gem is played on this, ", When::GemOnMe),
        ("Whenever you would summon an excess minion, ", When::Excess),
        ("When you buy or Discover this, ", When::Play),
    ] {
        if let Some(rest) = s.strip_prefix(p) {
            // Keep the verb of "End your turn with …".
            let at = if p == "Mission: End " {
                p.len() - 4
            } else {
                p.len()
            };
            debug_assert!(s.len() - rest.len() >= at);
            return Some((Lead::On(w), &s[at..]));
        }
    }
    if let Some(c) = re!(r"^Activate \((\d+)\): ").captures(s) {
        return Some((
            Lead::On(When::Activate(c[1].parse().ok()?)),
            &s[c[0].len()..],
        ));
    }
    if let Some(c) = re!(r"^After you play (\d) (\w+), ").captures(s) {
        let when = When::Plays(c[1].parse().ok()?, tribe_word(&c[2])?);
        return Some((Lead::On(when), &s[c[0].len()..]));
    }
    if let Some(c) = re!(r"^After you play a card from Tier (\d) or below, ").captures(s) {
        let when = When::PlayedLow(c[1].parse().ok()?);
        return Some((Lead::On(when), &s[c[0].len()..]));
    }
    if let Some(c) = re!(r"^Whenever you buy a card that costs \((\d)\) or less, ").captures(s) {
        let when = When::BoughtCheap(c[1].parse().ok()?);
        return Some((Lead::On(when), &s[c[0].len()..]));
    }
    if let Some(c) = re!(r"^Whenever you cast a spell on an? ([A-Z]\w+), ").captures(s) {
        let when = When::SpellOn(tribe_word(&c[1])?);
        return Some((Lead::On(when), &s[c[0].len()..]));
    }
    if let Some(c) = re!(r"^Whenever you summon an? (Aberration|Undead), ").captures(s) {
        let when = When::Summoned(tribe_word(&c[1])?);
        return Some((Lead::On(when), &s[c[0].len()..]));
    }
    if let Some(c) = re!(r"^After you play an? (\w+), ").captures(s) {
        return Some((
            Lead::On(When::AfterPlay(tribe_word(&c[1])?)),
            &s[c[0].len()..],
        ));
    }
    for (p, make) in [
        (
            re!(r"^Whenever you play or Magnetize an? (\w+), "),
            When::PlayOrMagnetize as fn(u16) -> When,
        ),
        (
            re!(r"^While this is in your hand, after you play an? (\w+), "),
            When::PlayedInHand as fn(u16) -> When,
        ),
    ] {
        if let Some(c) = p.captures(s) {
            return Some((Lead::On(make(tribe_word(&c[1])?)), &s[c[0].len()..]));
        }
    }
    if let Some(c) = re!(r"^(?:Whenever|After) you spend (\d+) Gold, ").captures(s) {
        return Some((Lead::On(When::Spent(c[1].parse().ok()?)), &s[c[0].len()..]));
    }
    if let Some(c) = re!(r"^Mission: Buy (\d+) cards to ").captures(s) {
        return Some((Lead::On(When::Bought(c[1].parse().ok()?)), &s[c[0].len()..]));
    }
    // These can only fire while minions fight.
    re!(
        r"^(Deathrattle|Start of Combat|Rally|(?:Deathrattle and )?Avenge \(\d+\)|Deathrattle and Rally): |^Whenever this (is attacked|takes damage|attacks)|^After this attacks|^After a friendly minion loses Divine Shield|^Whenever a friendly Rally minion attacks|^Once you have space each combat|^After you summon a Beast in combat|^Whenever you summon a Mech during combat|^Your Deathrattles trigger|^Mission: Once (this is attacked|this deals|\d+ friendly minions|this minion survives)|^Whenever a friendly Deathrattle minion dies|^This permanently keeps|^Adjacent Dragons permanently keep"
    )
    .is_match(s)
    .then_some((Lead::Combat, ""))
}
/// The part of a sentence that can last beyond a fight, with what sets it off.
fn aftermath(s: &str) -> Option<(Vec<Cue>, i32, &str)> {
    for (p, cues) in [
        ("Deathrattle: ", &[Cue::Dies][..]),
        ("Battlecry and Deathrattle: ", &[Cue::Dies]),
        ("Deathrattle and Rally: ", &[Cue::Dies, Cue::Rallies]),
        (
            "Battlecry, Deathrattle, and Rally: ",
            &[Cue::Dies, Cue::Rallies],
        ),
        ("Rally: ", &[Cue::Rallies]),
        ("Battlecry and Rally: ", &[Cue::Rallies]),
        ("Whenever this kills a minion, ", &[Cue::Kills]),
        (
            "Once per combat, when this attacks and kills a minion, ",
            &[Cue::Kills],
        ),
        ("After you summon a minion in combat, ", &[Cue::Summons]),
        ("If this minion survived last combat, ", &[Cue::Survives]),
        ("Whenever this is attacked, ", &[Cue::Attacked]),
        ("Whenever this takes damage, ", &[Cue::Hurt]),
        (
            "After a friendly minion loses Divine Shield, ",
            &[Cue::ShieldLost],
        ),
        (
            "Whenever a friendly Deathrattle minion dies, ",
            &[Cue::DeathrattleDies],
        ),
    ] {
        if let Some(rest) = s.strip_prefix(p) {
            return Some((cues.to_vec(), 0, rest));
        }
    }
    if let Some(rest) = s.strip_prefix("Mission: Once this minion survives combat, ") {
        return Some((vec![Cue::Survives], 1, rest));
    }
    if let Some(c) = re!(r"^(Deathrattle and )?Avenge \(\d+\): ").captures(s) {
        let dies = c.get(1).map(|_| Cue::Dies);
        let cues = dies.into_iter().chain([Cue::Avenges]).collect();
        return Some((cues, 0, &s[c[0].len()..]));
    }
    for (p, cue) in [
        (
            re!(r"^Mission: Once (\d+) friendly minions die, "),
            Cue::FriendDies,
        ),
        (
            re!(r"^Mission: Once this is attacked (\d+) times, "),
            Cue::Attacked,
        ),
    ] {
        if let Some(c) = p.captures(s) {
            return Some((vec![cue], c[1].parse().ok()?, &s[c[0].len()..]));
        }
    }
    None
}
/// Whether an effect still matters after the fight in which it happened.
///
/// Blood Gem, type and Deity bonuses are left out: the simulator reports how
/// far they grew, because they also change the fight itself.
fn lasts(e: &Effect, cue: Cue) -> bool {
    match e {
        Effect::Get(..)
        | Effect::SpellPower(..)
        | Effect::FreeRefresh(_)
        | Effect::Gold(_)
        | Effect::GoldNext(_)
        | Effect::MaxGold(_)
        | Effect::Fodder(..)
        | Effect::Gust(..)
        | Effect::Lockbox(_)
        | Effect::Rare(Rare::GetGolden(..))
        | Effect::CheaperUpgrade(_)
        | Effect::Tavern { .. } => true,
        Effect::Buff { who, .. } => matches!(who, Who::InHand | Who::FirstInHand),
        Effect::Aura(..) => matches!(cue, Cue::DeathrattleDies | Cue::FriendDies),
        Effect::Mate(inner) => inner.iter().any(|e| lasts(e, cue)),
        _ => false,
    }
}
fn passive(s: &str, p: &mut Passive) -> bool {
    let times = |s: &str| match s {
        "twice" => Some(2),
        "three times" => Some(3),
        _ => None,
    };
    let t = s.trim_end_matches('.');
    if let Some(n) = t.strip_prefix("Your Battlecries trigger ").and_then(times) {
        p.battlecries = n
    } else if let Some(n) = t
        .strip_prefix("Your end of turn effects trigger ")
        .and_then(times)
    {
        p.turn_ends = n
    } else if let Some(n) = t
        .strip_prefix("Your spells that target friendly minions cast ")
        .and_then(times)
    {
        p.spells = n
    } else if let Some(v) = t
        .strip_prefix("Your Tavern spells give an extra ")
        .and_then(stats)
    {
        p.spell_power = v
    } else if let Some(c) =
        re!(r"^The Tavern always offers (\d+) extra Tavern spells?$").captures(t)
    {
        p.extra_spells = c[1].parse().unwrap_or(0)
    } else if let Some(c) =
        re!(r"^If you lost your last combat, this minion sells for (\d+) Gold$").captures(t)
    {
        p.sell_after_loss = c[1].parse().unwrap_or(1)
    } else if let Some(c) = re!(r"^Has (\+\d+/\+\d+) for each (.+)$").captures(t) {
        let count = match &c[2] {
            "other Ancestral Automaton you've summoned this game" => Count::Automata,
            "of your team's San'layn Scribes that died this game" => Count::Scribes,
            "damage your hero has taken this game" => Count::Damage,
            "time your team has Passed this game" => Count::Passes,
            "card you've discarded this game" => Count::Discards,
            _ => return false,
        };
        let Some((a, h)) = stats(&c[1]) else {
            return false;
        };
        p.scales = Some((count, a, h))
    } else if t == "This costs Health to buy instead of Gold" {
        p.costs_health = true
    } else if t == "Casts When Bought" {
        p.cast_when_bought = true
    } else if t.starts_with("This minion is always Golden") {
        p.always_golden = true
    } else if let Some(c) = re!(r"^(One|Two) Pass(?:es)? each turn (?:is|are) free$").captures(t) {
        p.free_passes = if &c[1] == "One" { 1 } else { 2 }
    } else if t == "Each turn, your next Hero Power costs (1) less" {
        p.cheaper_power = 1
    } else if t == "Two Refreshes each turn cost Health instead of Gold" {
        p.health_refreshes = 2
    } else if t.starts_with("Has +") && t.ends_with(" that died this combat") {
        // Only matters while minions fight.
    } else if t == "Can Magnetize to Mechs or Undead" {
        p.magnetic_undead = true
    } else {
        return re!(r"^This costs \(\d+\)$").is_match(t)
            || timewarp::passive(t, p)
            || rare::passive(t, p);
    }
    true
}
/// Leading keywords, which have no period of their own on many cards.
fn keywords(text: &str) -> (u16, &str) {
    let mut rest = text.trim_start();
    let mut found = 0;
    'next: loop {
        for word in [
            "Divine Shield",
            "Taunt",
            "Reborn",
            "Windfury",
            "Venomous",
            "Stealth",
            "Magnetic",
            "Resilient",
        ] {
            if let Some(r) = rest.strip_prefix(word)
                && (r.is_empty() || r.starts_with([' ', ',', '.']))
            {
                found |= keyword(word).unwrap_or(0);
                rest = r.trim_start_matches([' ', ',', '.']);
                continue 'next;
            }
        }
        return (found, rest);
    }
}
fn sentences(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut quoted = false;
    let mut now = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        now.push(c);
        quoted ^= c == '"';
        if c == '.' && !quoted && chars.peek().is_none_or(|n| *n == ' ') {
            out.push(std::mem::take(&mut now).trim().into())
        }
    }
    if !now.trim().is_empty() {
        out.push(now.trim().into())
    }
    out
}
pub fn compile(text: &str, spell: bool, find: Lookup) -> Script {
    let raw_text = re!(r"\s+")
        .replace_all(&re!(r"<[^>]+>").replace_all(text, ""), " ")
        .replace("[x]", "");
    let (text, notes) = clean(&rare::tidy(&timewarp::tidy(&raw_text)));
    let mut out = Script {
        gaps: notes,
        ..Default::default()
    };
    out.passive.no_triple = raw_text.contains("Can't be tripled");
    out.per_keyword = raw_text.contains("Improved by each different");
    out.improves = text.contains("mprove this") || text.contains("mproves permanently");
    out.aim = Aim::read(&raw_text).unwrap_or_default();
    let (kw, rest) = keywords(&text);
    out.keywords = kw;
    let rest = match rest.strip_prefix("Casts When Bought ") {
        Some(r) => {
            out.passive.cast_when_bought = true;
            r
        }
        None => rest,
    };
    let mut current = spell.then_some(Lead::On(When::Play));
    let body = re!(r"^Choose One ?- ?").replace(rest, "§");
    if let Some(options) = body.strip_prefix('§') {
        for option in options.split("; or ") {
            // "+2 Health" repeats the sentence of the first option.
            let full = match (stats(option.trim_end_matches('.')), out.choose.is_empty()) {
                (Some(_), false) => options
                    .split("; or ")
                    .next()
                    .and_then(|first| {
                        let at = first.find('+')?;
                        let tail = first.find(" this game").map_or("", |n| &first[n..]);
                        Some(format!(
                            "{}{}{tail}",
                            &first[..at],
                            option.trim_end_matches('.')
                        ))
                    })
                    .unwrap_or_default(),
                _ => {
                    let mut c = option.trim().to_owned();
                    if c.starts_with('+') {
                        c = format!("Give a Beast {c}")
                    }
                    c
                }
            };
            let twice = full.trim_end_matches('.').ends_with(" twice");
            let line = full.trim_end_matches('.').trim_end_matches(" twice");
            match effect(line, find) {
                Some(mut e) => {
                    if twice {
                        e.extend(e.clone())
                    }
                    out.choose.push(e);
                    out.halves.push(Aim::read(&full).unwrap_or(out.aim))
                }
                None => out.gaps.push(option.into()),
            }
        }
        return out;
    }
    for note in std::mem::take(&mut out.gaps) {
        if !timewarp::note(&note, &mut out) && !rare::note(&note, &mut out) {
            out.gaps.push(note)
        }
    }
    let improved = out.gaps.clone();
    let mut fight: Option<(Vec<Cue>, i32)> = None;
    for raw in sentences(rest) {
        let mut s = raw.as_str();
        // Part of what getting a Lockbox means.
        if s == "If you already have one, it opens 1 turn sooner instead." {
            continue;
        }
        if passive(s, &mut out.passive) {
            continue;
        }
        if let (Some(by @ By::Target(_)), Some(last)) = (repeat(s), out.on.last_mut()) {
            let all = last.1.clone();
            last.1.push(Effect::Repeat(by, all));
            continue;
        }
        if let Some(by) = repeat(s) {
            match out.on.last_mut().and_then(|x| x.1.pop().map(|e| (x, e))) {
                Some((list, last)) => {
                    list.1.push(last.clone());
                    list.1.push(Effect::Repeat(by, vec![last]))
                }
                None => out.gaps.push(raw),
            }
            continue;
        }
        let mut lasting = None;
        if let Some((cues, mission, rest)) = aftermath(s) {
            fight = Some((cues, mission));
            lasting = Some(rest)
        } else if lead(s).is_some() {
            fight = None
        } else if fight.is_some() {
            lasting = Some(s)
        }
        if let (Some(line), Some((cues, mission))) = (lasting, &fight) {
            match effects(line, find) {
                Some(e) => {
                    for cue in cues {
                        let effects: Vec<Effect> =
                            e.iter().filter(|e| lasts(e, *cue)).cloned().collect();
                        if !effects.is_empty() {
                            out.fight.push(Aftermath {
                                cue: *cue,
                                mission: *mission,
                                effects,
                            })
                        }
                    }
                }
                None if timewarp::settled(line) => {}
                None => out.fight_gaps.push(line.into()),
            }
        }
        if let Some((next, rest)) = lead(s) {
            current = Some(next);
            s = rest
        }
        match &current {
            Some(Lead::Combat) => continue,
            None => out.gaps.push(raw),
            Some(Lead::On(when)) => {
                let when = *when;

                for prefix in ["Discard a card to ", "discard a card to "] {
                    if let Some(r) = s.strip_prefix(prefix) {
                        out.discards = true;
                        s = r
                    }
                }
                match effects(s, find) {
                    Some(e) => match out.on.last_mut() {
                        Some(last) if last.0 == when => last.1.extend(e),
                        _ => out.on.push((when, e)),
                    },
                    None => out.gaps.push(raw),
                }
            }
        }
    }
    if out.improves {
        out.printed = timewarp::printed(&text)
    }
    if out.on.is_empty() && out.gaps == improved {
        // "(Improved by …)" on a Deathrattle changes nothing before the fight.
        out.gaps.clear()
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn find(name: &str) -> Option<Id> {
        [
            "Fortify",
            "Goldrinn's Blessing",
            "Blood Gem",
            "@BG20_GEM_Taunt",
            "Sanctify",
            "Unholy Ritual",
        ]
        .iter()
        .position(|n| *n == name)
        .map(|n| n as Id)
    }
    fn go(text: &str, spell: bool) -> Script {
        compile(text, spell, &find)
    }
    fn buff(who: Who, a: i32, h: i32, kw: u16) -> Effect {
        Effect::Buff {
            who,
            a,
            h,
            kw,
            until_next: false,
        }
    }
    #[test]
    fn reads_targets_stats_and_keywords() {
        let s = go("Give a minion +7/+7 and <b>Taunt</b>.", true);
        assert_eq!(s.on, [(When::Play, vec![buff(Who::Target, 7, 7, TAUNT)])]);
        let s = go("<b>Battlecry:</b> Give your other Dragons\n+1/+3.", false);
        let dragons = Filter::tribe(tribe_word("Dragon").unwrap());
        assert_eq!(
            s.on,
            [(When::Play, vec![buff(Who::Others(dragons), 1, 3, 0)])]
        );
        assert!(s.gaps.is_empty());
    }
    #[test]
    fn plural_card_names_resolve() {
        let s = go("<b>Battlecry:</b> Get 2 Goldrinn's Blessings.", false);
        assert_eq!(s.on[0].1, [Effect::Get(Draw::Card(1), 2)]);
        let s = go(
            "[x]<b>Battlecry:</b> Get 2 <b>Blood Gems</b> that also give a Quilboar <b>Taunt</b>.",
            false,
        );
        assert_eq!(s.on[0].1, [Effect::Get(Draw::Card(3), 2)]);
    }
    #[test]
    fn combat_text_is_not_a_gap_but_unknown_text_is() {
        let s = go(
            "<b>Taunt</b> <b>Deathrattle:</b> Destroy everything twice.",
            false,
        );
        assert!(s.gaps.is_empty() && s.on.is_empty() && s.keywords == TAUNT);
        let s = go("<b>Battlecry:</b> Do something new.", false);
        assert_eq!(s.gaps, ["Battlecry: Do something new."]);
        // A partly understood card is still not modeled.
        let s = go("Gain 2 Gold. If you discard this, dance.", true);
        assert_eq!(s.on[0].1, [Effect::Gold(2)]);
        assert_eq!(s.gaps.len(), 1);
    }
    #[test]
    fn notes_that_change_values_stay_visible() {
        let (t, notes) = clean("Give a minion +1/+1. <i>(Improved by\nyour Mechs!)</i>");
        assert_eq!(t, "Give a minion +1/+1.");
        assert_eq!(notes, ["Improved by your Mechs!"]);
        assert!(
            clean("Your Beasts have +2/+2 <i>(wherever they are).</i>")
                .1
                .is_empty()
        );
        assert_eq!(clean("<b>Activate (1):</b> Go.").0, "Activate (1): Go.");
    }
    #[test]
    fn card_text_limits_targets() {
        let aim = |t: &str| Aim::read(t).unwrap();
        let a = aim("Battlecry: Give a friendly Murloc +2/+2.");
        assert_eq!(a.tribes, tribe_bit("MURLOC"));
        assert!(a.friendly);
        let a = aim("Choose a minion. Get a different minion of the same type.");
        assert_eq!((a.tribes, a.friendly), (ANY, false));
        let a = aim("Choose a friendly minion from Tier 4 or below. Make it Golden.");
        assert_eq!((a.tier, a.friendly), (Some(4), true));
        // "A Tavern spell" is no kind of minion.
        assert_eq!(aim("Get a Tavern spell. Give a Beast +1/+1.").tribes, 1);
    }
    #[test]
    fn choose_one_reads_both_options() {
        let s = go(
            "[x]<b>Choose One -</b> Your Tavern spells give an extra +2 Attack this game; or +2 Health.",
            false,
        );
        assert_eq!(
            s.choose,
            [
                vec![Effect::SpellPower(2, 0)],
                vec![Effect::SpellPower(0, 2)]
            ]
        );
    }
}
