use mechabob::{
    coach::{Step, Tape},
    history::Finish,
    insights::{self, Fight, Pace, Session},
    link::Live,
    model::*,
    planner::{self, Action, Partner},
};

fn body(id: i32, name: &str, stats: i32) -> Card {
    Card {
        entity_id: id,
        card_id: name.into(),
        name: name.into(),
        card_type: "MINION".into(),
        tier: 2,
        cost: 3,
        attack: stats,
        health: stats,
        ..Default::default()
    }
}
fn step(turn: i32, action: &str, played: i32, kind: &str, recommended: i32) -> Step {
    Step {
        state: State {
            mode: "duos".into(),
            phase: "recruit".into(),
            turn,
            gold: 5,
            shop: vec![body(1, "First", 3), body(2, "Second", 3)],
            ..Default::default()
        },
        action: action.into(),
        played,
        kind: kind.into(),
        recommended,
        ..Default::default()
    }
}
fn game(steps: Vec<Step>, fights: &[(i32, &str)]) -> Tape {
    Tape {
        steps,
        fights: fights.iter().map(|(t, r)| (*t, (*r).into())).collect(),
        ..Default::default()
    }
}
fn advised(step: &Step) -> Vec<Action> {
    vec![Action {
        kind: match step.kind.as_str() {
            "BUY" => "BUY",
            "ROLL" => "ROLL",
            _ => "LEVEL",
        },
        target_entity_id: step.recommended,
        ..Default::default()
    }]
}

