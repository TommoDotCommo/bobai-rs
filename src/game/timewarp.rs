//! The Timewarped Tavern: its offers, second Hero Powers, and the effects that
//! only its cards have.
//!
//! In every recorded game it opens at the start of turns 6 and 9, before the
//! normal Tavern, and sells five cards for two Chronum.
use super::{engine::*, power::Trick, rare::Per, rules::Rules, script::*, state::*};

/// Turn of each visit and the tier printed on its cards.
pub const VISITS: [(i32, i32); 2] = [(6, 3), (9, 5)];
const CHRONUM: i32 = 2;

/// What a Timewarped card does that no normal card does.
#[derive(Clone, Debug, PartialEq)]
pub enum Extra {
    /// Summons minions with this one's stats.
    SummonAlike(Id, usize),
    /// Attack, then Health, for minions that have less than this one.
    LiftLow(i32),
    /// Doubles the right-most minion of the Tavern, Health only or both stats.
    DoubleLast(bool),
    /// Eats the target for a multiple of its stats and some Gold.
    Devour(i32, i32),
    MagnetizeAll(Id),
    /// The stats of the healthiest minions in the Tavern.
    GainBest(usize),
    /// A multiple of the stats of the card that set this off.
    GainIts(i32),
    /// The same, with its keywords, if it is a minion.
    GainDiscarded(i32),
    CopyDiscarded,
    DiscoverGolden(Draw),
    BestGolden(usize),
    TurnEnds,
    PlainCopies(usize),
    MultiplyTavern(i32),
    MultiplyWeakest(i32),
    CastDrawn(Draw),
    /// For minions of at least the tier of the card just played.
    LiftTier(i32, i32),
    /// A multiple of this minion's stats for the target.
    GiveStats(i32),
    /// Only if the target has this type.
    Only(u16, Vec<Effect>),
    EachTypePerSpell(i32, i32),
    EveryTurn(Vec<Effect>),
    EveryRefresh(Vec<Effect>),
    /// Waits until no choice is open.
    Queue(Vec<Effect>),
    Fill(Id),
    FullShop,
    Armor(i32),
    /// The card chosen next gets these keywords.
    WithKeywords(u16),
    /// Eats a chosen Tavern minion for a multiple of its stats.
    Feast(i32),
    /// More Tavern minions of a type, with extra stats.
    OfferGrown(u16, usize, i32, i32),
    /// The Deity gets a multiple of the stats this just gained.
    ToDeity(i32),
    /// The left-most minions in hand get a multiple of what this just gained.
    ToHand(usize, i32),
    TripleTarget,
    /// The best other minion of this type becomes Golden too.
    GoldenToo(u16),
    /// Casts a spell on this very minion.
    OnMe(Id),
    Chronum(i32),
}

impl Extra {
    /// Numbers after some turns. A recorded card shows them itself.
    pub(super) fn ripen(&mut self, times: i32, shown: Option<(i32, i32)>) {
        if let Extra::OfferGrown(_, _, a, h) = self {
            let now = shown.map(|n| n.1);
            *a = now.unwrap_or(*a * times);
            *h = now.unwrap_or(*h * times)
        }
    }
}
impl Script {
    /// Its activation picks a card in the Tavern, not one on the board.
    pub fn eats(&self) -> bool {
        let mut all = self.on.iter().flat_map(|x| &x.1);
        all.any(|e| matches!(e, Effect::Extra(Extra::Feast(_))))
    }
}
/// Notes in parentheses that change what a card does.
pub(super) fn note(text: &str, s: &mut Script) -> bool {
    let times = re!(r"^(\d+|Twice) (?:times )?per turn\.$");
    if let Some(c) = times.captures(text) {
        s.per_turn = if &c[1] == "Twice" {
            2
        } else {
            c[1].parse().unwrap_or(0)
        };
        return true;
    }
    match text {
        "Improves each turn!" | "Upgrades each turn!" => s.ripens = true,
        "Improved by each Battlecry you've triggered this game!" => {
            s.per = Some(Per::Count(Count::Battlecries))
        }
        _ => return false,
    }
    true
}
/// Rules that hold while this minion is on the board.
pub(super) fn passive(t: &str, p: &mut Passive) -> bool {
    let off = |c: &regex::Captures, n: usize| c[n].parse().unwrap_or(0);
    if let Some(c) = re!(r"^Tavern spells that give stats cost \((\d)\) less$").captures(t) {
        p.cheap_stats = off(&c, 1)
    } else if let Some(c) = re!(r"^Battlecry minions in the Tavern cost \((\d)\) less$").captures(t)
    {
        p.cheap_battlecries = off(&c, 1)
    } else if let Some(c) = re!(r"^(\w+) Tavern spells each turn cost \((\d)\) less$").captures(t) {
        p.cheap_spells = (count(&c[1]).unwrap_or(0) as i32, off(&c, 2))
    } else if let Some(c) =
        re!(r"^Your Battlecries, Deathrattles, and Rallies trigger (twice|three times)$")
            .captures(t)
    {
        // The fight simulator repeats the other two.
        p.battlecries = if &c[1] == "twice" { 2 } else { 3 }
    } else {
        return re!(r"^All your Dragons keep Bonus Keywords and (double )?stats gained in combat$")
            .is_match(t);
    }
    true
}
/// Fight sentences that leave nothing the simulator does not report by itself.
pub(super) fn settled(line: &str) -> bool {
    re!(
        r"(?x) from\ your\ hand\ and\ give .* for\ this\ combat\ only
        | and\ summon\ it\ for\ this\ combat\ only
        | ^Give\ a\ friendly\ Beast\ \S+\ and\ this\ Deathrattle
        | ^Give\ \d\ different\ friendly\ minions\ Divine\ Shield\ permanently
        | ^Cast\ Goldrinn's\ Blessing
        | friendly\ minions?\ Windfury,\ Divine\ Shield,\ and\ Taunt
        | ^Any\ that\ don't\ fit\ give\ your\ Undead
        | ^If\ you\ control\ another\ Golden\ minion,\ gain\ Divine\ Shield
        | ^Summon\ \d\ Imps\ with\ this\ minion's\ maximum\ stats
        | ^(Double|Triple)\ this\ minion's\ stats
        | ^Give\ this\ minion's\ maximum\ stats\ to\ another\ friendly\ minion
        | ^This\ plays\ \d\ permanent\ Blood\ Gems\ on\ all\ your\ other\ minions
        | Deathrattle:\ Summon\ a\ (Golden\ )?Timewarped\ Nightmare
        | ^Give\ (double\ )?this\ minion's\ maximum\ Attack\ to\ your\ Deity
        | ^gain\ that\ much\ Attack
        | ^(double|triple)\ its\ stats
        | ^Trigger\ (an\ )?adjacent\ minions?'s?\ Deathrattles?"
    )
    .is_match(line)
}
/// "+5/+5" or "+3 Health", the first in this text.
pub(super) fn printed(text: &str) -> Option<(i32, i32)> {
    let c = re!(r"\+\d+(?:/\+\d+| Attack| Health)").captures(text)?;
    stats(&c[0])
}

