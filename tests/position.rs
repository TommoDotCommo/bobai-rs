use mechabob::{
    coach::{Step, Tape, pace},
    combat,
    log::Seen,
    model::*,
};
fn card(name: &str, a: i32, h: i32) -> Card {
    Card {
        name: name.into(),
        attack: a,
        health: h,
        card_type: "MINION".into(),
        ..Default::default()
    }
}
fn boards() -> [Seen; 4] {
    let wall = Card {
        divine_shield: true,
        ..card("wall", 5, 7)
    };
    [
        vec![card("big", 9, 1), card("small", 1, 1)],
        vec![card("ally", 1, 1)],
        vec![wall],
        vec![card("enemy", 1, 1)],
    ]
    .map(|board| Seen {
        board,
        ..Default::default()
    })
}
#[test]
fn test_edits_are_isolated_and_reindexed() {
    let team = boards();
    let v = combat::moved(&team[0].board, 0, 1).unwrap();
    assert_eq!(v[0].name, "small");
    assert_eq!(team[0].board[0].name, "big");
    assert_eq!(v[1].zone_position, 2);
    assert!(combat::moved(&v, 2, 0).is_none());
}
#[test]
fn compare_considers_reserves_and_recorded_leads() {
    let mut team = boards();
    let cat = Catalog::default();
    let result = combat::compare_slots(&team, 0, 1, 0, &cat).unwrap();
    assert_eq!(result, [[0, 0, 100], [0, 100, 0]]);
    assert!(combat::compare_slots(&team, 2, 1, 0, &cat).is_none());
    team[1].board = vec![card("carry", 99, 99)];
    assert_eq!(
        combat::compare_slots(&team, 0, 1, 0, &cat).unwrap(),
        [[100, 0, 0]; 2]
    );
    assert!(combat::team_order(team.each_ref(), &cat).is_none());
}
#[test]
fn reject_unknown_effects_and_sensitive_positions() {
    let mut team = boards();
    let mut cat = Catalog::default();
    team[0].board[1].card_id = "id".into();
    cat.cards.insert(
        "id".into(),
        Def {
            text: "Give your Leftmost minion a buff.".into(),
            ..Default::default()
        },
    );
    assert!(combat::compare_slots(&team, 0, 1, 0, &cat).is_none());
    assert!(combat::team_order(team.each_ref(), &cat).is_none());
    cat.cards.clear();
    team[3].board[0].name = "U'cha the Mighty".into();
    assert!(combat::compare_slots(&team, 0, 1, 0, &cat).is_none());
}
#[test]
fn pace_uses_one_snapshot_per_matching_game() {
    let s = State {
        turn: 5,
        tavern_tier: 3,
        mode: "duos".into(),
        phase: "recruit".into(),
        board: vec![card("small", 1, 1)],
        ..Default::default()
    };
    let game = |a, mode: &str| {
        (
            "game".to_owned(),
            Tape {
                steps: vec![
                    Step {
                        state: s.clone(),
                        ..Default::default()
                    },
                    Step {
                        state: State {
                            mode: mode.into(),
                            board: vec![card("big", a, 1)],
                            ..s.clone()
                        },
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        )
    };
    let mut history = vec![game(7, "duos"), game(9, "duos")];
    assert!(pace(&s, &history).is_none());
    history.push(game(11, "duos"));
    history.push((
        "solo".into(),
        Tape {
            steps: vec![Step {
                state: State {
                    mode: "solo".into(),
                    ..s.clone()
                },
                ..Default::default()
            }],
            ..Default::default()
        },
    ));
    let line = pace(&s, &history).unwrap();
    assert!(
        line.contains("10.0 median")
            && line.contains("3 prior")
            && line.contains("before leveling")
    );
}

#[test]
fn splash_marks_unshielded_neighbors_and_counts_shared_slots_once() {
    use mechabob::strategy::exposed;
    let mut board = vec![card("x", 2, 3); 5];
    board[1].taunt = true;
    board[3].taunt = true;
    board[4].divine_shield = true;
    assert_eq!(exposed(&board, &card("Blade Collector", 3, 1)), [0, 2]);
    assert!(exposed(&board, &card("Wildfire Elemental", 5, 1)).is_empty());
    assert_eq!(exposed(&board, &card("Wildfire Elemental", 6, 1)), [0, 2]);
    board[1].divine_shield = true;
    assert_eq!(exposed(&board, &card("Wildfire Elemental", 6, 1)), [2]);
    assert_eq!(exposed(&board, &card("Foe Reaper 4000", 6, 1)), [0, 2]);
}
#[test]
fn exposure_uses_recent_scouts_only() {
    let mut s = State {
        phase: "recruit".into(),
        turn: 10,
        board: vec![card("x", 1, 1); 3],
        ..Default::default()
    };
    s.board[1].taunt = true;
    let mut rival = Seen {
        turn: 7,
        board: vec![card("Cave Hydra", 2, 1)],
        ..Default::default()
    };
    assert!(mechabob::strategy::exposure(&s, &rival).is_none());
    rival.turn = 8;
    let e = mechabob::strategy::exposure(&s, &rival).unwrap();
    assert_eq!(e.slots, [0, 2]);
    assert!(e.detail.contains("B1, B3"));
}
