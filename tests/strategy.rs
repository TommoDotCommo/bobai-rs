use mechabob::{
    log::Seen,
    model::*,
    planner::Partner,
    strategy::{Role, Strategy, budget},
};
fn board(power: i32) -> Vec<Card> {
    (1..=5)
        .map(|id| Card {
            entity_id: id,
            zone_position: id,
            name: format!("Unit {id}"),
            card_type: "MINION".into(),
            attack: power,
            health: power,
            ..Default::default()
        })
        .collect()
}
fn recruit() -> State {
    State {
        phase: "recruit".into(),
        turn: 7,
        mode: "duos".into(),
        health: 30,
        board: board(10),
        tavern_tier: 3,
        gold: 6,
        tavern_upgrade_cost: Some(6),
        ..Default::default()
    }
}
#[test]
fn team_role_requires_current_evidence() {
    let s = recruit();
    let cat = Catalog::default();
    for (turn, stats, role) in [
        (6, 30, Role::Support),
        (6, 3, Role::Carry),
        (6, 11, Role::Balanced),
        (5, 30, Role::Unknown),
    ] {
        let a = Seen {
            turn,
            board: board(stats),
            ..Default::default()
        };
        let p = Partner::new(&s, &cat, Some(&a), None);
        assert_eq!(Strategy::new(&s, &cat, &p).role, role)
    }
}
#[test]
fn an_upgrade_beats_a_plain_minion_only_when_behind_the_usual_pace() {
    let mut s = recruit();
    s.gold = 9;
    s.tavern_upgrade_cost = Some(6);
    s.shop = (10..13)
        .map(|id| Card {
            entity_id: id,
            zone_position: id - 9,
            name: format!("Shop {id}"),
            card_type: "MINION".into(),
            attack: 5,
            health: 5,
            cost: 3,
            tier: 3,
            ..Default::default()
        })
        .collect();
    let mut cat = Catalog::default();
    let levels = |s: &State, cat: &Catalog| {
        let plan = mechabob::planner::plan(s, cat, None);
        assert!(!plan.is_empty(), "the table must be a real one");
        plan.into_iter().find(|a| a.kind == "LEVEL")
    };
    // Without public data the advice stays as it was.
    assert!(levels(&s, &cat).is_none());
    cat.tiers.insert(7, 4.03);
    let detail = levels(&s, &cat).unwrap().detail;
    assert!(
        detail.contains("usual pace on turn 7: Tier 4.0"),
        "{detail}"
    );
    s.tavern_tier = 4;
    assert!(levels(&s, &cat).is_none());
    s.tavern_tier = 3;
    s.health = 14;
    assert!(levels(&s, &cat).is_none());
}
#[test]
fn level_budget_counts_refund() {
    let mut s = recruit();
    assert!(budget(&s).unwrap().contains("now leaves 0g"));
    s.hero = Some("Forest Warden Omu".into());
    assert!(budget(&s).unwrap().contains("now leaves 2g"));
    assert!(budget(&s).unwrap().contains("~7g left next turn"));
}
#[test]
fn pivot_needs_support_and_a_playable_engine() {
    let mut s = recruit();
    let mut cat = Catalog::default();
    cat.builds.push(Build {
        name: "Pivot".into(),
        engines: vec!["Engine".into()],
        support: vec!["Unit 1".into(), "Unit 2".into()],
        tribe: "BEAST".into(),
        guide: String::new(),
        tactic: String::new(),
    });
    s.shop.push(Card {
        name: "Engine".into(),
        entity_id: 7,
        zone_position: 1,
        card_type: "MINION".into(),
        cost: 3,
        ..Default::default()
    });
    let check = |s: &State| Strategy::new(s, &cat, &Partner::default()).pivot.is_some();
    assert!(check(&s));
    s.gold = 1;
    assert!(!check(&s));
    s.gold = 6;
    s.health = 9;
    assert!(!check(&s));
    s.health = 30;
    s.board.remove(0);
    assert!(!check(&s));
}

