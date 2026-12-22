use anyhow::{Context, Result, ensure};
use bobai::{data, log::*, model::*, view::*};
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
            && let Some(o) = bobai::combat::duos(boards.each_ref(), cat, true)
        {
            ensure!(o.iter().sum::<i32>() == 100, "Team odds");
            team_reviews += 1;
            if verbose {
                println!("T{turn} team estimate {o:?}")
            }
        }
        if parser.history.len() > before {
            let w = parser.history.last().unwrap();
            let Some(o) = bobai::combat::captured_odds(w, cat, 200) else {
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
                        bobai::combat::order(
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
fn run_app() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let cmd = args.first().map_or(
        if cfg!(windows) { "centre" } else { "check" },
        String::as_str,
    );
    if matches!(cmd, "--help" | "help" | "-h") {
        println!(
            "bobai check | combat-check | combat-auto | insights | recheck | watch | overlay | centre | coach | replay LOG | review [LOG_DIR] | validate [LOG_DIR] | baseline [LOG_DIR] | import [LOG_DIR] | history | recover | recommend STATE.json | refresh | refresh-turns | doctor | serve | audit FILE_OR_DIR | jsonl FILE"
        );
        return Ok(());
    }
    #[cfg(windows)]
    if env::var_os("BOBAI_PREVIEW_DIR").is_none() && env::var_os("BOBAI_CENTRE_TEST").is_none() {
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
            bobai::turn_stats::refresh(&root)?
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
        "combat-check" | "combat-auto" => {
            let r = bobai::regression::run(&root, &cat, cmd == "combat-check")?;
            println!("{}", r.summary());
            println!("{}", r.calibration.summary());
            // Refresh the decision report in the same background pass.
            println!("{}", bobai::insights::run(&root, &cat)?.summary());
            let c = r.regression;
            println!(
                "{} games reused · {} cases reproduced · {} unmatched · {} blocked · {} regressions",
                c.reused, c.passed, c.unresolved, c.blocked, c.regressed
            );
        }
        "insights" => {
            let r = bobai::insights::run(&root, &cat)?;
            println!("{}", r.summary());
            for g in &r.groups {
                println!("{} · {} · {}", g.title(), g.detail(), g.verdict);
            }
        }
        "recheck" => {
            let games = bobai::history::History::open(&root)?.recordings()?;
            let mut counts = std::collections::BTreeMap::new();
            let mut checked = 0;
            let mut skipped = 0;
            let mut flags = 0;
            for (_, tape) in &games {
                for step in &tape.steps {
                    let plan = step.reconsider(&cat);
                    if let Some(a) = plan.first() {
                        *counts.entry(a.kind).or_insert(0usize) += 1;
                        flags += bobai::validation::check_plan(&step.state, &cat, &plan)?.len();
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
            let games = bobai::history::History::open(&root)?.recordings()?;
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
            let mut db = bobai::history::History::open(&root)?;
            let count = db.catch_up(&logs, &cat)?;
            if db.take_review_request() || bobai::regression::due(&root) {
                bobai::regression::run(&root, &cat, false)?;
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
            serde_json::to_string_pretty(&bobai::history::History::open(&root)?.recent()?)?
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
                let report = bobai::validation::run(&root, &paths, &cat, cmd == "baseline")?;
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
                let mut db = bobai::history::History::open(&root)?;
                let mut total = 0;
                for path in paths {
                    total += db.import(&path, &cat)?
                }
                println!("Added {total} completed matches");
                if db.take_review_request() || bobai::regression::due(&root) {
                    println!("{}", bobai::regression::run(&root, &cat, false)?.summary());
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
        "doctor" => println!(
            "{} cards, {} hero stats, {} guides, {} builds\nCache {}\nLatest log {:?}",
            cat.cards.len(),
            cat.heroes.len(),
            cat.guides.len(),
            cat.builds.len(),
            root.display(),
            data::latest(&logs)
        ),
        "serve" => bobai::compat::serve(&cat)?,
        "recommend" => {
            let file = args.get(1).context("Missing state file")?;
            let v: Value = serde_json::from_slice(&fs::read(file)?)?;
            println!("{}", bobai::compat::recommend(&v, &cat)?)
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
                    bobai::compat::audit(&f, &cat, cmd == "jsonl")?
                )
            }
        }
        _ => anyhow::bail!("Unknown command. Use bobai --help"),
    }
    Ok(())
}

fn main() -> Result<()> {
    let result = run_app();
    if matches!(
        env::args().nth(1).as_deref(),
        Some("combat-auto" | "combat-check")
    ) {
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
        && (env::args().len() == 1 || env::args().nth(1).as_deref() == Some("centre"))
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let message: Vec<_> = format!(
            "{err:#}\n\nFor missing data, run bobai.exe refresh in the Rust install directory.\0"
        )
        .encode_utf16()
        .collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                windows_sys::w!("BobAI Rust"),
                MB_ICONERROR,
            );
        }
    }
    result
}
