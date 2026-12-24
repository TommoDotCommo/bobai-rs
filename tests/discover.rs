use mechabob::{
    coach::{Step, Tape},
    combat,
    log::{Seen, Wave},
    model::*,
    planner::*,
};
fn card(id: i32, name: &str) -> Card {
    Card {
        entity_id: id,
        name: name.into(),
        card_type: "MINION".into(),
        attack: 1,
        health: 1,
        zone_position: 1,
        ..Default::default()
    }
}
#[test]
fn discover_respects_cost_and_explains_triples() {
    let mut s = State {
        phase: "pick".into(),
        board: vec![card(1, "Twin")],
        hand: vec![card(2, "Twin")],
        choices: vec![
            card(3, "Plain"),
            Card {
                cost: 3,
                ..card(4, "Twin")
            },
        ],
        ..Default::default()
    };
    let cat = Catalog::default();
    let a = plan(&s, &cat, None);
    assert_eq!((a[0].target_entity_id, a[0].cost), (4, 0));
    assert!(a[0].detail.contains("triple"));
    s.alternate = true;
    assert_eq!(offers(&s, &cat).len(), 1);
}
#[test]
fn board_spell_needs_recipients() {
    let mut cat = Catalog::default();
    cat.effects.insert(
        "ring".into(),
        vec![Effect {
            kind: "BOARD_BUFF".into(),
            attack: 3,
            health: 3,
            ..Default::default()
        }],
    );
    let mut s = State {
        phase: "pick".into(),
        choices: vec![
            card(3, "Plain"),
            Card {
                entity_id: 4,
                card_id: "ring".into(),
                card_type: "BATTLEGROUND_SPELL".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(offers(&s, &cat)[0].entity_id, 3);
    s.board = vec![card(1, "One"), card(2, "Two")];
    let ranking = ranked_offers(&s, &cat);
    assert_eq!(ranking[0].card.entity_id, 4);
    assert!(ranking[0].reason.contains("2 minions"));
}
#[test]
fn timing_sees_gold_and_hand_limits() {
    let mut s = State {
        hero_power: Some(Card {
            cost: 2,
            ..card(4, "I Spy")
        }),
        gold: 4,
        ..Default::default()
    };
    let a = Action {
        kind: "BUY",
        text: "Buy".into(),
        cost: 3,
        ..Default::default()
    };
    let cat = Catalog::default();
    assert!(
        power_timing(&s, std::slice::from_ref(&a), &cat)
            .unwrap()
            .contains("1g")
    );
    s.gold = 6;
    s.hand = vec![card(1, "Filler"); 9];
    assert!(power_timing(&s, &[a], &cat).unwrap().contains("fills"));
}
#[test]
fn lens_can_save_an_affordable_oil_before_another_spell() {
    let mut cat = Catalog::default();
    cat.cards.insert(
        "ring".into(),
        Def {
            is_pool_spell: true,
            ..Default::default()
        },
    );
    cat.effects.insert(
        "ring".into(),
        vec![Effect {
            kind: "BOARD_BUFF".into(),
            attack: 4,
            health: 4,
            ..Default::default()
        }],
    );
    let mut s = State {
        phase: "recruit".into(),
        hero_power: Some(Card {
            cost: 1,
            ..card(4, "The Galaxy's Lens")
        }),
        last_tavern_spell: Some("Strike Oil".into()),
        health: 30,
        tavern_tier: 3,
        gold: 2,
        board: vec![card(1, "Unit")],
        hand: vec![Card {
            entity_id: 3,
            zone_position: 1,
            name: "Ring".into(),
            card_id: "ring".into(),
            card_type: "SPELL".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(plan(&s, &cat, None)[0].kind, "POWER");
    s.health = 5;
    assert_eq!(plan(&s, &cat, None)[0].kind, "PLAY");
}
#[test]
fn recorded_review_preserves_reserve_and_ignores_wins() {
    let own = Seen {
        turn: 5,
        hero: "Ours".into(),
        board: vec![
            Card {
                attack: 9,
                ..card(1, "Big")
            },
            card(2, "Small"),
        ],
        ..Default::default()
    };
    let foe = Seen {
        turn: 5,
        board: vec![Card {
            attack: 5,
            health: 7,
            divine_shield: true,
            ..card(3, "Wall")
        }],
        ..Default::default()
    };
    let reserve = Seen {
        turn: 5,
        board: vec![card(4, "One")],
        ..Default::default()
    };
    let team = [reserve.clone(), own.clone(), reserve, foe.clone()];
    let mut t = Tape {
        steps: vec![Step {
            state: State {
                phase: "recruit".into(),
                turn: 5,
                ..Default::default()
            },
            ..Default::default()
        }],
        teams: [(5, team.clone())].into(),
        waves: vec![Wave {
            ours: true,
            left: own,
            right: foe,
        }],
        fights: [(5, "Win".into())].into(),
        ..Default::default()
    };
    let cat = Catalog::default();
    assert!(t.position_reviews(&cat).is_empty());
    t.fights.insert(5, "Loss".into());
    // A guaranteed loss turning into a tie must not be reported as a win gain.
    assert!(combat::recorded_placement(&team, 1, &cat).is_some());
    assert!(t.position_reviews(&cat).is_empty());
    t.teams.get_mut(&5).unwrap()[1].board[1].health = 20;
    t.waves[0].left.board[1].health = 20;
    let rows = t.position_reviews(&cat);
    assert_eq!(rows[0].side, 1);
    assert_eq!(rows[0].odds[1][0], 100);
    t.waves[0].ours = false;
    assert!(t.position_reviews(&cat).is_empty());
}
