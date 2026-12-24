use mechabob::{
    coach::{Step, Tape},
    decision::*,
    log::Seen,
    model::*,
    planner::{self, Partner},
    validation::check_plan,
};
fn unit(id: i32, name: &str, power: i32) -> Card {
    Card {
        entity_id: id,
        zone_position: 1,
        card_type: "MINION".into(),
        name: name.into(),
        cost: 3,
        attack: power,
        health: power,
        tier: 1,
        ..Default::default()
    }
}
fn state() -> State {
    State {
        mode: "solo".into(),
        phase: "recruit".into(),
        health: 30,
        turn: 6,
        tavern_tier: 3,
        gold: 4,
        shop: vec![unit(10, "Weak", 1)],
        ..Default::default()
    }
}
#[test]
fn sale_funds_replacement_without_speculative_resale() {
    let cat = Catalog::default();
    let mut s = state();
    s.gold = 2;
    s.board = vec![unit(1, "Weak", 1)];
    s.shop = vec![unit(9, "Upgrade", 30)];
    let p = planner::plan(&s, &cat, None);
    assert_eq!(
        p.iter().map(|x| x.kind).collect::<Vec<_>>(),
        ["SELL", "BUY", "PLAY"]
    );
    assert!(check_plan(&s, &cat, &p).unwrap().is_empty());
    assert_eq!(p[0].comparison.choices[0].gold_left, 0);
    s.board[0].golden = true;
    assert!(
        planner::plan(&s, &cat, None)
            .iter()
            .all(|x| x.kind != "SELL")
    );
}
#[test]
fn a_hand_with_more_than_ten_cards_still_gets_advice() {
    let cat = Catalog::default();
    let mut s = state();
    let place = |i| Card {
        zone_position: i,
        ..unit(20 + i, "Spare", 2)
    };
    s.hand = (1..=12).map(place).collect();
    assert!(s.valid());
    let p = planner::plan(&s, &cat, None);
    assert_eq!(p[0].kind, "PLAY");
    s.hand = (1..=15).map(place).collect();
    assert!(!s.valid());
}
#[test]
fn refresh_competes_with_buy_and_freeze_protects_triples() {
    let cat = Catalog::default();
    let mut s = state();
    let p = planner::plan(&s, &cat, None);
    assert_eq!(p[0].kind, "ROLL");
    assert!(p[0].comparison.choices.iter().any(|a| a.text == "Buy Weak"));
    let c = &p[0].comparison;
    assert!(c.choices.windows(2).all(|a| a[0].points >= a[1].points));
    let loaded: Comparison = serde_json::from_str(&serde_json::to_string(c).unwrap()).unwrap();
    assert_eq!(loaded.headline(), c.headline());
    s.board = vec![unit(1, "Weak", 1), unit(2, "Weak", 1)];
    s.board[1].zone_position = 2;
    s.gold = 1;
    let p = planner::plan(&s, &cat, None);
    assert_eq!((p[0].kind, p[0].cost), ("FREEZE", 0));
    s.shop[0].frozen = true;
    assert_eq!(planner::plan(&s, &cat, None)[0].kind, "END_TURN");
    s.shop[0].frozen = false;
    s.gold = 4;
    assert_eq!(planner::plan(&s, &cat, None)[0].kind, "BUY");
}
#[test]
fn scouted_copies_deplete_weight_and_confirmed_tribes_exclude() {
    let mut s = state();
    let cat = Catalog::parse(serde_json::json!([
        {"id":"x","name":"X","isBattlegroundsPoolMinion":true,"techLevel":1,"races":["BEAST"]},
        {"id":"y","name":"Y","isBattlegroundsPoolMinion":true,"techLevel":1,"races":["DRAGON"]}
    ]))
    .unwrap();
    let b = Build {
        name: "X".into(),
        tribe: "BEAST".into(),
        engines: vec!["X".into()],
        support: vec![],
        tactic: String::new(),
        guide: String::new(),
    };
    let chance = |s: &State| Pool::estimate(s, &cat, Some(&b), false).chance();
    assert_eq!(chance(&s), 0.5);
    s.scouted_copies.insert("X".into(), 5);
    assert!(chance(&s) < 0.5);
    s.available_tribes = vec!["DRAGON".into()];
    assert_eq!(chance(&s), 0.);
}
#[test]
fn projection_limits_growth_and_excludes_changed_lineups() {
    let a = Seen {
        turn: 3,
        board: vec![unit(1, "Same", 3)],
        ..Default::default()
    };
    let mut b = Seen {
        turn: 4,
        board: vec![unit(1, "Same", 12)],
        ..Default::default()
    };
    assert_eq!(stats(&project(5, &a, &b).unwrap().board), 32);
    assert!(project(7, &a, &b).is_none());
    b.board[0].name = "New".into();
    assert!(project(5, &a, &b).is_none());
}
#[test]
fn sale_removes_projected_growth() {
    let mut s = state();
    s.board.push(unit(1, "Engine", 9));
    s.stat_growth.insert(1, 7);
    assert_eq!(retained_gain(&s), 7);
    let cat = Catalog::default();
    assert!(
        planner::projected_routes(&s, &[], &cat)[0]
            .1
            .contains("+14 over two")
    );
    let a = planner::Action {
        kind: "SELL",
        target_entity_id: 1,
        ..Default::default()
    };
    assert!(
        !planner::projected_routes(&s, &[a], &cat)[0]
            .1
            .contains("+14 over two")
    );
}
#[test]
fn partner_triple_includes_portal_and_expires() {
    let mut s = state();
    s.mode = "duos".into();
    let cat = Catalog::default();
    let a = Seen {
        turn: 5,
        board: vec![unit(2, "Weak", 1), unit(3, "Weak", 1)],
        ..Default::default()
    };
    let p = Partner::new(&s, &cat, Some(&a), None);
    assert!(team_plan(&s, &p).unwrap().contains("4g with pass"));
    s.gold = 3;
    assert!(!team_plan(&s, &p).unwrap().contains("with pass"));
    s.turn = 9;
    assert!(team_plan(&s, &p).is_none());
}
#[test]
fn personal_feedback_excludes_free_missing_and_cross_turn_outcomes() {
    let mut t = Tape::default();
    let step = |action: &str| Step {
        state: state(),
        action: action.into(),
        ..Default::default()
    };
    for _ in 0..8 {
        t.steps.extend([step("ROLL"), step("BUY")]);
    }
    let mut free = step("ROLL");
    free.state.free_refreshes = 1;
    let mut late = step("BUY");
    late.state.turn += 1;
    t.steps.extend([free, step("ROLL"), late, step("ROLL")]);
    let mut h = Habits::default();
    h.learn(&t);
    assert!(h.hint(&state()).unwrap().contains("8/8"));
    let mut other = state();
    other.mode = "duos".into();
    assert!(h.hint(&other).is_none());
}

