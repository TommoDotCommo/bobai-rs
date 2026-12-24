use mechabob::{combat, compat, log::*, model::*, planner, view};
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
fn five_types_in_the_shop_settle_the_lobby() {
    let types = ["BEAST", "DEMON", "DRAGON", "MURLOC", "NAGA"];
    let mut cat = Catalog::default();
    for t in types {
        let d = mechabob::model::Def {
            card_id: t.into(),
            card_type: "MINION".into(),
            is_pool_minion: true,
            tribes: vec![t.into()],
            ..Default::default()
        };
        cat.cards.insert(t.into(), d);
    }
    let mut p = Parser::default();
    for l in stream().lines() {
        p.feed(l, &cat)
    }
    for (n, t) in types.iter().enumerate() {
        let s = p.snapshot(&cat).unwrap();
        assert_eq!(s.observed_tribes.len(), n);
        assert!(s.available_tribes.is_empty(), "{n} types say too little");
        let id = 60 + n;
        for m in [
            format!("FULL_ENTITY - Creating ID={id} CardID={t}"),
            "tag=CONTROLLER value=12".into(),
            "tag=ZONE value=PLAY".into(),
            "tag=CARDTYPE value=MINION".into(),
            format!("tag=ZONE_POSITION value={}", n + 2),
        ] {
            p.feed(&format!("D 12:00 GameState.DebugPrintPower() - {m}"), &cat)
        }
    }
    let s = p.snapshot(&cat).unwrap();
    assert_eq!(s.available_tribes, types);
    // The next game has its own five.
    for l in stream().lines() {
        p.feed(l, &cat)
    }
    assert!(p.snapshot(&cat).unwrap().available_tribes.is_empty());
}
#[test]
fn partial_stream_and_truncation() {
    let p = std::env::temp_dir().join(format!("mechabob-rust-test-{}.log", std::process::id()));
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

#[test]
fn duos_link_reaches_the_live_view_for_the_right_partner_only() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    for l in stream().lines() {
        p.feed_live(l, &cat);
    }
    for m in [
        "TAG_CHANGE Entity=User tag=BACON_DUO_TEAMMATE_PLAYER_ID value=5",
        "TAG_CHANGE Entity=40 tag=PLAYER_LEADERBOARD_PLACE value=1",
        "FULL_ENTITY - Creating ID=41 CardID=PartnerHero",
        "tag=PLAYER_ID value=5",
        "tag=CONTROLLER value=12",
        "tag=ZONE value=SETASIDE",
        "tag=CARDTYPE value=HERO",
        "tag=HEALTH value=30",
        "tag=PLAYER_LEADERBOARD_PLACE value=2",
    ] {
        p.feed_live(&format!("GameState.DebugPrintPower() - {m}"), &cat);
    }
    p.feed_live("GameState.DebugPrintOptions() - id=1", &cat);
    let turn = p.displayed_state(&cat).unwrap().turn;
    let twin = card("Twin", 2, 2);
    let mut live = mechabob::link::Live {
        turn,
        hero: "PartnerHero".into(),
        gold: 6,
        tier: 3,
        plan: "Buy Twin".into(),
        hand: vec![twin.clone(), twin],
        ..Default::default()
    };
    let mut note = |live: &mechabob::link::Live| {
        p.linked = Some(live.clone());
        let v = mechabob::view::live_view(&p, &cat, false, None, None);
        let page = v.tabs[1].iter().any(|x| x.title == "Partner live");
        let text = v
            .notes
            .into_iter()
            .find(|(k, t)| k == "ALLY" && t.starts_with("Live"));
        assert_eq!(page, text.is_some());
        text.map(|x| x.1)
    };
    let text = note(&live).unwrap();
    assert!(
        text.contains("6g · hand 2/10 · needs Twin · next: Buy Twin"),
        "{text}"
    );
    live.hero = "Stranger".into();
    assert_eq!(note(&live), None);
    live.hero = "PartnerHero".into();
    live.turn += 1;
    assert_eq!(note(&live), None);
}
#[test]
fn losing_the_final_uses_the_later_leaderboard_place() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    for l in stream().lines() {
        p.feed_live(l, &cat);
    }
    let mut feed = |entity: &str, tag: &str, value: &str| {
        p.feed_live(
            &format!(
                "GameState.DebugPrintPower() - TAG_CHANGE Entity={entity} tag={tag} value={value}"
            ),
            &cat,
        );
        p.completed.last().map(|g| g.place)
    };
    let hero = "40";
    let place = "PLAYER_LEADERBOARD_PLACE";
    feed(hero, place, "1");
    assert_eq!(feed("User", "PLAYSTATE", "LOST"), Some(1));
    assert_eq!(feed("9999", place, "4"), Some(1));
    assert_eq!(feed(hero, place, "2"), Some(2));
    assert_eq!(feed(hero, place, "1"), Some(2));
    assert_eq!(p.results.last().unwrap().1, 2);
}
#[test]
fn hand_restrictions_follow_entities_and_expire() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    for l in stream().lines() {
        p.feed(l, &cat);
    }
    let power =
        |p: &mut Parser, msg: &str| p.feed(&format!("GameState.DebugPrintPower() - {msg}"), &cat);
    for msg in [
        "FULL_ENTITY - Creating ID=61 CardID=Test",
        "tag=CONTROLLER value=4",
        "tag=ZONE value=HAND",
        "tag=CARDTYPE value=MINION",
        "tag=ZONE_POSITION value=1",
        "tag=ATK value=20",
        "tag=HEALTH value=20",
        "tag=BACON_DUO_PASSABLE value=1",
        "tag=BACON_DUO_NOTPASSABLE value=1",
        "tag=LITERALLY_UNPLAYABLE value=1",
        "tag=UNPLAYABLE_VISUALS value=1",
    ] {
        power(&mut p, msg);
    }
    let hand = |p: &Parser| p.snapshot(&cat).unwrap().hand.remove(0);
    assert!(hand(&p).minion() && !hand(&p).passable);
    assert_eq!(hand(&p).restriction(), Some(HandRestriction::Locked));
    for msg in [
        "TAG_CHANGE Entity=61 tag=LITERALLY_UNPLAYABLE value=0",
        "TAG_CHANGE Entity=61 tag=UNPLAYABLE_VISUALS value=0",
        "TAG_CHANGE Entity=61 tag=BACON_DUO_NOTPASSABLE value=0",
        "FULL_ENTITY - Creating ID=62 CardID=BG34_888e",
        "tag=CARDTYPE value=ENCHANTMENT",
        "tag=ATTACHED value=61",
        "tag=ZONE value=SETASIDE",
    ] {
        power(&mut p, msg);
    }
    assert!(hand(&p).safe_to_play() && hand(&p).passable);
    power(&mut p, "TAG_CHANGE Entity=62 tag=ZONE value=PLAY");
    assert_eq!(hand(&p).restriction(), Some(HandRestriction::DiesOnPlay));
    let v = view::view(&p, &cat, false, None);
    assert!(
        v.notes
            .iter()
            .any(|(k, m)| k == "Hold" && m.contains("Dies if played"))
    );
    power(&mut p, "TAG_CHANGE Entity=61 tag=IMMOLATING value=1");
    power(&mut p, "TAG_CHANGE Entity=62 tag=ZONE value=GRAVEYARD");
    assert_eq!(hand(&p).restriction(), Some(HandRestriction::DiesOnPlay));
    power(&mut p, "TAG_CHANGE Entity=61 tag=IMMOLATING value=0");
    assert!(hand(&p).safe_to_play());
    for (err, reason) in [
        ("REQ_LITERALLY_UNPLAYABLE", HandRestriction::Locked),
        ("REQ_TARGET_TO_PLAY", HandRestriction::NoTarget),
    ] {
        p.feed(&format!("GameState.DebugPrintOptions() - option 1 type=POWER mainEntity=[name=Test id=61 zone=HAND] error={err}"),&cat);
        assert_eq!(hand(&p).restriction(), Some(reason));
        p.feed("GameState.DebugPrintOptions() - id=2", &cat);
        assert!(hand(&p).safe_to_play());
    }
}

