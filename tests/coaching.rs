use mechabob::{
    coach::{Step, Tape},
    log::Seen,
    model::*,
    strategy::counter,
};
fn shop() -> Card {
    Card {
        name: "test".into(),
        entity_id: 1,
        zone_position: 1,
        card_type: "MINION".into(),
        attack: 2,
        windfury: true,
        cost: 3,
        ..Default::default()
    }
}
fn state() -> State {
    State {
        turn: 5,
        phase: "recruit".into(),
        gold: 3,
        shop: vec![shop()],
        ..Default::default()
    }
}
#[test]
fn counter_requires_recent_scout_and_badge_requires_affordable_card() {
    let shield = Card {
        divine_shield: true,
        ..shop()
    };
    let mut scout = Seen {
        turn: 3,
        board: vec![shield; 2],
        ..Default::default()
    };
    let mut s = state();
    assert_eq!(counter(&s, &scout).unwrap().shop_slot, Some(0));
    s.gold = 2;
    assert_eq!(counter(&s, &scout).unwrap().shop_slot, None);
    s.gold = 3;
    s.hand = vec![shop(); 10];
    assert_eq!(counter(&s, &scout).unwrap().shop_slot, None);
    scout.turn = 2;
    assert!(counter(&s, &scout).is_none());
}
#[test]
fn counters_distinguish_large_taunts_and_reborn() {
    let mut scout = Seen {
        turn: 4,
        board: vec![Card {
            taunt: true,
            health: 40,
            ..shop()
        }],
        ..Default::default()
    };
    let mut s = state();
    s.shop[0].venomous = true;
    assert_eq!(counter(&s, &scout).unwrap().shop_slot, Some(0));
    scout.board[0].reborn = true;
    assert_eq!(counter(&s, &scout).unwrap().shop_slot, None);
    s.shop[0].name = "Sin'dorei Straight Shot".into();
    assert_eq!(counter(&s, &scout).unwrap().shop_slot, Some(0));
}
fn step(turn: i32) -> Step {
    Step {
        action: "ROLL".into(),
        kind: "BUY".into(),
        recommended: 1,
        state: State { turn, ..state() },
        ..Default::default()
    }
}
#[test]
fn reviews_skip_later_purchases_and_wins() {
    let mut t = Tape {
        steps: vec![step(5), step(6)],
        fights: [(5, "Loss".into()), (6, "Win".into())].into(),
        ..Default::default()
    };
    assert_eq!(t.highlights().len(), 1);
    let mut buy = step(5);
    buy.action = "BUY".into();
    buy.played = 2;
    buy.state.shop[0].entity_id = 2;
    t.steps.insert(1, buy);
    assert!(t.highlights().is_empty());
}
#[test]
fn reviews_prioritize_triples_and_cap_distinct_turns() {
    let mut t = Tape {
        steps: vec![step(1), step(2), step(3), step(4), step(4)],
        fights: (1..=4).map(|i| (i, "Loss".into())).collect(),
        ..Default::default()
    };
    t.steps[0].state.board = vec![
        Card {
            entity_id: 2,
            ..shop()
        },
        Card {
            entity_id: 3,
            ..shop()
        },
    ];
    assert_eq!(
        t.highlights().iter().map(|r| r.index).collect::<Vec<_>>(),
        vec![0, 3, 2]
    );
}

#[test]
fn recorded_roll_matches_refresh_once_and_preserves_spend() {
    let mut step = Step {
        action: "ROLL".into(),
        kind: "ROLL".into(),
        suggested: "Refresh".into(),
        state: state(),
        ..Default::default()
    };
    assert_eq!(step.actual(), step.suggested);
    assert!(step.matched_refresh());
    let turns = Tape {
        steps: vec![step.clone()],
        ..Default::default()
    }
    .economy();
    assert_eq!((turns[0].rolls, turns[0].gold), (1, 1));
    step.kind = "BUY".into();
    step.suggested = "Buy test".into();
    assert!(!step.matched_refresh());
    step.action = "BUY".into();
    assert!(!step.matched_refresh());
}
