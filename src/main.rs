use anyhow::{Context, Result, ensure};
use mechabob::{data, log::*, model::*, view::*};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::Instant,
};
#[cfg(windows)]
mod windows;

fn replay(path: &Path, cat: &Catalog, verbose: bool) -> Result<Value> {
    let mut parser = Parser::default();
    let mut counts = std::collections::BTreeMap::new();
    let mut timings = vec![];
    let mut team_reviews = 0;
    let mut team_previews = 0;
    let mut pass_lines = 0;
    let mut reviewed = 0;
    let mut picks = 0;
    for line in BufReader::new(File::open(path)?).split(10) {
        let bytes = line?;
        let l = String::from_utf8_lossy(&bytes);
        if !l.contains("GameState.") {
            continue;
        }
        if l.contains("GameState.SendOption()") || l.contains("DebugPrintEntitiesChosen() - id=") {
            let start = Instant::now();
            let v = calibration_view(&parser, cat);
            if let Some(a) = v.plan.first() {
                if v.plan.iter().any(|a| a.kind == "PASS") {
                    pass_lines += 1
                }
                if v.team_odds {
                    team_previews += 1
                }
                *counts.entry(a.kind).or_insert(0) += 1;
                timings.push(start.elapsed().as_micros());
                if a.kind == "PICK" {
                    picks += 1
                }
                if verbose {
                    println!("{} · {} · {}", v.context, v.advice.name, v.advice.detail)
                }
                if let Some(s) = parser.snapshot(cat) {
                    if a.kind == "PASS" {
                        ensure!(
                            s.mode == "duos"
                                && s.hand
                                    .iter()
                                    .any(|c| c.entity_id == a.target_entity_id && c.passable),
                            "Unavailable pass"
                        );
                    }
                    ensure!(
                        a.target_entity_id == 0 || s.get(a.target_entity_id).is_some(),
                        "Unknown entity"
                    );
                    ensure!(
                        a.effect_target_entity_id == 0
                            || s.board
                                .iter()
                                .any(|c| c.entity_id == a.effect_target_entity_id),
                        "Unknown target"
                    );
                    ensure!(
                        a.cost <= s.gold || matches!(a.kind, "FREEZE" | "PICK"),
                        "Overspend"
                    );
                }
            }
        }
        let before = parser.history.len();
        let before_team = parser.teams.len();
        parser.feed(&l, cat);
        if parser.teams.len() > before_team
            && let Some((turn, boards)) = parser.teams.last_key_value()
            && let Some(o) = mechabob::combat::duos(boards.each_ref(), cat, true)
        {
            ensure!(o.iter().sum::<i32>() == 100, "Team odds");
            team_reviews += 1;
            if verbose {
                println!("T{turn} team estimate {o:?}")
            }
        }
        if parser.history.len() > before {
            let w = parser.history.last().unwrap();
            let Some(o) = mechabob::combat::captured_odds(w, cat, 200) else {
                continue;
            };
            ensure!(o.iter().sum::<i32>() == 100, "Odds");
            reviewed += 1;
            if verbose {
                println!(
                    "T{} vs {} · {:?} · {:?}",
                    w.left.turn,
                    w.right.hero,
                    o,
                    if w.left.secrets.is_empty() && w.right.secrets.is_empty() {
                        mechabob::combat::order(
                            &w.left.board,
                            &w.right.board,
                            cat,
                            (w.left.gems, w.right.gems),
                        )
                        .map(|x| x.2)
                    } else {
                        None
                    }
                )
            }
        }
    }
    timings.sort();
    let p95 = timings.get(timings.len() * 95 / 100).copied().unwrap_or(0);
    Ok(
        json!({"pass_lines":pass_lines,"team_reviews":team_reviews,"team_previews":team_previews,"games":parser.games,"decisions":timings.len(),"p95_us":p95,"actions":counts,"choices":picks,"fights":reviewed,"finishes":parser.results}),
    )
}
/// The command line, and the program that has to end first.
///
/// An update starts the new version while the old window still closes.
fn asked(mut args: Vec<String>) -> (Vec<String>, Option<u32>) {
    if args.len() < 2 || args[0] != "after" {
        return (args, None);
    }
    let old = args.drain(..2).nth(1).and_then(|id| id.parse().ok());
    (args, old)
}
fn run_app() -> Result<()> {
    #[cfg_attr(not(windows), allow(unused_variables))]
    let (args, old) = asked(env::args().skip(1).collect());
    #[cfg(windows)]
    if let Some(old) = old {
        windows::tray::ended(old, std::time::Duration::from_secs(15), || ());
    }
    let cmd = args.first().map_or(
        if cfg!(windows) { "centre" } else { "check" },
        String::as_str,
    );
    if matches!(cmd, "--help" | "help" | "-h") {
        println!(
            "mechabob version | check | combat-check | combat-auto | engine-check [--details] | engine-play [GAMES] | engine-games [GAMES [PLAYER PLAYER]] | engine-boards [GAMES [PLAYER]] | engine-growth [ROUNDS [GAMES]] | engine-learn | insights | flags | recheck | watch | overlay | centre | coach | replay LOG | rehearse [LOG [TIME [TURN]]] | rehearsal-check LOG | review [LOG_DIR] | validate [LOG_DIR] | baseline [LOG_DIR] | import [LOG_DIR] | history | recover | recommend STATE.json | refresh | refresh-turns | doctor | serve | audit FILE_OR_DIR | jsonl FILE"
        );
        return Ok(());
    }
    if cmd == "version" {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    #[cfg(windows)]
    if env::var_os("BOBAI_PREVIEW_DIR").is_none() && env::var_os("BOBAI_CENTRE_TEST").is_none() {
        if matches!(cmd, "overlay" | "wait-game" | "centre")
            && let Some(startup) = mechabob::setup::startup_folder()
            && let Some(local) = env::var_os("LOCALAPPDATA")
        {
            // Not worth stopping for: the old launcher then simply stays.
            let _ = mechabob::setup::renew_launcher(&startup, local.as_ref());
        }
        if matches!(cmd, "overlay" | "wait-game") {
            return windows::tray::run();
        }
        if cmd == "centre" {
            if !windows::tray::singleton("Local\\BobAI.Centre")? {
                windows::tray::focus_centre();
                return Ok(());
            }
            if windows::tray::status() == "Tracker off" {
                windows::launch("wait-game")?;
            }
        }
    }
    let root = data::cache();
    if cmd == "refresh-turns" {
        println!(
            "Firestone turn stats · {} cards",
            mechabob::turn_stats::refresh(&root)?
        );
        return Ok(());
    }
    if cmd == "refresh" {
        data::refresh(&root)?;
        println!("Data updated in {}", root.display());
        return Ok(());
    }
    if matches!(cmd, "overlay" | "centre" | "game-worker")
        && env::var_os("BOBAI_PREVIEW_DIR").is_none()
        && env::var_os("BOBAI_CENTRE_TEST").is_none()
    {
        if !root.join("cards-rust.json").exists() && !root.join("battlegrounds-cards.json").exists()
        {
            data::refresh(&root)?
        } else {
            let folder = root.clone();
            std::thread::spawn(move || data::check_updates(&folder));
        }
    }
    let cat = Catalog::load(&root)?;
    let logs = args.get(1).map(PathBuf::from).unwrap_or_else(data::logs);
    match cmd {
        #[cfg(windows)]
        "centre" => windows::centre::open(cat, &root, logs)?,
        #[cfg(windows)]
        "game-worker" | "wait-game" => windows::run(cat, logs, &root)?,
        "rehearse" => {
            let game = mechabob::rehearsal::find(&logs, args.get(2).map(String::as_str))?;
            let turn = args.get(3).and_then(|t| t.parse().ok()).unwrap_or(0);
            #[cfg(windows)]
            windows::rehearse(cat, game, turn, &root)?;
            #[cfg(not(windows))]
            anyhow::bail!(
                "{} from turn {turn} can only be played on Windows",
                game.session()
            );
        }
        "combat-check" | "combat-auto" => {
            let r = mechabob::regression::run(&root, &cat, cmd == "combat-check")?;
            println!("{}", r.summary());
            println!("{}", r.calibration.summary());
            // Refresh the decision report in the same background pass.
            println!("{}", mechabob::insights::run(&root, &cat)?.summary());
            let c = r.regression;
            println!(
                "{} games reused · {} cases reproduced · {} unmatched · {} blocked · {} regressions",
                c.reused, c.passed, c.unresolved, c.blocked, c.regressed
            );
        }
        "flags" => {
            use mechabob::{flags, second};
            let book = flags::Book::open(&root);
            let rules = mechabob::game::rules::Rules::new(&cat);
            for flag in &book.flags {
                print!("{}", flag.report());
                if let Some(a) = flag.today(&cat).first() {
                    println!("MechaBob v{} without scouting: {}", flags::VERSION, a.text);
                }
                if second::fits(&flag.state) {
                    let go = std::sync::atomic::AtomicBool::new(false);
                    let plan = flag.actions();
                    let x = second::consider(&flag.state, &flag.ally, &plan, &cat, &rules, &go);
                    if let Some(a) = flags::Ahead::of(&x) {
                        println!("Looking ahead v{}: {}", flags::VERSION, a.text());
                    }
                }
                println!();
            }
            let t = flags::Tally::of(&book.flags);
            println!(
                "{} flags · {} with a better move · looking ahead found it in {} of {}",
                book.flags.len(),
                t.answered,
                t.ahead,
                t.judged
            );
            if !book.checks.is_empty() {
                print!("\n{}", book.findings());
            }
        }
        "engine-play" => {
            let rules = mechabob::game::rules::Rules::new(&cat);
            let games = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(2000);
            let t = mechabob::game::play::random_games(&rules, games, 15, 1);
            println!(
                "{} random games · {} turns · {} actions · {:.0} turns per second · {} illegal positions",
                t.games,
                t.turns,
                t.actions,
                t.turns as f64 / t.seconds.max(1e-9),
                t.broken.len()
            );
            for b in t.broken.iter().take(20) {
                println!("  {b}")
            }
        }
        "engine-learn" => {
            let rules = mechabob::game::rules::Rules::new(&cat);
            mechabob::game::learn::serve(&rules, &cat)?
        }
        "engine-growth" => {
            let number =
                |n: usize, usual| args.get(n).and_then(|v| v.parse().ok()).unwrap_or(usual);
            let (rounds, games) = (number(1, 8), number(2, 12_000));
            let tell = |line| eprintln!("{line}");
            print!(
                "{}",
                mechabob::game::growth::learn(&cat, rounds, games, tell)
            )
        }
        "engine-boards" => {
            use mechabob::game::{
                bots::{Brain, Greedy},
                learn::{Learner, Net},
                rules::Rules,
                versus,
            };
            let rules = Rules::new(&cat);
            let games = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(100);
            let net = args.get(2).filter(|n| *n != "greedy");
            let net = net.map(|n| Net::load(n.as_ref(), &rules)).transpose()?;
            let make = |_, seed| -> Box<dyn Brain + '_> {
                match &net {
                    Some(net) => Box::new(Learner::new(net, seed)),
                    None => Box::new(Greedy::new(seed)),
                }
            };
            let tapes = mechabob::history::History::open(&root)?.recordings()?;
            println!(
                "{} recorded games against {games} simulated ones",
                tapes.len()
            );
            for r in versus::run(&rules, &cat, &tapes, games, make) {
                print!(
                    "turn {:>2} · {:>3} simulated teams · tier {:.1} · {:>5.0} stats",
                    r.turn, r.teams, r.tier, r.stats
                );
                for (name, s) in ["own", "opposing"].iter().zip(&r.recorded) {
                    if s.teams > 0 {
                        print!(
                            " | {} {name} teams · {:>5.0} stats · win {:>3.0}%",
                            s.teams,
                            s.stats,
                            100. * s.won
                        )
                    }
                }
                println!()
            }
        }
        "engine-games" => {
            use mechabob::game::{
                bots::{Brain, Greedy, Plan, Planner, Random},
                learn::{Learner, Net},
                lobby::{TEAMS, series},
            };
            let rules = mechabob::game::rules::Rules::new(&cat);
            println!("{} heroes with a known Hero Power", rules.heroes.len());
            let games: usize = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(200);
            // Planning is slow, so it gets fewer games.
            let mut plan = vec![
                (games, TEAMS / 2, ["greedy", "random"]),
                (games, TEAMS, ["greedy", ""]),
                (games.div_ceil(20), 1, ["planning", "greedy"]),
            ];
            // A player is a name from above or the file of a trained network.
            if let [_, _, a, b, ..] = &args[..] {
                plan = vec![(games, TEAMS, [a, ""]), (games, 1, [a, b])]
            }
            let mut nets = std::collections::HashMap::new();
            for name in plan.iter().flat_map(|p| p.2) {
                if !["greedy", "random", "planning", ""].contains(&name) {
                    nets.insert(name, Net::load(name.as_ref(), &rules)?);
                }
            }
            for (games, better, names) in plan {
                let title = if better == TEAMS {
                    format!("{TEAMS} {} teams", names[0])
                } else {
                    let rest = TEAMS - better;
                    format!("{better} {} and {rest} {} teams", names[0], names[1])
                };
                let clock = std::time::Instant::now();
                let make = |seat: usize, seed| -> Box<dyn Brain + '_> {
                    let name = names[usize::from(seat >= better * 2)];
                    if let Some(net) = nets.get(name) {
                        return Box::new(Learner::new(net, seed));
                    }
                    match name {
                        "planning" => Box::new(Planner::new(&cat, Plan::default(), seed)),
                        "greedy" => Box::new(Greedy::new(seed)),
                        _ => Box::new(Random::new(seed)),
                    }
                };
                let all = series(&rules, &cat, games, 1, make);
                let time = clock.elapsed().as_secs_f64();
                let sum = |f: fn(&mechabob::game::lobby::Outcome) -> usize| -> usize {
                    all.iter().map(f).sum()
                };
                let mut turns: Vec<i32> = all.iter().map(|g| g.turns).collect();
                turns.sort();
                println!(
                    "{games} games · {title} · {:.1} games per second · {} actions · {} refused · {} faults",
                    games as f64 / time.max(1e-9),
                    sum(|g| g.actions),
                    sum(|g| g.refused),
                    sum(|g| g.faults.len())
                );
                println!(
                    "  last turn {} to {}, middle {} · {} fights",
                    turns.first().unwrap_or(&0),
                    turns.last().unwrap_or(&0),
                    turns.get(turns.len() / 2).unwrap_or(&0),
                    sum(|g| g.fights)
                );
                if better < TEAMS {
                    let mean = |t: std::ops::Range<usize>| {
                        let n = (t.len() * games).max(1) as f64;
                        let places = all.iter().flat_map(|g| &g.places[t.clone()]);
                        places.sum::<usize>() as f64 / n
                    };
                    let wins = all.iter().filter(|g| g.places[..better].contains(&1));
                    println!(
                        "  average place {:.2} {}, {:.2} {} · {} team first in {} of {games}",
                        mean(0..better),
                        names[0],
                        mean(better..TEAMS),
                        names[1],
                        names[0],
                        wins.count()
                    );
                } else {
                    for turn in 0..15 {
                        let mut v: Vec<_> = all
                            .iter()
                            .filter_map(|g| g.shapes.get(turn))
                            .flatten()
                            .collect();
                        if v.is_empty() {
                            break;
                        }
                        let n = v.len() as f64;
                        v.sort_by_key(|s| s.stats);
                        println!(
                            "  turn {:>2} · tier {:.1} · {:.1} minions · {} stats in the middle",
                            turn + 1,
                            v.iter().map(|s| f64::from(s.tier)).sum::<f64>() / n,
                            v.iter().map(|s| s.minions as f64).sum::<f64>() / n,
                            v[v.len() / 2].stats
                        );
                    }
                }
                for f in all.iter().flat_map(|g| &g.faults).take(10) {
                    println!("  {f}")
                }
            }
        }
        "engine-check" => {
            use mechabob::game::replay::{Verdict, run};
            let r = run(
                &cat,
                &mechabob::history::History::open(&root)?.recordings()?,
            );
            println!("{}", r.summary());
            for a in [
                "BUY", "PLAY", "SELL", "ROLL", "LEVEL", "FREEZE", "POWER", "BOARD", "PASS", "PICK",
            ] {
                let [ok, gift, gap, bad, _] = r.count(Some(a));
                println!(
                    "  {a:<7}{ok:>4} reproduced {gift:>4} with partner card {gap:>4} missing rules {bad:>4} differ"
                );
            }
            let same = |f: fn(&mechabob::game::replay::TurnCheck) -> bool| {
                r.turns.iter().filter(|t| f(t)).count()
            };
            let (right, all) = r
                .turns
                .iter()
                .fold((0, 0), |n, t| (n.0 + t.minions.0, n.1 + t.minions.1));
            println!(
                "{} turn changes · Gold {} · upgrade price {} · shop size {} · {right}/{all} minions carried over exactly",
                r.turns.len(),
                same(|t| t.gold.is_some_and(|x| x.0 == x.1)),
                same(|t| t.upgrade.is_some_and(|x| x.0 == x.1)),
                same(|t| t.shop_size.is_some_and(|x| x.0 == x.1)),
            );
            let all: Vec<_> = (r.turns.iter())
                .flat_map(|t| t.fought.iter().map(move |f| (t.turn, f)))
                .collect();
            let fits =
                |f: &mechabob::game::replay::Fought| (f.range.0..=f.range.1).contains(&f.recorded);
            println!(
                "{}/{} minions left the recorded fight as some simulated fight had it · grew by {} in the recordings and {:.0} in the average simulation",
                all.iter().filter(|x| fits(x.1)).count(),
                all.len(),
                all.iter().map(|x| x.1.recorded - x.1.before).sum::<i32>(),
                all.iter()
                    .map(|x| x.1.mean - f64::from(x.1.before))
                    .sum::<f64>(),
            );
            if env::args().any(|a| a == "--details") {
                for (turn, f) in all.iter().filter(|x| !fits(x.1)) {
                    println!(
                        "fight on turn {turn}: {} {} → {:.0} ({} to {}), recorded {}",
                        f.name, f.before, f.mean, f.range.0, f.range.1, f.recorded
                    )
                }
            }
            if env::args().any(|a| a == "--details") {
                for t in &r.turns {
                    if t.gold.is_some_and(|x| x.0 != x.1)
                        || t.upgrade.is_some_and(|x| x.0 != x.1)
                        || t.shop_size.is_some_and(|x| x.0 != x.1)
                        || !t.notes.is_empty()
                    {
                        println!(
                            "turn {} gold {:?} upgrade {:?} shop {:?} {}",
                            t.turn,
                            t.gold.unwrap_or_default(),
                            t.upgrade.unwrap_or_default(),
                            t.shop_size.unwrap_or_default(),
                            t.notes.join(" · ")
                        )
                    }
                }
                for s in &r.steps {
                    if let Verdict::Differs(d) = &s.verdict {
                        println!(
                            "game {} step {} turn {} {} {}: {}",
                            s.game + 1,
                            s.step,
                            s.turn,
                            s.action,
                            s.card,
                            d.join(" · ")
                        );
                    }
                }
                let mut gaps: Vec<_> = r.gaps.iter().collect();
                gaps.sort_by_key(|x| std::cmp::Reverse(*x.1));
                for (g, n) in gaps {
                    println!("missing {n:>3} {g}");
                }
            }
        }
        "insights" => {
            let r = mechabob::insights::run(&root, &cat)?;
            println!("{}", r.summary());
            for g in &r.groups {
                println!("{} · {} · {}", g.title(), g.detail(), g.verdict);
            }
        }
        "recheck" => {
            let games = mechabob::history::History::open(&root)?.recordings()?;
            let mut counts = std::collections::BTreeMap::new();
            let mut checked = 0;
            let mut skipped = 0;
            let mut flags = 0;
            for (_, tape) in &games {
                for step in &tape.steps {
                    let plan = step.reconsider(&cat);
                    if let Some(a) = plan.first() {
                        *counts.entry(a.kind).or_insert(0usize) += 1;
                        flags += mechabob::validation::check_plan(&step.state, &cat, &plan)?.len();
                        checked += 1;
                    } else {
                        skipped += 1;
                    }
                }
            }
            println!(
                "{} saved games · {checked} plans · {skipped} skipped · {flags} flags · {counts:?}",
                games.len()
            );
        }
        "coach" => {
            let games = mechabob::history::History::open(&root)?.recordings()?;
            for (i, (name, tape)) in games.iter().enumerate() {
                println!(
                    "{}",
                    json!({"match":name,"positionReviews":tape.position_reviews(&cat),"scorecard":tape.scorecard(&games[i+1..]),"report":tape.report(),"combat":tape.fights,"economy":tape.economy()})
                );
            }
        }
        "overlay" => {
            #[cfg(windows)]
            {
                windows::run(cat, logs, &root)?
            }
            #[cfg(not(windows))]
            anyhow::bail!("Use ./run.sh from WSL for the native Windows overlay");
        }
        "check" | "--check" | "watch" => {
            let mut tail = Tail::default();
            let mut last = String::new();
            loop {
                if tail.poll(&logs, &cat)? || last.is_empty() {
                    let v = view(&tail.parser, &cat, tail.idle, None);
                    let out = serde_json::to_string_pretty(&v)?;
                    if out != last {
                        println!("{out}");
                        last = out
                    }
                }
                if cmd != "watch" {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }
        "recover" => {
            let mut db = mechabob::history::History::open(&root)?;
            let count = db.catch_up(&logs, &cat)?;
            if db.take_review_request() || mechabob::regression::due(&root) {
                mechabob::regression::run(&root, &cat, false)?;
            }
            let tapes = db.recordings()?;
            println!(
                "{} new games · {} recordings · {} decisions · {} combat waves · {} four-board rounds",
                count,
                tapes.len(),
                tapes.iter().map(|(_, t)| t.steps.len()).sum::<usize>(),
                tapes.iter().map(|(_, t)| t.waves.len()).sum::<usize>(),
                tapes.iter().map(|(_, t)| t.teams.len()).sum::<usize>()
            );
        }
        "history" => println!(
            "{}",
            serde_json::to_string_pretty(&mechabob::history::History::open(&root)?.recent()?)?
        ),
        "replay" | "review" | "import" | "validate" | "baseline" => {
            let mut paths = vec![];
            if logs.is_file() {
                paths.push(logs)
            } else {
                for name in ["Power.log", "Power_old.log"] {
                    let path = logs.join(name);
                    if path.is_file() {
                        paths.push(path)
                    }
                }
                for d in fs::read_dir(logs)?.flatten() {
                    for file in ["Power.log", "Power_old.log"] {
                        let path = d.path().join(file);
                        if path.is_file() {
                            paths.push(path)
                        }
                    }
                }
            }
            paths.sort();
            ensure!(!paths.is_empty(), "No Power.log files");
            if matches!(cmd, "validate" | "baseline") {
                let report = mechabob::validation::run(&root, &paths, &cat, cmd == "baseline")?;
                println!("{}", report.summary());
                println!("{}", report.calibration.summary());
                for (mode, c) in &report.recruit {
                    println!("Recruit {mode} · {}", c.summary());
                }
                ensure!(
                    report.errors.is_empty(),
                    "Plan validation failed. See validation.json"
                );
                return Ok(());
            }
            if cmd == "import" {
                let mut db = mechabob::history::History::open(&root)?;
                let mut total = 0;
                for path in paths {
                    total += db.import(&path, &cat)?
                }
                println!("Added {total} completed matches");
                if db.take_review_request() || mechabob::regression::due(&root) {
                    println!(
                        "{}",
                        mechabob::regression::run(&root, &cat, false)?.summary()
                    );
                }
                return Ok(());
            }
            for path in paths {
                println!(
                    "{} {}",
                    path.display(),
                    replay(&path, &cat, cmd == "replay")?
                )
            }
        }
        "rehearsal-check" => {
            for game in mechabob::rehearsal::games(&logs)? {
                let r = mechabob::rehearsal::check(&game, &cat)?;
                let mut took: Vec<_> = (r.looks.iter())
                    .filter(|l| l.phase != "combat")
                    .map(|l| l.took * 1000.)
                    .collect();
                took.sort_by(f64::total_cmp);
                let at = |q: f64| {
                    took.get((took.len() as f64 * q) as usize)
                        .copied()
                        .unwrap_or(0.)
                };
                println!(
                    "{} {} · {:.0} min · {} turns · {} looks · half {:.0} ms, 95% {:.0} ms, 99% {:.0} ms, slowest {:.0} ms",
                    game.session(),
                    game.started,
                    game.length / 60.,
                    game.turns(),
                    r.looks.len(),
                    at(0.5),
                    at(0.95),
                    at(0.99),
                    took.last().unwrap_or(&0.)
                );
                let mut slow: Vec<_> = r.looks.iter().filter(|l| l.phase != "combat").collect();
                slow.sort_by(|a, b| b.took.total_cmp(&a.took));
                for l in slow.iter().take(6) {
                    println!(
                        "  slow {:.0} ms at {:.0}s turn {} {} {}",
                        l.took * 1000.,
                        l.at,
                        l.turn,
                        l.phase,
                        l.advice
                    );
                }
                println!(
                    "  openings {}",
                    r.openings
                        .iter()
                        .map(|(t, s)| format!("{t}:{s:.2}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
                println!("  silent {:?}", r.silent);
                if let Some(w) = env::var("LOOKS").ok().and_then(|w| {
                    let (a, b) = w.split_once('-')?;
                    Some(a.parse::<f64>().ok()?..b.parse::<f64>().ok()?)
                }) {
                    for l in r.looks.iter().filter(|l| w.contains(&l.at)) {
                        println!(
                            "  look {:.2} turn {} {} took {:.0} delay {:.0} · {}",
                            l.at,
                            l.turn,
                            l.phase,
                            l.took * 1000.,
                            l.delay * 1000.,
                            l.advice
                        );
                    }
                }
                for a in r.apart.iter().filter(|x| x.long > 0.4) {
                    println!(
                        "  apart {:.1}s from {:.0}s: panel {} · screen {}",
                        a.long, a.at, a.panel, a.screen
                    );
                }
                for fight in [false, true] {
                    for empty in [true, false] {
                        let mut long: Vec<_> = r
                            .amiss
                            .iter()
                            .filter(|a| a.fight == fight && a.empty == empty)
                            .map(|a| a.long)
                            .collect();
                        long.sort_by(f64::total_cmp);
                        let half = long.get(long.len() / 2).unwrap_or(&0.);
                        println!(
                            "  marks {} in the {}: {} times, {:.0}s together, half {half:.2}s, longest {:.1}s",
                            if empty {
                                "on nothing"
                            } else {
                                "on another card"
                            },
                            if fight { "fight" } else { "shop" },
                            long.len(),
                            long.iter().sum::<f64>(),
                            long.last().unwrap_or(&0.)
                        );
                    }
                }
                if env::var_os("AMISS").is_some() {
                    for a in r.amiss.iter().filter(|a| a.long > 0.3) {
                        println!(
                            "  amiss {:.1}s at {:.1}s turn {} fight {} empty {}",
                            a.long, a.at, a.turn, a.fight, a.empty
                        );
                    }
                }
                println!(
                    "  blinks {} for {:.1}s",
                    r.blinks.len(),
                    r.blinks.iter().sum::<f64>()
                );
                println!("  restless {}", r.restless.len());
                for (l, before) in r.restless.iter().take(12) {
                    println!(
                        "    {:.1}s turn {} {}: {} -> {}",
                        l.at, l.turn, l.phase, before, l.advice
                    );
                }
            }
        }
        "doctor" => println!(
            "{} cards, {} hero stats, {} guides, {} builds\nCache {}\nLatest log {:?}",
            cat.cards.len(),
            cat.heroes.len(),
            cat.guides.len(),
            cat.builds.len(),
            root.display(),
            data::latest(&logs)
        ),
        "serve" => mechabob::compat::serve(&cat)?,
        "recommend" => {
            let file = args.get(1).context("Missing state file")?;
            let v: Value = serde_json::from_slice(&fs::read(file)?)?;
            println!("{}", mechabob::compat::recommend(&v, &cat)?)
        }
        "audit" | "jsonl" => {
            ensure!(args.len() > 1, "Recording path required");
            let files = if logs.is_dir() {
                fs::read_dir(&logs)?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|f| f.extension().is_some_and(|x| x == "jsonl"))
                    .collect::<Vec<_>>()
            } else {
                vec![logs]
            };
            for f in files {
                println!(
                    "{} {}",
                    f.display(),
                    mechabob::compat::audit(&f, &cat, cmd == "jsonl")?
                )
            }
        }
        _ => anyhow::bail!("Unknown command. Use mechabob --help"),
    }
    Ok(())
}

fn main() -> Result<()> {
    let result = run_app();
    let cmd = asked(env::args().skip(1).collect()).0.into_iter().next();
    let cmd = cmd.as_deref();
    if matches!(cmd, Some("combat-auto" | "combat-check")) {
        let path = data::cache().join("combat-check-error.txt");
        match &result {
            Ok(()) => {
                let _ = fs::remove_file(path);
            }
            Err(err) => {
                let _ = fs::write(path, format!("{err:#}"));
            }
        }
    }
    #[cfg(windows)]
    if let Err(err) = &result
        && matches!(cmd, None | Some("centre" | "rehearse"))
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let help = if cmd == Some("rehearse") {
            ""
        } else {
            "\n\nFor missing data, run mechabob.exe refresh in the Rust install directory."
        };
        let message: Vec<_> = format!("{err:#}{help}\0").encode_utf16().collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                windows_sys::w!("MechaBob"),
                MB_ICONERROR,
            );
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_names_the_program_to_wait_for() {
        let split = |line: &str| asked(line.split(' ').map(String::from).collect());
        assert_eq!(
            split("after 1234 centre"),
            (vec!["centre".into()], Some(1234))
        );
        assert_eq!(split("after ? centre").1, None);
        assert_eq!(split("replay after").0, ["replay", "after"]);
    }
}
