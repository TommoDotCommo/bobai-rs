//! The game engine on a small made-up card set.
use mechabob::{
    coach::{Step, Tape},
    combat::{Clash, Cue, clash},
    game::{
        bots::{Brain, Greedy, Plan, Planner, Random},
        engine::*,
        learn::{self, Learner, Match, Net},
        lobby::*,
        play,
        practice::{self, Order, Practice, Scene, Skill},
        replay,
        rules::Rules,
        state::*,
        versus,
    },
    log::Seen,
    model::{Card, Catalog, Def, State},
};
use rand::{SeedableRng, rngs::StdRng};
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
        is_pool_minion: kind == "MINION",
        is_pool_spell: kind == "BATTLEGROUND_SPELL",
        ..Default::default()
    }
}
fn catalog() -> Catalog {
    let mut cards = vec![
        def("BG_BLANK", "Blank", "MINION", 2, 3, ""),
        def(
            "BG_GREET",
            "Greeter",
            "MINION",
            1,
            1,
            "<b>Battlecry:</b> Give a minion +2/+1.",
        ),
        def("BG_MECH", "Tinker", "MINION", 2, 2, ""),
        def("BG_BOLT", "Boltling", "MINION", 1, 4, "<b>Magnetic</b>"),
        def(
            "BG_RALLY",
            "Banner",
            "MINION",
            3,
            3,
            "At the end of your turn, gain +1/+1.",
        ),
        def(
            "BG_ODD",
            "Oddity",
            "MINION",
            1,
            1,
            "<b>Battlecry:</b> Reverse the Tavern.",
        ),
        def(
            "BG_CROWN",
            "Crown",
            "BATTLEGROUND_SPELL",
            0,
            0,
            "Give minions in the Tavern +2/+2 this game.",
        ),
        def(
            "BG_COIN",
            "Purse",
            "BATTLEGROUND_SPELL",
            0,
            0,
            "Gain 1 Gold.",
        ),
    ];
    cards[2].tribes = vec!["MECHANICAL".into()];
    cards[3].tribes = vec!["MECHANICAL".into()];
    cards[3].mechanics = vec!["MAGNETIC".into()];
    // Blank is the only card here with a golden version.
    cards[0].dbf_id = Some(1);
    cards[0].golden_db = Some(2);
    let mut gold = def("BG_BLANK_G", "Blank", "MINION", 4, 6, "");
    gold.dbf_id = Some(2);
    gold.normal_db = Some(1);
    gold.is_pool_minion = false;
    cards.push(gold);
    let mut reward = def(
        "TB_BaconShop_Triples_01",
        "Triple Reward",
        "SPELL",
        0,
        0,
        "",
    );
    reward.is_pool_spell = false;
    cards.push(reward);
    Catalog {
        by_db: HashMap::from([(1, "BG_BLANK".into()), (2, "BG_BLANK_G".into())]),
        cards: cards.into_iter().map(|d| (d.card_id.clone(), d)).collect(),
        ..Default::default()
    }
}
fn unit(rules: &Rules, key: &str, uid: i32) -> Unit {
    let id = rules.id(key).unwrap();
    let d = rules.get(id);
    Unit {
        id,
        uid,
        a: d.a,
        h: d.h,
        kw: d.kw,
        cost: 3,
        golden: d.golden,
        tier: 2,
        ..Default::default()
    }
}
fn player() -> Player {
    Player {
        turn: 5,
        hp: 30,
        gold: 7,
        tier: 1,
        upgrade: Some(2),
        refresh_cost: 1,
        ..Default::default()
    }
}
fn stats(u: &Unit) -> (i32, i32) {
    (u.a, u.h)
}
fn act(rules: &Rules, p: &mut Player, a: Act) -> Result<(), &'static str> {
    Engine::new(rules, p, &mut play::Dice::new(1)).apply(a)
}

#[test]
fn shop_prices_and_limits() {
    let rules = Rules::new(&catalog());
    let mut p = player();
    p.shop = vec![unit(&rules, "BG_BLANK", 1), unit(&rules, "BG_GREET", 2)];
    act(&rules, &mut p, Act::Buy(1)).unwrap();
    assert_eq!((p.gold, p.hand.len(), p.shop.len()), (4, 1, 1));
    act(&rules, &mut p, Act::Play(1, 0, 1)).unwrap();
    act(&rules, &mut p, Act::Sell(1)).unwrap();
    assert_eq!((p.gold, p.board.len()), (5, 0));
    act(&rules, &mut p, Act::Level).unwrap();
    assert_eq!((p.gold, p.tier, p.upgrade), (3, 2, Some(UPGRADE[2])));
    act(&rules, &mut p, Act::Roll).unwrap();
    // Four minions and one spell on Tier 2.
    assert_eq!((p.gold, p.shop.len()), (2, SHOP_MINIONS[2] + 1));
    let first = p.shop[0].uid;
    assert!(act(&rules, &mut p, Act::Buy(first)).is_err());
    assert_eq!(p.gold, 2);
}
#[test]
fn battlecry_reaches_its_target() {
    let rules = Rules::new(&catalog());
    let mut p = player();
    p.board = vec![unit(&rules, "BG_BLANK", 1)];
    p.hand = vec![unit(&rules, "BG_GREET", 2)];
    act(&rules, &mut p, Act::Play(2, 1, 1)).unwrap();
    assert_eq!(p.board.iter().map(|u| u.uid).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(stats(&p.board[1]), (4, 4));
}
#[test]
fn three_copies_combine_and_keep_their_gains() {
    let rules = Rules::new(&catalog());
    let mut p = player();
    p.board = vec![unit(&rules, "BG_BLANK", 1), unit(&rules, "BG_BLANK", 2)];
    p.board[0].a += 5;
    p.shop = vec![unit(&rules, "BG_BLANK", 3)];
    act(&rules, &mut p, Act::Buy(3)).unwrap();
    assert!(p.board.is_empty());
    assert_eq!(p.hand.len(), 1);
    assert!(p.hand[0].golden);
    assert_eq!(stats(&p.hand[0]), (9, 6));
    // Playing it pays the reward.
    let uid = p.hand[0].uid;
    act(&rules, &mut p, Act::Play(uid, 0, 1)).unwrap();
    assert_eq!(rules.get(p.hand[0].id).name, "Triple Reward");
}
#[test]
fn magnetic_joins_a_mech_when_the_board_is_full() {
    let rules = Rules::new(&catalog());
    let mut p = player();
    p.board = (1..=7)
        .map(|n| unit(&rules, if n == 4 { "BG_MECH" } else { "BG_GREET" }, n))
        .collect();
    p.hand = vec![unit(&rules, "BG_BOLT", 9)];
    act(&rules, &mut p, Act::Play(9, 0, 4)).unwrap();
    assert_eq!((p.board.len(), p.hand.len()), (7, 0));
    assert_eq!(stats(&p.board[3]), (3, 6));
}
#[test]
fn tavern_bonuses_last_and_new_turns_pay_income() {
    let rules = Rules::new(&catalog());
    let mut p = player();
    p.board = vec![unit(&rules, "BG_RALLY", 1)];
    p.hand = vec![unit(&rules, "BG_CROWN", 2)];
    p.shop = vec![unit(&rules, "BG_BLANK", 3)];
    act(&rules, &mut p, Act::Play(2, 0, 0)).unwrap();
    assert_eq!(stats(&p.shop[0]), (4, 5));
    Engine::new(&rules, &mut p, &mut play::Dice::new(4)).next_turn();
    assert_eq!((p.turn, p.gold, p.upgrade), (6, 8, Some(1)));
    assert_eq!(stats(&p.board[0]), (4, 4));
    for u in p.shop.iter().filter(|u| rules.get(u.id).minion()) {
        let d = rules.get(u.id);
        assert_eq!(stats(u), (d.a + 2, d.h + 2));
    }
}
#[test]
fn unknown_text_is_reported_and_not_guessed() {
    let rules = Rules::new(&catalog());
    let mut p = player();
    p.hand = vec![unit(&rules, "BG_ODD", 1)];
    let mut dice = play::Dice::new(1);
    let mut e = Engine::new(&rules, &mut p, &mut dice);
    e.apply(Act::Play(1, 0, 1)).unwrap();
    assert_eq!(e.gaps, ["Oddity: Battlecry: Reverse the Tavern."]);
}
#[test]
fn random_turns_stay_legal_and_repeat() {
    let rules = Rules::new(&catalog());
    let a = play::random_games(&rules, 60, 12, 7);
    assert_eq!(a.broken, Vec::<String>::new());
    assert_eq!(a.turns, 60 * 12);
    let b = play::random_games(&rules, 60, 12, 7);
    assert_eq!(a.actions, b.actions);
}

fn card(cat: &Catalog, key: &str, uid: i32) -> Card {
    let d = &cat.cards[key];
    Card {
        entity_id: uid,
        card_id: key.into(),
        name: d.name.clone(),
        card_type: d.card_type.clone(),
        attack: d.attack,
        health: d.health,
        cost: 3,
        ..Default::default()
    }
}
fn state(gold: i32) -> State {
    State {
        phase: "recruit".into(),
        turn: 5,
        gold,
        health: 30,
        tavern_tier: 1,
        tavern_upgrade_cost: Some(2),
        refresh_cost: Some(1),
        ..Default::default()
    }
}
fn step(state: State, action: &str, played: i32) -> Step {
    Step {
        state,
        action: action.into(),
        played,
        ..Default::default()
    }
}
#[test]
fn replay_tells_matches_from_mismatches_and_moved_cards() {
    let cat = catalog();
    let mut one = state(7);
    one.shop = vec![card(&cat, "BG_BLANK", 1), card(&cat, "BG_GREET", 2)];
    // The purchase works as the rules say.
    let mut two = state(4);
    two.shop = vec![card(&cat, "BG_GREET", 2)];
    two.hand = vec![card(&cat, "BG_BLANK", 1)];
    // This refresh cost 3 Gold, which the engine cannot explain.
    let mut three = state(1);
    three.shop = vec![card(&cat, "BG_MECH", 3)];
    three.hand = two.hand.clone();
    let mut moved = step(two.clone(), "BUY", 2);
    moved.position = 1;
    let tape = Tape {
        steps: vec![
            step(one, "BUY", 1),
            moved,
            step(two, "ROLL", 0),
            step(three, "ROLL", 0),
        ],
        ..Default::default()
    };
    let r = replay::run(&cat, &[("made up".into(), tape)]);
    let v: Vec<_> = r.steps.iter().map(|s| &s.verdict).collect();
    assert_eq!(*v[0], replay::Verdict::Match);
    assert!(matches!(v[1], replay::Verdict::Skipped(_)));
    let replay::Verdict::Differs(why) = v[2] else {
        panic!("{:?}", v[2])
    };
    assert!(why.contains(&"Gold 3, recorded 1".to_string()), "{why:?}");
}
#[test]
fn one_odd_card_does_not_become_a_type_bonus() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let mut s = state(7);
    s.shop = vec![
        card(&cat, "BG_MECH", 1),
        card(&cat, "BG_BLANK", 2),
        card(&cat, "BG_GREET", 3),
    ];
    s.shop[0].attack += 6;
    s.shop[0].health += 6;
    let (p, _) = observe(&s, &rules, None);
    let mech = rules.get(rules.id("BG_MECH").unwrap()).tribes;
    assert_eq!(p.in_tavern(mech, 0, 1), (0, 0));
    // Every card higher means a bonus for the whole Tavern.
    for c in &mut s.shop[1..] {
        c.attack += 6;
        c.health += 6
    }
    let (p, _) = observe(&s, &rules, None);
    assert_eq!(p.in_tavern(mech, 0, 1), (6, 6));
    assert_eq!(p.in_tavern(0, 0, 1), (6, 6));
}

