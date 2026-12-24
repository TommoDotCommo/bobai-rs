//! A recorded game played again, on a small made-up log.
use mechabob::{
    log::{Parser, Tail},
    model::Catalog,
    rehearsal::{Player, Screen, check, find, games, kept},
    view::{Follow, Hold, Row, TrackerRow, live_view, threats},
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

/// Who writes a line: the server, the game acting it out, or both at once.
#[derive(Clone, Copy, PartialEq)]
enum By {
    Server,
    Game,
    Both,
}
use By::*;
/// One line of a log, so many seconds after eight o'clock in the evening.
fn line(at: f64, what: &str) -> String {
    let (m, s) = ((at / 60.) as u32, at % 60.);
    format!("D 20:{m:02}:{s:010.7} {what}\n")
}
fn power(at: f64, by: By, what: &str) -> String {
    let mut out = String::new();
    if by != Game {
        out += &line(at, &format!("GameState.DebugPrintPower() - {what}"));
    }
    if by != Server {
        let what = format!("PowerTaskList.DebugPrintPower() -     {what}");
        out += &line(at, &what);
    }
    out
}
fn minion(at: f64, by: By, id: i32, owner: i32, place: i32, attack: i32) -> String {
    [
        format!("FULL_ENTITY - Creating ID={id} CardID=Minion{id}"),
        format!("tag=CONTROLLER value={owner}"),
        "tag=ZONE value=PLAY".into(),
        "tag=CARDTYPE value=MINION".into(),
        format!("tag=ZONE_POSITION value={place}"),
        format!("tag=ATK value={attack}"),
        "tag=HEALTH value=4".into(),
    ]
    .iter()
    .map(|m| power(at, by, m))
    .collect()
}
const FIGHT: &str = "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=1";
const REST: &str = "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0";
const OPEN: &str = "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_ACTION";
const HIT: &str = "TAG_CHANGE Entity=40 tag=DAMAGE value=7";

fn beginning() -> String {
    let mut s = String::new();
    for m in [
        "CREATE_GAME",
        "GameEntity EntityID=10",
        "tag=STATE value=RUNNING",
        "Player EntityID=11 PlayerID=4",
        "tag=CONTROLLER value=4",
        "tag=HERO_ENTITY value=40",
        "tag=PLAYER_TECH_LEVEL value=1",
        "tag=CURRENT_PLAYER value=1",
        "tag=RESOURCES value=3",
        "Player EntityID=12 PlayerID=12",
        "tag=BACON_DUMMY_PLAYER value=1",
    ] {
        s += &power(0., Server, m);
    }
    s += &line(0., "GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS");
    s += &line(
        0.,
        "GameState.DebugPrintGame() - PlayerID=4, PlayerName=User",
    );
    for m in [
        "CREATE_GAME",
        "GameEntity EntityID=10",
        "tag=STATE value=RUNNING",
        "Player EntityID=11 PlayerID=4",
        "tag=CONTROLLER value=4",
        "tag=HERO_ENTITY value=40",
        "tag=PLAYER_TECH_LEVEL value=1",
        "tag=CURRENT_PLAYER value=1",
        "tag=RESOURCES value=3",
        "Player EntityID=12 PlayerID=12",
        "tag=BACON_DUMMY_PLAYER value=1",
    ] {
        s += &power(0.5, Game, m);
    }
    for m in [
        "FULL_ENTITY - Creating ID=40 CardID=Hero",
        "tag=PLAYER_ID value=4",
        "tag=CONTROLLER value=4",
        "tag=ZONE value=PLAY",
        "tag=CARDTYPE value=HERO",
        "tag=HEALTH value=30",
        "tag=PLAYER_LEADERBOARD_PLACE value=1",
    ] {
        s += &power(1., Both, m);
    }
    s
}
/// The heroes are still arriving when the server has opened the first shop.
fn first_shop() -> String {
    let turn = "TAG_CHANGE Entity=GameEntity tag=TURN value=1";
    let mut s = minion(4., Server, 50, 12, 1, 3) + &minion(4., Server, 51, 12, 2, 2);
    s += &power(5., Server, turn);
    s += &power(5., Server, OPEN);
    s += &line(5., "GameState.DebugPrintOptions() - id=1");
    s + &table()
}
fn table() -> String {
    let turn = "TAG_CHANGE Entity=GameEntity tag=TURN value=1";
    minion(14., Game, 50, 12, 1, 3)
        + &minion(14., Game, 51, 12, 2, 2)
        + &power(15., Game, turn)
        + &power(15., Game, OPEN)
}
/// The server knows the end of the fight a second after its start.
fn fight() -> String {
    let mut s = String::new();
    for id in [50, 51] {
        let gone = format!("TAG_CHANGE Entity={id} tag=ZONE value=REMOVEDFROMGAME");
        s += &power(39., Both, &gone);
    }
    s += &minion(39., Both, 60, 4, 1, 3);
    s += &power(40., Server, "TAG_CHANGE Entity=GameEntity tag=TURN value=2");
    s += &power(40., Server, FIGHT);
    let rival = [
        "FULL_ENTITY - Creating ID=70 CardID=Rival",
        "tag=CARDTYPE value=HERO",
        "tag=PLAYER_ID value=6",
        "tag=CONTROLLER value=12",
        "tag=ZONE value=PLAY",
        "tag=HEALTH value=30",
    ];
    let start = |at, by| {
        let hero: String = rival.iter().map(|m| power(at, by, m)).collect();
        hero + &minion(at, by, 71, 12, 1, 2)
            + &minion(at, by, 72, 12, 2, 15)
            + &power(at, by, "TAG_CHANGE Entity=GameEntity tag=2022 value=1")
            + &power(at, by, "TAG_CHANGE Entity=GameEntity tag=2022 value=0")
    };
    let falls = [
        "TAG_CHANGE Entity=71 tag=ZONE value=GRAVEYARD",
        "TAG_CHANGE Entity=72 tag=ZONE_POSITION value=1",
    ];
    s += &start(40., Server);
    s += &power(41., Game, FIGHT);
    for m in falls.into_iter().chain([HIT, REST]) {
        s += &power(41., Server, m);
    }
    s += &start(41., Game);
    for m in falls {
        s += &power(50., Game, m);
    }
    s
}
fn second_shop() -> String {
    let turn = "TAG_CHANGE Entity=GameEntity tag=TURN value=3";
    let mut s = power(60., Game, HIT);
    for id in [70, 72] {
        let gone = format!("TAG_CHANGE Entity={id} tag=ZONE value=REMOVEDFROMGAME");
        s += &power(60., Both, &gone);
    }
    s += &minion(60., Server, 80, 12, 1, 4);
    s += &power(60., Server, turn);
    s += &power(60., Server, OPEN);
    s += &line(60., "GameState.DebugPrintOptions() - id=2");
    s += &minion(70., Game, 80, 12, 1, 4);
    s + &power(70., Game, REST) + &power(70., Game, turn) + &power(71., Game, OPEN)
}
fn game() -> String {
    beginning() + &first_shop() + &fight() + &second_shop()
}
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mechabob-again-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}
fn read(p: &mut Parser, text: &str) {
    let cat = Catalog::default();
    text.lines().for_each(|l| p.feed_live(l, &cat));
}

