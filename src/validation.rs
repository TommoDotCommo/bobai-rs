//! Re-run the live advisor on recorded decision boundaries. Only summaries leave memory.
use crate::{
    combat,
    log::Parser,
    model::*,
    planner::{self, Action},
    view,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub pass_examples: Vec<(i32, String)>,
    pub pass_trials: usize,
    pub pass_decisions: usize,
    pub calibration: Calibration,
    pub recruit: BTreeMap<String, Calibration>,
    pub projected: BTreeMap<String, Calibration>,
    pub paired: BTreeMap<String, Calibration>,
    pub version: String,
    pub baseline_version: String,
    pub baseline_estimated: usize,
    pub baseline_complete: usize,
    pub first_changed: usize,
    pub timestamp: String,
    pub missing_boards: Vec<String>,
    pub games: usize,
    pub decisions: usize,
    pub actions: usize,
    pub p95_us: u128,
    pub max_us: u128,
    pub compared: usize,
    pub changed: usize,
    pub missing: usize,
    pub added: usize,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub examples: Vec<String>,
    pub fights: usize,
    pub duos: usize,
    pub complete: usize,
    pub estimated: usize,
    pub blockers: BTreeMap<String, usize>,
    pub blocked_turns: Vec<String>,
    pub solo: usize,
    pub solo_estimated: usize,
    pub moves: BTreeMap<String, String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Calibration {
    #[serde(default)]
    pub bins: [(usize, usize); 5],
    pub rounds: usize,
    pub wins: usize,
    pub expected: f64,
    pub squared_error: f64,
    pub surprises: Vec<String>,
}
impl Calibration {
    pub(crate) fn observe(&mut self, key: &str, turn: i32, [w, _, l]: [i32; 3], result: &str) {
        if w + l == 0 || !matches!(result, "Win" | "Loss") {
            return;
        }
        let p = w as f64 / (w + l) as f64;
        let y = usize::from(result == "Win");
        let bin = &mut self.bins[((p * 5.) as usize).min(4)];
        bin.0 += y;
        bin.1 += 1;
        self.rounds += 1;
        self.wins += y;
        self.expected += p;
        let error = (p - y as f64).abs();
        self.squared_error += error * error;
        if error >= 0.8 {
            self.surprises.push(format!(
                "{key} T{turn} · {:.0}% conditional win · {result}",
                p * 100.
            ));
        }
    }
    pub fn summary(&self) -> String {
        if self.rounds == 0 {
            return "No matched decisive results".into();
        }
        let n = self.rounds as f64;
        format!(
            "{} decisive {} · {:.1}% predicted wins · {:.1}% observed · Brier {:.3}",
            self.rounds,
            if self.rounds == 1 { "round" } else { "rounds" },
            100. * self.expected / n,
            100. * self.wins as f64 / n,
            self.squared_error / n
        )
    }
}
impl Report {
    pub fn summary(&self) -> String {
        format!(
            "{} games · {} plans · {} errors · {} flags · {} changed of {} compared · {} of {} complete Duos fights estimated",
            self.games,
            self.decisions,
            self.errors.len(),
            self.warnings.len(),
            self.changed,
            self.compared,
            self.estimated,
            self.complete
        )
    }
    fn compare(&mut self, previous: &Self) {
        self.baseline_version.clone_from(&previous.version);
        self.baseline_estimated = previous.estimated;
        self.baseline_complete = previous.complete;
        for (key, old) in &previous.moves {
            if let Some(new) = self.moves.get(key) {
                self.compared += 1;
                if old != new {
                    self.changed += 1;
                    if old.split(" / ").next() != new.split(" / ").next() {
                        self.first_changed += 1;
                    }
                    if self.examples.len() < 30 {
                        self.examples
                            .push(format!("{key}\nBefore   {old}\nNow   {new}"))
                    }
                }
            } else {
                self.missing += 1
            }
        }
        self.added = self.moves.len() - self.compared;
    }
}
pub fn check_plan(initial: &State, cat: &Catalog, plan: &[Action]) -> Result<Vec<String>> {
    let mut s = initial.clone();
    let mut flags = vec![];
    let mut bought = BTreeSet::new();
    let core = planner::fit(&s.board, cat).map(|x| x.0);
    for (n, a) in plan.iter().enumerate() {
        let id = a.target_entity_id;
        let last = n + 1 == plan.len();
        let effect = a.effect_target_entity_id;
        let c = s.get(id).cloned();
        if effect != 0 {
            ensure!(
                if a.kind == "POWER" {
                    s.shop.iter().any(|v| v.entity_id == effect)
                } else {
                    s.board.iter().any(|v| v.entity_id == effect)
                },
                "target left its zone at step {}",
                n + 1
            );
            if let Some(card) = &c {
                ensure!(
                    card.targets.is_empty() || card.targets.contains(&effect),
                    "invalid effect target"
                )
            }
        }
        ensure!(a.cost >= 0 || a.kind == "SELL", "unexpected negative cost");
        if !matches!(a.kind, "FREEZE" | "PICK") {
            ensure!(
                a.cost <= s.gold,
                "{} costs {} with {}g left",
                a.kind,
                a.cost,
                s.gold
            );
            s.gold -= a.cost;
        }
        match a.kind {
            "BUY" => {
                let i = s
                    .shop
                    .iter()
                    .position(|v| v.entity_id == id)
                    .ok_or_else(|| anyhow::anyhow!("buy missing card"))?;
                let card = s.shop.remove(i);
                ensure!(
                    card.cost == a.cost && card.cost != 999,
                    "incorrect buy cost"
                );
                ensure!(s.hand.len() < 10, "buy into full hand");
                ensure!(last || s.copies(&card) < 2, "continued after triple");
                bought.insert(id);
                s.hand.push(card)
            }
            "PASS" | "PLAY" => {
                let i = s
                    .hand
                    .iter()
                    .position(|v| v.entity_id == id)
                    .ok_or_else(|| anyhow::anyhow!("{} missing hand card", a.kind))?;
                let card = s.hand.remove(i);
                ensure!(
                    card.safe_to_play(),
                    "unsafe hand action: {:?}",
                    card.restriction()
                );
                if a.kind == "PASS" {
                    ensure!(
                        s.mode == "duos" && a.cost == 1 && (card.passable || bought.contains(&id)),
                        "unavailable pass"
                    );
                } else if card.minion() {
                    ensure!(s.board.len() < 7, "play onto full board");
                    s.board.push(card)
                } else {
                    let effects = planner::effects(&card, cat);
                    if let Some(e) = effects
                        .iter()
                        .find(|e| e.choice.as_ref().is_none_or(|x| a.detail.contains(x)))
                    {
                        if e.kind == "GAIN_GOLD" {
                            s.gold += e.amount
                        }
                        ensure!(!e.target || effect != 0, "missing spell target");
                        ensure!(last || e.kind != "REPLAN", "continued after random reveal");
                    }
                }
            }
            "SELL" => {
                ensure!(
                    a.cost == -1 && !bought.contains(&id),
                    "invalid or immediate resale"
                );
                let i = s
                    .board
                    .iter()
                    .position(|v| v.entity_id == id)
                    .ok_or_else(|| anyhow::anyhow!("sell missing minion"))?;
                let card = s.board.remove(i);
                if core.is_some_and(|b| b.engines.contains(&card.name)) || card.golden {
                    flags.push(format!("Review sale of {} · core or golden", card.name))
                }
                let funded = plan
                    .get(n + 1)
                    .zip(plan.get(n + 2))
                    .is_some_and(|(buy, play)| {
                        buy.kind == "BUY"
                            && buy.cost == s.gold
                            && play.kind == "PLAY"
                            && play.target_entity_id == buy.target_entity_id
                            && s.shop
                                .iter()
                                .any(|c| c.entity_id == buy.target_entity_id && c.minion())
                    });
                if !funded
                    && !plan.get(n + 1).is_some_and(|a| {
                        a.kind == "PLAY"
                            && s.hand
                                .iter()
                                .any(|c| c.minion() && c.entity_id == a.target_entity_id)
                    })
                {
                    flags.push("Sale without a replacement minion".into())
                }
            }
            "LEVEL" => {
                ensure!(
                    s.tavern_upgrade_cost.take() == Some(a.cost),
                    "incorrect level cost or repeated level"
                );
                if s.hero.as_deref() == Some("Forest Warden Omu") {
                    s.gold += 2
                }
            }
            "ROLL" => ensure!(
                last && a.cost == planner::refresh_price(&s),
                "wrong refresh price or continued after refresh"
            ),
            "PICK" if initial.alternate => {
                ensure!(
                    planner::offers(initial, cat)
                        .iter()
                        .any(|v| v.entity_id == id)
                        && plan[..n].iter().all(|p| p.target_entity_id != id),
                    "invalid Timewarped offer"
                );
                ensure!(a.cost <= s.gold, "basket exceeds Chronum");
                s.gold -= a.cost;
            }
            "PICK" => ensure!(
                n == 0 && last && planner::offers(&s, cat).iter().any(|v| v.entity_id == id),
                "invalid offer"
            ),
            "ACTIVATE" => ensure!(
                s.board
                    .iter()
                    .any(|v| v.entity_id == id && v.active && v.cost == a.cost),
                "inactive ability"
            ),
            "POWER" => ensure!(
                !s.hero_power_used
                    && s.hero_power.as_ref().is_some_and(|v| v.entity_id == id
                        && v.cost == a.cost
                        && (v.name != "Imprison" || (effect > 0 && v.targets.contains(&effect)))
                        && (!matches!(
                            v.name.as_str(),
                            "Imprison" | "I Spy" | "The Galaxy's Lens"
                        ) || s.hand.len() < 10)),
                "unavailable hero power"
            ),
            "FREEZE" => ensure!(
                last && s.shop.iter().any(|v| v.entity_id == id && !v.frozen),
                "invalid freeze"
            ),
            "END_TURN" => ensure!(last, "actions after end turn"),
            _ => anyhow::bail!("unknown action {}", a.kind),
        }
    }
    Ok(flags)
}

fn scan(path: &Path, cat: &Catalog, r: &mut Report, times: &mut Vec<u128>) -> Result<()> {
    let mut p = Parser::default();
    let mut reader = BufReader::new(fs::File::open(path)?);
    let mut bytes = vec![];
    let mut key = String::new();
    let mut idx = 0;
    let mut mode = String::new();
    let mut local = BTreeSet::new();
    let mut full = BTreeSet::new();
    let mut forecasts = BTreeMap::new();
    let mut recruit = BTreeMap::new();
    let mut games = BTreeSet::new();
    let dir = path
        .parent()
        .and_then(Path::file_name)
        .unwrap_or_default()
        .to_string_lossy();
    loop {
        bytes.clear();
        if reader.read_until(10, &mut bytes)? == 0 {
            break;
        }
        let l = String::from_utf8_lossy(&bytes);
        if !l.contains("GameState.") {
            continue;
        }
        if l.contains("GameState.DebugPrintPower() - CREATE_GAME") {
            key = format!(
                "{} {}",
                dir.trim_start_matches("Hearthstone_"),
                l.split_whitespace().nth(1).unwrap_or_default()
            );
            idx = 0;
            mode.clear();
            forecasts.clear();
            recruit.clear();
        }
        if l.contains("GameState.SendOption()")
            || l.contains("GameState.DebugPrintEntitiesChosen() - id=")
        {
            idx += 1;
            if let Some(s) = p.snapshot(cat) {
                mode.clone_from(&s.mode);
                games.insert(key.clone());
                let start = Instant::now();
                let v = view::calibration_view(&p, cat);
                let elapsed = start.elapsed().as_micros();
                if s.phase == "recruit" && s.choices.is_empty() && !s.alternate {
                    recruit.remove(&s.turn);
                    if (s.mode == "solo" || v.team_odds)
                        && let Some(odds) = v.odds
                    {
                        recruit.insert(s.turn, (odds, v.stress_odds, v.stale_odds));
                    }
                }
                if !v.passes.is_empty() {
                    r.pass_decisions += 1;
                    r.pass_trials += v.passes.len();
                    for trial in &v.passes {
                        let c = &s.shop[trial.shop];
                        let prefix = format!("{key} T{} · {} · ", s.turn, c.name);
                        let gap = trial.edge().abs();
                        if r.pass_examples
                            .iter()
                            .any(|(n, line)| *n >= gap && line.starts_with(&prefix))
                        {
                            continue;
                        }
                        r.pass_examples
                            .retain(|(_, line)| !line.starts_with(&prefix));
                        r.pass_examples.push((
                            gap,
                            format!(
                                "{prefix}#{idx} · {} · {}",
                                trial.summary(),
                                trial.detail(c.cost)
                            ),
                        ));
                        r.pass_examples.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
                        r.pass_examples.truncate(6);
                    }
                }
                let id = format!("{key} T{} #{idx}", s.turn);
                if !v.plan.is_empty() {
                    times.push(elapsed);
                    r.decisions += 1;
                    r.actions += v.plan.len();
                    let desc = v
                        .plan
                        .iter()
                        .map(|a| {
                            format!(
                                "{} [{}→{} {}g]",
                                a.text, a.target_entity_id, a.effect_target_entity_id, a.cost
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" / ");
                    match check_plan(&s, cat, &v.plan) {
                        Err(e) => r.errors.push(format!("{id} · {e} · {desc}")),
                        Ok(flags) => {
                            for flag in flags {
                                r.warnings.push(format!("{id} · {flag} · {desc}"))
                            }
                        }
                    }
                    r.moves.insert(id, desc);
                }
            }
        }
        let before = (p.history.len(), p.teams.len());
        p.feed(&l, cat);
        if p.history.len() > before.0
            && let Some(w) = p.history.last()
        {
            r.fights += 1;
            if mode == "duos" {
                local.insert((key.clone(), w.left.turn));
            } else if mode == "solo" {
                r.solo += 1;
                if combat::omitted(&w.left.board, &w.right.board).is_none() {
                    r.solo_estimated += 1
                }
            }
        }
        if p.teams.len() > before.1
            && let Some((turn, boards)) = p.teams.last_key_value()
        {
            full.insert((key.clone(), *turn));
            let blocked = boards
                .iter()
                .flat_map(combat::wave_blockers)
                .collect::<BTreeSet<_>>();
            if let Some(o) = combat::duos(boards.each_ref(), cat, true) {
                ensure!(o.iter().sum::<i32>() == 100, "invalid odds");
                forecasts.insert(*turn, o);
                r.estimated += 1;
            } else {
                for card in &blocked {
                    *r.blockers.entry((*card).to_string()).or_default() += 1;
                }
                r.blocked_turns.push(format!(
                    "{key} T{turn} · {}",
                    blocked.into_iter().collect::<Vec<_>>().join(", ")
                ));
            }
        }
        for game in p.completed.drain(..) {
            for (&turn, result) in &game.tape.fights {
                if let Some((odds, stress, stale)) = recruit.remove(&turn) {
                    let group = if stale {
                        format!("{} · older scouts (hidden)", game.mode)
                    } else {
                        game.mode.clone()
                    };
                    r.recruit
                        .entry(group)
                        .or_default()
                        .observe(&key, turn, odds, result);
                    if let Some(alt) = stress
                        && alt[0] + alt[2] > 0
                        && odds[0] + odds[2] > 0
                    {
                        r.projected
                            .entry(game.mode.clone())
                            .or_default()
                            .observe(&key, turn, alt, result);
                        r.paired
                            .entry(game.mode.clone())
                            .or_default()
                            .observe(&key, turn, odds, result);
                    }
                }
            }
            if game.mode == "duos" {
                for (turn, result) in game.tape.fights {
                    if let Some(odds) = forecasts.remove(&turn) {
                        r.calibration.observe(&key, turn, odds, &result);
                    }
                }
            }
            forecasts.clear();
            recruit.clear();
        }
    }
    for (game, turn) in local.difference(&full) {
        r.missing_boards.push(format!("{game} T{turn}"));
    }
    r.games += games.len();
    r.duos += local.union(&full).count();
    r.complete += full.len();
    Ok(())
}
pub fn run(root: &Path, files: &[PathBuf], cat: &Catalog, baseline: bool) -> Result<Report> {
    let mut report = Report {
        timestamp: time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)?,
        version: env!("CARGO_PKG_VERSION").into(),
        ..Default::default()
    };
    let mut times = vec![];
    for path in files {
        scan(path, cat, &mut report, &mut times)?
    }
    ensure!(!times.is_empty(), "No recorded decisions found");
    times.sort_unstable();
    report.p95_us = times[times.len() * 95 / 100];
    report.max_us = *times.last().unwrap();
    let previous = root.join("validation-baseline.json");
    if previous.exists() {
        report.compare(&serde_json::from_slice(&fs::read(&previous)?)?);
    }
    let bytes = serde_json::to_vec_pretty(&report)?;
    let write = |path: &Path| -> Result<()> {
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, &bytes)?;
        fs::rename(tmp, path)?;
        Ok(())
    };
    write(&root.join("validation.json"))?;
    if (baseline || !previous.exists()) && report.errors.is_empty() {
        write(&previous)?
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_openers_followups_and_unmatched_decisions() {
        let report = |rows: [(&str, &str); 3]| Report {
            moves: rows
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
            ..Default::default()
        };
        let old = report([("1", "A / B"), ("2", "C / D"), ("3", "A")]);
        let mut new = report([("1", "A / C"), ("2", "A / D"), ("4", "B")]);
        new.compare(&old);
        assert_eq!(
            (
                new.compared,
                new.changed,
                new.first_changed,
                new.added,
                new.missing
            ),
            (2, 2, 1, 1, 1)
        );
    }
}

#[cfg(test)]
mod calibration_tests {
    use super::*;
    #[test]
    fn conditional_odds_exclude_unresolved_and_all_tie_rounds() {
        let mut c = Calibration::default();
        c.observe("test", 1, [0, 100, 0], "Win");
        c.observe("test", 2, [90, 0, 10], "Unresolved");
        c.observe("test", 3, [45, 50, 5], "Loss");
        c.observe("test", 4, [50, 0, 50], "Win");
        assert_eq!((c.rounds, c.wins, c.surprises.len()), (2, 1, 1));
        assert_eq!(c.bins[4], (0, 1));
        assert_eq!(c.bins[2], (1, 1));
        assert!((c.expected - 1.4).abs() < 1e-9);
        assert!(c.summary().contains("0.530"));
    }
}