#[test]
fn a_minion_can_only_be_activated_once_per_turn() {
    let mut cat = catalog();
    let d = def(
        "BG_LEVER",
        "Lever",
        "MINION",
        1,
        1,
        "<b>Activate (1):</b> Gain +1/+1.",
    );
    cat.cards.insert(d.card_id.clone(), d);
    let rules = Rules::new(&cat);
    let mut p = player();
    p.board = vec![unit(&rules, "BG_LEVER", 1)];
    act(&rules, &mut p, Act::Activate(1, 0)).unwrap();
    assert_eq!((p.gold, stats(&p.board[0])), (6, (2, 2)));
    assert!(act(&rules, &mut p, Act::Activate(1, 0)).is_err());
    assert_eq!((p.gold, stats(&p.board[0])), (6, (2, 2)));
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).next_turn();
    assert!(!p.board[0].used);
}

fn fighter(name: &str, a: i32, h: i32, tier: i32) -> Card {
    Card {
        name: name.into(),
        card_type: "MINION".into(),
        attack: a,
        health: h,
        tier,
        ..Default::default()
    }
}
fn side(tier: i32, board: Vec<Card>) -> Seen {
    Seen {
        tier,
        board,
        ..Default::default()
    }
}
#[test]
fn a_team_fight_uses_both_partners_and_scores_the_survivors() {
    let cat = Catalog::default();
    let none = side(1, vec![]);
    let weak = side(2, vec![fighter("A", 1, 1, 1)]);
    let strong = side(3, vec![fighter("B", 9, 90, 4), fighter("C", 9, 90, 2)]);
    for seed in 0..50 {
        let mut rng = StdRng::seed_from_u64(seed);
        // The second partner wins after the first one falls. The higher tier of
        // the two counts, plus the tiers of everyone left standing.
        let end = clash([[&weak, &strong], [&weak, &weak]], &cat, &mut rng);
        assert_eq!((end.winner, end.damage), (Some(0), 3 + 4 + 2));
        assert_eq!(end.spoils[0][1].kept.len(), 2);
        // A partner who never had to fight still counts.
        let end = clash([[&weak, &weak], [&strong, &weak]], &cat, &mut rng);
        assert_eq!((end.winner, end.damage), (Some(1), 3 + 4 + 2 + 1));
        let end = clash([[&none, &none], [&none, &none]], &cat, &mut rng);
        assert_eq!(end, Clash::default());
        // Opening effects count for either side: 2/2 becomes 4/4 and beats 3/3.
        let plain = side(1, vec![fighter("D", 3, 3, 1)]);
        let opens = side(1, vec![fighter("Runic Arcanist", 2, 2, 1)]);
        for (n, teams) in [
            [[&opens, &none], [&plain, &none]],
            [[&plain, &none], [&opens, &none]],
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(clash(teams, &cat, &mut rng).winner, Some(n));
        }
    }
}

#[test]
fn the_shared_pool_runs_out() {
    let rules = Rules::new(&catalog());
    let mut pool = Pool::new(&rules, 1);
    let blank = rules.id("BG_BLANK").unwrap();
    for _ in 0..COPIES[1] {
        assert_eq!(pool.card(&[blank], Place::Shop), Some(blank));
    }
    assert_eq!(pool.left(blank), 0);
    assert_eq!(pool.card(&[blank], Place::Shop), None);
    // Tavern spells are not counted.
    let coin = rules.id("BG_COIN").unwrap();
    assert!((0..99).all(|_| pool.card(&[coin], Place::Shop) == Some(coin)));
}
#[test]
fn a_golden_minion_holds_three_copies() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let mut lobby = Lobby::new(&rules, &cat, 1);
    for p in &mut lobby.players {
        p.shop.clear()
    }
    let blank = rules.id("BG_BLANK").unwrap() as usize;
    assert_eq!(lobby.recount()[blank], COPIES[1]);
    lobby.players[0].board = vec![unit(&rules, "BG_BLANK_G", 1)];
    lobby.players[5].hand = vec![unit(&rules, "BG_BLANK", 1)];
    assert_eq!(lobby.recount()[blank], COPIES[1] - 4);
}
#[test]
fn passed_cards_reach_the_partner() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let mut lobby = Lobby::new(&rules, &cat, 1);
    lobby.players[2].hand = vec![unit(&rules, "BG_BLANK", 900)];
    lobby.players[3].hand = vec![unit(&rules, "BG_GREET", 900)];
    lobby.act(2, Act::Pass(900)).unwrap();
    assert!(lobby.players[2].hand.is_empty());
    let hand = &lobby.players[3].hand;
    assert_eq!(hand.len(), 2);
    assert_ne!(hand[0].uid, hand[1].uid);
    // A refused action changes nothing.
    let before = lobby.players[3].clone();
    assert!(lobby.act(3, Act::Pass(12345)).is_err());
    assert_eq!(lobby.players[3].hand, before.hand);
    assert_eq!(lobby.players[3].gold, before.gold);
}

