//! Rest the pointer on a card and get MechaBob's view of that one card.
use crate::{
    cues::Tone,
    decision,
    ink::Glyph,
    model::*,
    planner::{self, Action},
    replacement::Swap,
    table::{BOARD, SHOP},
    view::Outlook,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub zone: usize,
    pub slot: i32,
    pub count: usize,
    pub title: String,
    /// Empty when the card is neither wanted nor in the way.
    pub tone: Option<Tone>,
    pub facts: Vec<(Glyph, String)>,
}
/// Everything already worked out for this shop.
pub struct Known<'a> {
    pub plan: &'a [Action],
    pub others: &'a [Action],
    pub swaps: &'a [Swap],
    pub build: Option<&'a Build>,
    /// Board slots next to a likely cleave, counted from zero.
    pub exposed: &'a [usize],
}
const FACTS: usize = 3;

/// Copies nobody has shown yet. The real pool is hidden, so this is a ceiling.
fn unseen(s: &State, c: &Card) -> Option<i32> {
    let size = decision::pool_size(c.tier)?;
    let held = s
        .owned()
        .chain(&s.shop)
        .filter(|v| v.name == c.name)
        .map(|v| if v.golden { 3 } else { 1 })
        .sum::<i32>();
    let scouted = s.scouted_copies.get(&c.name).copied().unwrap_or(0);
    Some((size - held - scouted).max(0))
}
fn growth(info: &Outlook) -> Option<String> {
    Some(match info.later.as_str() {
        "?" => return None,
        "Engine" => "Key card for your build".into(),
        "Support" => "Supports your build".into(),
        "Ally core" => "Key card for your partner".into(),
        "Ally help" => "Helps your partner's build".into(),
        "Build core" => {
            let name = info.reason.split(" · ").nth(1).unwrap_or("a build");
            format!("Could start {name}")
        }
        "Per turn" => "Does something every turn".into(),
        "Lasting" => "Its effect lasts".into(),
        "Trigger" => "Grows as you play".into(),
        gain => format!("{gain} every turn"),
    })
}
fn shop(s: &State, cat: &Catalog, k: &Known, c: &Card) -> Answer {
    let step = k
        .plan
        .iter()
        .position(|a| a.kind == "BUY" && a.target_entity_id == c.entity_id);
    let second = k
        .others
        .iter()
        .any(|a| a.kind == "BUY" && a.target_entity_id == c.entity_id);
    let copies = s.copies(c);
    let short = c.cost - s.gold;
    let (title, tone) = match step {
        Some(0) => ("Buy this now".into(), Some(Tone::Go)),
        Some(_) => ("Buy this next".into(), Some(Tone::Go)),
        None if copies >= 2 && short <= 0 => ("Finishes a triple".into(), Some(Tone::Rare)),
        None if c.cost < 100 && short > 0 => (format!("{short} more gold to buy"), None),
        None if second => ("A close second".into(), Some(Tone::Go)),
        None => ("Not needed now".into(), None),
    };
    let mut facts = vec![];
    match copies {
        0 => {}
        1 => facts.push((Glyph::Hand, "Makes a pair".into())),
        _ => facts.push((Glyph::Hand, "Third copy".into())),
    }
    if c.ally_triple {
        facts.push((Glyph::Hand, "Third copy for your partner".into()));
    } else if c.ally_pair {
        facts.push((Glyph::Hand, "Makes a pair for your partner".into()));
    }
    let slot = c.zone_position as usize - 1;
    if let Some(swap) = k.swaps.iter().find(|v| v.shop == slot) {
        let d = swap.delta();
        facts.push((
            Glyph::Shield,
            if d.abs() < 3 {
                "Changes little in the next fight".into()
            } else {
                format!("{d:+}% to win the next fight")
            },
        ));
    }
    let info = crate::view::outlook(c, cat, k.build, None);
    if c.minion()
        && let Some(line) = growth(&info)
    {
        facts.push((Glyph::Up, line));
    }
    if copies == 1
        && let Some(n) = unseen(s, c)
    {
        facts.push((Glyph::Refresh, format!("Up to {n} more in the pool")));
    }
    done(SHOP, s.shop.len(), c, title, tone, facts)
}
fn board(s: &State, cat: &Catalog, k: &Known, c: &Card, weakest: Option<i32>) -> Answer {
    let step = k
        .plan
        .iter()
        .position(|a| a.kind == "SELL" && a.target_entity_id == c.entity_id);
    let guard = planner::sale_guard(s, c, k.build);
    let (title, tone) = match step {
        Some(0) => ("Sell this now".into(), Some(Tone::Lose)),
        Some(_) => ("Sell this soon".into(), Some(Tone::Lose)),
        None if weakest == Some(c.entity_id) => ("First to replace".into(), Some(Tone::Touch)),
        None if guard.is_some() => ("Keep this".into(), Some(Tone::Go)),
        None => ("Fine for now".into(), None),
    };
    let mut facts = vec![];
    match guard {
        Some("Golden") => facts.push((Glyph::Coin, "Golden".into())),
        Some("Pair") => {
            facts.push((Glyph::Hand, "Half of a pair".into()));
            if let Some(n) = unseen(s, c) {
                facts.push((Glyph::Refresh, format!("Up to {n} more in the pool")));
            }
        }
        Some("Lethal trade") => facts.push((Glyph::Skull, "Kills whatever it hits".into())),
        Some("Hand summon") => facts.push((Glyph::Hand, "Summons from your hand".into())),
        _ => {}
    }
    if k.exposed.contains(&(c.zone_position as usize - 1)) {
        facts.push((Glyph::Skull, "In reach of a cleave".into()));
    }
    if let Some(line) = growth(&crate::view::outlook(c, cat, k.build, None)) {
        facts.push((Glyph::Up, line));
    }
    done(BOARD, s.board.len(), c, title, tone, facts)
}
fn done(
    zone: usize,
    count: usize,
    c: &Card,
    title: String,
    tone: Option<Tone>,
    mut facts: Vec<(Glyph, String)>,
) -> Answer {
    facts.truncate(FACTS);
    Answer {
        zone,
        slot: c.zone_position,
        count,
        title,
        tone,
        facts,
    }
}
/// One answer for every card in the shop and on the board.
pub fn answers(s: &State, cat: &Catalog, k: &Known) -> Vec<Answer> {
    if s.phase != "recruit" || s.alternate || !s.choices.is_empty() || !s.valid() {
        return vec![];
    }
    // Only a full board has to give something up.
    let weakest = (s.board.len() == 7)
        .then(|| {
            s.board
                .iter()
                .filter(|c| planner::sale_guard(s, c, k.build).is_none())
                .min_by(|a, b| {
                    planner::value(a, &s.board, cat).total_cmp(&planner::value(b, &s.board, cat))
                })
                .map(|c| c.entity_id)
        })
        .flatten();
    s.shop
        .iter()
        .map(|c| shop(s, cat, k, c))
        .chain(s.board.iter().map(|c| board(s, cat, k, c, weakest)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(id: i32, pos: i32, name: &str) -> Card {
        Card {
            entity_id: id,
            zone_position: pos,
            name: name.into(),
            card_type: "MINION".into(),
            attack: 3,
            health: 3,
            cost: 3,
            tier: 2,
            ..Default::default()
        }
    }
    fn ask(s: &State, k: &Known, zone: usize, slot: i32) -> Answer {
        answers(s, &Catalog::default(), k)
            .into_iter()
            .find(|a| a.zone == zone && a.slot == slot)
            .unwrap()
    }
    const NONE: Known = Known {
        plan: &[],
        others: &[],
        swaps: &[],
        build: None,
        exposed: &[],
    };
    fn state() -> State {
        State {
            phase: "recruit".into(),
            gold: 3,
            shop: vec![card(1, 1, "A"), card(2, 2, "B"), card(3, 3, "C")],
            board: vec![card(11, 1, "A"), card(12, 2, "A"), card(13, 3, "B")],
            ..Default::default()
        }
    }
    #[test]
    fn the_plan_decides_the_headline() {
        let s = state();
        let plan = [Action {
            kind: "BUY",
            target_entity_id: 3,
            ..Default::default()
        }];
        let k = Known {
            plan: &plan,
            ..NONE
        };
        assert_eq!(ask(&s, &k, SHOP, 3).title, "Buy this now");
        let triple = ask(&s, &k, SHOP, 1);
        assert_eq!(triple.tone, Some(Tone::Rare));
        assert_eq!(triple.facts[0].1, "Third copy");
        let poor = State { gold: 1, ..s };
        assert_eq!(ask(&poor, &NONE, SHOP, 2).title, "2 more gold to buy");
    }
    #[test]
    fn small_combat_changes_are_not_dressed_up_as_gains() {
        let s = state();
        let swap = |win| Swap {
            shop: 1,
            outgoing: None,
            team: false,
            before: [50, 0, 50],
            after: [win, 0, 100 - win],
        };
        for (win, want) in [
            (52, "Changes little in the next fight"),
            (58, "+8% to win the next fight"),
            (41, "-9% to win the next fight"),
        ] {
            let k = Known {
                swaps: &[swap(win)],
                ..NONE
            };
            let a = ask(&s, &k, SHOP, 2);
            assert!(a.facts.iter().any(|f| f.1 == want), "{a:?}");
        }
    }
    #[test]
    fn a_pair_counts_every_copy_in_sight() {
        let mut s = state();
        s.scouted_copies.insert("B".into(), 2);
        // Tier 2 holds 14. One is on the board, one in the shop, two were scouted.
        let a = ask(&s, &NONE, SHOP, 2);
        assert!(a.facts.iter().any(|f| f.1 == "Up to 10 more in the pool"));
        assert!(a.facts.len() <= FACTS);
    }
    #[test]
    fn only_a_full_board_names_a_card_to_replace() {
        let mut s = state();
        assert_eq!(ask(&s, &NONE, BOARD, 3).title, "Fine for now");
        assert_eq!(ask(&s, &NONE, BOARD, 1).title, "Keep this");
        s.board = (1..=7)
            .map(|i| Card {
                attack: i,
                ..card(20 + i, i, &format!("M{i}"))
            })
            .collect();
        assert_eq!(ask(&s, &NONE, BOARD, 1).title, "First to replace");
        s.phase = "combat".into();
        assert!(answers(&s, &Catalog::default(), &NONE).is_empty());
    }
}