#[test]
fn finds_the_shops_and_fights_of_every_battlegrounds_game() {
    let dir = folder("games");
    let log = dir.join("Power.log");
    let other = game().replace("GT_BATTLEGROUNDS", "GT_RANKED");
    // The last line is cut off, as when the game crashes.
    fs::write(&log, other + &game() + "D 20:59").unwrap();
    let found = games(&log).unwrap();
    assert_eq!(found.len(), 1);
    let g = &found[0];
    assert_eq!(g.started, "20:00:00.0000000");
    let marks: Vec<_> = g.marks.iter().map(|m| (m.turn, m.fight, m.at)).collect();
    // A fight begins and ends when the player sees it.
    assert_eq!(
        marks,
        [
            (0, false, 0.),
            (1, false, 5.),
            (1, true, 41.),
            (2, false, 70.)
        ]
    );
    assert_eq!((g.length, g.turns(), g.turn(2)), (71., 2, Some(70.)));
    assert!(g.mark(45.).fight && !g.mark(20.).fight);
    // Forward to the next shop. Back to the start of this one, then further.
    assert_eq!(g.shop(20., true), 70.);
    assert_eq!(g.shop(20., false), 5.);
    assert_eq!(g.shop(6., false), 0.);
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn finds_a_saved_match_while_hearthstone_keeps_its_log() {
    let logs = folder("find");
    let (old, new) = (
        "Hearthstone_2026_01_01_20_00_00",
        "Hearthstone_2026_01_02_20_00_00",
    );
    for s in [old, new, "Hearthstone_2026_01_03_20_00_00"] {
        fs::create_dir(logs.join(s)).unwrap();
    }
    let later = game().replace("D 20:", "D 21:");
    fs::write(logs.join(old).join("Power_old.log"), game()).unwrap();
    fs::write(logs.join(old).join("Power.log"), &later).unwrap();
    fs::write(logs.join(new).join("Power.log"), &later).unwrap();
    let folder = kept(&logs, old).unwrap();
    let g = find(&folder, Some("20:00:00.0000000")).unwrap();
    assert!(g.path.ends_with("Power_old.log"));
    assert_eq!(g.session(), old);
    // Without a time it is the last game, of a session or of all.
    assert_eq!(find(&folder, None).unwrap().started, "21:00:00.0000000");
    assert_eq!(find(&logs, None).unwrap().session(), new);
    assert!(find(&folder, Some("22:00:00.0000000")).is_err());
    // The session without a log, and names that lead elsewhere.
    for gone in ["Hearthstone_2026_01_03_20_00_00", "", "..", "local", "a/b"] {
        assert!(kept(&logs, gone).is_none(), "{gone}");
    }
    fs::remove_dir_all(logs).unwrap();
}
#[test]
fn the_overlay_reads_a_rehearsal_like_a_game() {
    let dir = folder("player");
    fs::write(dir.join("Power.log"), game()).unwrap();
    let g = find(&dir, None).unwrap();
    let stage = dir.join("stage");
    let mut p = Player::new(g, &stage).unwrap();
    let cat = Catalog::default();
    let mut tail = Tail::default();
    let mut lines = 0;
    let mut show = |p: &mut Player, to: f64| {
        let mut again = false;
        p.seek(to, || again = true, &mut |_| lines += 1).unwrap();
        tail.poll(p.log(), &cat).unwrap();
        let s = tail.parser.displayed_state(&cat).unwrap_or_default();
        (again, s.turn, s.phase)
    };
    assert_eq!(show(&mut p, 20.), (false, 1, "recruit".into()));
    assert_eq!(show(&mut p, 45.), (false, 1, "combat".into()));
    assert_eq!(show(&mut p, 71.), (false, 2, "recruit".into()));
    assert!(p.over());
    assert_eq!(fs::read_to_string(p.log()).unwrap(), game());
    // Going back starts the log again.
    assert_eq!(show(&mut p, 20.), (true, 1, "recruit".into()));
    assert!(!p.over());
    assert_eq!(p.clock(), 20. * 3600. + 20.);
    // Time passes at the chosen speed, and not at all in a pause.
    p.speed = 4.;
    p.tick(2., &mut |_| ()).unwrap();
    assert_eq!(p.at(), 28.);
    p.paused = true;
    p.tick(2., &mut |_| ()).unwrap();
    assert_eq!(p.at(), 28.);
    // The log holds names of other players. It goes with the rehearsal.
    drop(p);
    assert!(!stage.exists());
    assert!(dir.join("Power.log").exists());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn a_whole_game_runs_through_without_a_silent_turn() {
    let dir = folder("check");
    fs::write(dir.join("Power.log"), game()).unwrap();
    let seen = check(&find(&dir, None).unwrap(), &Catalog::default()).unwrap();
    assert!(seen.silent.is_empty(), "{:?}", seen.silent);
    assert_eq!(seen.openings.len(), 2);
    assert!(seen.restless.is_empty());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn the_screen_follows_what_the_game_acts_out() {
    let cat = Catalog::default();
    let mut screen = Screen::default();
    let mut read = |text: &str| {
        text.lines().for_each(|l| screen.feed(l, &cat));
        screen.state(&cat).unwrap_or_default()
    };
    // The server has opened the shop. The table is still empty.
    let (early, late) = (beginning() + &first_shop(), table());
    let s = read(early.strip_suffix(&late).unwrap());
    assert!(s.shop.is_empty());
    let s = read(&late);
    assert_eq!((s.turn, s.phase.as_str(), s.shop.len()), (1, "recruit", 2));
    let all = fight();
    let (start, blow) = all.split_at(all.find(&line(50., "")[..12]).unwrap());
    assert_eq!(read(start).opponent_board.len(), 2);
    assert_eq!(read(blow).opponent_board.len(), 1);
}

#[test]
fn first_marks_wait_for_the_table() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    let (early, late) = (beginning() + &first_shop(), table());
    read(&mut p, early.strip_suffix(&late).unwrap());
    // The advice is there, but its cards are not on the table yet.
    let v = live_view(&p, &cat, false, None, None);
    assert!(p.early() && !v.plan.is_empty() && v.cues.is_empty() && v.bare);
    read(&mut p, &late);
    let v = live_view(&p, &cat, false, None, None);
    assert!(!p.early() && !v.cues.is_empty() && !v.bare);
}
#[test]
fn marks_on_an_offer_wait_until_it_is_shown() {
    let mut p = Parser::default();
    read(&mut p, &(beginning() + &first_shop()));
    let say = |what| {
        line(
            20.,
            &format!("ChoiceCardMgr.WaitThenShowChoices() - id=3 {what}"),
        )
    };
    read(&mut p, &say("WAIT for taskList 9"));
    assert!(p.early());
    read(&mut p, &say("BEGIN"));
    assert!(!p.early());
    // Some offers are answered before anybody sees them.
    read(&mut p, &say("WAIT for taskList 10"));
    read(
        &mut p,
        &line(21., "GameState.SendChoices() - id=3 ChoiceType=GENERAL"),
    );
    assert!(!p.early());
}
#[test]
fn a_fight_does_not_give_away_its_end() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    let all = fight();
    let (start, blow) = all.split_at(all.find(&line(50., "")[..12]).unwrap());
    read(&mut p, &(beginning() + &first_shop() + start));
    let health = |p: &Parser| {
        let v = live_view(p, &cat, false, None, None);
        let you = |r: &Row| match &r.display {
            TrackerRow::Standing { role, hp, .. } if role == "You" => Some(*hp),
            _ => None,
        };
        v.tabs[0][0].rows.iter().find_map(you).unwrap()
    };
    // For the server the fight is over and seven health are gone.
    assert_eq!(p.snapshot(&cat).unwrap().health, 23);
    assert_eq!(health(&p), 30);
    // The strong minion stands second, and first once its neighbour has fallen.
    let v = live_view(&p, &cat, false, None, None);
    let at = |b: &[mechabob::view::Badge]| b.iter().map(|b| b.slot).collect::<Vec<_>>();
    assert_eq!(at(&v.badges), [2]);
    let mut follow = Follow::default();
    let now = Instant::now();
    follow.keep(p.games, &v);
    assert!(follow.moved(&p, &cat, now).is_none());
    read(&mut p, blow);
    assert_eq!(at(&threats(&p, &cat)), [1]);
    // Not more often than anyone could read.
    assert!(follow.moved(&p, &cat, now).is_none());
    let next = follow.moved(&p, &cat, now + Duration::from_millis(200));
    assert_eq!(at(&next.unwrap().badges), [1]);
    read(&mut p, &second_shop());
    assert_eq!(health(&p), 23);
}
#[test]
fn a_visit_ends_the_fight_on_screen() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    read(&mut p, &(beginning() + &first_shop() + &fight()));
    assert!(p.fighting());
    assert_eq!(p.displayed_state(&cat).unwrap().phase, "combat");
    let visit = "TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=1";
    read(&mut p, &power(55., Both, visit));
    assert!(!p.fighting());
    assert_ne!(p.displayed_state(&cat).unwrap_or_default().phase, "combat");
}
#[test]
fn advice_stays_while_the_game_works_on_a_move() {
    let cat = Catalog::default();
    let mut p = Parser::default();
    read(&mut p, &(beginning() + &first_shop()));
    let mut hold = Hold::default();
    let now = Instant::now();
    let after = |ms| now + Duration::from_millis(ms);
    let v = live_view(&p, &cat, false, None, None);
    assert!(hold.instead(p.games, &v, now).is_none());
    hold.keep(p.games, &v);
    read(
        &mut p,
        &line(20., "GameState.SendOption() - selectedOption=1"),
    );
    let next = live_view(&p, &cat, false, None, None);
    assert!(next.between && next.plan.is_empty());
    let held = hold.instead(p.games, &next, after(10)).unwrap();
    assert_eq!(held.plan[0].text, v.plan[0].text);
    // The cards are moving, so nothing points at them.
    assert!(held.cues.is_empty() && held.badges.is_empty());
    assert!(hold.waiting() && !hold.stale(after(1000)));
    // Another game never sees this advice, and nobody sees it for long.
    assert!(hold.instead(p.games + 1, &next, after(20)).is_none());
    assert!(hold.stale(after(1600)));
    assert!(hold.instead(p.games, &next, after(1600)).is_none());
}
