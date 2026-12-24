//! One-of-a-kind cards of the normal Tavern on a small made-up card set.
use mechabob::{
    game::{
        engine::*,
        play,
        rules::Rules,
        script::{Draw, Effect, SHIELD},
        state::*,
    },
    model::{Catalog, Def},
};

const SPELL: &str = "BATTLEGROUND_SPELL";

fn def(id: &str, kind: &str, a: i32, h: i32, text: &str) -> Def {
    Def {
        card_id: format!("BG_{id}"),
        card_type: kind.into(),
        name: id.into(),
        tier: 1,
        cost: 1,
        attack: a,
        health: h,
        text: text.into(),
        is_pool_minion: kind == "MINION",
        is_pool_spell: kind == SPELL,
        ..Default::default()
    }
}
fn minion(id: &str, text: &str) -> Def {
    def(id, "MINION", 2, 2, text)
}
fn spell(id: &str, text: &str) -> Def {
    def(id, SPELL, 0, 0, text)
}
fn of(tribe: &str, d: Def) -> Def {
    Def {
        tribes: vec![tribe.into()],
        ..d
    }
}
/// Every card has to be understood, or the test proves nothing.
fn rules(more: Vec<Def>) -> Rules {
    let mut cards = vec![minion("Plain", "")];
    cards.extend(more);
    let rules = Rules::new(&Catalog {
        cards: (cards.into_iter())
            .map(|d| (d.card_id.clone(), d))
            .collect(),
        ..Default::default()
    });
    for d in &rules.cards {
        assert_eq!(d.script.gaps, Vec::<String>::new(), "{}", d.name);
        assert_eq!(d.script.fight_gaps, Vec::<String>::new(), "{}", d.name)
    }
    rules
}
fn unit(rules: &Rules, key: &str, uid: i32) -> Unit {
    let id = rules.id(&format!("BG_{key}")).unwrap();
    let d = rules.get(id);
    Unit {
        id,
        uid,
        a: d.a,
        h: d.h,
        kw: d.kw,
        cost: if d.minion() { 3 } else { d.cost },
        golden: d.golden,
        ..Default::default()
    }
}
/// A board and a hand, numbered from 1 and from 11.
fn player(rules: &Rules, board: &[&str], hand: &[&str]) -> Player {
    let row = |keys: &[&str], from: i32| {
        let units = keys.iter().zip(from..).map(|(k, n)| unit(rules, k, n));
        units.collect()
    };
    Player {
        turn: 8,
        hp: 30,
        gold: 10,
        tier: 5,
        refresh_cost: 1,
        counting: true,
        board: row(board, 1),
        hand: row(hand, 11),
        ..Default::default()
    }
}
fn act(rules: &Rules, p: &mut Player, a: Act) {
    Engine::new(rules, p, &mut play::Dice::new(1))
        .apply(a)
        .unwrap()
}
fn stats(p: &Player) -> Vec<(i32, i32)> {
    p.board.iter().map(|u| (u.a, u.h)).collect()
}