#[test]
fn full_board_sales_always_name_and_play_a_replacement() {
    use mechabob::planner::*;
    let mut s = recruit();
    s.board = (1..=7)
        .map(|i| Card {
            entity_id: i,
            zone_position: i,
            name: format!("Minion {i}"),
            card_type: "MINION".into(),
            attack: i,
            health: i,
            ..Default::default()
        })
        .collect();
    s.board[0].golden = true;
    s.board[1].venomous = true;
    s.board[2].name = "Twin".into();
    s.board[3].name = "Twin".into();
    s.hand = vec![Card {
        entity_id: 9,
        name: "Power".into(),
        zone_position: 1,
        attack: 40,
        health: 40,
        card_type: "MINION".into(),
        ..Default::default()
    }];
    s.gold = 0;
    s.hero = Some("Trade Prince Gallywix".into());
    let cat = Catalog::default();
    let p = plan(&s, &cat, None);
    assert_eq!((p[0].kind, p[0].target_entity_id), ("SELL", 5));
    assert!(p[0].detail.contains("Power"));
    assert_eq!((p[1].kind, p[1].target_entity_id), ("PLAY", 9));
    assert!(
        mechabob::validation::check_plan(&s, &cat, &p)
            .unwrap()
            .is_empty()
    );
    assert!(
        planned_routes(&s, &p)
            .iter()
            .any(|(label, d)| label.starts_with("Stay")
                && d.contains("11g")
                && !d.contains("fill"))
    );
    for c in &mut s.board {
        c.golden = true;
    }
    assert!(plan(&s, &cat, None).iter().all(|a| a.kind != "SELL"));
}
#[test]
fn routes_model_planned_board_and_level_timing() {
    use mechabob::planner::*;
    let mut s = recruit();
    s.hand = vec![Card {
        entity_id: 8,
        card_type: "MINION".into(),
        ..Default::default()
    }];
    let play = Action {
        kind: "PLAY",
        target_entity_id: 8,
        ..Default::default()
    };
    let options = planned_routes(&s, &[play]);
    assert_eq!(options.len(), 3);
    assert!(
        options
            .iter()
            .any(|(label, d)| label == "Level on T8" && d.contains("5g left"))
    );
    assert!(
        options
            .iter()
            .any(|(label, d)| label.starts_with("Stay") && d.contains("fill 1"))
    );
    assert_eq!(
        planned_routes(
            &s,
            &[Action {
                kind: "LEVEL",
                ..Default::default()
            }]
        )
        .len(),
        1
    );
}

fn power(name: &str, cost: i32) -> Card {
    Card {
        entity_id: 42,
        card_type: "HERO_POWER".into(),
        name: name.into(),
        cost,
        ..Default::default()
    }
}
#[test]
fn spy_prioritizes_recent_possible_triple_with_gold_left() {
    use mechabob::planner::power_option;
    let mut s = recruit();
    s.board[1].name = "Unit 1".into();
    s.hero_power = Some(power("I Spy", 2));
    let mut foe = Seen {
        turn: 6,
        board: board(5),
        ..Default::default()
    };
    let cat = Catalog::default();
    assert!(power_option(&s, &cat, Some(&foe)).unwrap().1);
    s.gold = 4;
    assert!(!power_option(&s, &cat, Some(&foe)).unwrap().1);
    s.gold = 6;
    foe.turn = 4;
    assert!(!power_option(&s, &cat, Some(&foe)).unwrap().1);
    s.hand = board(2).into_iter().cycle().take(10).collect();
    assert!(power_option(&s, &cat, Some(&foe)).is_none());
}
#[test]
fn imprison_uses_only_available_shop_targets() {
    use mechabob::{planner, validation};
    let mut s = recruit();
    s.gold = 1;
    s.tavern_upgrade_cost = None;
    s.shop = vec![Card {
        entity_id: 20,
        name: "Prize".into(),
        tier: 4,
        cost: 3,
        zone_position: 1,
        card_type: "MINION".into(),
        ..Default::default()
    }];
    let mut p = power("Imprison", 1);
    p.targets = vec![20];
    s.hero_power = Some(p);
    let cat = Catalog::default();
    let plan = planner::plan(&s, &cat, None);
    assert_eq!(
        (plan[0].kind, plan[0].effect_target_entity_id),
        ("POWER", 20)
    );
    assert!(validation::check_plan(&s, &cat, &plan).is_ok());
    s.hero_power.as_mut().unwrap().targets.clear();
    assert!(validation::check_plan(&s, &cat, &plan).is_err());
    assert!(planner::power_option(&s, &cat, None).is_none());
}
#[test]
fn lens_needs_observed_spell_and_prefers_free_copy() {
    use mechabob::planner;
    let mut s = recruit();
    let cat = Catalog::default();
    s.hero_power = Some(power("The Galaxy's Lens", 0));
    assert!(planner::power_option(&s, &cat, None).is_none());
    s.last_tavern_spell = Some("Strike Oil".into());
    let plan = planner::plan(&s, &cat, None);
    assert_eq!(plan[0].kind, "POWER");
    assert!(plan[0].detail.contains("Strike Oil"));
}
#[test]
fn commitment_counts_distinct_support() {
    use mechabob::strategy::commitment;
    let b = Build {
        name: "Test".into(),
        tribe: "".into(),
        engines: vec!["Unit 1".into()],
        support: vec!["Unit 2".into(), "Unit 3".into()],
        guide: "".into(),
        tactic: "".into(),
    };
    let mut v = board(2);
    assert!(commitment(&v, &b).committed);
    v[2].name = "Unit 2".into();
    assert!(!commitment(&v, &b).committed);
}
#[test]
fn growth_requires_recent_and_stable_lineups() {
    use mechabob::strategy::growth;
    let past = Seen {
        turn: 8,
        board: board(5),
        ..Default::default()
    };
    let mut now = Seen {
        turn: 10,
        board: board(10),
        ..Default::default()
    };
    assert!(growth(11, &past, &now).unwrap().contains("~125"));
    assert!(growth(13, &past, &now).is_none());
    for c in &mut now.board {
        c.name = "Unit 1".into();
    }
    assert!(growth(11, &past, &now).unwrap().contains("changed"));
}
