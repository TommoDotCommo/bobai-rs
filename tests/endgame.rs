use mechabob::{
    coach::{Step, Tape},
    combat::Estimate,
    endgame::{Profile, survival_penalty},
    log::Seen,
    model::*,
};
fn seen(power: i32, turn: i32) -> Seen {
    Seen {
        turn,
        board: vec![
            Card {
                card_type: "MINION".into(),
                attack: power,
                health: power,
                ..Default::default()
            };
            5
        ],
        ..Default::default()
    }
}
fn state() -> State {
    State {
        next: 1,
        next_partner: 2,
        turn: 10,
        phase: "recruit".into(),
        mode: "duos".into(),
        health: 10,
        gold: 3,
        board: seen(4, 10).board,
        ..Default::default()
    }
}
#[test]
fn coaching_needs_recent_matching_duos_boards_and_uses_visible_answers() {
    let mut s = state();
    let skill = Profile {
        losses: 4,
        games: 3,
        ..Default::default()
    };
    let mut rival = seen(5, 9);
    rival.board[0].divine_shield = true;
    s.shop = vec![Card {
        name: "Spore".into(),
        card_type: "MINION".into(),
        venomous: true,
        cost: 3,
        zone_position: 2,
        ..Default::default()
    }];
    let hint = skill.coach(&s, &seen(4, 9), &rival, &rival).unwrap();
    assert!(hint.contains("4/4") && hint.contains("Spore") && hint.contains("shields"));
    s.gold = 2;
    assert!(
        !skill
            .coach(&s, &seen(4, 9), &rival, &rival)
            .unwrap()
            .contains("Spore")
    );
    assert!(skill.coach(&s, &seen(4, 7), &rival, &rival).is_none());
    assert!(skill.coach(&s, &seen(5, 9), &rival, &rival).is_none());
    s.next_partner = 1;
    assert!(skill.coach(&s, &seen(4, 9), &rival, &rival).is_none());
}
#[test]
fn profile_counts_games_once_and_ignores_unresolved_early_and_missing_boards() {
    let mut t = Tape::default();
    for turn in 8..=12 {
        t.teams.insert(
            turn,
            [seen(4, turn), seen(4, turn), seen(5, turn), seen(5, turn)],
        );
        t.fights
            .insert(turn, if turn == 11 { "Unresolved" } else { "Loss" }.into());
        t.steps.push(Step {
            state: State { turn, ..state() },
            ..Default::default()
        });
    }
    t.teams.get_mut(&12).unwrap()[0].board.clear();
    let profile = Profile::learn(&[(String::new(), t)]);
    assert_eq!((profile.games, profile.losses, profile.complete), (1, 2, 2));
    assert_eq!(profile.review, Some((0, 2)));
    assert!(
        !profile
            .coach(&state(), &seen(4, 9), &seen(5, 9), &seen(5, 9))
            .unwrap()
            .contains("Lost")
    );
}
#[test]
fn elimination_matters_more_than_expected_damage_when_cap_allows_it() {
    let mut s = state();
    let e = Estimate {
        damage: 4.,
        lethal: 40,
        ..Default::default()
    };
    let safe = Estimate {
        damage: 5.,
        lethal: 0,
        ..Default::default()
    };
    assert!(survival_penalty(&s, &e) > survival_penalty(&s, &safe));
    s.damage_cap = 9;
    assert!(survival_penalty(&s, &e) < survival_penalty(&s, &safe));
}