#[test]
fn unsafe_hand_cards_never_enable_plays_passes_or_sales() {
    let cat = Catalog::default();
    let mut c = card("Pair", 100, 100);
    c.passable = true;
    let mut ally = team_board(c.clone());
    ally.board.push(c.clone());
    let mut s = State {
        mode: "duos".into(),
        phase: "recruit".into(),
        turn: 6,
        tavern_tier: 3,
        health: 30,
        gold: 1,
        hand: vec![c],
        ..Default::default()
    };
    for restriction in [
        HandRestriction::Locked,
        HandRestriction::DiesOnPlay,
        HandRestriction::NoTarget,
    ] {
        s.hand[0].hand_restriction = Some(restriction);
        for full in [false, true] {
            s.board.clear();
            if full {
                for i in 1..=7 {
                    let mut b = card("Weak", 1, 1);
                    b.zone_position = i;
                    b.entity_id = i + 10;
                    s.board.push(b);
                }
            }
            let partner = planner::Partner::new(&s, &cat, Some(&ally), None);
            let result = planner::advise(&s, &cat, None, &partner, &mut vec![]);
            assert!(
                result
                    .iter()
                    .all(|a| !matches!(a.kind, "PLAY" | "PASS" | "SELL"))
            );
            let bad = planner::Action {
                kind: "PLAY",
                target_entity_id: 1,
                ..Default::default()
            };
            assert!(mechabob::validation::check_plan(&s, &cat, &[bad]).is_err());
        }
    }
    s.board.clear();
    s.hand[0].hand_restriction = None;
    assert!(
        planner::plan(&s, &cat, None)
            .iter()
            .any(|a| a.kind == "PLAY")
    );
}