/// Rewrites sentences whose meaning is spread over several places.
pub(super) fn tidy(text: &str) -> String {
    let t = text
        .replace("At end of turn, ", "At the end of your turn, ")
        .replace(
            ". (Improved by each Tavern spell you've cast this turn!)",
            " for each spell this turn.",
        )
        .replace(
            "with less Attack than this. Repeat with Health.",
            "with less Attack than this, then with Health.",
        )
        .replace("Casts When Bought. ", "Casts When Bought ")
        .replace(
            "Discard a card for this to play ",
            "Discard a card to this plays ",
        )
        .replace("left- most", "left-most")
        .replace(
            "Get a Lockbox. If you already have one, it opens 2 turns sooner instead.",
            "Get a Lockbox, twice as soon.",
        )
        .replace("Immune while attacking.", "")
        .replace("Also damages adjacent minions. ", "")
        .replace(" (except Timewarped minions)", "")
        .replace(
            "At the start of your turn, if this minion",
            "If this minion",
        )
        .replace(
            "(Improves permanently after this gains Attack!)",
            "After this gains Attack, improve this.",
        );
    let t = re!(r"Improves after you (cast a spell|play a minion with no type)\.")
        .replace(&t, "After you $1, improve this.");
    let t = re!(r"Choose a minion in the Tavern\. Consume it to gain its Bonus Keywords and (double its )?stats\.")
        .replace(&t, "Consume a Tavern minion for its Bonus Keywords and ${1}stats.");
    let t =
        re!(r"Battlecry and Activate \(0\): (.+)$").replace(&t, "Battlecry: $1 Activate (0): $1");
    let t =
        re!(r"(Get an? [^.]+)\. Repeat at the start of each turn\.").replace(&t, "$1 every turn.");
    let t = re!(r"Choose a friendly (minion|[A-Z]\w+)\. Summon an exact copy of it\.")
        .replace(&t, "Clone a friendly $1.");
    let t = re!(r"Discover a (.+)\. Give it Reborn\.").replace(&t, "Discover a Reborn $1.");
    re!(r"The Tavern offers (an|two|\d+) extra ([A-Z]\w+(?: with \S+)?) whenever it is Refreshed\.")
        .replace(&t, "Whenever the Tavern is restocked, offer $1 extra $2.")
        .into_owned()
}
/// Triggers of Timewarped cards. No trigger means the rest happens in fights.
pub(super) fn lead(s: &str) -> Option<(Option<When>, &str)> {
    for (p, w) in [
        ("If this minion survived last combat, ", None),
        ("Battlecry and Rally: ", Some(When::Play)),
        ("After the Tavern is Refreshed, ", Some(When::Refreshed)),
        ("Whenever the Tavern is restocked, ", Some(When::Restocked)),
        ("After you cast a spell, ", Some(When::AfterAnySpell)),
        (
            "After you play a minion with no type, ",
            Some(When::PlayedPlain),
        ),
        ("Whenever you play a minion, ", Some(When::AfterPlay(ANY))),
        ("Whenever you play a card, ", Some(When::PlayedCard)),
        ("After you buy a card, ", Some(When::BoughtCheap(99))),
        ("After you discard a card, ", Some(When::AfterDiscard)),
        ("Whenever you discard a minion, ", Some(When::AfterDiscard)),
        ("After this gains Attack, ", Some(When::GainsAttack)),
        (
            "Whenever a friendly minion gains Attack, ",
            Some(When::FriendGainsAttack),
        ),
        (
            "Whenever this gains stats outside combat, ",
            Some(When::Gains),
        ),
        ("After this gains stats, ", Some(When::Gains)),
        ("After you Magnetize this to a Mech, ", Some(When::Attached)),
        ("After you Magnetize this, ", Some(When::Attached)),
        ("After you summon a minion, ", Some(When::Summoned(ANY))),
        ("Whenever this kills a minion, ", None),
        (
            "Once per combat, when this attacks and kills a minion, ",
            None,
        ),
        ("After a friendly Divine Shield prevents damage, ", None),
        ("Whenever a friendly minion is attacked, ", None),
        ("Whenever a friendly Beast dies, ", None),
        ("After a friendly minion is Reborn, ", None),
        ("After another friendly minion loses Divine Shield, ", None),
        ("After you trigger a Deathrattle, ", None),
        ("After you summon a minion in combat, ", None),
    ] {
        if let Some(rest) = s.strip_prefix(p) {
            return Some((w, rest));
        }
    }
    let number = |c: &regex::Captures, n: usize| c[n].parse::<i32>().ok();
    let tribe = |c: &regex::Captures, n: usize| tribe_word(&c[n]).filter(|t| *t != ANY);
    type Make = fn(i32, u16) -> When;
    let with_type: [(&regex::Regex, Make); 5] = [
        (re!(r"^After you summon an? (\w+), "), |_, t| {
            When::Summoned(t)
        }),
        (
            re!(r"^While this is in your hand, after a different friendly (\w+) gains stats, "),
            |_, t| When::GainsInHand(t),
        ),
        (re!(r"^After you sell an? (\w+), "), |_, t| {
            When::Sells(1, t)
        }),
        (re!(r"^After you buy an? (\w+), "), |_, t| When::Buys(t)),
        (re!(r"^Whenever you play an? (\w+), "), |_, t| {
            When::AfterPlay(t)
        }),
    ];
    for (p, make) in with_type {
        if let Some(c) = p.captures(s)
            && let Some(t) = tribe(&c, 1)
        {
            return Some((Some(make(0, t)), &s[c[0].len()..]));
        }
    }
    if let Some(c) = re!(r"^After you sell (\d) (\w+), ").captures(s) {
        let when = When::Sells(number(&c, 1)?, tribe(&c, 2)?);
        return Some((Some(when), &s[c[0].len()..]));
    }
    let with_number: [(&regex::Regex, Make); 5] = [
        (re!(r"^After you sell a Tier (\d) minion, "), |n, _| {
            When::SoldTier(n)
        }),
        (re!(r"^After you Refresh (\d) times, "), |n, _| {
            When::Refreshes(n)
        }),
        (re!(r"^After you cast (\d) Tavern spells, "), |n, _| {
            When::Spells(n)
        }),
        (
            re!(r"^After you play a card from Tier (\d) or above, "),
            |n, _| When::PlayedHigh(n),
        ),
        (
            re!(r"^Mission: Add (\d+) cards to your hand for "),
            |n, _| When::Collected(n),
        ),
    ];
    for (p, make) in with_number {
        if let Some(c) = p.captures(s) {
            return Some((Some(make(number(&c, 1)?, 0)), &s[c[0].len()..]));
        }
    }
    None
}
pub(super) fn draw(t: &str, find: Lookup) -> Option<Draw> {
    if matches!(
        t,
        "random Tavern spell that gives stats" | "random Tavern spells that give stats"
    ) {
        return Some(Draw::StatSpell);
    }
    if let Some(c) = re!(r"^random Tavern spells? that costs? \((\d)\) or more$").captures(t) {
        return Some(Draw::DearSpell(c[1].parse().ok()?));
    }
    if let Some(c) =
        re!(r"^(?:random )?(\d)-Cost (card|minion)s? from the (Minor|Major) Timewarp$").captures(t)
    {
        return Some(Draw::Timewarped {
            tier: VISITS[usize::from(&c[3] == "Major")].1,
            cost: c[1].parse().ok()?,
            minion: &c[2] == "minion",
        });
    }
    if t == "Triple Reward" {
        return find("@TB_BaconShop_Triples_01").map(Draw::Card);
    }
    if let Some(name) = t.strip_prefix("copy of ") {
        return named(name, find).map(Draw::Card);
    }
    if let Some(c) = re!(r"^random minions? from Tier (\d)$").captures(t) {
        return super::script::draw(&format!("Tier {} minion", &c[1]), find);
    }
    if t == "the last Tavern spell you cast" {
        return Some(Draw::LastSpell);
    }
    if t == "minions of the same type" {
        return super::script::draw("minion of the same type", find);
    }
    if matches!(t, "minions from your Tier" | "random minions of your Tier") {
        return super::script::draw("minion of your Tier", find);
    }
    if t == "Magnetic Mechs" {
        return super::script::draw("random Magnetic Mech", find);
    }
    if let Some(c) = re!(r"^Deathrattle minion from Tier (\d) or higher$").captures(t) {
        return Some(Draw::Minion {
            filter: Filter {
                kw: DEATHRATTLE,
                ..Default::default()
            },
            tier: Tier::From(c[1].parse().ok()?),
        });
    }
    None
}
/// One sentence without its trigger.
pub(super) fn effect(t: &str, find: Lookup) -> Option<Vec<Effect>> {
    let x = |e| Some(vec![Effect::Extra(e)]);
    let times = |c: &regex::Captures, n: usize| if c.get(n).is_some() { 2 } else { 1 };
    let grown = |w: &str| if w == "Triple" { 3 } else { 2 };
    match t {
        "double the Health of its right-most minion" => return x(Extra::DoubleLast(false)),
        "double the stats of its right-most minion" => return x(Extra::DoubleLast(true)),
        "Trigger all your minions' end of turn effects" => return x(Extra::TurnEnds),
        "get a copy of it" => return x(Extra::CopyDiscarded),
        "The Tavern always has 7 cards this game" => return x(Extra::FullShop),
        "make the highest-Tier minion in the Tavern Golden" => return x(Extra::BestGolden(1)),
        "make the two highest-Tier minions in the Tavern Golden" => {
            return x(Extra::BestGolden(2));
        }
        "make it Golden" => return Some(vec![Effect::Golden]),
        "double the target's stats" => return Some(vec![Effect::DoubleStats]),
        "triple the target's stats" => return x(Extra::TripleTarget),
        "this gains double its stats" => return Some(vec![Effect::Absorb; 2]),
        "Get a Lockbox, twice as soon" => return Some(vec![Effect::Lockbox(2)]),
        "Sell a friendly minion to gain its Bonus Keywords and double its stats" => {
            return Some(vec![Effect::SellAbsorb(2)]);
        }
        "also give the stats to your Deity" => return x(Extra::ToDeity(1)),
        "also give double the stats to your Deity" => return x(Extra::ToDeity(2)),
        "trigger all friendly Battlecries" => {
            return Some(vec![Effect::Battlecries(Who::All(Filter::default()))]);
        }
        "Give a minion every Bonus Keyword" => {
            return Some(vec![Effect::Buff {
                who: Who::Target,
                a: 0,
                h: 0,
                kw: BONUS,
                until_next: false,
            }]);
        }
        _ => {}
    }
    if let Some(c) = re!(r"^summon (an?|\d) Tabbycats? with this minion's stats$").captures(t) {
        return x(Extra::SummonAlike(find("Tabbycat")?, count(&c[1])?));
    }
    if let Some(c) =
        re!(r"^give \+(\d+) Attack to your minions with less Attack than this, then with Health$")
            .captures(t)
    {
        return x(Extra::LiftLow(c[1].parse().ok()?));
    }
    if let Some(c) =
        re!(r"^Consume another friendly minion to gain (double )?its stats and (\d+) Gold$")
            .captures(t)
    {
        return x(Extra::Devour(times(&c, 1), c[2].parse().ok()?));
    }
    if t == "Magnetize a 4/4 Satellite to all your Mechs" {
        return x(Extra::MagnetizeAll(find("@BG34_Giant_610t")?));
    }
    if let Some(c) =
        re!(r"^gain the stats of the (\d+) highest-Health minions in the Tavern$").captures(t)
    {
        return x(Extra::GainBest(c[1].parse().ok()?));
    }
    if let Some(c) = re!(r"^gain (double )?its stats$").captures(t) {
        return x(Extra::GainIts(times(&c, 1)));
    }
    if let Some(c) = re!(r"^gain its Bonus Keywords and (double its )?stats$").captures(t) {
        return x(Extra::GainDiscarded(times(&c, 1)));
    }
    if let Some(c) = re!(r"^get (an|\d) extra cop(?:y|ies) of it$").captures(t) {
        return Some(vec![Effect::Get(Draw::LastSpell, count(&c[1])?)]);
    }
    if let Some(c) = re!(r"^[Yy]our (\w+) have an extra (.+) this game$").captures(t) {
        let (a, h) = stats(&c[2])?;
        return Some(vec![Effect::Aura(tribe_word(&c[1])?, a, h)]);
    }
    if let Some(c) = re!(r"^your Tavern spells to give an extra (\S+) this game$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return Some(vec![Effect::SpellPower(a, h)]);
    }
    if let Some(c) = re!(r"^Make another (\w+) Golden$").captures(t) {
        return x(Extra::Only(tribe_word(&c[1])?, vec![Effect::Golden]));
    }
    if let Some(c) = re!(r"^Make two other (\w+) Golden$").captures(t) {
        let tribe = tribe_word(&c[1])?;
        return Some(vec![
            Effect::Extra(Extra::Only(tribe, vec![Effect::Golden])),
            Effect::Extra(Extra::GoldenToo(tribe)),
        ]);
    }
    if let Some(c) = re!(r"^[Cc]ast (.+) four times$").captures(t) {
        return Some(vec![Effect::Cast(named(&c[1], find)?, Who::Me, 4)]);
    }
    if let Some(c) = re!(r"^Clone a friendly (\w+)$").captures(t) {
        return x(Extra::Only(
            tribe_word(&c[1])?,
            vec![Effect::Trick(Trick::Clone)],
        ));
    }
    if let Some(c) =
        re!(r"^Get (an?|\d) plain cop(?:y|ies) of a random friendly minion$").captures(t)
    {
        return x(Extra::PlainCopies(count(&c[1])?));
    }
    if let Some(c) = re!(r"^(Double|Triple) the stats of minions in the Tavern$").captures(t) {
        return x(Extra::MultiplyTavern(grown(&c[1])));
    }
    if let Some(c) =
        re!(r"^(Double|Triple) the stats of your two lowest-Attack minions$").captures(t)
    {
        return x(Extra::MultiplyWeakest(grown(&c[1])));
    }
    if let Some(c) = re!(r"^cast (an?|\d) random Elemental Invocations? on it$").captures(t) {
        let e = Effect::Extra(Extra::CastDrawn(Draw::Named("Invocation")));
        return Some(vec![e; count(&c[1])?]);
    }
    if let Some(c) = re!(r"^give friendly minions of its Tier or higher (\S+)$").captures(t) {
        let (a, h) = stats(&c[1])?;
        return x(Extra::LiftTier(a, h));
    }
    if let Some(c) =
        re!(r"^Give a different friendly minion (double )?this minion's stats$").captures(t)
    {
        return x(Extra::GiveStats(times(&c, 1)));
    }
    if let Some(c) =
        re!(r"^give a friendly minion of each type (\S+) for each spell this turn$").captures(t)
    {
        let (a, h) = stats(&c[1])?;
        return x(Extra::EachTypePerSpell(a, h));
    }
    if let Some(c) =
        re!(r"^[Gg]et (an?|\d) Blood Gems? and play (another|\d more) on this$").captures(t)
    {
        let more = count(c[2].trim_end_matches(" more"))?;
        return Some(vec![
            Effect::Get(Draw::Card(find("Blood Gem")?), count(&c[1])?),
            Effect::Gems(Who::Me, more),
        ]);
    }
    if let Some(c) = re!(r"^reduce the Cost of your next Tavern spell by \((\d)\)$").captures(t) {
        return Some(vec![Effect::SpellDiscount(c[1].parse().ok()?)]);
    }
    if let Some(c) =
        re!(r"^also give (twice )?the stats to the (\w+) left-most minions in your hand$")
            .captures(t)
    {
        return x(Extra::ToHand(count(&c[2])?, times(&c, 1)));
    }
    if let Some(c) =
        re!(r"^Consume a Tavern minion for its Bonus Keywords and (double its )?stats$").captures(t)
    {
        return x(Extra::Feast(times(&c, 1)));
    }
    if let Some(c) = re!(r"^Cast (.+) on this and another friendly minion$").captures(t) {
        let id = named(&c[1], find)?;
        return Some(vec![
            Effect::Extra(Extra::OnMe(id)),
            Effect::Cast(id, Who::Target, 1),
        ]);
    }
    if let Some(c) = re!(r"^Summon and get (.+)$").captures(t) {
        // The simulator summons others of the same kind.
        return super::script::effects(&format!("Get {}", &c[1]), find);
    }
    if let Some(c) = re!(r"^offer (\w+) extra (\w+) with (\S+)$").captures(t) {
        let (a, h) = stats(&c[3])?;
        return x(Extra::OfferGrown(tribe_word(&c[2])?, count(&c[1])?, a, h));
    }
    if let Some(c) = re!(r"^offer (an|\d+) extra (\w+?)$").captures(t) {
        let e = Effect::Trick(Trick::Offer(tribe_word(&c[2])?));
        return Some(vec![e; count(&c[1])?]);
    }
    if let Some(c) = re!(r"^(Get an? .+) every turn$").captures(t) {
        let mut e = effects(&c[1], find)?;
        e.push(Effect::Extra(Extra::EveryTurn(e.clone())));
        return Some(e);
    }
    if let Some(c) = re!(r"^After the Tavern is Refreshed this game, (cast .+)$").captures(t) {
        return x(Extra::EveryRefresh(effects(&c[1], find)?));
    }
    if let Some(c) = re!(r"^Fill your hand with (.+)$").captures(t) {
        return x(Extra::Fill(named(&c[1], find)?));
    }
    if let Some(c) = re!(r"^Gain (\d+) Armor$").captures(t) {
        return x(Extra::Armor(c[1].parse().ok()?));
    }
    if let Some(c) = re!(r"^Gain (\d) extra Chronum at your next Timewarp$").captures(t) {
        return x(Extra::Chronum(c[1].parse().ok()?));
    }
    if let Some(c) = re!(r"^Discover a Reborn (.+)$").captures(t) {
        return Some(vec![
            Effect::Discover(super::script::draw(&c[1], find)?),
            Effect::Extra(Extra::WithKeywords(REBORN)),
        ]);
    }
    if let Some(c) = re!(r"^Discover a (\d)-Cost and (\d)-Cost (.+)$").captures(t) {
        let one = |n: &str| draw(&format!("{n}-Cost {}", &c[3]), find).map(Effect::Discover);
        return x(Extra::Queue(vec![one(&c[1])?, one(&c[2])?]));
    }
    if let Some(c) = re!(r"^Discover (an?|two) Golden (Tier \d minion)s?$").captures(t) {
        let e = Effect::Extra(Extra::DiscoverGolden(super::script::draw(&c[2], find)?));
        return x(Extra::Queue(vec![e; count(&c[1])?]));
    }
    let c = re!(r"^Discover (two|\d) (.+)$").captures(t)?;
    let e = Effect::Discover(super::script::draw(&c[2], find)?);
    x(Extra::Queue(vec![e; count(&c[1])?]))
}