struct Idle;
impl Brain for Idle {
    fn act(&mut self, _: &Rules, _: &Player, _: &Player) -> Option<Act> {
        None
    }
}
#[test]
fn damage_is_capped_until_the_first_team_falls() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let mut lobby = Lobby::new(&rules, &cat, 3);
    // One unbeatable team deals 6 + 7 + 7 = 20 against empty boards.
    for seat in [0, 1] {
        let mut u = unit(&rules, "BG_BLANK_G", 0);
        (u.a, u.h) = (50, 50);
        lobby.players[seat].tier = 6;
        lobby.players[seat].board = (1..=7).map(|uid| Unit { uid, ..u.clone() }).collect();
    }
    let mut brains: Vec<Box<dyn Brain>> = (0..SEATS)
        .map(|_| -> Box<dyn Brain> { Box::new(Idle) })
        .collect();
    assert!(lobby.round(&mut brains));
    let mut left: Vec<i32> = lobby.teams.iter().map(|t| t.hp + t.armor).collect();
    left.sort();
    assert_eq!(
        left,
        [30 + ARMOR - DAMAGE_CAP, 30 + ARMOR, 30 + ARMOR, 30 + ARMOR]
    );
    while lobby.round(&mut brains) {}
    let mut ends: Vec<(usize, i32)> = lobby.teams.iter().map(|t| (t.place, t.hp)).collect();
    ends.sort();
    // Four capped hits of 15 finish the first team, then 20 lands in full.
    assert_eq!(
        ends,
        [(0, 30), (2, 54 - 45 - 20), (3, 54 - 45 - 20), (4, 54 - 60)]
    );
    assert_eq!(lobby.out.places[0], 1);
}
#[test]
fn whole_games_keep_every_card_accounted_for() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    for seed in 0..12 {
        let game = || {
            let mut brains: Vec<Box<dyn Brain>> = (0..SEATS as u64)
                .map(|s| -> Box<dyn Brain> {
                    if s < 4 {
                        Box::new(Greedy::new(s))
                    } else {
                        Box::new(Random::new(s))
                    }
                })
                .collect();
            let mut lobby = Lobby::new(&rules, &cat, seed);
            loop {
                let more = lobby.round(&mut brains);
                assert_eq!(lobby.counted(), lobby.recount());
                if !more {
                    return lobby.out;
                }
            }
        };
        let out = game();
        assert_eq!(out.faults, Vec::<String>::new());
        assert!(
            out.places.iter().all(|p| (1..=TEAMS).contains(p)),
            "{:?}",
            out.places
        );
        // The same seed always plays the same game.
        assert_eq!(out, game());
    }
}

#[test]
fn paying_with_health_can_change_the_shop() {
    let mut cat = catalog();
    for d in [
        def(
            "BG_DEBT",
            "Debt",
            "MINION",
            5,
            5,
            "This costs Health to buy instead of Gold.",
        ),
        def(
            "BG_IMP",
            "Imp",
            "MINION",
            1,
            1,
            "After your hero takes damage, consume the highest-Health minion in the Tavern to gain its stats.",
        ),
    ] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    let rules = Rules::new(&cat);
    let mut p = player();
    p.board = vec![unit(&rules, "BG_IMP", 1)];
    p.shop = vec![unit(&rules, "BG_BLANK", 2), unit(&rules, "BG_DEBT", 3)];
    act(&rules, &mut p, Act::Buy(3)).unwrap();
    // The bought card is safe in hand, and the Imp ate the other one.
    assert_eq!((p.hp, p.gold), (27, 7));
    assert_eq!(p.hand.iter().map(|u| u.uid).collect::<Vec<_>>(), [3]);
    assert!(p.shop.is_empty());
    assert_eq!(stats(&p.board[0]), (3, 4));
}

#[test]
fn a_fight_reports_what_lasts() {
    let mut cat = catalog();
    for d in [
        def(
            "BG_A",
            "Razorfen Vineweaver",
            "MINION",
            4,
            4,
            "<b>Rally:</b> This plays 4 permanent <b>Blood Gems</b> on itself.",
        ),
        def(
            "BG_B",
            "Prickly Piper",
            "MINION",
            5,
            1,
            "<b>Deathrattle:</b> Your <b>Blood Gems</b> give an extra +1 Attack this game.",
        ),
        def(
            "BG_C",
            "Prize Hog",
            "MINION",
            1,
            1,
            "<b>Avenge (2):</b> Get a Purse.",
        ),
        def(
            "BG_D",
            "Tarecgosa",
            "MINION",
            1,
            40,
            "This permanently keeps <b>Bonus Keywords</b> and stats gained in combat.",
        ),
        def(
            "BG_E",
            "Humming Bird",
            "MINION",
            1,
            90,
            "<b>Start of Combat:</b> For the rest of this combat, your minions have +1 Attack.",
        ),
    ] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    let rules = Rules::new(&cat);
    let fight = |keys: &[&str], foe: Card| {
        let mut p = player();
        p.gems = (2, 1);
        p.board = (1..).zip(keys).map(|(n, k)| unit(&rules, k, n)).collect();
        let ours = seen(&p, &rules, &cat, None);
        let none = side(1, vec![]);
        let foe = side(1, vec![foe]);
        let end = clash(
            [[&none, &ours], [&foe, &none]],
            &cat,
            &mut StdRng::seed_from_u64(4),
        );
        (p, end.spoils[0][1].clone())
    };
    let wall = |a, h| fighter("Wall", a, h, 1);
    // One Rally, then the target is dead. Four gems of +2/+1.
    let (mut p, s) = fight(&["BG_A"], wall(0, 4));
    assert_eq!((s.kept[0].a, s.kept[0].h), (8, 4));
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).bring_home(&s);
    assert_eq!(stats(&p.board[0]), (12, 8));
    // A Deathrattle raises the gems themselves.
    let (mut p, s) = fight(&["BG_B"], wall(9, 99));
    assert_eq!(s.gems, (1, 0));
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).bring_home(&s);
    assert_eq!((p.gems, p.hand.len()), ((3, 1), 0));
    // The Hog survives behind two Taunts, so it counts both deaths.
    let mut p = player();
    p.board = vec![
        unit(&rules, "BG_BLANK", 1),
        unit(&rules, "BG_BLANK", 2),
        unit(&rules, "BG_C", 3),
    ];
    p.board[0].kw |= mechabob::game::script::TAUNT;
    p.board[1].kw |= mechabob::game::script::TAUNT;
    let ours = seen(&p, &rules, &cat, None);
    let (none, foe) = (side(1, vec![]), side(1, vec![wall(9, 999)]));
    let end = clash(
        [[&ours, &none], [&foe, &none]],
        &cat,
        &mut StdRng::seed_from_u64(4),
    );
    let s = &end.spoils[0][0];
    assert_eq!(
        s.moments.iter().filter(|m| m.cue == Cue::Avenges).count(),
        1
    );
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).bring_home(s);
    assert_eq!(
        p.hand
            .iter()
            .map(|u| &rules.get(u.id).name)
            .collect::<Vec<_>>(),
        ["Purse"]
    );
    // Only Tarecgosa keeps the Humming Bird's Attack, and damage is not a loss.
    let (_, s) = fight(&["BG_D", "BG_E"], wall(3, 9));
    assert_eq!((s.kept[0].a, s.kept[0].h), (1, 0));
    assert_eq!((s.kept[1].a, s.kept[1].h), (0, 0));
}
#[test]
fn growth_cards_and_gifts() {
    let mut cat = catalog();
    for d in [
        def(
            "BG_AUTO",
            "Ancestral Automaton",
            "MINION",
            3,
            4,
            "Has +4/+2 for each other Ancestral Automaton you've summoned this game <i>(wherever this is)</i>.",
        ),
        def(
            "BG_PAL",
            "Pal",
            "MINION",
            1,
            1,
            "<b>Battlecry:</b> You and your teammate each get a Purse.",
        ),
        def(
            "BG_WIND",
            "Wind",
            "MINION",
            1,
            1,
            "<b>Battlecry:</b> After the Tavern is <b>Refreshed</b> this game, give a random minion in it +6/+6.",
        ),
        def(
            "BG_WYRM",
            "Wyrm",
            "MINION",
            2,
            2,
            "After you trigger a <b>Battlecry</b>, give your minions +3/+3.",
        ),
    ] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    for k in ["BG_PAL", "BG_WIND"] {
        cat.cards.get_mut(k).unwrap().mechanics = vec!["BATTLECRY".into()];
    }
    let rules = Rules::new(&cat);
    let mut p = player();
    p.counting = true;
    p.hand = vec![unit(&rules, "BG_AUTO", 1), unit(&rules, "BG_AUTO", 2)];
    act(&rules, &mut p, Act::Play(1, 0, 1)).unwrap();
    // Each one counts the others, never itself.
    assert_eq!((stats(&p.board[0]), stats(&p.hand[0])), ((3, 4), (7, 6)));
    act(&rules, &mut p, Act::Play(2, 0, 2)).unwrap();
    assert_eq!((stats(&p.board[0]), stats(&p.board[1])), ((7, 6), (7, 6)));

    let mut p = player();
    p.board = vec![unit(&rules, "BG_WYRM", 1)];
    p.hand = vec![unit(&rules, "BG_PAL", 2), unit(&rules, "BG_WIND", 3)];
    act(&rules, &mut p, Act::Play(2, 0, 2)).unwrap();
    assert_eq!((p.hand.len(), p.gifts.len()), (2, 1));
    assert_eq!(stats(&p.board[0]), (5, 5));
    let gifts = std::mem::take(&mut p.gifts);
    let mut mate = player();
    Engine::new(&rules, &mut mate, &mut play::Dice::new(1)).accept(&gifts);
    assert_eq!(mate.hand.len(), 1);
    act(&rules, &mut p, Act::Play(3, 0, 3)).unwrap();
    act(&rules, &mut p, Act::Roll).unwrap();
    let big = p.shop.iter().filter(|u| {
        let d = rules.get(u.id);
        d.minion() && (u.a, u.h) == (d.a + 6, d.h + 6)
    });
    assert_eq!(big.count(), 1);
}