#[test]
fn locked_spells_and_legacy_cards_remain_unavailable() {
    let mut cat = Catalog::default();
    cat.effects.insert(
        "Coin".into(),
        vec![Effect {
            kind: "GAIN_GOLD".into(),
            amount: 1,
            ..Default::default()
        }],
    );
    for mut c in [
        Card {
            card_id: "Coin".into(),
            card_type: "SPELL".into(),
            hand_restriction: Some(HandRestriction::Locked),
            ..Default::default()
        },
        serde_json::from_value(json!({"cardId":"Coin","cardType":"LOCKED"})).unwrap(),
    ] {
        assert!(planner::effects(&c, &cat).is_empty());
        c.hand_restriction = None;
        c.card_type = "SPELL".into();
        assert_eq!(planner::effects(&c, &cat).len(), 1);
    }
}

#[test]
fn active_battlecruiser_upgrades_use_attached_values() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    for line in stream().lines() {
        p.feed(line, &cat);
    }
    let power =
        |p: &mut Parser, msg: &str| p.feed(&format!("GameState.DebugPrintPower() - {msg}"), &cat);
    for m in [
        "FULL_ENTITY - Creating ID=61 CardID=BG31_HERO_801pt",
        "tag=CONTROLLER value=4",
        "tag=ZONE value=PLAY",
        "tag=CARDTYPE value=MINION",
        "tag=ZONE_POSITION value=1",
        "tag=ATK value=26",
        "tag=HEALTH value=15",
        "tag=DEATHRATTLE value=1",
    ] {
        power(&mut p, m);
    }
    for (id, key, n) in [(62, "ce", 9), (63, "de", 16), (64, "ee", 15)] {
        power(
            &mut p,
            &format!("FULL_ENTITY - Creating ID={id} CardID=BG31_HERO_801pt{key}"),
        );
        for m in [
            "tag=CARDTYPE value=ENCHANTMENT",
            "tag=ATTACHED value=61",
            "tag=ZONE value=PLAY",
        ] {
            power(&mut p, m);
        }
        assert!(
            combat::unsupported(&p.snapshot(&cat).unwrap().board)
                .next()
                .is_some()
        );
        power(
            &mut p,
            &format!("TAG_CHANGE Entity={id} tag=TAG_SCRIPT_DATA_NUM_1 value={n}"),
        );
    }
    let s = p.snapshot(&cat).unwrap();
    assert_eq!(
        s.board[0].combat.cruiser,
        Some(Cruiser {
            twice: false,
            shot: 9,
            rally: 16,
            death: 15
        })
    );
    assert!(combat::unsupported(&s.board).next().is_none());
    power(&mut p, "TAG_CHANGE Entity=63 tag=ZONE value=GRAVEYARD");
    assert_eq!(
        p.snapshot(&cat).unwrap().board[0]
            .combat
            .cruiser
            .unwrap()
            .rally,
        0
    );
    for (id, card) in [
        (65, "BG31_HERO_801ptie"),
        (66, "BG31_HERO_801ptje"),
        (67, "BG22_HERO_001p_t1e"),
        (68, "BG22_HERO_001p_t1e"),
    ] {
        power(
            &mut p,
            &format!("FULL_ENTITY - Creating ID={id} CardID={card}"),
        );
        for m in [
            "tag=CARDTYPE value=ENCHANTMENT",
            "tag=ATTACHED value=61",
            "tag=ZONE value=PLAY",
        ] {
            power(&mut p, m);
        }
    }
    let tags = p.snapshot(&cat).unwrap().board[0].combat;
    let ship = tags.cruiser.unwrap();
    assert_eq!((ship.twice, ship.shot), (true, 9));
    assert_eq!((tags.rebuilt, tags.earth), (true, 2));
}