impl Rules {
    /// Timewarped cards the engine and the fight simulator both follow.
    pub fn timewarped(&self, tier: i32, tribes: u16) -> impl Iterator<Item = Id> {
        self.warps.iter().copied().filter(move |id| {
            let d = self.get(*id);
            d.tier == tier && (tribes == 0 || d.needs == 0 || d.needs & tribes != 0)
        })
    }
}

impl Player {
    /// Closes whatever choice is open.
    pub fn shut(&mut self) {
        if self.warp {
            self.gold = self.bank
        }
        self.choices.clear();
        self.queue.clear();
        self.basket.clear();
        self.pending = Pending::None;
        self.with_kw = 0;
        (self.warp, self.visiting) = (false, false)
    }
}

impl Engine<'_> {
    /// Opens the Timewarped Tavern if this is one of its turns.
    pub(super) fn visit(&mut self) -> bool {
        // A recording shows for itself when the Tavern opens.
        let turn = self.p.turn;
        let powers = self.p.power.iter().chain(&self.p.second);
        let more = powers.filter_map(|u| self.rules.get(u.id).script.power.visit);
        let visits: Vec<(i32, i32)> = VISITS.into_iter().chain(more).collect();
        let Some((_, tier)) = visits.iter().find(|v| v.0 == turn && self.p.counting) else {
            return false;
        };
        // The upgrade only gets cheaper once the visit is over.
        self.p.upgrade = self.p.upgrade.map(|n| n + 1);
        if !self.p.kept {
            self.p.shop.clear()
        }
        self.p.purse = CHRONUM + std::mem::take(&mut self.p.saved);
        self.p.basket = self.basket(*tier);
        self.p.visiting = true;
        self.browse();
        true
    }
    /// Three minions and two spells. One of the spells makes a second Hero
    /// Power on the first visit, and a quarter of all visits have a dear one.
    fn basket(&mut self, tier: i32) -> Vec<Unit> {
        let rules = self.rules;
        let gives = |id: Id| {
            let mut all = rules.get(id).script.effects(When::Play);
            all.find_map(|e| match e {
                Effect::SecondPower(p) => Some(*p),
                _ => None,
            })
        };
        let power = |id: Id| gives(id).is_some();
        // Nobody gets the power their hero already has.
        let own = self.p.power.as_ref().map(|u| &rules.get(u.id).name);
        let mut from: Vec<Id> = (rules.timewarped(tier, self.p.tribes))
            .filter(|id| gives(*id).is_none_or(|p| Some(&rules.get(p).name) != own))
            .collect();
        let dear = self.chance.pick(4) == 0;
        let first = tier == VISITS[0].1;
        let which = self.chance.pick(2);
        let mut slots: Vec<(bool, i32, bool)> = vec![];
        for cost in [[2, 2, 1], [2, 1, 1]][usize::from(dear)] {
            slots.push((true, cost, false))
        }
        for (n, cost) in [[1, 1], [2, 1]][usize::from(dear)].into_iter().enumerate() {
            slots.push((false, cost, first && n == which))
        }
        let mut out = vec![];
        for (minion, cost, second) in slots {
            let fits = |id: &Id| {
                let d = rules.get(*id);
                d.minion() == minion && d.cost == cost && power(*id) == second
            };
            let options: Vec<Id> = from.iter().copied().filter(fits).collect();
            if let Some(id) = self.draw(&options, Place::Choices) {
                from.retain(|x| *x != id);
                let mut u = self.make(id, Place::Choices);
                u.cost = cost;
                out.push(u)
            }
        }
        out
    }
    /// Opens the next choice that waits, then goes on with the visit.
    pub(super) fn browse(&mut self) {
        while self.p.choices.is_empty() && !self.p.queue.is_empty() {
            let e = self.p.queue.remove(0);
            self.run(&[e], 0, None, 0, false)
        }
        if !self.p.choices.is_empty() || !self.p.visiting {
            return;
        }
        let left = self.p.purse;
        self.p.basket.retain(|c| c.cost <= left);
        if !self.p.basket.is_empty() {
            self.p.choices = std::mem::take(&mut self.p.basket);
            self.p.bank = self.p.gold;
            self.p.gold = left;
            self.p.warp = true;
            return;
        }
        (self.p.visiting, self.p.purse) = (false, 0);
        self.p.upgrade = self.p.upgrade.map(|n| (n - 1).max(0));
        if self.p.kept {
            self.top_up()
        } else {
            self.restock()
        }
    }
    /// Buys one card. The Tavern closes when nothing is affordable.
    pub(super) fn warp(&mut self, n: usize) -> Result<(), &'static str> {
        let u = self.p.choices.remove(n);
        if self.p.gold < u.cost {
            return Err("Not enough Chronum");
        }
        self.p.purse = self.p.gold - u.cost;
        self.p.basket = std::mem::take(&mut self.p.choices);
        // Whatever the card does, it deals in Gold.
        self.p.gold = self.p.bank;
        (self.p.warp, self.p.visiting) = (false, true);
        let d = self.rules.get(u.id);
        if d.script.passive.cast_when_bought {
            self.note_gaps(u.id);
            self.cast(&u, 0)
        } else {
            self.receive(u)
        }
        self.browse();
        Ok(())
    }
    /// Uses the Hero Power bought here, which has limits of its own.
    pub(super) fn second(&mut self, target: i32) -> Result<(), &'static str> {
        if self.p.second.is_none() {
            return Err("No second Hero Power");
        }
        self.swap_powers();
        let done = self.power(target);
        self.swap_powers();
        done
    }
    pub(super) fn swap_powers(&mut self) {
        let p = &mut *self.p;
        std::mem::swap(&mut p.power, &mut p.second);
        std::mem::swap(&mut p.powered, &mut p.second_used)
    }
    pub(super) fn take_second(&mut self, id: Id) {
        let mut u = self.make(id, Place::Choices);
        u.cost = self.rules.get(id).cost;
        self.p.second = Some(u);
        self.p.second_used = 0;
        self.triples()
    }
    /// A minion on the board gained stats.
    pub(super) fn grew(&mut self, uid: i32, a: i32, h: i32) {
        let rules = self.rules;
        self.gained = (a, h);
        self.reached(uid);
        self.trigger(uid, When::Gains, None);
        if a > 0 {
            self.trigger(uid, When::GainsAttack, None);
            self.announce(Some(uid), |w| w == When::FriendGainsAttack)
        }
        let tribes = self.unit(uid).map_or(0, |u| rules.get(u.id).tribes);
        let listens = |u: &Unit| {
            let script = &rules.get(u.id).script;
            let mut on = script.on.iter();
            on.any(|x| matches!(x.0, When::GainsInHand(t) if t & tribes != 0))
        };
        let hand: Vec<(i32, Id)> = (self.p.hand.iter().filter(|u| listens(u)))
            .map(|u| (u.uid, u.id))
            .collect();
        for (me, id) in hand {
            for (w, e) in &rules.get(id).script.on {
                if matches!(w, When::GainsInHand(_)) {
                    self.run(e, me, None, 0, false)
                }
            }
        }
    }
    /// End-of-turn effects of the warband.
    pub(super) fn turn_ends(&mut self) {
        let times = self.passive(|p| p.turn_ends).max(1);
        for uid in self.board_ids() {
            for _ in 0..times {
                self.minion_ends(uid)
            }
        }
    }
    pub(super) fn minion_ends(&mut self, uid: i32) {
        self.trigger(uid, When::TurnEnd, None);
        if let Some(u) = self.unit(uid) {
            u.a += u.growth.0;
            u.h += u.growth.1
        }
    }
    /// Tavern minions, best first.
    fn best_in_shop(&self, by: impl Fn(&Unit) -> i32) -> Vec<i32> {
        let mut row: Vec<&Unit> = (self.p.shop.iter())
            .filter(|u| self.rules.get(u.id).minion())
            .collect();
        row.sort_by_key(|u| std::cmp::Reverse(by(u)));
        row.iter().map(|u| u.uid).collect()
    }
    fn multiply(&mut self, uid: i32, by: i32) {
        if let Some((a, h)) = self.unit(uid).map(|u| (u.a, u.h)) {
            self.buff(uid, a * (by - 1), h * (by - 1), 0, false)
        }
    }
    pub(super) fn extra(&mut self, x: &Extra, me: i32, about: Option<i32>, tier: i32) {
        let rules = self.rules;
        match x {
            Extra::SummonAlike(id, n) => {
                let Some((a, h)) = self.unit(me).map(|u| (u.a, u.h)) else {
                    return;
                };
                for _ in 0..*n {
                    let room = self.p.board.len() < BOARD;
                    let old = self.board_ids();
                    self.run(&[Effect::Summon(*id, 1)], me, None, 0, false);
                    let new = self.board_ids().into_iter().find(|u| !old.contains(u));
                    if let Some(u) = new.filter(|_| room).and_then(|u| self.unit(u)) {
                        (u.a, u.h) = (a, h)
                    }
                }
            }
            Extra::LiftLow(n) => {
                let Some((a, h)) = self.unit(me).map(|u| (u.a, u.h)) else {
                    return;
                };
                for uid in self.board_ids() {
                    let Some((x, y)) = self.unit(uid).map(|u| (u.a, u.h)) else {
                        continue;
                    };
                    let up = |low: bool| if low { *n } else { 0 };
                    self.buff(uid, up(x < a), up(y < h), 0, false)
                }
            }
            Extra::DoubleLast(both) => {
                let last = self.p.shop.iter_mut().rev();
                if let Some(u) = last.into_iter().find(|u| rules.get(u.id).minion()) {
                    u.h *= 2;
                    if *both {
                        u.a *= 2
                    }
                }
            }
            Extra::Devour(by, gold) => {
                let Some(n) = about.filter(|t| *t != me).and_then(|t| self.at(t)) else {
                    return;
                };
                let u = self.p.board.remove(n);
                self.p.gold += gold;
                self.buff(me, u.a * by, u.h * by, 0, false)
            }
            Extra::MagnetizeAll(id) => {
                let mechs = Filter {
                    tribe: tribe_bit("MECHANICAL"),
                    ..Default::default()
                };
                for uid in self.targets(Who::All(mechs), me, None) {
                    let part = self.make(*id, Place::Hand);
                    self.attach(&part, uid)
                }
            }
            Extra::GainBest(n) => {
                for uid in self.best_in_shop(|u| u.h).into_iter().take(*n) {
                    if let Some((a, h)) = self.unit(uid).map(|u| (u.a, u.h)) {
                        self.buff(me, a, h, 0, false)
                    }
                }
            }
            Extra::GainIts(by) => {
                if let Some(u) = self.subject.clone() {
                    self.buff(me, u.a * by, u.h * by, 0, false)
                }
            }
            Extra::GainDiscarded(by) => {
                let subject = self.subject.clone();
                if let Some(u) = subject.filter(|u| rules.get(u.id).minion()) {
                    self.buff(me, u.a * by, u.h * by, u.kw & BONUS, false)
                }
            }
            Extra::CopyDiscarded => {
                if let Some(mut u) = self.subject.clone() {
                    u.uid = self.fresh_uid();
                    self.receive(u)
                }
            }
            Extra::DiscoverGolden(draw) => {
                self.run(&[Effect::Discover(*draw)], me, None, tier, false);
                for n in 0..self.p.choices.len() {
                    if let Some(id) = rules.get(self.p.choices[n].id).twin {
                        let uid = self.p.choices[n].uid;
                        self.p.choices[n] = Unit {
                            uid,
                            ..self.make(id, Place::Choices)
                        }
                    }
                }
            }
            Extra::BestGolden(n) => {
                let row = self.best_in_shop(|u| if u.golden { 0 } else { rules.get(u.id).tier });
                for uid in row.into_iter().take(*n) {
                    self.run(&[Effect::Golden], me, Some(uid), tier, false)
                }
            }
            Extra::TurnEnds => self.turn_ends(),
            Extra::PlainCopies(n) => {
                let from: Vec<Id> = (self.p.board.iter())
                    .filter(|u| !rules.get(u.id).warp)
                    .map(|u| u.id)
                    .collect();
                if !from.is_empty() {
                    let id = from[self.chance.pick(from.len())];
                    for _ in 0..*n {
                        self.give(id)
                    }
                }
            }
            Extra::MultiplyTavern(by) => {
                for uid in self.best_in_shop(|_| 0) {
                    self.multiply(uid, *by)
                }
            }
            Extra::MultiplyWeakest(by) => {
                let mut row: Vec<(i32, i32)> = self.p.board.iter().map(|u| (u.a, u.uid)).collect();
                row.sort();
                for (_, uid) in row.into_iter().take(2) {
                    self.multiply(uid, *by)
                }
            }
            Extra::CastDrawn(draw) => {
                let options = self.options(*draw, None, tier);
                // Without a target of its own it goes to the minion that casts it.
                let known = about.filter(|t| {
                    let row = self.p.board.iter().chain(&self.p.shop);
                    row.into_iter().any(|u| u.uid == *t)
                });
                match self.draw(&options, Place::Nowhere) {
                    Some(id) => {
                        let to = known.or(Some(me));
                        self.run(&[Effect::Cast(id, Who::Target, 1)], me, to, 0, false)
                    }
                    None => self.gaps.push("A spell cast at random".into()),
                }
            }
            Extra::LiftTier(a, h) => {
                let least = self.played;
                for uid in self.board_ids() {
                    let id = self.unit(uid).map(|u| u.id);
                    if id.is_some_and(|id| rules.get(id).tier >= least) {
                        self.buff(uid, *a, *h, 0, false)
                    }
                }
            }
            Extra::GiveStats(by) => {
                if let Some((a, h)) = self.unit(me).map(|u| (u.a, u.h))
                    && let Some(t) = about.filter(|t| *t != me && self.at(*t).is_some())
                {
                    self.buff(t, a * by, h * by, 0, false)
                }
            }
            Extra::Only(tribe, inner) => {
                let id = (about.filter(|t| *t != me && self.at(*t).is_some()))
                    .and_then(|t| self.unit(t))
                    .map(|u| u.id);
                if id.is_some_and(|id| *tribe == ANY || rules.get(id).tribes & tribe != 0) {
                    self.run(inner, me, about, tier, false)
                }
            }
            Extra::EachTypePerSpell(a, h) => {
                let n = 1 + self.p.spells_now;
                self.run(&[Effect::EachType(a * n, h * n)], me, None, tier, false)
            }
            Extra::EveryTurn(inner) => self.p.each_turn.extend(inner.iter().cloned()),
            Extra::EveryRefresh(inner) => self.p.each_refresh.extend(inner.iter().cloned()),
            Extra::Queue(inner) => {
                // A choice that opens later no longer knows the target.
                let tribe =
                    (about.and_then(|t| self.unit(t).cloned())).map(|u| rules.get(u.id).tribes);
                self.p.queue.extend(inner.iter().map(|e| match (e, tribe) {
                    (Effect::Discover(Draw::SameType { .. }), Some(tribe)) if tribe != ANY => {
                        let filter = Filter {
                            tribe,
                            ..Default::default()
                        };
                        let tier = Tier::Any;
                        Effect::Discover(Draw::Minion { filter, tier })
                    }
                    _ => e.clone(),
                }));
                if self.p.choices.is_empty() {
                    let e = self.p.queue.remove(0);
                    self.run(&[e], me, None, tier, false)
                }
            }
            Extra::Fill(id) => {
                while self.p.hand.len() < HAND {
                    self.give(*id)
                }
            }
            Extra::FullShop => {
                self.p.full_shop = true;
                self.top_up()
            }
            Extra::Feast(by) => {
                let shop = &self.p.shop;
                let eaten = |u: &Unit| Some(u.uid) == about && rules.get(u.id).minion();
                if let Some(n) = shop.iter().position(eaten) {
                    let mut food = self.p.shop.remove(n);
                    food.a *= by;
                    food.h *= by;
                    self.fed(me, &food)
                }
            }
            Extra::OfferGrown(tribe, n, a, h) => {
                for _ in 0..*n {
                    let old = self.p.shop.len();
                    self.trick(&Trick::Offer(*tribe), None);
                    if let Some(u) = self.p.shop.get_mut(old) {
                        u.a += a;
                        u.h += h
                    }
                }
            }
            Extra::ToDeity(by) => {
                let (a, h) = self.gained;
                self.run(&[Effect::Deity(a * by, h * by)], me, None, tier, false)
            }
            Extra::TripleTarget => {
                if let Some(t) = about {
                    self.multiply(t, 3)
                }
            }
            Extra::GoldenToo(tribe) => {
                let fits = |u: &&Unit| {
                    let d = rules.get(u.id);
                    let mine = u.uid == me || Some(u.uid) == about;
                    !mine && !u.golden && d.twin.is_some() && d.tribes & tribe != 0
                };
                let best = self.p.board.iter().filter(fits).max_by_key(|u| u.a + u.h);
                if let Some(uid) = best.map(|u| u.uid) {
                    self.run(&[Effect::Golden], me, Some(uid), tier, false)
                }
            }
            Extra::ToHand(n, by) => {
                let (a, h) = self.gained;
                let hand = self.p.hand.iter().filter(|u| rules.get(u.id).minion());
                let hand: Vec<i32> = hand.take(*n).map(|u| u.uid).collect();
                for uid in hand {
                    self.buff(uid, a * by, h * by, 0, false)
                }
            }
            Extra::OnMe(id) => {
                self.note_gaps(*id);
                let u = self.make(*id, Place::Hand);
                self.cast(&u, me)
            }
            Extra::Armor(n) => self.p.armor += n,
            Extra::WithKeywords(kw) => self.p.with_kw = *kw,
            Extra::Chronum(n) => self.p.saved += n,
        }
    }
}
