use bobai::{combat, compat, log::*, model::*, planner, view};
use serde_json::{Value, json};
use std::{fs, io::Write};
fn card(name: &str, a: i32, h: i32) -> Card {
    Card {
        name: name.into(),
        card_id: name.into(),
        card_type: "MINION".into(),
        attack: a,
        health: h,
        entity_id: 1,
        zone_position: 1,
        ..Default::default()
    }
}
fn odds(a: Card, b: Card) -> [i32; 3] {
    combat::odds(&[a], &[b], &Catalog::default(), ((1, 1), (1, 1)), 100)
}
#[test]
fn damage_and_keywords() {
    let plain = card("small", 1, 1);
    assert_eq!(odds(plain.clone(), plain.clone()), [0, 100, 0]);
    for c in [
        Card {
            divine_shield: true,
            ..plain.clone()
        },
        Card {
            reborn: true,
            ..plain.clone()
        },
        card("Sewer Rat", 1, 1),
        card("Handless Forsaken", 1, 1),
    ] {
        assert_eq!(odds(c, plain.clone()), [100, 0, 0])
    }
    assert_eq!(
        odds(card("Leeroy the Reckless", 1, 1), card("Big", 20, 30)),
        [0, 100, 0]
    );
    assert_eq!(odds(card("a", 0, 4), card("b", 0, 9)), [0, 100, 0]);
}
#[test]
fn order_verification() {
    let cat = Catalog::default();
    let a = [card("big", 9, 1), card("small", 1, 1)];
    let b = [Card {
        divine_shield: true,
        ..card("wall", 5, 7)
    }];
    let (i, first, _) = combat::order(&a, &b, &cat, ((1, 1), (1, 1))).unwrap();
    assert_eq!((i, first), (1, true));
    assert!(combat::order(&a, &[card("Monstrous Macaw", 1, 1)], &cat, ((1, 1), (1, 1))).is_none())
}
fn stream() -> String {
    let mut s = String::new();
    for m in [
        "CREATE_GAME",
        "GameEntity EntityID=10",
        "tag=STATE value=RUNNING",
        "Player EntityID=11 PlayerID=4",
        "tag=CONTROLLER value=4",
        "tag=HERO_ENTITY value=40",
        "tag=PLAYER_TECH_LEVEL value=2",
        "tag=CURRENT_PLAYER value=1",
        "tag=RESOURCES value=5",
        "Player EntityID=12 PlayerID=12",
        "tag=BACON_DUMMY_PLAYER value=1",
        "FULL_ENTITY - Creating ID=40 CardID=Hero",
        "tag=PLAYER_ID value=4",
        "tag=CONTROLLER value=4",
        "tag=ZONE value=PLAY",
        "tag=CARDTYPE value=HERO",
        "tag=HEALTH value=30",
        "FULL_ENTITY - Creating ID=50 CardID=Recruit",
        "tag=CONTROLLER value=12",
        "tag=ZONE value=PLAY",
        "tag=CARDTYPE value=MINION",
        "tag=ZONE_POSITION value=1",
        "tag=ATK value=3",
        "tag=HEALTH value=3",
        "TAG_CHANGE Entity=GameEntity tag=TURN value=5",
        "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_ACTION",
    ] {
        s += &format!("D 12:00 GameState.DebugPrintPower() - {m}\n")
    }
    s += "GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS_DUO\nGameState.DebugPrintGame() - PlayerID=4, PlayerName=User\nGameState.DebugPrintOptions() - id=1\n";
    s
}
#[test]
fn log_phases_and_masks() {
    let mut p = Parser::default();
    let cat = Catalog::default();
    for l in stream().lines() {
        p.feed(l, &cat)
    }
    let s = p.snapshot(&cat).unwrap();
    assert_eq!(
        (&*s.phase, s.turn, s.gold, s.shop[0].cost),
        ("recruit", 3, 5, 3)
    );
    p.feed("PowerTaskList.DebugPrintPower() - CREATE_GAME", &cat);
    assert_eq!(p.games, 1);
    p.feed("GameState.SendOption() - selectedOption=3", &cat);
    assert!(view::view(&p, &cat, false, None).badges.is_empty());
    p.feed("GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",&cat);
    let s = p.snapshot(&cat).unwrap();
    assert_eq!(s.phase, "combat");
    assert!(s.shop.is_empty());
    assert!(planner::plan(&s, &cat, None).is_empty());
    p.feed("GameState.DebugPrintPower() - CREATE_GAME", &cat);
    assert!(p.snapshot(&cat).is_none())
}
#[test]
fn partial_stream_and_truncation() {
    let p = std::env::temp_dir().join(format!("bobai-rust-test-{}.log", std::process::id()));
    let cat = Catalog::default();
    let mut tail = Tail::default();
    let mut file = fs::File::create_new(&p).unwrap();
    write!(file, "{}", stream().trim_end()).unwrap();
    tail.poll(&p, &cat).unwrap();
    assert_eq!(tail.parser.snapshot(&cat).unwrap().phase, "unknown");
    writeln!(file).unwrap();
    drop(file);
    tail.poll(&p, &cat).unwrap();
    assert_eq!(tail.parser.snapshot(&cat).unwrap().phase, "recruit");
    fs::write(&p, "GameState.DebugPrintPower() - CREATE_GAME\n").unwrap();
    tail.poll(&p, &cat).unwrap();
    assert!(tail.parser.snapshot(&cat).is_none());
    fs::remove_file(p).unwrap();
}
#[test]
fn protocol() {
    let mut v: Value = serde_json::from_str(include_str!("recruit-state.json")).unwrap();
    let cat = Catalog::default();
    assert!(compat::recommend(&json!({}), &cat).is_err());
    let result = compat::recommend(&v, &cat).unwrap();
    assert_eq!(result["schemaVersion"], 1);
    v["mode"] = json!("duos");
    assert_eq!(
        compat::recommend(&v, &cat).unwrap()["action"]["type"],
        "WAIT"
    );
    v["turn"] = json!(-1);
    assert!(compat::recommend(&v, &cat).is_err())
}
#[test]
fn heroes_keep_locked_slots() {
    let mut p = Parser::default();
    let cat = Catalog::default();
    for l in stream().lines() {
        p.feed(l, &cat)
    }
    for id in 71..=74 {
        for msg in [
            format!("FULL_ENTITY - Creating ID={id} CardID=H{id}"),
            "tag=CARDTYPE value=HERO".into(),
            format!("tag=ZONE_POSITION value={}", id - 70),
            format!(
                "tag=BACON_LOCKED_MULLIGAN_HERO value={}",
                i32::from(id == 71 || id == 74)
            ),
        ] {
            p.feed(&format!("GameState.DebugPrintPower() - {msg}"), &cat)
        }
    }
    p.feed(
        "GameState.DebugPrintEntityChoices() - id=5 Player=User TaskList=5 ChoiceType=MULLIGAN",
        &cat,
    );
    for i in 0..4 {
        p.feed(
            &format!(
                "GameState.DebugPrintEntityChoices() - Entities[{i}]={}",
                71 + i
            ),
            &cat,
        )
    }
    let v = view::view(&p, &cat, false, None);
    assert_eq!(v.badges.len(), 2);
    assert_eq!((v.badges[0].count, v.badges[0].slot), (4, 2))
}