fn shredder() -> Card {
    Card {
        card_id: "BG21_HERO_030t".into(),
        deathrattle: true,
        health: 1,
        ..unit(71, "Sneed's New Shredder", 2)
    }
}
fn saber() -> Card {
    Card {
        card_id: "BG26_800".into(),
        deathrattle: true,
        health: 1,
        ..unit(72, "Manasaber", 4)
    }
}
#[test]
fn sneed_holds_the_only_manasaber() {
    let mut s = state();
    s.turn = 2;
    s.tavern_tier = 1;
    s.tavern_upgrade_cost = Some(4);
    s.board = vec![shredder()];
    s.hand = vec![saber()];
    let cat = Catalog::default();
    let p = planner::plan(&s, &cat, None);
    assert_eq!(p[0].kind, "LEVEL");
    assert!(p[0].detail.contains("Hold Manasaber"));
    assert!(!p.iter().any(|a| a.kind == "PLAY"));
    s.gold = 0;
    assert_eq!(planner::plan(&s, &cat, None)[0].text, "Keep in hand");
    s.board.clear();
    assert_eq!(planner::plan(&s, &cat, None)[0].kind, "PLAY");
}

#[test]
fn shredder_prioritizes_health_splits_ties_and_handles_gold() {
    let mut s = state();
    s.board = vec![shredder()];
    s.hand = vec![saber(), unit(3, "Big", 4), unit(4, "Same", 4)];
    let t = planner::shredder_targets(&s);
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|(c, p)| c.health == 4 && *p == 0.5));
    s.board[0].golden = true;
    assert!(
        planner::shredder_targets(&s)
            .iter()
            .all(|(c, p)| c.health == 4 && *p == 1.)
    );
}
#[test]
fn turn_one_values_actual_random_recruits() {
    let cat=Catalog::parse(serde_json::json!([
        {"id":"BG26_800","name":"Manasaber","techLevel":1,"attack":4,"health":1,"isBattlegroundsPoolMinion":true,"text":"Deathrattle: Summon two 0/1 Cublings with Taunt."},
        {"id":"BG20_100","name":"Razorfen Geomancer","techLevel":1,"attack":2,"health":1,"isBattlegroundsPoolMinion":true,"mechanics":["BATTLECRY"],"text":"Battlecry: Get 2 Blood Gems."}
    ])).unwrap();
    let mut s = state();
    s.turn = 1;
    s.gold = 3;
    s.tavern_tier = 1;
    s.board = vec![shredder()];
    s.shop = vec![
        Card {
            card_id: "BG20_100".into(),
            health: 1,
            ..unit(5, "Razorfen Geomancer", 2)
        },
        Card {
            zone_position: 2,
            ..saber()
        },
        Card {
            entity_id: 73,
            zone_position: 3,
            ..saber()
        },
        Card {
            entity_id: 74,
            zone_position: 4,
            card_id: "BG28_512".into(),
            card_type: "BATTLEGROUND_SPELL".into(),
            name: "Enchanted Lasso".into(),
            cost: 2,
            ..Default::default()
        },
    ];
    let plan = planner::plan(&s, &cat, None);
    assert_eq!(plan[0].text, "Buy Manasaber");
    assert!(plan[0].detail.contains("Hold Manasaber"));
    assert!(
        plan[0]
            .comparison
            .choices
            .iter()
            .any(|c| c.text == "Buy Enchanted Lasso")
    );
    s.shop[3].card_id = "BG28_504".into();
    s.shop[3].name = "Recruit a Trainee".into();
    assert_eq!(planner::plan(&s, &cat, None)[0].text, "Buy Manasaber");
    s.gold = 2;
    assert_eq!(
        planner::plan(&s, &cat, None)[0].text,
        "Buy Recruit a Trainee"
    );
}