#[test]
fn moving_a_shop_card_is_not_a_purchase() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    p.recording = true;
    for l in stream().lines() {
        p.feed(l, &cat);
    }
    let options = [
        "DebugPrintOptions() - id=2",
        "DebugPrintOptions() -   option 1 type=POWER mainEntity=[entityName=Recruit id=50 zone=PLAY zonePos=1 cardId=Recruit player=12] error=NONE errorParam=",
        "DebugPrintOptions() -   option 2 type=POWER mainEntity=[entityName=Drag To Buy id=90 zone=PLAY zonePos=0 cardId=TB_BaconShop_DragBuy player=4] error=NONE errorParam=",
    ];
    // The game sends the options again after every click.
    for click in [
        "SendOption() - selectedOption=1 selectedSubOption=-1 selectedTarget=0 selectedPosition=1",
        "SendOption() - selectedOption=2 selectedSubOption=-1 selectedTarget=50 selectedPosition=0",
    ] {
        for m in options.into_iter().chain([click]) {
            p.feed(&format!("GameState.{m}"), &cat);
        }
    }
    for m in [
        "TAG_CHANGE Entity=40 tag=PLAYER_LEADERBOARD_PLACE value=3",
        "TAG_CHANGE Entity=11 tag=PLAYSTATE value=LOST",
    ] {
        p.feed(&format!("GameState.DebugPrintPower() - {m}"), &cat);
    }
    let steps = &p.completed[0].tape.steps;
    let got: Vec<_> = steps.iter().map(|s| (&*s.action, s.played)).collect();
    assert_eq!(got, [("BUY", 50)]);
}

