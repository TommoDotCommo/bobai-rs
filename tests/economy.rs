use mechabob::{
    coach::{Step, Tape},
    economy::Budget,
    model::{Card, State},
};

#[test]
fn free_rolls_before_paid() {
    let mut s = State {
        gold: 7,
        free_refreshes: 2,
        refresh_cost: Some(2),
        ..Default::default()
    };
    let b = Budget::new(&s);
    assert_eq!((b.rolls, b.remaining), (4, 7));
    s.gold = 3;
    assert!(!Budget::new(&s).crosses_reserve);
    s.free_refreshes = 0;
    assert!(Budget::new(&s).crosses_reserve);
    s.gold = 1;
    assert_eq!(Budget::new(&s).rolls, 0);
    assert!(!Budget::new(&s).crosses_reserve);
}
#[test]
fn millhouse_keeps_two() {
    let s = State {
        gold: 6,
        hero: Some("Millhouse Manastorm".into()),
        ..Default::default()
    };
    let b = Budget::new(&s);
    assert_eq!((b.reserve, b.rolls, b.remaining), (2, 2, 4));
}
#[test]
fn review_tracks_original_indices_and_free_rolls() {
    let step = |turn, gold, free_refreshes, action: &str| Step {
        state: State {
            turn,
            gold,
            free_refreshes,
            ..Default::default()
        },
        action: action.into(),
        ..Default::default()
    };
    let tape = Tape {
        steps: vec![
            step(0, 0, 0, "PICK"),
            step(1, 3, 1, "ROLL"),
            step(1, 3, 0, "ROLL"),
            step(1, 2, 0, "PASS"),
            step(2, 4, 0, "BUY"),
        ],
        ..Default::default()
    };
    let t = tape.economy();
    assert_eq!(t.len(), 2);
    assert_eq!(
        (
            t[0].free,
            t[0].gold,
            t[0].passes,
            t[0].first_roll,
            t[0].reserve_break
        ),
        (1, 1, 1, Some(1), Some(2))
    );
    assert_eq!((t[1].buys, t[1].first_roll), (1, None));
}
#[test]
fn triples_require_affordable_non_golden_copies() {
    let card = |entity_id| Card {
        entity_id,
        name: "Test".into(),
        cost: 3,
        card_type: "MINION".into(),
        ..Default::default()
    };
    let mut step = Step {
        action: "ROLL".into(),
        state: State {
            turn: 3,
            gold: 3,
            board: vec![card(1)],
            hand: vec![card(2)],
            shop: vec![card(3), card(4)],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut steps = vec![step.clone()];
    step.state.gold = 2;
    steps.push(step.clone());
    step.state.gold = 3;
    step.state.hand[0].golden = true;
    steps.push(step);
    let tape = Tape {
        steps,
        ..Default::default()
    };
    assert_eq!(tape.economy()[0].triples, vec![(0, "Test".to_owned())]);
}