fn team_board(c: Card) -> Seen {
    Seen {
        board: vec![c],
        turn: 5,
        gems: (1, 1),
        ..Default::default()
    }
}
#[test]
fn consecutive_boards_keep_damage_and_spent_shields() {
    let cat = Catalog::default();
    let wall = team_board(card("wall", 5, 5));
    let weak = team_board(card("weak", 1, 1));
    let first = team_board(card("first", 3, 2));
    let last = team_board(card("last", 2, 5));
    // The wall takes three, then dies trading with the second opponent.
    assert_eq!(
        combat::duos([&wall, &weak, &first, &last], &cat, true),
        Some([100, 0, 0])
    );
    let last = team_board(card("last", 2, 7));
    assert_eq!(
        combat::duos([&wall, &weak, &first, &last], &cat, true),
        Some([0, 0, 100])
    );
    let shield = team_board(Card {
        divine_shield: true,
        ..card("shield", 5, 2)
    });
    assert_eq!(
        combat::duos([&shield, &weak, &first, &last], &cat, true),
        Some([0, 0, 100])
    );
    assert_eq!(
        combat::duos([&weak, &wall, &weak, &wall], &cat, true),
        Some([0, 100, 0])
    );
    assert_eq!(
        combat::duos([&weak, &wall, &weak, &Seen::default()], &cat, false),
        None
    );
    let unknown = team_board(card("U'cha the Mighty", 1, 1));
    assert_eq!(
        combat::duos([&weak, &wall, &weak, &unknown], &cat, false),
        None
    );
}
#[test]
fn pass_competes_with_play_and_buy() {
    let cat = Catalog::default();
    let mut c = card("pair", 1, 1);
    c.passable = true;
    c.cost = 3;
    let mut ally = team_board(c.clone());
    ally.board.push(c.clone());
    let mut s = State {
        mode: "duos".into(),
        phase: "recruit".into(),
        turn: 6,
        tavern_tier: 3,
        health: 30,
        gold: 1,
        hand: vec![c.clone()],
        ..Default::default()
    };
    let decide = |s: &State| {
        let p = planner::Partner::new(s, &cat, Some(&ally), None);
        planner::advise(s, &cat, None, &p, &mut vec![])
            .into_iter()
            .map(|a| a.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(decide(&s), ["PASS"]);
    s.hand[0].passable = false;
    assert!(!decide(&s).contains(&"PASS"));
    s.hand.clear();
    s.shop.push(c);
    s.gold = 4;
    assert_eq!(decide(&s), ["BUY", "PASS"]);
    s.gold = 3;
    assert!(!decide(&s).contains(&"PASS"));
    s.gold = 4;
    s.turn = 8;
    assert!(!decide(&s).contains(&"PASS"));
    s.turn = 6;
    s.mode = "solo".into();
    assert!(!decide(&s).contains(&"PASS"));
    s.mode = "duos".into();
    s.shop[0].attack = 50;
    s.shop[0].health = 50;
    assert_eq!(decide(&s), ["BUY", "PLAY"]);
}

#[test]
fn lens_tracks_local_tavern_spells_only_and_resets() {
    let mut p = Parser::default();
    let mut cat = Catalog::default();
    cat.cards.insert(
        "OIL".into(),
        Def {
            name: "Strike Oil".into(),
            is_pool_spell: true,
            ..Default::default()
        },
    );
    cat.cards.insert(
        "OTHER".into(),
        Def {
            name: "Other".into(),
            is_pool_spell: true,
            ..Default::default()
        },
    );
    for l in stream().lines() {
        p.feed(l, &cat);
    }
    for (id, owner) in [("OIL", 4), ("OTHER", 12), ("GEM", 4)] {
        p.feed(&format!("GameState.DebugPrintPower() - BLOCK_START BlockType=PLAY Entity=[entityName=Spell id=20 zone=HAND zonePos=1 cardId={id} player={owner}]"),&cat);
    }
    assert_eq!(
        p.snapshot(&cat).unwrap().last_tavern_spell.as_deref(),
        Some("Strike Oil")
    );
    for l in stream().lines() {
        p.feed(l, &cat);
    }
    assert!(p.snapshot(&cat).unwrap().last_tavern_spell.is_none());
}

#[test]
fn spell_income_expires_on_the_correct_turn() {
    let mut p = Parser::default();
    let mut cat = Catalog::default();
    for l in stream().lines() {
        p.feed(l, &cat);
    }
    for key in ["BG28_800", "BG28_805", "BG28_800"] {
        cat.cards.insert(
            key.into(),
            Def {
                name: key.into(),
                is_pool_spell: true,
                ..Default::default()
            },
        );
        p.feed(&format!("GameState.DebugPrintPower() - BLOCK_START BlockType=PLAY Entity=[entityName=Spell id=20 zone=HAND zonePos=1 cardId={key} player=4]"),&cat);
    }
    let s = p.snapshot(&cat).unwrap();
    assert_eq!(s.income_bonus, [5, 1]);
    assert_eq!(s.gold, 5);
    p.feed(
        "GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=TURN value=7",
        &cat,
    );
    p.feed("GameState.DebugPrintOptions() - id=2", &cat);
    assert_eq!(p.snapshot(&cat).unwrap().income_bonus, [1, 1]);
}

#[test]
fn playback_suppresses_next_shop_without_delaying_the_recorder() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    for l in stream().lines() {
        p.feed_live(l, &cat);
    }
    for msg in [
        "GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
        "PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
        "GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
        "GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=TURN value=7",
        "GameState.DebugPrintOptions() - id=2",
    ] {
        p.feed_live(msg, &cat);
    }
    assert_eq!(p.snapshot(&cat).unwrap().turn, 4);
    assert_eq!(p.displayed_state(&cat).unwrap().turn, 3);
    let v = view::view(&p, &cat, false, None);
    assert_eq!(v.advice.name, "Combat");
    assert!(v.plan.is_empty());
    assert!(p.displayed_state(&cat).unwrap().shop.is_empty());
    let n = p.changes;
    p.feed_live("PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0 ",&cat);
    assert!(p.changes > n);
    assert_eq!(p.displayed_state(&cat).unwrap().phase, "recruit");
}

#[test]
fn playback_stops_only_on_the_local_final_result() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    for l in stream().lines() {
        p.feed_live(l, &cat);
    }
    for source in ["GameState", "PowerTaskList"] {
        p.feed_live(&format!("{source}.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1"),&cat);
    }
    p.feed_live(
        "GameState.DebugPrintPower() - TAG_CHANGE Entity=User tag=PLAYSTATE value=LOST",
        &cat,
    );
    p.feed_live(
        "PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=Opponent tag=PLAYSTATE value=LOST",
        &cat,
    );
    assert_eq!(p.displayed_state(&cat).unwrap().phase, "combat");
    p.feed_live(
        "PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=User tag=PLAYSTATE value=LOST",
        &cat,
    );
    assert!(p.displayed_state(&cat).is_none());
}