#[test]
fn recorded_stages_follow_game_state_not_playback() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    p.recording = true;
    for l in stream().lines() {
        p.feed_live(l, &cat);
    }
    for m in [
        "FULL_ENTITY - Creating ID=61 CardID=Body",
        "tag=ZONE value=PLAY",
        "tag=CONTROLLER value=4",
        "tag=CARDTYPE value=MINION",
        "tag=ZONE_POSITION value=1",
        "tag=ATK value=2",
        "tag=HEALTH value=4",
        "FULL_ENTITY - Creating ID=62 CardID=Buff",
        "tag=ZONE value=PLAY",
        "tag=CARDTYPE value=ENCHANTMENT",
        "tag=ATTACHED value=61",
        "tag=TAG_SCRIPT_DATA_NUM_1 value=5",
        "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_END",
        "TAG_CHANGE Entity=GameEntity tag=TURN value=6",
        "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1",
        "FULL_ENTITY - Creating ID=70 CardID=Rival",
        "tag=CARDTYPE value=HERO",
        "tag=PLAYER_ID value=6",
        "tag=CONTROLLER value=12",
        "tag=ZONE value=PLAY",
        "TAG_CHANGE Entity=GameEntity tag=2022 value=1",
        "TAG_CHANGE Entity=61 tag=ATK value=3",
        "TAG_CHANGE Entity=GameEntity tag=2022 value=0",
        "TAG_CHANGE Entity=61 tag=ATK value=8",
        "TAG_CHANGE Entity=62 tag=ZONE value=GRAVEYARD",
        "BLOCK_START BlockType=ATTACK Entity=61 EffectCardId=0",
        "TAG_CHANGE Entity=61 tag=ZONE value=GRAVEYARD",
        "BLOCK_START BlockType=ATTACK Entity=70 EffectCardId=0",
        "TAG_CHANGE Entity=40 tag=DAMAGE value=5",
        "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",
        "TAG_CHANGE Entity=40 tag=PLAYER_LEADERBOARD_PLACE value=3",
        "TAG_CHANGE Entity=11 tag=PLAYSTATE value=LOST",
    ] {
        p.feed_live(&format!("GameState.DebugPrintPower() - {m}"), &cat);
        p.feed_live(&format!("PowerTaskList.DebugPrintPower() - {m}"), &cat);
    }
    let t = &p.completed[0].tape;
    let r = &t.stages[&3];
    assert_eq!(r.recruit.as_ref().unwrap().board[0].attack, 2);
    assert_eq!(r.opening.as_ref().unwrap().left.board[0].attack, 3);
    assert_eq!(t.waves.len(), 1);
    assert_eq!(t.waves[0].left.board[0].attack, 8);
    let changes = r.opening_changes(&t.waves[0]);
    assert_eq!(changes.len(), 1);
    assert!(changes[0].contains("3/4 → 8/4"));
    assert!(r.finish.as_ref().unwrap().left.board.is_empty());
    assert_eq!(r.damage_taken, Some(5));
    assert_eq!(r.effects["opening"][0].values, [Some(5), None]);
    assert!(r.effects["wave1"].is_empty());
    assert_eq!(t.fights[&3], "Loss");
}

#[test]
fn active_dark_gifts_and_magnetic_effects_follow_the_host() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    for line in stream().lines() {
        p.feed(line, &cat);
    }
    let power =
        |p: &mut Parser, msg: &str| p.feed(&format!("GameState.DebugPrintPower() - {msg}"), &cat);
    for line in [
        "FULL_ENTITY - Creating ID=61 CardID=Host",
        "tag=CONTROLLER value=4",
        "tag=ZONE value=PLAY",
        "tag=CARDTYPE value=MINION",
        "tag=ZONE_POSITION value=1",
        "tag=ATK value=5",
        "tag=HEALTH value=4",
    ] {
        power(&mut p, line);
    }
    for (id, key) in [
        (62, "BG36_MidGameEffect_000t16e"),
        (63, "BG36_MidGameEffect_000t60e"),
        (64, "BG_BOT_312e"),
        (65, "TB_BaconUps_032e"),
    ] {
        power(
            &mut p,
            &format!("FULL_ENTITY - Creating ID={id} CardID={key}"),
        );
        for line in [
            "tag=CARDTYPE value=ENCHANTMENT",
            "tag=ATTACHED value=61",
            "tag=ZONE value=PLAY",
        ] {
            power(&mut p, line);
        }
    }
    let board = |p: &Parser| p.snapshot(&cat).unwrap().board.remove(0);
    let c = board(&p);
    assert!(c.combat.jaws_of_death);
    assert_eq!(c.immune_while_attacking, Some(true));
    assert_eq!(c.combat.menace, [1, 1]);
    power(
        &mut p,
        "TAG_CHANGE Entity=61 tag=IMMUNE_WHILE_ATTACKING value=0",
    );
    assert_eq!(board(&p).immune_while_attacking, Some(false));
    for id in 62..=65 {
        power(
            &mut p,
            &format!("TAG_CHANGE Entity={id} tag=ZONE value=GRAVEYARD"),
        );
    }
    assert!(!board(&p).combat.jaws_of_death);
    assert_eq!(board(&p).combat.menace, [0, 0]);
}