#[test]
fn attached_effects_survive_a_triple_and_reach_the_fight() {
    let mut cat = catalog();
    let mut ghoul = def("BG_GHOUL", "Ghoul", "MINION", 2, 2, "");
    ghoul.tribes = vec!["UNDEAD".into()];
    let rite = def(
        "BG_RITE",
        "Rite",
        "BATTLEGROUND_SPELL",
        0,
        0,
        "Give an Undead \"<b>Deathrattle:</b> Summon one 1/1 Skeleton.\"",
    );
    for d in [ghoul, rite] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    let rules = Rules::new(&cat);
    let mut p = player();
    p.board = vec![unit(&rules, "BG_GHOUL", 1)];
    p.hand = vec![unit(&rules, "BG_RITE", 2), unit(&rules, "BG_RITE", 3)];
    act(&rules, &mut p, Act::Play(2, 1, 0)).unwrap();
    act(&rules, &mut p, Act::Play(3, 1, 0)).unwrap();
    assert_eq!(p.board[0].rituals, 2);
    // The fight simulator gets them, and a recording gives them back.
    let c = mechabob::game::lobby::card(&p.board[0], 0, &rules, &cat).unwrap();
    assert_eq!(c.rituals, Some(2));
    let mut s = state(7);
    s.board = vec![c];
    assert_eq!(observe(&s, &rules, None).0.board[0].rituals, 2);

    let mut p = player();
    p.board = vec![unit(&rules, "BG_BLANK", 1), unit(&rules, "BG_BLANK", 2)];
    p.board[0].growth = (2, 2);
    p.board[1].growth = (3, 2);
    p.board[1].rituals = 1;
    p.shop = vec![unit(&rules, "BG_BLANK", 3)];
    act(&rules, &mut p, Act::Buy(3)).unwrap();
    assert_eq!((p.hand[0].growth, p.hand[0].rituals), ((5, 4), 1));
    // The log knows a new Golden card only by its own number.
    let mut s = state(4);
    s.hand = vec![card(&cat, "BG_BLANK_G", 77)];
    s.hand[0].golden = true;
    let (seen, _) = observe(&s, &rules, Some(&p));
    assert_eq!(seen.hand[0].growth, (5, 4));
}
#[test]
fn wave_watcher_works_once_more_than_its_text_says() {
    let mut cat = catalog();
    let mut watcher = def(
        "BG_WAVE",
        "Wave Watcher",
        "MINION",
        4,
        3,
        "At the end of your turn, give your Elementals +4/+3. Repeat for each different <b>Bonus Keyword</b> in your warband.",
    );
    watcher.tribes = vec!["ELEMENTAL".into()];
    cat.cards.insert(watcher.card_id.clone(), watcher);
    let rules = Rules::new(&cat);
    let mut p = player();
    p.board = vec![unit(&rules, "BG_WAVE", 1), unit(&rules, "BG_BLANK", 2)];
    p.board[1].kw |= mechabob::game::script::TAUNT
        | mechabob::game::script::REBORN
        | mechabob::game::script::WINDFURY;
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).end_turn();
    // Three keywords gave five rounds in the recorded games.
    assert_eq!(stats(&p.board[0]), (4 + 5 * 4, 3 + 5 * 3));
    assert_eq!(stats(&p.board[1]), (2, 3));
}
#[test]
fn a_recorded_fight_is_simulated_to_check_what_minions_bring_home() {
    let cat = catalog();
    let mut one = state(0);
    one.board = vec![card(&cat, "BG_RALLY", 1)];
    let mut two = state(7);
    two.turn = 6;
    two.board = vec![card(&cat, "BG_RALLY", 9)];
    (two.board[0].attack, two.board[0].health) = (4, 4);
    let board = |key: &str| Seen {
        turn: 5,
        tier: 1,
        board: vec![card(&cat, key, 1)],
        ..Default::default()
    };
    let four = ["BG_RALLY", "BG_BLANK", "BG_GREET", "BG_MECH"].map(board);
    let wave = mechabob::log::Wave {
        left: four[0].clone(),
        right: four[2].clone(),
        ours: true,
    };
    let mut tape = Tape {
        steps: vec![step(one, "FREEZE", 0), step(two, "ROLL", 0)],
        ..Default::default()
    };
    tape.teams.insert(5, four);
    let run = |tape: &Tape| {
        let r = replay::run(&cat, &[("made up".into(), tape.clone())]);
        r.turns[0].fought.clone()
    };
    // Without the first wave nobody knows whose board is whose.
    assert!(run(&tape).is_empty());
    tape.waves = vec![wave];
    let all = run(&tape);
    assert_eq!(all.len(), 1);
    let f = &all[0];
    assert_eq!((f.before, f.range, f.recorded), (8, (8, 8), 8));
}
#[test]
fn a_varied_game_only_changes_health_and_upgrade_prices() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let plain = Lobby::new(&rules, &cat, 4);
    let mut other = Lobby::new(&rules, &cat, 4);
    other.twist(Twist {
        health: 50,
        rebate: 3,
    });
    for (a, b) in plain.teams.iter().zip(&other.teams) {
        assert_eq!((b.hp, b.armor), (a.hp, a.armor + 50))
    }
    for (a, b) in plain.players.iter().zip(&other.players) {
        assert_eq!(b.upgrade, a.upgrade.map(|n| n - 3));
        assert_eq!((&a.shop, a.gold), (&b.shop, b.gold))
    }
    // Later upgrades are cheaper too, and never below zero.
    let mut p = other.players[0].clone();
    p.gold = 10;
    act(&rules, &mut p, Act::Level).unwrap();
    assert_eq!((p.tier, p.upgrade), (2, Some(UPGRADE[2] - 3)));
    p.rebate = 99;
    act(&rules, &mut p, Act::Level).unwrap();
    assert_eq!(p.upgrade, Some(0));
}
#[test]
fn recorded_boards_meet_simulated_ones_of_the_same_turn() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let board = |a: i32, h: i32| {
        let mut c = card(&cat, "BG_BLANK", 1);
        (c.attack, c.health) = (a, h);
        Seen {
            turn: 3,
            tier: 1,
            board: vec![c],
            ..Default::default()
        }
    };
    let mut tape = Tape::default();
    let four = [board(500, 500), board(500, 500), board(0, 1), board(0, 1)];
    tape.teams.insert(3, four);
    let make = |_, seed| -> Box<dyn Brain> { Box::new(Greedy::new(seed)) };
    let rows = versus::run(&rules, &cat, &[("made up".into(), tape)], 3, make);
    let at = |turn| rows.iter().find(|r| r.turn == turn).unwrap();
    assert_eq!(at(3).teams, 12);
    let [ours, theirs] = at(3).recorded;
    assert_eq!((ours.teams, ours.stats, ours.won), (1, 2000., 1.));
    assert_eq!((theirs.teams, theirs.stats, theirs.won), (1, 2., 0.));
    assert_eq!(at(2).recorded, [versus::Side::default(); 2]);
}

