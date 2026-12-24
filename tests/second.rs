//! The second opinion, on a small made-up card set.
use mechabob::{
    game::rules::Rules,
    model::{Card, Catalog, Def, State},
    planner::Action,
    second::{Second, Thinker, consider, fits},
};
use std::{
    sync::{Arc, atomic::AtomicBool, mpsc},
    time::Duration,
};

fn def(id: &str, name: &str, a: i32, h: i32) -> Def {
    Def {
        card_id: id.into(),
        card_type: "MINION".into(),
        name: name.into(),
        tier: 1,
        attack: a,
        health: h,
        is_pool_minion: true,
        ..Default::default()
    }
}
fn catalog() -> Catalog {
    let cards = [
        def("BG_SMALL", "Pebble", 1, 1),
        def("BG_LARGE", "Boulder", 9, 9),
    ];
    Catalog {
        cards: cards.into_iter().map(|d| (d.card_id.clone(), d)).collect(),
        ..Default::default()
    }
}
fn card(cat: &Catalog, id: &str, entity: i32, place: i32) -> Card {
    let d = &cat.cards[id];
    Card {
        entity_id: entity,
        card_id: id.into(),
        name: d.name.clone(),
        card_type: "MINION".into(),
        zone_position: place,
        attack: d.attack,
        health: d.health,
        tier: 1,
        cost: 3,
        ..Default::default()
    }
}
/// Three Gold for one of two cards.
fn shop(cat: &Catalog) -> State {
    State {
        phase: "recruit".into(),
        mode: "duos".into(),
        turn: 1,
        gold: 3,
        health: 30,
        tavern_tier: 1,
        shop: vec![card(cat, "BG_SMALL", 11, 1), card(cat, "BG_LARGE", 12, 2)],
        ..Default::default()
    }
}
fn step(kind: &'static str, id: i32) -> Vec<Action> {
    vec![Action {
        kind,
        target_entity_id: id,
        ..Default::default()
    }]
}
fn ask(s: &State, plan: &[Action], cat: &Catalog) -> Second {
    let rules = Rules::new(cat);
    consider(s, &[], plan, cat, &rules, &AtomicBool::new(false))
}

#[test]
fn a_much_stronger_move_is_named_with_its_gain() {
    let cat = catalog();
    let Second::Other { action, art, gain } = ask(&shop(&cat), &step("BUY", 11), &cat) else {
        panic!("The small minion is no match for the large one");
    };
    assert_eq!((action.kind, action.target_entity_id), ("BUY", 12));
    assert_eq!(action.text, "Buy Boulder");
    assert_eq!(art, "BG_LARGE");
    assert!(gain.is_some_and(|n| n > 3));
}
#[test]
fn agreement_counts_copies_and_later_steps() {
    let cat = catalog();
    let mut s = shop(&cat);
    assert!(matches!(ask(&s, &step("BUY", 12), &cat), Second::Same));
    // Another copy of the same card is the same move.
    s.shop[0] = card(&cat, "BG_LARGE", 11, 1);
    for id in [11, 12] {
        assert!(matches!(ask(&s, &step("BUY", id), &cat), Second::Same));
    }
    // So is a step that comes later in the plan.
    let mut plan = step("LEVEL", 0);
    plan.extend(step("BUY", 12));
    assert!(matches!(ask(&s, &plan, &cat), Second::Same));
}
#[test]
fn a_magnetic_card_is_named_with_the_mech_it_joins() {
    let mut cat = catalog();
    let mut mech = def("BG_MECH", "Tinker", 2, 2);
    mech.tribes = vec!["MECHANICAL".into()];
    let mut bolt = def("BG_BOLT", "Boltling", 4, 4);
    bolt.tribes = mech.tribes.clone();
    bolt.mechanics = vec!["MAGNETIC".into()];
    for d in [mech, bolt] {
        cat.cards.insert(d.card_id.clone(), d);
    }
    let mut s = shop(&cat);
    (s.gold, s.shop) = (0, vec![]);
    s.board = (1..=7).map(|n| card(&cat, "BG_SMALL", n, n)).collect();
    s.board[2] = card(&cat, "BG_MECH", 3, 3);
    s.hand = vec![card(&cat, "BG_BOLT", 20, 1)];
    let out = ask(&s, &[], &cat);
    let Second::Other { action, .. } = out else {
        panic!("Joining the Mech makes the board stronger, not {out:?}");
    };
    assert_eq!(action.text, "Play Boltling → Tinker");
    assert_eq!(
        (action.target_entity_id, action.effect_target_entity_id),
        (20, 3)
    );
}
#[test]
fn an_unknown_card_is_admitted() {
    let cat = catalog();
    let mut s = shop(&cat);
    s.shop[0].card_id = "BG_NEW".into();
    s.shop[0].name = "Newcomer".into();
    let out = ask(&s, &step("BUY", 12), &cat);
    assert!(matches!(out, Second::Unsure(name) if name == "Newcomer"));
}
#[test]
fn only_measured_positions_get_an_opinion() {
    let cat = catalog();
    let good = shop(&cat);
    assert!(fits(&good));
    let change = |f: fn(&mut State)| {
        let mut s = good.clone();
        f(&mut s);
        s
    };
    assert!(!fits(&change(|s| s.mode = "solo".into())));
    assert!(!fits(&change(|s| s.alternate = true)));
    assert!(!fits(&change(|s| s.phase = "combat".into())));
    assert!(!fits(&change(|s| s.turn = 0)));
    assert!(!fits(&change(|s| {
        s.phase = "pick".into();
        s.choices = vec![Card {
            card_type: "HERO".into(),
            ..Default::default()
        }]
    })));
}
#[test]
fn the_thinker_answers_the_newest_question_once() {
    let cat = Arc::new(catalog());
    let (ring, bell) = mpsc::channel();
    let mut t = Thinker::new(cat.clone(), move || {
        let _ = ring.send(());
    });
    let old = shop(&cat);
    let mut s = old.clone();
    s.gold = 4;
    let plan = step("BUY", 11);
    assert!(matches!(t.ask(&old, &[], &plan), Some(Second::Thinking)));
    assert!(matches!(t.ask(&s, &[], &plan), Some(Second::Thinking)));
    assert!(t.busy());
    // The first question may have been answered before the second one came.
    while !t.poll() {
        bell.recv_timeout(Duration::from_secs(60)).unwrap();
    }
    assert!(!t.busy());
    assert!(!t.poll());
    let again = t.ask(&s, &[], &plan);
    assert!(matches!(again, Some(Second::Other { action, .. }) if action.target_entity_id == 12));
    // The enemy board is no part of the question.
    s.opponent_board = vec![card(&cat, "BG_SMALL", 90, 1)];
    assert!(!matches!(t.ask(&s, &[], &plan), Some(Second::Thinking)));
    s.phase = "combat".into();
    assert!(t.ask(&s, &[], &plan).is_none());
    assert!(!t.busy());
}
