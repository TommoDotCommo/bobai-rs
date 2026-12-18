use bobai::{
    combat,
    model::*,
    planner::{self, Action},
    validation::check_plan,
};
fn minion(name: &str, id: i32) -> Card {
    Card {
        name: name.into(),
        entity_id: id,
        attack: 1,
        health: 1,
        card_type: "MINION".into(),
        cost: 3,
        zone_position: 1,
        ..Default::default()
    }
}
fn step(kind: &'static str, id: i32, cost: i32) -> Action {
    Action {
        kind,
        target_entity_id: id,
        cost,
        ..Default::default()
    }
}
#[test]
fn check_followups_and_costs() {
    let cat = Catalog::default();
    let mut s = State {
        mode: "duos".into(),
        gold: 4,
        shop: vec![minion("A", 1)],
        ..Default::default()
    };
    let buy = step("BUY", 1, 3);
    let pass = step("PASS", 1, 1);
    let play = step("PLAY", 1, 0);
    assert!(check_plan(&s, &cat, &[buy.clone(), pass.clone()]).is_ok());
    assert!(check_plan(&s, &cat, &[buy.clone(), play.clone(), pass.clone()]).is_err());
    assert!(check_plan(&s, &cat, &[buy.clone(), play, step("SELL", 1, -1)]).is_err());
    assert!(check_plan(&s, &cat, &[step("BUY", 1, 4)]).is_err());
    s.gold = 3;
    assert!(check_plan(&s, &cat, &[buy, pass]).is_err());
}
#[test]
fn invalidated_target_after_sale() {
    let cat = Catalog::default();
    let s = State {
        board: vec![minion("old", 1)],
        hand: vec![minion("new", 2)],
        ..Default::default()
    };
    let mut play = step("PLAY", 2, 0);
    play.effect_target_entity_id = 1;
    assert!(check_plan(&s, &cat, &[step("SELL", 1, -1), play]).is_err());
}
#[test]
fn evoker_buff_affects_plan_and_fires_once() {
    let cat = Catalog::default();
    let mut c = minion("Fire-forged Evoker", 1);
    let wall = minion("Wall", 3);
    assert!(combat::omitted(std::slice::from_ref(&c), &[]).is_some());
    c.script_stats = Some((6, 6));
    c.tribes = vec!["DRAGON".into()];
    let board = [c.clone()];
    assert!(planner::value(&c, &board, &cat) > 5.);
    assert_eq!(
        combat::odds(
            &board,
            std::slice::from_ref(&wall),
            &cat,
            ((1, 1), (1, 1)),
            40
        ),
        [100, 0, 0]
    );
    c.after_opening = true;
    assert_eq!(
        combat::odds(&[c], &[wall], &cat, ((1, 1), (1, 1)), 40),
        [0, 100, 0]
    );
}
#[test]
fn scaled_summons_require_observed_stats() {
    let cat = Catalog::default();
    let mut wall = minion("Wall", 2);
    wall.health = 8;
    wall.attack = 5;
    for name in ["Auto Assembler", "U'cha the Mighty"] {
        let mut c = minion(name, 1);
        assert_eq!(combat::omitted(std::slice::from_ref(&c), &[]), Some(name));
        c.script_stats = Some((10, 10));
        c.automaton_count = Some(2);
        assert!(combat::omitted(std::slice::from_ref(&c), &[]).is_none());
        assert_eq!(
            combat::odds(
                &[c],
                std::slice::from_ref(&wall),
                &cat,
                ((1, 1), (1, 1)),
                40
            ),
            [100, 0, 0]
        );
    }
}
#[test]
fn macaw_declines_unknown_rattles() {
    let mut unknown = minion("Other", 2);
    unknown.deathrattle = true;
    let m = minion("Monstrous Macaw", 1);
    assert_eq!(
        combat::omitted(&[m.clone(), unknown], &[]),
        Some("Monstrous Macaw")
    );
    let mut rat = minion("Sewer Rat", 2);
    rat.deathrattle = true;
    assert_eq!(combat::omitted(&[m, rat], &[]), None);
}