/// The small card set plus one hero for each power text.
fn heroes(powers: &[&str]) -> Catalog {
    let mut cat = catalog();
    cat.cards.get_mut("BG_GREET").unwrap().mechanics = vec!["BATTLECRY".into()];
    let mut add = |d: Def| {
        if let Some(n) = d.dbf_id {
            cat.by_db.insert(n, d.card_id.clone());
        }
        cat.cards.insert(d.card_id.clone(), d);
    };
    add(def(
        "BG_TC",
        "Tavern Coin",
        "BATTLEGROUND_SPELL",
        0,
        0,
        "Gain 1 Gold.",
    ));
    let mut hammer = def(
        "BG_HAMMER",
        "Sulfuras",
        "HERO_POWER",
        0,
        0,
        "At the end of your turn, give your left and right- most minions +8/+8.",
    );
    hammer.tier = 0;
    add(hammer);
    for (n, text) in powers.iter().enumerate() {
        let n = n as i32;
        add(Def {
            dbf_id: Some(100 + n),
            ..def(
                &format!("BG_P{n}"),
                &format!("Power {n}"),
                "HERO_POWER",
                0,
                0,
                text,
            )
        });
        add(Def {
            armor: 10 + n,
            is_hero: true,
            hero_power_dbf_id: Some(100 + n),
            ..def(&format!("BG_H{n}"), &format!("Hero {n}"), "HERO", 0, 30, "")
        });
    }
    cat
}
fn hero(rules: &Rules, n: usize) -> Player {
    let mut p = Player {
        counting: true,
        ..player()
    };
    let id = rules.id(&format!("BG_P{n}")).unwrap();
    Engine::new(rules, &mut p, &mut play::Dice::new(3)).take_power(id);
    p
}
#[test]
fn heroes_with_unknown_powers_are_left_out() {
    let cat = heroes(&[
        "At the start of your turn, gain a free <b>Refresh</b>.",
        "Bend the rules of the Tavern.",
        "<b>Start of Combat:</b> Summon a dragon nobody has heard of.",
        "After you buy a Pirate, gain 1 Gold.",
        "<b>Start of Combat:</b> Give your left-most minion <b>Windfury</b>, <b>Divine Shield</b>, and <b>Taunt</b>.",
    ]);
    let rules = Rules::new(&cat);
    let names: Vec<&str> = rules.heroes.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["Hero 0", "Hero 3", "Hero 4"]);
    // This hero needs Pirates in the lobby.
    let types: Vec<bool> = rules.heroes.iter().map(|h| h.tribes != 0).collect();
    assert_eq!(types, [false, true, false]);
    assert_eq!(rules.heroes[1].armor, 13);
}
#[test]
fn hero_powers_respect_their_limits() {
    let rules = Rules::new(&heroes(&[
        "Give a minion <b>Divine Shield</b>.",
        "Twice per turn, give a minion Attack equal to your Tier. <i>(Swaps to Health next turn!)</i>",
        "Once per game, summon an exact copy of a friendly minion.",
        "<b>Discover</b> a minion from your Tier. Costs (1) more after each use.",
        "Trigger a friendly minion's <b>Battlecry</b>. <i>(Unlocks on Turn 6.)</i>",
        "Steal all cards from the Tavern. Each turn, your next Hero Power costs (1) less.",
    ]));
    assert_eq!(rules.heroes.len(), 6);
    let mut p = hero(&rules, 0);
    p.board = vec![unit(&rules, "BG_BLANK", 1)];
    // Only a friendly minion is a target, and only once per turn.
    assert!(act(&rules, &mut p, Act::Power(0)).is_err());
    act(&rules, &mut p, Act::Power(1)).unwrap();
    assert!(act(&rules, &mut p, Act::Power(1)).is_err());
    assert_eq!(p.board[0].kw, mechabob::game::script::SHIELD);

    let mut p = hero(&rules, 1);
    (p.tier, p.board) = (3, vec![unit(&rules, "BG_BLANK", 1)]);
    act(&rules, &mut p, Act::Power(1)).unwrap();
    act(&rules, &mut p, Act::Power(1)).unwrap();
    assert!(act(&rules, &mut p, Act::Power(1)).is_err());
    assert_eq!(stats(&p.board[0]), (8, 3));
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).next_turn();
    act(&rules, &mut p, Act::Power(1)).unwrap();
    assert_eq!(stats(&p.board[0]), (8, 6));

    let mut p = hero(&rules, 2);
    p.board = vec![unit(&rules, "BG_BLANK", 1)];
    p.board[0].a = 40;
    act(&rules, &mut p, Act::Power(1)).unwrap();
    assert_eq!((p.board.len(), stats(&p.board[1])), (2, (40, 3)));
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).next_turn();
    assert!(act(&rules, &mut p, Act::Power(1)).is_err());

    let mut p = hero(&rules, 3);
    act(&rules, &mut p, Act::Power(0)).unwrap();
    assert_eq!((p.choices.len(), p.power.as_ref().unwrap().cost), (3, 1));

    let mut p = hero(&rules, 4);
    p.board = vec![unit(&rules, "BG_BLANK", 1), unit(&rules, "BG_GREET", 2)];
    assert!(act(&rules, &mut p, Act::Power(2)).is_err());
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).next_turn();
    // Blank has no Battlecry.
    assert!(act(&rules, &mut p, Act::Power(1)).is_err());
    act(&rules, &mut p, Act::Power(2)).unwrap();

    let mut p = hero(&rules, 5);
    p.power.as_mut().unwrap().cost = 3;
    p.shop = vec![unit(&rules, "BG_GREET", 7), unit(&rules, "BG_COIN", 8)];
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).next_turn();
    assert_eq!(p.power.as_ref().unwrap().cost, 2);
    let n = p.shop.len();
    act(&rules, &mut p, Act::Power(0)).unwrap();
    assert_eq!((p.shop.len(), p.hand.len()), (0, n));
}
#[test]
fn hero_powers_that_work_by_themselves() {
    let rules = Rules::new(&heroes(&[
        "After you buy 3 minions, get a Tavern Coin. <i>(3 left!)</i>",
        "After you buy 2 cards, get Sulfuras. <i>(2 left!)</i>",
        "Minions in the Tavern have +1/+1. Improves after you buy 3 minions. <i>(3 left!)</i>",
        "At end of turn, give a friendly minion +1/+1. Repeat 0 times. <i>(Improves each turn!)</i>",
        "Minions and <b>Refreshes</b> cost 2 Gold. Upgrading the Tavern costs (1) more.",
        "Every third Tavern spell you buy costs (0). <i>(2 left!)</i>",
        "You only need 2 copies to make minions Golden. They give Tavern Coins instead of Triple Rewards.",
        "Minions cost (2). The Tavern offers one fewer minion and <b>Freezes</b> at the end of each turn.",
    ]));
    assert_eq!(rules.heroes.len(), 8);
    let blanks =
        |n: i32| -> Vec<Unit> { (1..=n).map(|uid| unit(&rules, "BG_GREET", uid)).collect() };
    let names = |row: &[Unit]| -> Vec<String> {
        row.iter().map(|u| rules.get(u.id).name.clone()).collect()
    };
    let mut p = hero(&rules, 0);
    (p.gold, p.shop) = (20, blanks(4));
    for uid in 1..=4 {
        act(&rules, &mut p, Act::Buy(uid)).unwrap()
    }
    let coins = names(&p.hand)
        .iter()
        .filter(|n| *n == "Tavern Coin")
        .count();
    assert_eq!((coins, p.power.as_ref().unwrap().n), (1, Some((2, 0))));

    let mut p = hero(&rules, 1);
    (p.gold, p.shop, p.board) = (20, blanks(2), vec![unit(&rules, "BG_BLANK", 9)]);
    act(&rules, &mut p, Act::Buy(1)).unwrap();
    act(&rules, &mut p, Act::Buy(2)).unwrap();
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).end_turn();
    // One minion is both ends, but only once.
    assert_eq!(stats(&p.board[0]), (10, 11));

    let mut p = hero(&rules, 2);
    act(&rules, &mut p, Act::Roll).unwrap();
    let grown = |p: &Player, by: i32| {
        p.shop.iter().filter(|u| rules.get(u.id).minion()).all(|u| {
            let d = rules.get(u.id);
            (u.a, u.h) == (d.a + by, d.h + by)
        })
    };
    assert!(grown(&p, 1));
    (p.gold, p.shop) = (20, blanks(3));
    for uid in 1..=3 {
        act(&rules, &mut p, Act::Buy(uid)).unwrap()
    }
    act(&rules, &mut p, Act::Roll).unwrap();
    assert!(grown(&p, 2));

    let mut p = hero(&rules, 3);
    p.board = vec![unit(&rules, "BG_BLANK", 1), unit(&rules, "BG_BLANK", 2)];
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).end_turn();
    let sum: i32 = p.board.iter().map(|u| u.a).sum();
    assert_eq!(sum, 4 + p.turn);

    let mut p = hero(&rules, 4);
    assert_eq!((p.refresh_cost, p.upgrade), (2, Some(3)));
    p.gold = 10;
    act(&rules, &mut p, Act::Roll).unwrap();
    assert_eq!(p.gold, 8);
    let minion = p.shop.iter().find(|u| rules.get(u.id).minion()).unwrap();
    assert_eq!(minion.cost, 2);
    act(&rules, &mut p, Act::Level).unwrap();
    assert_eq!(p.upgrade, Some(UPGRADE[2] + 1));

    let mut p = hero(&rules, 5);
    let mut spells: Vec<Unit> = (1..=4).map(|n| unit(&rules, "BG_COIN", n)).collect();
    spells.iter_mut().for_each(|u| u.cost = 0);
    p.shop = spells;
    for uid in 1..=2 {
        act(&rules, &mut p, Act::Buy(uid)).unwrap()
    }
    assert_eq!(p.power.as_ref().unwrap().n, Some((0, 0)));
    act(&rules, &mut p, Act::Buy(3)).unwrap();
    assert_eq!(p.power.as_ref().unwrap().n, Some((2, 0)));

    let mut p = hero(&rules, 6);
    p.hand = vec![unit(&rules, "BG_BLANK", 1), unit(&rules, "BG_BLANK", 2)];
    act(&rules, &mut p, Act::Freeze).unwrap();
    assert_eq!((p.hand.len(), p.hand[0].golden), (1, true));
    let uid = p.hand[0].uid;
    act(&rules, &mut p, Act::Play(uid, 0, 1)).unwrap();
    assert_eq!(names(&p.hand), ["Tavern Coin"]);

    let mut p = hero(&rules, 7);
    act(&rules, &mut p, Act::Roll).unwrap();
    let minions = p.shop.iter().filter(|u| rules.get(u.id).minion()).count();
    assert_eq!(minions, SHOP_MINIONS[1] - 1);
    let before: Vec<i32> = p.shop.iter().map(|u| u.uid).collect();
    Engine::new(&rules, &mut p, &mut play::Dice::new(1)).next_turn();
    assert!(before.iter().all(|id| p.shop.iter().any(|u| u.uid == *id)));
}
#[test]
fn lobbies_deal_heroes() {
    let texts = ["Start the game with 30 extra Health."; 8];
    let mut texts: Vec<&str> = texts.to_vec();
    texts.push("Start of Game: Copy your teammate's Hero Power.");
    let cat = heroes(&texts);
    let rules = Rules::new(&cat);
    let lobby = Lobby::new(&rules, &cat, 5);
    let mut dealt = lobby.out.heroes.clone();
    dealt.sort();
    dealt.dedup();
    assert_eq!(dealt.len(), SEATS);
    for (t, team) in lobby.teams.iter().enumerate() {
        let two = [0, 1].map(|n| &rules.heroes[lobby.out.heroes[t * 2 + n]]);
        let healthy = two.iter().filter(|h| h.name != "Hero 8").count() as i32;
        assert_eq!(team.hp, 30 + 30 * healthy);
        assert_eq!(team.armor, two[0].armor + two[1].armor - 4);
        // Whoever copies has the partner's power.
        assert!(two.iter().all(|h| {
            let seat = lobby.out.heroes[t * 2..]
                .iter()
                .position(|n| rules.heroes[*n] == **h);
            let p = &lobby.players[t * 2 + seat.unwrap()];
            h.name != "Hero 8" || p.power.as_ref().unwrap().id != h.power
        }));
    }
    // Without enough heroes a lobby plays without them.
    let few = heroes(&texts[..3]);
    let rules = Rules::new(&few);
    let lobby = Lobby::new(&rules, &few, 5);
    assert!(lobby.out.heroes.is_empty() && lobby.players[0].power.is_none());
}

