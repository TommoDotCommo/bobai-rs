use mechabob::{model::*, planner, timewarp, validation};

fn offer(id: i32, slot: i32, cost: i32, stats: i32) -> Card {
    Card {
        entity_id: id,
        card_id: format!("T{id}"),
        name: format!("Timewarped {id}"),
        card_type: "MINION".into(),
        tier: 3,
        cost,
        attack: stats,
        health: stats,
        zone_position: slot,
        ..Default::default()
    }
}
fn catalog() -> Catalog {
    let mut cat = Catalog::default();
    // Six typical bodies at each price give the comparison a baseline.
    for cost in 1..=2 {
        for i in 0..6 {
            let id = format!("P{cost}{i}");
            cat.cards.insert(
                id.clone(),
                Def {
                    card_id: id,
                    name: format!("Timewarped Peer {cost}{i}"),
                    card_type: "MINION".into(),
                    tier: 3,
                    cost,
                    attack: 3 * cost,
                    health: 3 * cost,
                    ..Default::default()
                },
            );
        }
    }
    cat
}
fn state(choices: Vec<Card>) -> State {
    State {
        phase: "pick".into(),
        mode: "duos".into(),
        turn: 6,
        gold: 2,
        health: 30,
        tavern_tier: 3,
        alternate: true,
        slots: choices.len(),
        choices,
        ..Default::default()
    }
}
#[test]
fn compares_two_cheap_cards_with_one_expensive_card() {
    let cat = catalog();
    let strong = state(vec![
        offer(1, 1, 2, 12),
        offer(2, 2, 1, 3),
        offer(3, 3, 1, 3),
    ]);
    let plan = planner::plan(&strong, &cat, None);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].target_entity_id, 1);

    let cheap = state(vec![
        offer(1, 1, 2, 6),
        offer(2, 2, 1, 9),
        offer(3, 3, 1, 8),
    ]);
    let plan = planner::plan(&cheap, &cat, None);
    assert_eq!(
        plan.iter().map(|a| a.target_entity_id).collect::<Vec<_>>(),
        [2, 3]
    );
    assert!(plan[0].detail.contains("Take both"));
    assert!(validation::check_plan(&cheap, &cat, &plan).is_ok());
}
#[test]
fn average_cards_do_not_favor_buying_two() {
    let cat = catalog();
    let s = state(vec![
        offer(1, 1, 2, 6),
        offer(2, 2, 1, 3),
        offer(3, 3, 1, 3),
    ]);
    let all = timewarp::baskets(&s, &cat);
    let top = all.iter().filter(|b| b.cost == 2).collect::<Vec<_>>();
    assert!((top[0].score - top[1].score).abs() < 1.);
}
#[test]
fn spends_all_chronum_and_respects_the_budget() {
    let cat = catalog();
    let s = state(vec![
        offer(2, 1, 1, 3),
        offer(3, 2, 1, 3),
        offer(4, 3, 1, 3),
    ]);
    for b in timewarp::baskets(&s, &cat) {
        assert!(b.cost <= 2);
    }
    assert_eq!(timewarp::baskets(&s, &cat)[0].cost, 2);
    let last = State { gold: 1, ..s };
    assert_eq!(planner::plan(&last, &cat, None).len(), 1);
}
#[test]
fn full_hand_only_allows_cards_cast_on_purchase() {
    let mut cat = catalog();
    let power = Card {
        card_type: "BATTLEGROUND_SPELL".into(),
        ..offer(9, 2, 1, 0)
    };
    cat.cards.insert(
        "T9".into(),
        Def {
            card_id: "T9".into(),
            card_type: "BATTLEGROUND_SPELL".into(),
            text: "[x]<b>Casts When Bought</b>\nMake it your second Hero Power.".into(),
            ..Default::default()
        },
    );
    let mut s = state(vec![offer(1, 1, 2, 9), power]);
    s.hand = (20..30).map(|i| offer(i, i - 19, 3, 1)).collect();
    let ids = timewarp::baskets(&s, &cat)
        .into_iter()
        .map(|b| b.ids)
        .collect::<Vec<_>>();
    assert_eq!(ids, [vec![9]]);
}
#[test]
fn solo_results_nudge_but_do_not_decide_duos() {
    let mut cat = catalog();
    let s = state(vec![offer(1, 1, 2, 6), offer(2, 2, 2, 6)]);
    cat.warp_samples.insert("T2".into(), (3.0, 200));
    let duos = timewarp::baskets(&s, &cat);
    assert_eq!(duos[0].ids, [2]);
    let solo = timewarp::baskets(
        &State {
            mode: "solo".into(),
            ..s
        },
        &cat,
    );
    assert!(solo[0].score - solo[1].score > duos[0].score - duos[1].score);
}
#[test]
fn full_hand_still_gets_advice() {
    let cat = catalog();
    let mut s = state(vec![offer(1, 1, 2, 9), offer(2, 2, 1, 3)]);
    s.hand = (20..30).map(|i| offer(i, i - 19, 3, 1)).collect();
    let plan = planner::plan(&s, &cat, None);
    assert_eq!(plan[0].target_entity_id, 1);
    assert!(plan[0].detail.contains("Make room in hand"));
}
