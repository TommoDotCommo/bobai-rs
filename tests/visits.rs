//! The Timewarped Tavern of the game engine on a small made-up card set.
use mechabob::{
    game::{
        bots::{Brain, Greedy},
        engine::*,
        lobby, play,
        rules::Rules,
        script::Count,
        state::*,
    },
    model::{Catalog, Def},
};
use std::collections::HashMap;

fn def(id: &str, name: &str, kind: &str, a: i32, h: i32, text: &str) -> Def {
    Def {
        card_id: id.into(),
        card_type: kind.into(),
        name: name.into(),
        tier: 1,
        attack: a,
        health: h,
        text: text.into(),
        ..Default::default()
    }
}
/// A card of the first visit.
fn warp(id: &str, cost: i32, kind: &str, text: &str) -> Def {
    Def {
        tier: 3,
        cost,
        is_warp: true,
        ..def(id, &format!("Timewarped {id}"), kind, 4, 4, text)
    }
}
fn minion(id: &str, text: &str) -> Def {
    warp(id, 1, "MINION", text)
}
fn with_tribe(d: Def, tribe: &str) -> Def {
    Def {
        tribes: vec![tribe.into()],
        ..d
    }
}
const SPELL: &str = "BATTLEGROUND_SPELL";

fn catalog(more: Vec<Def>) -> Catalog {
    let pool = |d: Def| Def {
        is_pool_minion: d.card_type == "MINION",
        is_pool_spell: d.card_type == SPELL,
        ..d
    };
    let mut cards = vec![
        pool(def("BLANK", "Blank", "MINION", 2, 3, "")),
        pool(with_tribe(
            def("FISH", "Fish", "MINION", 1, 2, ""),
            "MURLOC",
        )),
        pool(with_tribe(
            def("ROBOT", "Robot", "MINION", 2, 2, ""),
            "MECHANICAL",
        )),
        pool(Def {
            cost: 2,
            ..def("BREW", "Brew", SPELL, 0, 0, "Give a minion +2/+2.")
        }),
        pool(Def {
            cost: 2,
            ..def("COIN", "Coin", SPELL, 0, 0, "Gain 1 Gold.")
        }),
    ];
    // Fish is the only card here with a golden version.
    cards[1].golden_db = Some(2);
    cards[1].dbf_id = Some(1);
    cards.push(Def {
        dbf_id: Some(2),
        normal_db: Some(1),
        ..with_tribe(def("FISH_G", "Fish", "MINION", 2, 4, ""), "MURLOC")
    });
    cards.extend(more);
    let by_db = cards
        .iter()
        .filter_map(|d| Some((d.dbf_id?, format!("BG_{}", d.card_id))))
        .collect::<HashMap<_, _>>();
    let named = |d: Def| Def {
        card_id: format!("BG_{}", d.card_id),
        ..d
    };
    Catalog {
        by_db,
        cards: (cards.into_iter().map(named))
            .map(|d| (d.card_id.clone(), d))
            .collect(),
        ..Default::default()
    }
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
fn player(turn: i32) -> Player {
    Player {
        turn,
        hp: 30,
        gold: 7,
        tier: 3,
        upgrade: Some(6),
        refresh_cost: 1,
        counting: true,
        ..Default::default()
    }
}
fn act(rules: &Rules, p: &mut Player, a: Act) {
    Engine::new(rules, p, &mut play::Dice::new(1))
        .apply(a)
        .unwrap()
}
fn next_turn(rules: &Rules, p: &mut Player) {
    Engine::new(rules, p, &mut play::Dice::new(5)).next_turn()
}
fn stats(u: &Unit) -> (i32, i32) {
    (u.a, u.h)
}
/// Every card of this set has to be understood, or the test proves nothing.
fn rules(more: Vec<Def>) -> Rules {
    let rules = Rules::new(&catalog(more));
    for d in &rules.cards {
        assert_eq!(d.script.gaps, Vec::<String>::new(), "{}", d.name);
        assert_eq!(d.script.fight_gaps, Vec::<String>::new(), "{}", d.name)
    }
    rules
}
fn power(id: &str, name: &str, text: &str) -> [Def; 2] {
    let hero = def(id, name, "HERO_POWER", 0, 0, text);
    let text = format!("Make '{name}' your second Hero Power.");
    [hero, warp(&format!("OF_{id}"), 1, "SPELL", &text)]
}

#[test]
fn a_visit_sells_for_chronum_before_the_tavern_opens() {
    let mut set: Vec<Def> = (0..4)
        .map(|n| warp(&format!("M{n}"), 1 + n % 2, "MINION", ""))
        .collect();
    set.push(warp("GOLD", 1, SPELL, "Gain 3 Gold."));
    set.extend(power("SHIELD", "Shieldwork", "Gain 2 Gold."));
    let rules = rules(set);
    assert_eq!(rules.warps.len(), 6);
    let mut p = player(4);
    next_turn(&rules, &mut p);
    assert!(!p.warp && !p.shop.is_empty());
    assert_eq!(p.upgrade, Some(5));
    next_turn(&rules, &mut p);
    // Three minions and two spells, one of which is a Hero Power.
    assert!(p.warp && p.shop.is_empty());
    let minions = p.choices.iter().filter(|u| rules.get(u.id).minion());
    assert_eq!((p.choices.len(), minions.count()), (5, 3));
    assert_eq!((p.gold, p.wallet(), p.upgrade), (2, 8, Some(5)));
    let gold = rules.id("BG_GOLD").unwrap();
    let coins = p.choices.iter().find(|u| u.id == gold).unwrap().uid;
    act(&rules, &mut p, Act::Pick(coins));
    // One Chronum is left, so the dear cards are gone.
    assert!(p.warp && p.choices.iter().all(|u| u.cost == 1));
    assert_eq!((p.chronum(), p.wallet(), p.hand.len()), (1, 8, 1));
    let last = p.choices[0].uid;
    act(&rules, &mut p, Act::Pick(last));
    assert!(!p.warp && p.choices.is_empty() && !p.shop.is_empty());
    assert_eq!((p.gold, p.chronum(), p.upgrade), (8, 0, Some(4)));
    act(&rules, &mut p, Act::Play(coins, 0, 0));
    assert_eq!(p.gold, 11);
}
#[test]
fn a_second_power_has_its_own_limit_and_is_never_the_first() {
    let mut set = vec![minion("M", "")];
    set.extend(power("SHIELD", "Shieldwork", "Give a minion +1/+1."));
    set.extend(power("PURSE", "Purse", "Gain 2 Gold."));
    let rules = rules(set);
    let mut p = player(5);
    let own = rules.id("BG_SHIELD").unwrap();
    Engine::new(&rules, &mut p, &mut play::Dice::new(3)).take_power(own);
    p.board = vec![unit(&rules, "BLANK", 1)];
    next_turn(&rules, &mut p);
    let offered: Vec<&str> = (p.choices.iter().map(|u| &rules.get(u.id).key))
        .filter(|k| k.starts_with("BG_OF"))
        .map(|k| k.as_str())
        .collect();
    assert_eq!(offered, ["BG_OF_PURSE"]);
    let id = rules.id("BG_OF_PURSE").unwrap();
    let uid = p.choices.iter().find(|u| u.id == id).unwrap().uid;
    act(&rules, &mut p, Act::Pick(uid));
    while p.warp {
        let uid = p.choices[0].uid;
        act(&rules, &mut p, Act::Pick(uid))
    }
    if p.second.is_none() {
        act(&rules, &mut p, Act::Play(uid, 0, 0))
    }
    let gold = p.gold;
    act(&rules, &mut p, Act::Second(0));
    act(&rules, &mut p, Act::Power(1));
    assert_eq!((p.gold, stats(&p.board[0])), (gold + 2, (3, 4)));
    let again = Engine::new(&rules, &mut p, &mut play::Dice::new(1)).apply(Act::Second(0));
    assert!(again.is_err());
}
#[test]
fn minions_change_prices_only_while_they_are_there() {
    let rules = rules(vec![
        minion("SALE", "Tavern spells that give stats cost (1) less."),
        minion("CLERK", "Two Tavern spells each turn cost (1) less."),
    ]);
    let costs = |p: &Player| -> Vec<i32> { p.shop.iter().map(|u| u.cost).collect() };
    let mut p = player(4);
    p.shop = vec![unit(&rules, "BREW", 1), unit(&rules, "COIN", 2)];
    p.hand = vec![unit(&rules, "SALE", 3)];
    act(&rules, &mut p, Act::Play(3, 0, 1));
    assert_eq!(costs(&p), [1, 2]);
    act(&rules, &mut p, Act::Sell(3));
    assert_eq!(costs(&p), [2, 2]);
    p.hand = vec![unit(&rules, "CLERK", 4)];
    p.shop.push(unit(&rules, "COIN", 5));
    p.shop.push(unit(&rules, "COIN", 6));
    act(&rules, &mut p, Act::Play(4, 0, 1));
    p.gold = 10;
    act(&rules, &mut p, Act::Buy(5));
    act(&rules, &mut p, Act::Buy(6));
    assert_eq!((p.gold, costs(&p)), (8, vec![2, 2]));
}
#[test]
fn cards_that_improve_each_turn_do_so_in_hand_and_on_the_board() {
    let set = vec![
        warp("PIG", 1, SPELL, "Gain 2 Gold. <i>(Improves each turn!)</i>"),
        minion(
            "SCOUT",
            "When you sell this, <b>Discover</b> a Tier 1 minion. <i>(Improves each turn!)</i>",
        ),
        Def {
            is_pool_minion: true,
            tier: 2,
            ..def("TWO", "Two", "MINION", 3, 3, "")
        },
    ];
    let rules = rules(set);
    let mut p = player(6);
    p.hand = vec![unit(&rules, "PIG", 1)];
    p.board = vec![unit(&rules, "SCOUT", 2)];
    next_turn(&rules, &mut p);
    let gold = p.gold;
    act(&rules, &mut p, Act::Play(1, 0, 0));
    assert_eq!(p.gold, gold + 4);
    act(&rules, &mut p, Act::Sell(2));
    let two = rules.id("BG_TWO").unwrap();
    assert!(!p.choices.is_empty() && p.choices.iter().all(|u| u.id == two));
}
#[test]
fn gained_stats_reach_the_hand() {
    let text = |n: &str| {
        format!(
            "After this gains stats, also give {n}the stats to the two left-most minions in your hand."
        )
    };
    let rules = rules(vec![
        minion("ONCE", &text("")),
        minion("TWICE", &text("twice ")),
    ]);
    for (key, by) in [("ONCE", 1), ("TWICE", 2)] {
        let mut p = player(4);
        p.board = vec![unit(&rules, key, 1)];
        let hand = ["BREW", "BLANK", "ROBOT", "FISH"].into_iter().zip(2..);
        p.hand = hand.map(|(k, n)| unit(&rules, k, n)).collect();
        act(&rules, &mut p, Act::Play(2, 1, 0));
        assert_eq!(stats(&p.board[0]), (6, 6));
        let hand: Vec<_> = p.hand.iter().map(stats).collect();
        assert_eq!(
            hand,
            [(2 + 2 * by, 3 + 2 * by), (2 + 2 * by, 2 + 2 * by), (1, 2)]
        )
    }
}
#[test]
fn some_triggers_run_out_until_the_next_turn() {
    let rules = rules(vec![minion(
        "NUMB",
        "Whenever you cast a spell on this, gain 1 Gold. <i>(Twice per turn.)</i>",
    )]);
    let mut p = player(6);
    p.board = vec![unit(&rules, "NUMB", 9)];
    p.hand = (1..=4).map(|n| unit(&rules, "BREW", n)).collect();
    for n in 1..=3 {
        act(&rules, &mut p, Act::Play(n, 9, 0))
    }
    assert_eq!((p.gold, stats(&p.board[0])), (9, (10, 10)));
    next_turn(&rules, &mut p);
    let gold = p.gold;
    act(&rules, &mut p, Act::Play(4, 9, 0));
    assert_eq!(p.gold, gold + 1);
}
#[test]
fn magnetizing_multiplies_the_whole_mech() {
    let part = |id: &str, word: &str| Def {
        mechanics: vec!["MAGNETIC".into()],
        ..with_tribe(
            minion(
                id,
                &format!(
                    "<b>Magnetic</b> After you <b>Magnetize</b> this, {word} the target's stats."
                ),
            ),
            "MECHANICAL",
        )
    };
    let rules = rules(vec![part("GEAR", "double"), part("GEARS", "triple")]);
    for (key, by) in [("GEAR", 2), ("GEARS", 3)] {
        let mut p = player(4);
        p.board = vec![unit(&rules, "ROBOT", 1)];
        p.hand = vec![unit(&rules, key, 2)];
        act(&rules, &mut p, Act::Play(2, 0, 1));
        assert_eq!((p.board.len(), stats(&p.board[0])), (1, (6 * by, 6 * by)))
    }
}
#[test]
fn a_golden_battlecry_reaches_a_second_minion() {
    let rules = rules(vec![minion(
        "SLING",
        "<b>Battlecry:</b> Make two other Murlocs Golden.",
    )]);
    let mut p = player(4);
    p.board = ["FISH", "FISH", "BLANK"]
        .into_iter()
        .zip(1..)
        .map(|(k, n)| unit(&rules, k, n))
        .collect();
    p.hand = vec![unit(&rules, "SLING", 9)];
    act(&rules, &mut p, Act::Play(9, 1, 4));
    let gold: Vec<bool> = p.board.iter().map(|u| u.golden).collect();
    assert_eq!(gold, [true, true, false, false]);
}
#[test]
fn two_choices_open_one_after_the_other() {
    let rules = rules(vec![minion(
        "BLEND",
        "<b>Activate (1):</b> Choose another friendly minion. <b>Discover</b> 2 minions of the same type.",
    )]);
    let mut p = player(4);
    p.board = vec![unit(&rules, "BLEND", 1), unit(&rules, "ROBOT", 2)];
    act(&rules, &mut p, Act::Activate(1, 2));
    let robot = rules.id("BG_ROBOT").unwrap();
    for n in 0..2 {
        assert_eq!(p.hand.len(), n);
        // The second choice still knows the type.
        assert!(!p.choices.is_empty() && p.choices.iter().all(|u| u.id == robot));
        let uid = p.choices[0].uid;
        act(&rules, &mut p, Act::Pick(uid))
    }
    assert!(p.choices.is_empty());
    assert_eq!(p.hand.len(), 2);
}
#[test]
fn the_simulator_sees_the_numbers_of_the_moment() {
    let cat = catalog(vec![
        minion(
            "Converter",
            "<b>Deathrattle:</b> Give your Deity +3/+3. <i>(Improved by each card you've discarded this game!)</i>",
        ),
        minion(
            "Promo-Drake",
            "<b>Start of Combat:</b> Give your minions +5/+5. At the end of your turn, improve this.",
        ),
    ]);
    let rules = Rules::new(&cat);
    let mut p = player(4);
    p.board = vec![unit(&rules, "Converter", 1), unit(&rules, "Promo-Drake", 2)];
    p.counts[Count::Discards as usize] = 2;
    let numbers = |p: &Player| -> Vec<_> {
        let seen = lobby::seen(p, &rules, &cat, None);
        seen.board.iter().map(|c| c.script_stats).collect()
    };
    assert_eq!(numbers(&p), [Some((9, 9)), Some((5, 5))]);
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).end_turn();
    assert_eq!(numbers(&p), [Some((9, 9)), Some((10, 10))]);
}
#[test]
fn whole_games_with_visits_repeat_and_have_no_faults() {
    let mut set: Vec<Def> = (0..6)
        .map(|n| warp(&format!("M{n}"), 1 + n % 2, "MINION", ""))
        .collect();
    set.push(warp("GOLD", 1, SPELL, "Gain 3 Gold."));
    set.extend(power("SHIELD", "Shieldwork", "Give a minion +1/+1."));
    let late: Vec<Def> = (set.iter().filter(|d| d.is_warp).cloned())
        .map(|d| Def {
            card_id: format!("{}_LATE", d.card_id),
            name: format!("{} late", d.name),
            tier: 5,
            ..d
        })
        .collect();
    set.extend(late);
    let cat = catalog(set);
    let rules = Rules::new(&cat);
    let play = || {
        let mut brains: Vec<Box<dyn Brain>> = (0..lobby::SEATS as u64)
            .map(|s| Box::new(Greedy::new(s)) as Box<dyn Brain>)
            .collect();
        lobby::play(&rules, &cat, &mut brains, 11, Default::default())
    };
    let (a, b) = (play(), play());
    assert_eq!(a.faults, Vec::<String>::new());
    assert!(a.turns >= 6);
    assert_eq!((a.places, a.actions), (b.places, b.actions));
}