#[test]
fn planning_looks_past_this_turn() {
    // Many points now, or few points and more every turn.
    let mut cat = catalog();
    for d in [
        def("BG_NOW", "Ogre", "MINION", 8, 8, ""),
        def(
            "BG_SOON",
            "Sapling",
            "MINION",
            1,
            1,
            "At the end of your turn, gain +4/+4.",
        ),
    ] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    let rules = Rules::new(&cat);
    let mut p = player();
    (p.gold, p.upgrade) = (3, None);
    p.shop = vec![unit(&rules, "BG_NOW", 1), unit(&rules, "BG_SOON", 2)];
    let plan = |ahead| Plan {
        ahead,
        tries: 8,
        width: 8,
        aims: 1,
    };
    let me = p.clone();
    let mate = player();
    let mut brain = Planner::new(&cat, plan(4), 1);
    assert_eq!(brain.act(&rules, &me, &mate), Some(Act::Buy(2)));
    let mut brain = Planner::new(&cat, plan(0), 1);
    assert_eq!(brain.act(&rules, &me, &mate), Some(Act::Buy(1)));
    // Thinking changes nothing on the real board.
    assert_eq!(me, p);
}
#[test]
fn quick_players_make_room_for_a_small_minion_that_grows_the_others() {
    let mut cat = catalog();
    for d in [
        def("BG_BIG", "Ogre", "MINION", 9, 9, ""),
        def(
            "BG_COACH",
            "Coach",
            "MINION",
            1,
            5,
            "At the end of your turn, give your other minions +3/+3.",
        ),
    ] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    let rules = Rules::new(&cat);
    let mut p = player();
    (p.gold, p.upgrade) = (0, None);
    p.board = (1..=7).map(|n| unit(&rules, "BG_BIG", n)).collect();
    p.hand = vec![unit(&rules, "BG_COACH", 8)];
    let mut bot = Greedy::new(1);
    let mate = player();
    let sale = bot.act(&rules, &p, &mate).unwrap();
    assert!(matches!(sale, Act::Sell(1..=7)), "{sale:?}");
    act(&rules, &mut p, sale).unwrap();
    assert_eq!(bot.act(&rules, &p, &mate), Some(Act::Play(8, 0, 7)));
    // Another plain minion of the same size is no reason to sell one.
    let mut p = player();
    (p.gold, p.upgrade) = (0, None);
    p.board = (1..=7).map(|n| unit(&rules, "BG_BIG", n)).collect();
    p.hand = vec![unit(&rules, "BG_BIG", 8)];
    assert_eq!(bot.act(&rules, &p, &mate), None);
}
#[test]
fn quick_players_aim_only_what_can_be_aimed() {
    let rules = Rules::new(&catalog());
    let mate = player();
    let mut p = player();
    (p.gold, p.upgrade) = (0, None);
    p.board = vec![unit(&rules, "BG_BLANK", 1), unit(&rules, "BG_MECH", 2)];
    // Its text names no target, so there is none.
    p.hand = vec![unit(&rules, "BG_RALLY", 3)];
    let mut bot = Greedy::new(1);
    assert_eq!(bot.act(&rules, &p, &mate), Some(Act::Play(3, 0, 3)));
    p.hand = vec![unit(&rules, "BG_GREET", 3)];
    let step = bot.act(&rules, &p, &mate);
    assert!(matches!(step, Some(Act::Play(3, 1 | 2, 3))), "{step:?}");
    // A Magnetic minion still helps a full board: it joins the only Mech.
    p.board = (1..=7).map(|n| unit(&rules, "BG_RALLY", n)).collect();
    p.board[3] = unit(&rules, "BG_MECH", 4);
    p.hand = vec![unit(&rules, "BG_BOLT", 8)];
    let join = bot.act(&rules, &p, &mate).unwrap();
    assert_eq!(join, Act::Play(8, 0, 4));
    act(&rules, &mut p, join).unwrap();
    assert_eq!((p.board.len(), stats(&p.board[3])), (7, (3, 6)));
}
#[test]
fn quick_players_discard_and_save_stats_for_a_purchase() {
    let mut cat = catalog();
    for d in [
        def(
            "BG_BANKER",
            "Banker",
            "MINION",
            2,
            2,
            "<b>Activate (0):</b> Discard a card to give your minions +4/+4.",
        ),
        def(
            "BG_SLAB",
            "Slab",
            "MINION",
            2,
            2,
            "<b>Activate (0):</b> Give the next minion you buy this turn +9/+9 and double its stats.",
        ),
    ] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    let rules = Rules::new(&cat);
    for key in ["BG_BANKER", "BG_SLAB"] {
        assert!(rules.get(rules.id(key).unwrap()).script.gaps.is_empty());
    }
    let mate = player();
    let mut bot = Greedy::new(1);
    let mut p = player();
    (p.gold, p.upgrade) = (0, None);
    p.board = (1..=6).map(|n| unit(&rules, "BG_RALLY", n)).collect();
    p.board.push(unit(&rules, "BG_BANKER", 7));
    p.hand = vec![unit(&rules, "BG_ODD", 8)];
    assert_eq!(bot.act(&rules, &p, &mate), Some(Act::Activate(7, 8)));
    // First the stats, then the minion that gets them.
    p.board = vec![unit(&rules, "BG_SLAB", 7)];
    (p.gold, p.hand) = (3, vec![]);
    p.shop = vec![unit(&rules, "BG_BLANK", 9)];
    let step = bot.act(&rules, &p, &mate).unwrap();
    assert_eq!(step, Act::Activate(7, 0));
    act(&rules, &mut p, step).unwrap();
    assert_eq!(bot.act(&rules, &p, &mate), Some(Act::Buy(9)));
}
#[test]
fn quick_players_spend_their_last_gold_late() {
    let rules = Rules::new(&catalog());
    let mate = player();
    let mut p = player();
    (p.gold, p.upgrade, p.turn) = (1, None, 7);
    let mut bot = Greedy::new(1);
    assert_eq!(bot.act(&rules, &p, &mate), None);
    p.turn = 8;
    assert_eq!(bot.act(&rules, &p, &mate), Some(Act::Roll));
}
#[test]
fn planning_compares_where_a_card_goes() {
    // Stats on a Reborn minion count most now. The host passes its own on every turn.
    let mut cat = catalog();
    let host =
        "At the end of your turn, give this minion's stats to the left-most minion in your hand.";
    for d in [
        def("BG_HOST", "Host", "MINION", 2, 2, host),
        def("BG_WALL", "Wall", "MINION", 4, 4, ""),
        def("BG_SEED", "Seed", "MINION", 1, 1, ""),
        def(
            "BG_GIFT",
            "Gift",
            "BATTLEGROUND_SPELL",
            0,
            0,
            "Give a minion +12/+12.",
        ),
    ] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    // Nothing else is for sale.
    for d in cat.cards.values_mut() {
        (d.is_pool_minion, d.is_pool_spell) = (false, false)
    }
    let rules = Rules::new(&cat);
    let mut p = player();
    (p.gold, p.upgrade) = (0, None);
    p.board = vec![unit(&rules, "BG_HOST", 1), unit(&rules, "BG_BLANK", 2)];
    p.board[1].kw |= mechabob::game::script::REBORN;
    p.board
        .extend((3..8).map(|uid| unit(&rules, "BG_WALL", uid)));
    p.hand = vec![unit(&rules, "BG_SEED", 8), unit(&rules, "BG_GIFT", 9)];
    let mut aim = |aims, turn| {
        p.turn = turn;
        let plan = Plan {
            aims,
            ..Default::default()
        };
        match Planner::new(&cat, plan, 1).act(&rules, &p, &player()) {
            Some(Act::Play(9, aim, _)) => aim,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(aim(1, 8), 2);
    assert_eq!(aim(4, 8), 1);
    // Early turns stay quick.
    assert_eq!(aim(4, 3), 2);
}
#[test]
fn planners_finish_games_and_repeat_them() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let quick = Plan {
        ahead: 1,
        tries: 1,
        width: 2,
        aims: 1,
    };
    let game = || {
        series(&rules, &cat, 1, 5, |seat, seed| -> Box<dyn Brain + '_> {
            if seat < 2 {
                Box::new(Planner::new(&cat, quick, seed))
            } else {
                Box::new(Greedy::new(seed))
            }
        })
    };
    let all = game();
    for g in &all {
        assert!(g.faults.is_empty(), "{:?}", g.faults);
        assert_eq!(g.refused, 0);
    }
    assert_eq!(all, game());
}