#[test]
fn a_target_of_the_wrong_type_gets_nothing() {
    let rules = rules(vec![
        of("NAGA", minion("Naga", "")),
        spell("Tide", "Give a Naga +1/+1 twice."),
        spell(
            "Shift",
            "Give a minion +1/+1 twice. If it's a Naga, repeat this.",
        ),
    ]);
    let mut p = player(
        &rules,
        &["Plain", "Naga"],
        &["Tide", "Tide", "Shift", "Shift"],
    );
    act(&rules, &mut p, Act::Play(11, 1, 0));
    assert_eq!(stats(&p), [(2, 2), (2, 2)]);
    act(&rules, &mut p, Act::Play(12, 2, 0));
    assert_eq!(stats(&p), [(2, 2), (4, 4)]);
    act(&rules, &mut p, Act::Play(13, 1, 0));
    act(&rules, &mut p, Act::Play(14, 2, 0));
    assert_eq!(stats(&p), [(4, 4), (8, 8)]);
}
#[test]
fn buffs_reach_a_type_and_golden_minions_twice() {
    let rules = rules(vec![
        of("NAGA", minion("Naga", "")),
        spell(
            "Queen",
            "Give your minions +2/+2. Give all your Naga another +2/+2.",
        ),
        spell(
            "Wave",
            "Give your minions +3/+3. Give Golden ones another +3/+3.",
        ),
        spell(
            "Tableware",
            "Give your minions +3/+3. Repeat for each different friendly minion type.",
        ),
    ]);
    let mut p = player(&rules, &["Plain", "Naga"], &["Queen", "Wave", "Tableware"]);
    act(&rules, &mut p, Act::Play(11, 0, 0));
    assert_eq!(stats(&p), [(4, 4), (6, 6)]);
    p.board[0].golden = true;
    act(&rules, &mut p, Act::Play(12, 0, 0));
    assert_eq!(stats(&p), [(10, 10), (9, 9)]);
    // Once for itself and once for Naga. A bonus for spells counts each time.
    p.spell_power = (1, 0);
    act(&rules, &mut p, Act::Play(13, 0, 0));
    assert_eq!(stats(&p), [(18, 16), (17, 15)]);
}
#[test]
fn cheaper_cards_stay_cheaper_until_the_next_refresh() {
    let rules = rules(vec![
        minion(
            "Banker",
            "Activate (1): Reduce the Cost of cards in the Tavern by (1).",
        ),
        spell("Coin", "Gain 1 Gold."),
    ]);
    let mut p = player(&rules, &["Banker"], &[]);
    p.shop = vec![
        unit(&rules, "Plain", 21),
        unit(&rules, "Plain", 22),
        unit(&rules, "Coin", 23),
    ];
    act(&rules, &mut p, Act::Activate(1, 0));
    assert_eq!(p.shop.iter().map(|u| u.cost).collect::<Vec<_>>(), [2, 2, 0]);
    act(&rules, &mut p, Act::Buy(21));
    assert_eq!((p.gold, p.shop[0].cost), (7, 2));
    act(&rules, &mut p, Act::Roll);
    let minions = p.shop.iter().filter(|u| rules.get(u.id).minion());
    assert!(minions.map(|u| u.cost).all(|c| c == 3));
}
#[test]
fn the_next_minion_bought_gets_the_stats_first() {
    let rules = rules(vec![minion(
        "Slab",
        "Activate (0): Give the next minion you buy this turn +30/+30 and double its stats.",
    )]);
    let mut p = player(&rules, &["Slab"], &[]);
    p.shop = vec![unit(&rules, "Plain", 21), unit(&rules, "Plain", 22)];
    act(&rules, &mut p, Act::Activate(1, 0));
    act(&rules, &mut p, Act::Buy(21));
    act(&rules, &mut p, Act::Buy(22));
    let hand: Vec<_> = p.hand.iter().map(|u| (u.a, u.h)).collect();
    assert_eq!(hand, [(64, 64), (2, 2)]);
}
#[test]
fn a_discard_takes_its_neighbors_along() {
    let rules = rules(vec![minion(
        "Fiend",
        "Activate (0): Discard a card and its neighbors. Gain 1 Gold for each discarded.",
    )]);
    for (card, gold, left) in [(11, 12, 2), (12, 13, 1), (14, 12, 2)] {
        let mut p = player(&rules, &["Fiend"], &["Plain", "Plain", "Plain", "Plain"]);
        act(&rules, &mut p, Act::Activate(1, card));
        assert_eq!((p.gold, p.hand.len()), (gold, left), "{card}");
    }
}
#[test]
fn a_sold_minion_passes_its_stats_on() {
    let rules = rules(vec![spell(
        "Channel",
        "Sell a friendly minion. Give its stats to a random friendly minion.",
    )]);
    let mut p = player(&rules, &["Plain", "Plain"], &["Channel"]);
    p.board[0].a = 20;
    act(&rules, &mut p, Act::Play(11, 1, 0));
    assert_eq!((stats(&p), p.gold), (vec![(22, 4)], 11));
}
#[test]
fn missions_are_rewarded_once() {
    let rules = rules(vec![
        minion(
            "Thorn",
            "Mission: Once 2 spells are cast on this, your Blood Gems give an extra +2/+2 this game. (2 left!)",
        ),
        minion(
            "Scarlet",
            "Mission: Once this reaches 6 Attack, gain Divine Shield permanently.",
        ),
        minion(
            "Cook",
            "Mission: Once friendly minions gain Bonus Keywords 2 times, get a Plain. (2 left!)",
        ),
        spell("Edge", "Give a minion +2 Attack."),
        spell("Wall", "Give a minion Taunt."),
    ]);
    let edges = ["Edge"; 6];
    let mut p = player(&rules, &["Thorn", "Scarlet"], &edges);
    let gems = p.gems;
    for n in 11..15 {
        act(&rules, &mut p, Act::Play(n, 1, 0))
    }
    assert_eq!(p.gems, (gems.0 + 2, gems.1 + 2));
    act(&rules, &mut p, Act::Play(15, 2, 0));
    assert_eq!(p.board[1].kw & SHIELD, 0);
    act(&rules, &mut p, Act::Play(16, 2, 0));
    assert_eq!(p.board[1].kw & SHIELD, SHIELD);

    let mut p = player(&rules, &["Cook", "Plain", "Plain", "Thorn"], &["Wall"; 5]);
    // A second Taunt on the same minion is no gain.
    for (n, to, cards) in [(11, 2, 4), (12, 2, 3), (13, 3, 3), (14, 4, 2), (15, 1, 1)] {
        act(&rules, &mut p, Act::Play(n, to, 0));
        assert_eq!(p.hand.len(), cards, "{n}")
    }
}
#[test]
fn end_of_turn_effects_can_run_early() {
    let rules = rules(vec![
        minion(
            "Engineer",
            "Activate (1): Trigger another friendly minion's end of turn effects.",
        ),
        minion("Baker", "At the end of your turn, gain +3/+3."),
    ]);
    let mut p = player(&rules, &["Engineer", "Baker"], &[]);
    act(&rules, &mut p, Act::Activate(1, 2));
    assert_eq!(stats(&p), [(2, 2), (5, 5)]);
}
#[test]
fn bounties_cast_again_and_magnets_stick_twice() {
    let rules = rules(vec![
        minion("Privateer", "Your Bounties cast twice."),
        spell("Big Bounty", "Give a minion +1/+1."),
        spell("Forest's Bounty", "Give a minion +1/+1."),
        of(
            "MECHANICAL",
            minion(
                "Boxer",
                "Whenever you Magnetize to a different minion, it also Magnetizes to this.",
            ),
        ),
        of("MECHANICAL", minion("Bot", "")),
        of("MECHANICAL", minion("Module", "<b>Magnetic</b>")),
    ]);
    let hand = ["Big Bounty", "Forest's Bounty", "Module"];
    let mut p = player(&rules, &["Privateer", "Boxer", "Bot"], &hand);
    act(&rules, &mut p, Act::Play(11, 1, 0));
    assert_eq!(p.board[0].a, 4);
    act(&rules, &mut p, Act::Play(12, 1, 0));
    assert_eq!(p.board[0].a, 5);
    act(&rules, &mut p, Act::Play(13, 3, 3));
    assert_eq!(stats(&p)[1..], [(4, 4), (4, 4)]);
}
#[test]
fn numbers_grow_with_what_the_turn_brought() {
    let rules = rules(vec![
        minion(
            "Balladist",
            "Battlecry: Give a minion +2 Health. (Improved by each Gold you spent this turn!)",
        ),
        minion(
            "Conductor",
            "Battlecry: Give a minion +2/+2 (Improved by each Orc-estra your team has played this game).",
        ),
    ]);
    let hand = ["Balladist", "Conductor", "Conductor"];
    let mut p = player(&rules, &["Plain"], &hand);
    p.shop = vec![unit(&rules, "Plain", 21)];
    act(&rules, &mut p, Act::Buy(21));
    act(&rules, &mut p, Act::Play(11, 1, 2));
    assert_eq!(p.board[0].h, 2 + 2 * 4);
    act(&rules, &mut p, Act::Play(12, 1, 2));
    act(&rules, &mut p, Act::Play(13, 1, 2));
    // The partner hears of both.
    assert_eq!((p.board[0].a, p.gifts.len()), (2 + 2 + 4, 2));
}
#[test]
fn the_partner_gets_what_is_not_chosen() {
    let more = ["A", "B", "C"].map(|n| minion(n, ""));
    let rules = rules(
        (more.into_iter())
            .chain([spell(
                "Bundle",
                "Discover a minion. Your teammate gets the other options.",
            )])
            .collect(),
    );
    let mut p = player(&rules, &[], &["Bundle"]);
    act(&rules, &mut p, Act::Play(11, 0, 0));
    assert_eq!(p.choices.len(), 3);
    let (mine, rest) = (p.choices[1].clone(), [p.choices[0].id, p.choices[2].id]);
    act(&rules, &mut p, Act::Pick(mine.uid));
    assert_eq!((p.hand.len(), p.hand[0].id), (1, mine.id));
    let gifts = p.gifts.iter().map(|g| match g {
        Effect::Get(Draw::Card(id), 1) => *id,
        g => panic!("{g:?}"),
    });
    assert_eq!(gifts.collect::<Vec<_>>(), rest);
}
#[test]
fn undead_that_do_not_fit_still_count() {
    let rules = rules(vec![
        minion(
            "Abomination",
            "Whenever you summon an Undead, gain +3/+3 permanently. (+9/+9 if it doesn't fit!)",
        ),
        Def {
            is_pool_minion: false,
            ..of("UNDEAD", def("Skeleton", "MINION", 1, 1, ""))
        },
        spell("Grave", "Summon a 1/1 Skeleton."),
    ]);
    let board = ["Abomination", "Plain", "Plain", "Plain", "Plain", "Plain"];
    let mut p = player(&rules, &board, &["Grave", "Grave"]);
    act(&rules, &mut p, Act::Play(11, 0, 0));
    assert_eq!((p.board.len(), p.board[0].a), (7, 5));
    act(&rules, &mut p, Act::Play(12, 0, 0));
    assert_eq!((p.board.len(), p.board[0].a), (7, 14));
}
