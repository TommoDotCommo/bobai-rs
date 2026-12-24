use mechabob::{log::Seen, model::*, planner::Partner, replacement::compare, view::board_meter};
fn minion(n: i32) -> Card {
    Card {
        entity_id: n,
        zone_position: n,
        name: format!("Unit {n}"),
        card_type: "MINION".into(),
        attack: 1,
        health: 1,
        cost: 3,
        ..Default::default()
    }
}
fn game() -> (State, Seen) {
    let mut s = State {
        phase: "recruit".into(),
        mode: "solo".into(),
        turn: 10,
        gold: 3,
        health: 20,
        board: (1..=7).map(minion).collect(),
        shop: vec![Card {
            attack: 100,
            health: 100,
            zone_position: 1,
            ..minion(9)
        }],
        ..Default::default()
    };
    for c in &mut s.board[..6] {
        c.golden = true;
    }
    let seen = Seen {
        turn: 9,
        board: vec![Card {
            attack: 10,
            health: 20,
            ..minion(10)
        }],
        ..Default::default()
    };
    (s, seen)
}
#[test]
fn guarded_swaps_use_only_unprotected_slots() {
    let (mut s, enemy) = game();
    let result = compare(&s, &Catalog::default(), &enemy, &Partner::default());
    assert_eq!(result[0].outgoing, Some(6));
    assert_eq!(result[0].delta(), 100);
    s.board[6].venomous = true;
    assert!(compare(&s, &Catalog::default(), &enemy, &Partner::default()).is_empty());
}
#[test]
fn team_uses_both_reserves_and_filters_old_scouting() {
    let (mut s, mut enemy) = game();
    s.mode = "duos".into();
    s.next = 1;
    s.next_partner = 2;
    let reserve = Seen {
        turn: 8,
        board: vec![minion(99)],
        ..Default::default()
    };
    let p = Partner {
        seen: Some(&reserve),
        rival: Some(&reserve),
        ..Default::default()
    };
    assert!(compare(&s, &Catalog::default(), &enemy, &p)[0].team);
    enemy.turn = 7;
    assert!(compare(&s, &Catalog::default(), &enemy, &p).is_empty());
}
#[test]
fn skip_unaffordable_triples_and_full_hands() {
    let (mut s, enemy) = game();
    let empty = |s: &State| compare(s, &Catalog::default(), &enemy, &Partner::default()).is_empty();
    s.gold = 2;
    assert!(empty(&s));
    s.gold = 3;
    s.hand = vec![minion(8); 10];
    assert!(empty(&s));
    s.hand.truncate(2);
    s.shop[0].name = "Unit 8".into();
    assert!(empty(&s));
}
#[test]
fn meter_shows_raw_share_only_with_a_comparison() {
    let (s, enemy) = game();
    let (text, share) = board_meter(&s.board, Some(&enemy));
    assert!(text.contains("7 ATK"));
    assert_eq!(share, Some(31));
    assert_eq!(board_meter(&s.board, None).1, None);
}

fn duo() -> (State, Seen, Seen, Seen) {
    let (mut s, enemy) = game();
    s.mode = "duos".into();
    s.next = 2;
    s.next_partner = 4;
    s.gold = 4;
    let ally = Seen {
        turn: 9,
        board: vec![minion(50)],
        ..Default::default()
    };
    let rival = Seen {
        turn: 8,
        board: vec![minion(51)],
        ..Default::default()
    };
    (s, enemy, ally, rival)
}
fn passes(s: &State, e: &Seen, a: &Seen, r: &Seen) -> Vec<mechabob::replacement::PassTrial> {
    mechabob::replacement::analyze(
        s,
        &Catalog::default(),
        e,
        &Partner {
            seen: Some(a),
            rival: Some(r),
            ..Default::default()
        },
    )
    .passes
}
#[test]
fn compare_keep_and_pass_with_portal_cost_and_guarded_sale() {
    let (mut s, e, a, r) = duo();
    let p = passes(&s, &e, &a, &r);
    assert_eq!(p.len(), 1);
    let p = &p[0];
    assert_eq!((p.keep_slot, p.pass_slot), (Some(6), None));
    assert_eq!((p.base[0], p.keep[0], p.pass[0]), (0, 100, 100));
    assert!(p.detail(3).contains("Pass 4g"));
    s.gold = 3;
    assert!(passes(&s, &e, &a, &r).is_empty());
    s.gold = 4;
    s.mode = "solo".into();
    assert!(passes(&s, &e, &a, &r).is_empty());
}
#[test]
fn reject_stale_or_unsafe_pass_projections() {
    let (mut s, e, mut a, mut r) = duo();
    r.turn = 7;
    assert!(passes(&s, &e, &a, &r).is_empty());
    r.turn = 9;
    a.turn = 6;
    assert!(passes(&s, &e, &a, &r).is_empty());
    a.turn = 9;
    s.shop[0].ally_triple = true;
    assert!(passes(&s, &e, &a, &r).is_empty());
    s.shop[0].ally_triple = false;
    a.board = vec![s.shop[0].clone(); 2];
    assert!(passes(&s, &e, &a, &r).is_empty());
    a.board = (1..=7)
        .map(|id| Card {
            golden: true,
            ..minion(id)
        })
        .collect();
    assert!(passes(&s, &e, &a, &r).is_empty());
    a.board[2].golden = false;
    assert_eq!(passes(&s, &e, &a, &r)[0].pass_slot, Some(2));
    a.board[2].name = "U'cha the Mighty".into();
    assert!(passes(&s, &e, &a, &r).is_empty());
}
#[test]
fn pass_can_outperform_keep_with_a_partner_synergy() {
    let (mut s, mut e, mut a, mut r) = duo();
    s.board = vec![minion(1)];
    s.shop[0] = Card {
        name: "Fire-forged Evoker".into(),
        script_stats: Some((100, 100)),
        ..minion(9)
    };
    a.board[0].tribes = vec!["DRAGON".into()];
    a.board[0].after_opening = true;
    e.board[0].attack = 30;
    r.board = e.board.clone();
    let p = passes(&s, &e, &a, &r);
    assert_eq!((p[0].keep[0], p[0].pass[0]), (0, 100));
    assert_eq!(a.board[0].attack, 1);
}