/// A network file that only looks at the kind of action, one score for each.
fn network(kinds: [f32; learn::KINDS], cards: &[&str]) -> Vec<u8> {
    let (embed, unit, one, two, action) = (2, 3, 4, 5, 2);
    let shapes = [
        ("embed", cards.len(), embed),
        ("card", embed + learn::CARD, unit),
        ("one", learn::ZONES * unit + learn::PLACE, one),
        ("two", one, two),
        ("state", two, action),
        ("action", learn::KINDS + learn::CHANGE + 2 * unit, action),
        ("out", action, 1),
    ];
    let mut tables = vec![];
    let mut body = vec![];
    for (name, inputs, wide) in shapes {
        let mut w = vec![0f32; inputs * wide];
        match name {
            "action" => (0..kinds.len()).for_each(|k| w[k * wide] = kinds[k]),
            "out" => w[0] = 1.,
            _ => {}
        }
        w.extend(vec![0.; wide]);
        tables.push((format!("{name}.w"), inputs, wide));
        tables.push((format!("{name}.b"), 1, wide));
        body.extend(w.iter().flat_map(|v| v.to_le_bytes()))
    }
    let head = serde_json::json!({"cards": cards, "tables": tables}).to_string();
    let size = (head.len() as u32).to_le_bytes();
    [b"BOBNET1\n", &size[..], head.as_bytes(), &body].concat()
}
/// End, Freeze, Roll, Level, Buy, Sell, Play, Power, Activate, Pass, Pick.
const EAGER: [f32; learn::KINDS] = [1., 0., 2., 3., 4., 0., 5., 0., 0., 0., 1., 0.];
#[test]
fn a_network_file_decides_what_to_play() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let net = Net::read(&network(EAGER, &["BG_BLANK"]), &rules).unwrap();
    let mut p = player();
    p.shop = vec![unit(&rules, "BG_BLANK", 1), unit(&rules, "BG_RALLY", 2)];
    p.hand = vec![unit(&rules, "BG_GREET", 3)];
    let mate = player();
    let act = |p: &Player| Learner::new(&net, 1).act(&rules, p, &mate);
    assert!(matches!(act(&p), Some(Act::Play(3, ..))));
    p.hand.clear();
    assert!(matches!(act(&p), Some(Act::Buy(_))));
    // Actions the player cannot pay for are not even considered.
    p.gold = 0;
    p.free = 0;
    assert_eq!(act(&p), None);
}
#[test]
fn damaged_network_files_are_refused() {
    let rules = Rules::new(&catalog());
    let good = network(EAGER, &["BG_BLANK"]);
    assert!(Net::read(&good, &rules).is_ok());
    assert!(Net::read(b"something else", &rules).is_err());
    for cut in [4, 10, 60, good.len() - 1] {
        assert!(Net::read(&good[..cut], &rules).is_err(), "{cut}")
    }
    let mut odd = good.clone();
    let end = odd.len();
    odd[end - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(Net::read(&odd, &rules).is_err());
}
#[test]
fn trained_players_finish_games_and_repeat_them() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let net = Net::read(&network(EAGER, &["BG_BLANK"]), &rules).unwrap();
    let games = || {
        series(&rules, &cat, 3, 7, |seat, seed| -> Box<dyn Brain + '_> {
            if seat < 4 {
                Box::new(Learner::new(&net, seed))
            } else {
                Box::new(Greedy::new(seed))
            }
        })
    };
    let all = games();
    assert_eq!(all, games());
    for g in &all {
        assert_eq!(g.faults, Vec::<String>::new());
        assert_eq!(g.refused, 0)
    }
}
#[test]
fn recorded_games_fill_every_column() {
    let cat = catalog();
    let rules = Rules::new(&cat);
    let net = Net::read(&network(EAGER, &["BG_BLANK"]), &rules).unwrap();
    let path = std::env::temp_dir().join(format!("mechabob-tape-{}", std::process::id()));
    let size = |net: Option<&Net>, share| {
        let m = Match {
            net,
            rival: None,
            share,
            rise: 25,
            vary: 50,
        };
        let tape = learn::record(&rules, &cat, &m, 2, 3);
        tape.save(&path).unwrap();
        let file = std::fs::read(&path).unwrap();
        let n: Vec<usize> = (file[..32].chunks(8))
            .map(|b| u64::from_le_bytes(b.try_into().unwrap()) as usize)
            .collect();
        assert_eq!(n[1], tape.decisions());
        assert!(n[2] > 0 && n[3] >= n[1]);
        let wide = 7 + 2 * (learn::PLACE + learn::SECRET);
        assert_eq!(
            file.len(),
            32 + n[0] * 6
                + n[1] * wide
                + n[2] * 2 * (1 + learn::CARD)
                + n[3] * (3 + 2 * learn::CHANGE)
        );
        n[0]
    };
    assert_eq!(size(Some(&net), 0), 2 * SEATS);
    // Rivals take half the seats and are not written down.
    assert_eq!(size(Some(&net), 100), SEATS);
    // Without a network the simple player shows how it is done.
    assert_eq!(size(None, 0), 2 * SEATS);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn simulated_players_choose_where_a_magnetic_minion_goes() {
    let rules = Rules::new(&catalog());
    let mut p = player();
    p.counting = true;
    p.board = vec![unit(&rules, "BG_MECH", 1), unit(&rules, "BG_BLANK", 2)];
    p.hand = vec![unit(&rules, "BG_BOLT", 9)];
    for (at, minions) in [(1, 2), (3, 3)] {
        for seed in 0..8 {
            let mut p = p.clone();
            let mut dice = play::Dice::new(seed);
            Engine::new(&rules, &mut p, &mut dice)
                .apply(Act::Play(9, 0, at))
                .unwrap();
            assert_eq!(p.board.len(), minions)
        }
    }
}

/// Buys and plays whatever fits. Good enough to reach the end of a game.
fn play_turn(game: &mut Practice) {
    for _ in 0..12 {
        let s = game.scene().state;
        let act = if let Some(c) = s.choices.first() {
            Act::Pick(c.entity_id)
        } else if let Some(c) = s.hand.iter().find(|c| c.minion() && s.board.len() < 7) {
            Act::Play(c.entity_id, 0, 1)
        } else if let Some(c) = s.shop.iter().find(|c| c.minion() && c.cost <= s.gold)
            && s.board.len() < 7
        {
            Act::Buy(c.entity_id)
        } else {
            return;
        };
        game.obey(Order::Act(act, None));
        if game.scene().refused.is_some() {
            return;
        }
    }
}
fn look(s: &Scene) -> String {
    format!("{:?} {:?} {:?}", s.state, s.partner, s.rivals)
}
#[test]
fn a_practice_game_goes_back_and_comes_out_the_same() {
    let cat = heroes(&["At the start of your turn, gain a free <b>Refresh</b>."; 12]);
    let rules = Rules::new(&cat);
    let hero = practice::offers(&rules, &cat, 5);
    assert_eq!(hero.len(), 4);
    assert_eq!(hero, practice::offers(&rules, &cat, 5));
    let mut game = Practice::new(&rules, &cat, 5, Some(hero[0]), Skill::Quick);
    let first = game.scene();
    assert_eq!((first.state.turn, first.undo), (1, 0));
    assert_eq!(first.rivals.iter().filter(|r| r.mine).count(), 1);
    assert_eq!(first.rivals.iter().filter(|r| r.next).count(), 1);
    assert_eq!(
        first.state.hero_card_id.as_deref(),
        Some(rules.heroes[hero[0]].key.as_str())
    );

    // A move, taken back, and the same move again.
    let buy = first.state.shop.iter().find(|c| c.minion()).unwrap();
    let buy = Order::Act(Act::Buy(buy.entity_id), None);
    game.obey(buy);
    let bought = game.scene();
    assert_eq!(bought.state.hand.len(), first.state.hand.len() + 1);
    assert_eq!(bought.undo, 1);
    game.obey(Order::Undo);
    assert_eq!(look(&game.scene()), look(&first));
    game.obey(buy);
    assert_eq!(look(&game.scene()), look(&bought));

    // Something impossible changes nothing and says why.
    game.obey(Order::Act(Act::Buy(987_654), None));
    let refused = game.scene();
    assert!(refused.refused.is_some());
    assert_eq!(look(&refused), look(&bought));
    assert_eq!(refused.undo, 1);

    // The whole game, then a second try from turn three.
    let mut starts = vec![];
    while game.scene().place.is_none() {
        starts.push(look(&game.scene()));
        assert!(starts.len() < 60, "The game never ends");
        play_turn(&mut game);
        game.obey(Order::End);
    }
    let end = game.scene();
    assert!((1..=4).contains(&end.place.unwrap()));
    assert_eq!(end.record.len(), starts.len());
    for (i, f) in end.record.iter().enumerate() {
        assert_eq!(f.turn, i as i32 + 1);
        assert!((98..=102).contains(&f.odds.iter().sum::<i32>()));
        assert_eq!(f.damage == 0, f.won.is_none(), "turn {}", f.turn);
    }
    game.obey(Order::Rewind(3));
    let again = game.scene();
    assert_eq!((again.place, again.record.len()), (None, 2));
    assert_eq!(look(&again), starts[2]);
    // Played the same way, it ends the same way.
    while game.scene().place.is_none() {
        play_turn(&mut game);
        game.obey(Order::End);
    }
    assert_eq!(game.scene().place, end.place);
    assert_eq!(game.scene().record.len(), end.record.len());
}
#[test]
fn a_practice_card_can_ask_for_a_target() {
    let cat = heroes(&["At the start of your turn, gain a free <b>Refresh</b>."; 12]);
    let rules = Rules::new(&cat);
    // Look for a game whose shop has the minion with a targeted Battlecry.
    let found = (0..60).find_map(|seed| {
        let mut game = Practice::new(&rules, &cat, seed, None, Skill::Quick);
        play_turn(&mut game);
        game.obey(Order::End);
        let s = game.scene().state;
        let card = s.shop.iter().find(|c| c.card_id == "BG_GREET")?.entity_id;
        (!s.board.is_empty()).then_some((game, card))
    });
    let (mut game, card) = found.expect("No shop with that minion");
    game.obey(Order::Act(Act::Buy(card), None));
    let s = game.scene();
    let aims = &s.uses[&card][0].aims;
    assert!(!aims.is_empty());
    assert!(
        aims.iter()
            .all(|id| s.state.board.iter().any(|c| c.entity_id == *id))
    );
    let target = aims[0];
    let before = s.state.get(target).unwrap().attack;
    game.obey(Order::Act(Act::Play(card, target, 9), None));
    let s = game.scene();
    assert!(s.refused.is_none());
    assert!(s.state.get(target).unwrap().attack > before);
    assert_eq!(s.state.board.last().unwrap().entity_id, card);
}
