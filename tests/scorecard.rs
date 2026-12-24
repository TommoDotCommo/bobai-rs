use mechabob::{
    coach::{Step, Tape},
    model::*,
    planner::*,
};
fn game(mode: &str, results: &str) -> Tape {
    let mut tape = Tape::default();
    for (i, r) in results.chars().enumerate() {
        let turn = i as i32 + 1;
        tape.steps.push(Step {
            state: State {
                mode: mode.into(),
                turn,
                phase: "recruit".into(),
                ..Default::default()
            },
            ..Default::default()
        });
        tape.fights.insert(
            turn,
            match r {
                'W' => "Win",
                'L' => "Loss",
                _ => "Unresolved",
            }
            .into(),
        );
    }
    tape
}
#[test]
fn grading_excludes_unknowns_and_ignores_agreement() {
    for (results, grade) in [
        ("WWWW??", "pending"),
        ("WWW?WWWLL", "A"),
        ("WWWLL", "B"),
        ("WWWLLL", "C"),
        ("WLLLL", "D"),
    ] {
        assert_eq!(game("solo", results).scorecard(&[]).grade, grade);
    }
}
#[test]
fn comparison_needs_same_mode_and_resolved_turns() {
    let current = game("duos", "WWWWWWWWLL?");
    let mut earlier = vec![];
    for m in ["solo", "duos", "duos"] {
        earlier.push((String::new(), game(m, "WWWWWWWWWWW")));
    }
    earlier.push((String::new(), game("duos", "WWWWWWWWW?W")));
    assert_eq!(current.scorecard(&earlier).focus, None);
    earlier.push((String::new(), game("duos", "WWWWWWWWWWL")));
    let c = current.scorecard(&earlier);
    assert_eq!(c.focus, Some(2));
    assert_eq!(c.phases[2].baseline, Some(100.));
    assert_eq!(c.phases[2].first_loss, Some(8));
    assert_eq!(c.unknown, 1);
}
fn card(n: i32, name: &str, kind: &str) -> Card {
    Card {
        name: name.into(),
        card_id: name.into(),
        entity_id: n,
        zone_position: 1,
        card_type: kind.into(),
        attack: 2,
        health: 2,
        ..Default::default()
    }
}
fn base() -> State {
    State {
        mode: "solo".into(),
        phase: "recruit".into(),
        turn: 8,
        health: 30,
        tavern_tier: 4,
        board: vec![card(1, "B", "MINION")],
        ..Default::default()
    }
}
#[test]
fn investments_stack_and_do_not_fund_current_purchases() {
    let mut s = base();
    let mut cat = Catalog::default();
    for (i, name) in ["investment", "strike_oil"].into_iter().enumerate() {
        let mut c = card(i as i32 + 2, name, "SPELL");
        c.zone_position = i as i32 + 1;
        s.hand.push(c);
        cat.effects.insert(
            name.into(),
            vec![Effect {
                kind: "CUSTOM".into(),
                code: Some(name.into()),
                ..Default::default()
            }],
        );
    }
    s.shop.push(Card {
        cost: 1,
        ..card(4, "Shop", "MINION")
    });
    let actions = plan(&s, &cat, None);
    assert_eq!(actions.len(), 2);
    assert!(actions.iter().all(|a| a.kind == "PLAY"));
    let routes = planned_routes(&s, &actions);
    assert!(routes[0].1.contains("T9 13g") && routes[0].1.contains("T10 11g"));
}
#[test]
fn play_minion_before_party_buff() {
    let mut s = base();
    s.hand = vec![
        card(2, "Ring", "SPELL"),
        Card {
            zone_position: 2,
            ..card(3, "Unit", "MINION")
        },
    ];
    let mut cat = Catalog::default();
    cat.effects.insert(
        "Ring".into(),
        vec![Effect {
            kind: "BOARD_BUFF".into(),
            attack: 2,
            health: 2,
            ..Default::default()
        }],
    );
    let a = plan(&s, &cat, None);
    assert_eq!(a[0].target_entity_id, 3);
    assert!(a[0].detail.contains("before Ring"));
    assert!(a[1].detail.contains("2 minions"));
}
#[test]
fn gem_echo_buff_is_predicted_only_when_deterministic() {
    let mut s = base();
    s.board.push(Card {
        zone_position: 2,
        ..card(2, "Geomagus Roogug", "MINION")
    });
    s.hand.push(Card {
        targets: vec![2],
        ..card(4, "Gem", "SPELL")
    });
    let mut cat = Catalog::default();
    cat.effects.insert(
        "Gem".into(),
        vec![Effect {
            kind: "TARGET_BUFF".into(),
            code: Some("blood_gem".into()),
            target: true,
            ..Default::default()
        }],
    );
    s.gems = (6, 5);
    assert!(plan(&s, &cat, None)[0].detail.contains("Also buffs B"));
    s.board.push(Card {
        zone_position: 3,
        ..card(3, "C", "MINION")
    });
    assert!(plan(&s, &cat, None)[0].detail.contains("random Gem"));
}