#[test]
fn another_order_is_not_a_disagreement() {
    let tape = game(
        vec![
            step(3, "BUY", 2, "BUY", 1),
            step(3, "BUY", 1, "ROLL", 0),
            step(4, "ROLL", 0, "BUY", 1),
            // The same card on a later turn does not count.
            step(5, "BUY", 1, "BUY", 1),
        ],
        &[(3, "Win"), (4, "Loss"), (5, "Win")],
    );
    assert_eq!(tape.disagreements(), [1, 2]);
    assert_eq!(insights::next_after(&[1, 2], 1), Some(2));
    assert_eq!(insights::next_after(&[1, 2], 2), Some(1));
    assert_eq!(insights::next_after(&[], 2), None);
    let report = insights::analyze(&[("g".into(), tape)], advised);
    assert_eq!(
        (report.decisions, report.agreed, report.order_only),
        (4, 1, 1)
    );
}
#[test]
fn turn_steps_land_on_first_decisions() {
    let tape = game(
        [3, 3, 4, 4, 4, 6]
            .map(|t| step(t, "BUY", 1, "BUY", 1))
            .to_vec(),
        &[],
    );
    assert_eq!(tape.turn_from(0, true), 2);
    assert_eq!(tape.turn_from(3, true), 5);
    assert_eq!(tape.turn_from(5, true), 5);
    assert_eq!(tape.turn_from(4, false), 2);
    assert_eq!(tape.turn_from(2, false), 0);
    assert_eq!(tape.turn_from(0, false), 0);
    assert_eq!(game(vec![], &[]).turn_from(0, true), 0);
}
#[test]
fn flagged_decisions_are_listed_in_play_order() {
    let turns = 4..=8;
    let mut lost = game(
        turns
            .clone()
            .map(|t| step(t, "ROLL", 0, "BUY", 1))
            .collect(),
        &turns.map(|t| (t, "Loss")).collect::<Vec<_>>(),
    );
    assert_eq!(lost.mistakes(), [0, 1, 2, 3, 4]);
    assert_eq!(lost.highlights().len(), 3);
    lost.fights.insert(5, "Win".into());
    assert_eq!(lost.mistakes(), [0, 2, 3, 4]);
}
#[test]
fn verdicts_need_enough_fights_and_a_clear_gap() {
    let play = |games: usize, won: bool| {
        (0..games)
            .map(|i| {
                let tape = game(
                    vec![step(6, "ROLL", 0, "BUY", 1), step(7, "BUY", 1, "BUY", 1)],
                    &[
                        (6, if won { "Win" } else { "Loss" }),
                        (7, if won { "Loss" } else { "Win" }),
                    ],
                );
                (format!("g{i}"), tape)
            })
            .collect::<Vec<_>>()
    };
    let verdict = |games, won| {
        insights::analyze(&play(games, won), advised).groups[0]
            .verdict
            .clone()
    };
    assert_eq!(verdict(4, true), "Too few fights to compare");
    assert_eq!(verdict(12, true), "Your choice came out ahead");
    assert_eq!(verdict(12, false), "MechaBob's advice came out ahead");
    let mut even = play(8, true);
    even.extend(play(8, false));
    let report = insights::analyze(&even, advised);
    assert_eq!(report.groups[0].verdict, "No clear winner");
    assert_eq!(report.groups[0].title(), "Advised buy · you chose refresh");
}
#[test]
fn lesson_repeats_a_recurring_habit() {
    let lost = || game(vec![step(6, "LEVEL", 0, "BUY", 1)], &[(6, "Loss")]);
    let records = [("new".to_string(), lost()), ("old".to_string(), lost())];
    let lesson = insights::lesson(&records).unwrap();
    assert_eq!((lesson.kind, lesson.step), ("level", Some(0)));
    assert!(
        lesson
            .detail
            .contains("came up in 1 of the 1 games before it")
    );
    assert_eq!(insights::lesson(&[]), None);
}
#[test]
fn pace_only_warns_when_behind_at_a_known_dip() {
    let record = |stats: i32, later: &'static str| {
        let mut s = step(7, "BUY", 1, "BUY", 1);
        s.state.board = vec![body(9, "Body", stats)];
        game(
            vec![s],
            &[(5, "Win"), (6, "Win"), (7, "Win"), (8, later), (9, later)],
        )
    };
    let mut records = vec![];
    for i in 0..4 {
        records.push((format!("w{i}"), record(40, "Win")));
        records.push((format!("l{i}"), record(15, "Loss")));
        records.push((format!("m{i}"), record(16, "Loss")));
    }
    let pace = Pace::learn(&records);
    let mut now = record(20, "Win").steps.remove(0).state;
    let line = pace.warning(&now).unwrap();
    assert!(line.contains("board 40 vs 80"), "{line}");
    now.board[0].attack = 60;
    assert_eq!(pace.warning(&now), None);
    now.board[0].attack = 20;
    now.mode = "solo".into();
    assert_eq!(pace.warning(&now), None);
}
#[test]
fn session_counts_games_since_the_reset() {
    let game = |start: &str, place| Finish {
        start: start.into(),
        mode: "duos".into(),
        place,
        ..Default::default()
    };
    let games = [
        game("2030-01-02 20:00", 1),
        game("2030-01-02 19:00", 4),
        game("2030-01-01 19:00", 2),
    ];
    let mut session = Session::default();
    assert_eq!(session.games(&games).len(), 2);
    let recap = Session::recap(session.games(&games), "duos").unwrap();
    assert_eq!((recap.wins, recap.top, recap.average), (1, 1, 2.5));
    session.after = Some("2030-01-02 19:00".into());
    assert_eq!(session.games(&games).len(), 1);
    session.after = Some("2030-01-02 20:00".into());
    assert!(session.games(&games).is_empty());
    assert_eq!(Session::recap(&[], "duos"), None);
    assert!(!insights::duos_only(&games));
    assert!(insights::duos_only(&vec![game("x", 1); 5]));
}
#[test]
fn luck_ignores_ties_and_missing_odds() {
    let fight = |odds, result: &str| Fight {
        turn: 1,
        odds,
        result: result.into(),
    };
    let luck = insights::luck(&[
        fight(Some([50, 0, 50]), "Win"),
        fight(Some([25, 50, 25]), "Loss"),
        fight(Some([90, 5, 5]), "Tie"),
        fight(None, "Win"),
    ])
    .unwrap();
    assert_eq!((luck.fights, luck.wins, luck.expected), (2, 1, 1.));
    assert_eq!(insights::luck(&[]), None);
}
fn row(mut cards: Vec<Card>) -> Vec<Card> {
    for (i, c) in cards.iter_mut().enumerate() {
        c.zone_position = i as i32 + 1;
    }
    cards
}
#[test]
fn full_board_gets_no_credit_for_a_worse_minion_in_hand() {
    let cat = Catalog::default();
    let mut s = State {
        mode: "duos".into(),
        phase: "recruit".into(),
        turn: 11,
        gold: 3,
        health: 30,
        tavern_tier: 5,
        board: row((1..=7).map(|i| body(i, &format!("Big {i}"), 30)).collect()),
        shop: row(vec![body(20, "Small", 2)]),
        ..Default::default()
    };
    let first = |s: &State| {
        planner::advise(s, &cat, None, &Partner::default(), &mut vec![])
            .into_iter()
            .next()
            .map(|a| a.kind)
    };
    assert_eq!(first(&s), Some("ROLL"));
    s.shop[0].attack = 120;
    s.shop[0].health = 120;
    assert_eq!(first(&s), Some("BUY"));
}
#[test]
fn live_partner_hand_reveals_a_triple_and_a_full_hand() {
    let cat = Catalog::default();
    let mut c = body(1, "Twin", 1);
    c.passable = true;
    let s = State {
        mode: "duos".into(),
        phase: "recruit".into(),
        turn: 6,
        tavern_tier: 3,
        health: 30,
        gold: 1,
        hand: row(vec![c.clone()]),
        ..Default::default()
    };
    let passes = |live: &Live| {
        let seen = live.seen(&s, "Partner");
        let p = Partner::new(&s, &cat, Some(&seen), None).with_live(&cat, Some(live), None);
        planner::advise(&s, &cat, None, &p, &mut vec![])
            .iter()
            .any(|a| a.kind == "PASS")
    };
    // Both copies sit in hand, where scouting alone cannot see them.
    let mut live = Live {
        turn: 6,
        tier: 3,
        board: vec![body(5, "Other", 2)],
        hand: vec![c.clone(), c.clone()],
        ..Default::default()
    };
    assert_eq!(live.wanted(), ["Twin"]);
    assert!(passes(&live));
    live.hand.extend((0..8).map(|i| body(50 + i, "Filler", 1)));
    assert!(!passes(&live));
    live.hand.clear();
    assert!(!passes(&live));
}
