use mechabob::{
    coach::{Model, Step, Tape},
    combat,
    history::{Finish, History},
    log::Seen,
    model::*,
    planner,
};
fn creature(name: &str, a: i32, h: i32) -> Card {
    Card {
        name: name.into(),
        card_type: "MINION".into(),
        attack: a,
        health: h,
        tier: 3,
        entity_id: 9,
        zone_position: 1,
        ..Default::default()
    }
}
fn recruit() -> State {
    State {
        phase: "recruit".into(),
        mode: "duos".into(),
        turn: 6,
        health: 6,
        tavern_tier: 3,
        gold: 1,
        ..Default::default()
    }
}
#[test]
fn damage_caps_and_opening_buffs() {
    let mut s = recruit();
    s.board = vec![creature("weak", 1, 1)];
    let opponent = Seen {
        board: vec![creature("large", 10, 10)],
        tier: 4,
        ..Default::default()
    };
    let cat = Catalog::default();
    let a = combat::solo_forecast(&s, &opponent, &cat);
    assert_eq!((a.damage, a.lethal), (7., 100));
    s.damage_cap = 5;
    let b = combat::solo_forecast(&s, &opponent, &cat);
    assert_eq!((b.damage, b.lethal), (5., 0));
    s.board = vec![creature("Humming Bird", 0, 2)];
    let foe = Seen {
        board: vec![creature("plain", 1, 1)],
        ..Default::default()
    };
    assert_eq!(combat::solo_forecast(&s, &foe, &cat).odds, [100, 0, 0]);
}
#[test]
fn logged_refresh_price_and_free_roll() {
    let mut s = recruit();
    s.refresh_cost = Some(2);
    let cat = Catalog::default();
    assert_eq!(planner::plan(&s, &cat, None)[0].kind, "END_TURN");
    s.gold = 2;
    assert_eq!(planner::plan(&s, &cat, None)[0].cost, 2);
    s.gold = 0;
    s.free_refreshes = 1;
    let a = &planner::plan(&s, &cat, None)[0];
    assert_eq!((a.kind, a.cost), ("ROLL", 0));
}
#[test]
fn roll_catalog_filters_tiers() {
    let cat = Catalog {
        cards: [("engine", 1), ("extra", 3), ("later", 5)]
            .into_iter()
            .map(|(name, tier)| {
                (
                    name.into(),
                    Def {
                        name: name.into(),
                        tier,
                        is_pool_minion: true,
                        ..Default::default()
                    },
                )
            })
            .collect(),
        ..Default::default()
    };
    let b = Build {
        name: "test".into(),
        tribe: "neutral".into(),
        engines: vec!["engine".into()],
        support: vec![],
        tactic: String::new(),
        guide: String::new(),
    };
    let mut s = recruit();
    s.shop = vec![creature("extra", 1, 2); 2];
    // 16 tier-one copies vs 12 tier-three copies. Two slots drawn without replacement.
    let (targets, p) = planner::roll_odds(&s, &cat, &b).unwrap();
    assert_eq!(targets, 1);
    assert!((p - 100. * (1. - 12. / 28. * 11. / 27.)).abs() < 1e-8);
    s.hand.push(creature("engine", 1, 1));
    assert_eq!(planner::roll_odds(&s, &cat, &b), None);
    s.hand.clear();
    s.board.push(creature("engine", 3, 4));
    assert_eq!(planner::roll_odds(&s, &cat, &b), None);
}
fn tape() -> Tape {
    let mut t = Tape::default();
    for turn in 1..=12 {
        let mut s = recruit();
        s.turn = turn;
        t.steps.push(Step {
            action: "ROLL".into(),
            kind: "ROLL".into(),
            state: s,
            ..Default::default()
        });
        t.fights
            .insert(turn, if turn % 2 == 0 { "Win" } else { "Loss" }.into());
    }
    t
}
#[test]
fn prediction_validation_never_tests_on_same_game() {
    let mut games = vec![("game".into(), tape()); 3];
    games[0].1.fights.insert(2, "Unresolved".into());
    let m = Model::fit(&games, "duos");
    assert_eq!((m.n, m.tested), (35, 11));
    assert!(m.estimate(&recruit()).is_none());
    assert_eq!(Model::fit(&games, "solo").n, 0);
}
#[test]
fn save_backfills_tape_without_duplicate_games() {
    let dir = std::env::temp_dir().join(format!(
        "mechabob-history-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut db = History::open(&dir).unwrap();
    let path = dir.join("Power.log");
    let mut r = Finish {
        place: 2,
        start: "00:07:04.013".into(),
        ..Default::default()
    };
    assert_eq!(db.save(&path, &[r.clone()]).unwrap(), 1);
    r.tape = tape();
    assert_eq!(db.save(&path, &[r.clone(), r]).unwrap(), 0);
    let games = db.recordings().unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].1.steps.len(), 12);
    assert_eq!(games[0].1.steps[0].agrees(), Some(true));
    drop(db);
    std::fs::remove_file(dir.join("matches.sqlite3")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
