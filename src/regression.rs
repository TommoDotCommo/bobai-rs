//! Local, incremental review of completed games. Only the background worker
//! takes this lock. Recording and the live simulator never wait on it.
use crate::{
    coach::Tape,
    combat,
    combat_review::{Flag, Review, stall_explains},
    history::History,
    log::{Seen, Wave},
    model::Catalog,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    path::Path,
};

const REPORT: &str = "combat-review.json";
const CACHE: &str = "combat-checks.json";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Summary {
    pub reused: usize,
    pub passed: usize,
    pub unresolved: usize,
    pub blocked: usize,
    pub regressed: usize,
    pub cases: Vec<String>,
}

// Deliberately exclude the game label, timestamps, actions, account names,
// decision history and raw log. Preserve only the inputs needed to rerun a flag.
#[derive(Serialize, Deserialize)]
enum Case {
    Team {
        boards: Box<[Seen; 4]>,
        won: bool,
    },
    Handoff {
        wave: Box<Wave>,
        outcome: usize,
        ours_ready: bool,
        enemy_ready: bool,
    },
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Status {
    Reproduced,
    Missed,
    Blocked,
}

impl Case {
    fn from_flag(t: &Tape, flag: &Flag) -> Option<Self> {
        let turn = flag.turn;
        if let Some(number) = flag.wave {
            let waves = t
                .waves
                .iter()
                .filter(|w| w.left.turn == turn)
                .collect::<Vec<_>>();
            let i = number.checked_sub(1)?;
            let w = *waves.get(i)?;
            let next = *waves.get(i + 1)?;
            let outcome = match (w.ours == next.ours, w.right.hero == next.right.hero) {
                (true, false) => 0,
                (false, false) => 1,
                (false, true) => 2,
                _ => return None,
            };
            Some(Self::Handoff {
                wave: Box::new(w.clone()),
                outcome,
                ours_ready: waves[..i].iter().all(|p| p.ours == w.ours),
                enemy_ready: waves[..i].iter().all(|p| p.right.hero == w.right.hero),
            })
        } else {
            let won = match t.fights.get(&turn)?.as_str() {
                "Win" => true,
                "Loss" => false,
                _ => return None,
            };
            Some(Self::Team {
                boards: Box::new(t.teams.get(&turn)?.clone()),
                won,
            })
        }
    }
    fn label(&self) -> String {
        match self {
            Self::Team { boards, won } => format!(
                "Team · {} vs {} · recorded {}",
                boards[0].hero,
                boards[2].hero,
                if *won { "win" } else { "loss" }
            ),
            Self::Handoff { wave, .. } => format!(
                "Handoff · {} vs {} · T{}",
                wave.left.hero, wave.right.hero, wave.left.turn
            ),
        }
    }
    fn test(&self, cat: &Catalog) -> Status {
        let reproduced = match self {
            Self::Team { boards, won } => {
                combat::team_forecast(boards.each_ref(), cat, true, 800, 0, 0)
                    .map(|e| e.odds[if *won { 0 } else { 2 }] > 0)
            }
            Self::Handoff {
                wave,
                outcome,
                ours_ready,
                enemy_ready,
            } => combat::captured_estimate(wave, cat, 320).map(|e| {
                e.odds.get(*outcome).is_some_and(|p| *p > 0)
                    || stall_explains(e.stalled, *ours_ready, *enemy_ready, *outcome)
            }),
        };
        match reproduced {
            Some(true) => Status::Reproduced,
            Some(false) => Status::Missed,
            None => Status::Blocked,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SavedCase {
    input: Case,
    status: Status,
    ever_passed: bool,
}
#[derive(Default, Serialize, Deserialize)]
struct Cache {
    revision: u64,
    games: BTreeMap<String, Review>,
    cases: BTreeMap<String, SavedCase>,
}
fn key(data: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    data.hash(&mut h);
    h.finish()
}

fn audit(
    games: &[(String, Tape)],
    cat: &Catalog,
    cache: &mut Cache,
    revision: u64,
    force: bool,
) -> Result<Review> {
    let mut report = Review {
        version: VERSION.into(),
        ..Default::default()
    };
    let refresh = force || cache.revision != revision;
    let mut old = std::mem::take(&mut cache.games);
    cache.revision = revision;
    for entry in games {
        let (name, t) = entry;
        let id = key(serde_json::to_vec(&(
            name, &t.waves, &t.teams, &t.fights, &t.attacks,
        ))?)
        .to_string();
        let mut previous = old.remove(&id);
        let review = if !refresh && let Some(saved) = previous.take() {
            report.regression.reused += 1;
            saved
        } else {
            Review::run(std::slice::from_ref(entry), cat)
        };
        for f in &review.flags {
            if let Some(input) = Case::from_flag(t, f) {
                let case_id = key(serde_json::to_vec(&input)?).to_string();
                let previously_matched = previous
                    .as_ref()
                    .is_some_and(|r| r.reproduced.contains(&(f.turn, f.wave)));
                let saved = cache.cases.entry(case_id).or_insert(SavedCase {
                    input,
                    status: Status::Missed,
                    ever_passed: false,
                });
                saved.ever_passed |= previously_matched;
            }
        }
        // Store just the per-game summary, not the recording.
        report.merge(review.clone());
        cache.games.insert(id, review);
    }
    let summary = &mut report.regression;
    for case in cache.cases.values_mut() {
        if refresh {
            case.status = case.input.test(cat);
        }
        let label = match case.status {
            Status::Reproduced => {
                summary.passed += 1;
                case.ever_passed = true;
                "Reproduced"
            }
            Status::Blocked => {
                summary.blocked += 1;
                "Missing inputs"
            }
            Status::Missed if case.ever_passed => {
                summary.regressed += 1;
                "Regressed"
            }
            Status::Missed => {
                summary.unresolved += 1;
                "Still unmatched"
            }
        };
        summary
            .cases
            .push(format!("{label} · {}", case.input.label()));
    }
    Ok(report)
}

fn catalog_path(root: &Path) -> std::path::PathBuf {
    let cards = root.join("cards-rust.json");
    if cards.exists() {
        cards
    } else {
        root.join("battlegrounds-cards.json")
    }
}
pub fn due(root: &Path) -> bool {
    let Ok(stamp) = root.join(REPORT).metadata().and_then(|m| m.modified()) else {
        return true;
    };
    if !root.join(CACHE).is_file()
        || [root.join("matches.sqlite3"), catalog_path(root)]
            .iter()
            .any(|p| {
                p.metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t > stamp)
            })
    {
        return true;
    }
    fs::read(root.join(REPORT))
        .ok()
        .and_then(|b| serde_json::from_slice::<Review>(&b).ok())
        .is_none_or(|r| r.version != VERSION)
}
fn write(root: &Path, name: &str, value: &impl Serialize) -> Result<()> {
    let tmp = root.join(format!("{name}.tmp"));
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(tmp, root.join(name))?;
    Ok(())
}
pub fn run(root: &Path, cat: &Catalog, force: bool) -> Result<Review> {
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("combat-check.lock"))?;
    lock.lock()?;
    let mut cache = match fs::read(root.join(CACHE)) {
        Ok(raw) => serde_json::from_slice::<Cache>(&raw)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Cache::default(),
        Err(e) => return Err(e.into()),
    };
    let revision = key((VERSION, fs::read(catalog_path(root))?));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(if force { 2 } else { 1 })
        .build()?;
    let games = History::open(root)?.combat_recordings()?;
    let report = pool.install(|| audit(&games, cat, &mut cache, revision, force))?;
    write(root, CACHE, &cache)?;
    write(root, REPORT, &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Card;
    fn side(hero: &str, power: i32) -> Seen {
        Seen {
            hero: hero.into(),
            turn: 3,
            board: vec![Card {
                name: "Body".into(),
                attack: power,
                health: power,
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    fn game() -> (String, Tape) {
        let mut t = Tape::default();
        let boards = [side("A", 25), side("B", 25), side("C", 1), side("D", 1)];
        t.waves.push(Wave {
            ours: true,
            left: boards[0].clone(),
            right: boards[2].clone(),
        });
        t.waves.push(Wave {
            ours: false,
            left: boards[1].clone(),
            right: boards[2].clone(),
        });
        t.fights.insert(3, "Loss".into());
        t.teams.insert(3, boards);
        t.steps.push(crate::coach::Step {
            suggested: "private decision".into(),
            ..Default::default()
        });
        ("private session".into(), t)
    }
    #[test]
    fn failed_checks_survive_rotation_and_do_not_store_decisions() {
        let mut cache = Cache::default();
        let cat = Catalog::default();
        let r = audit(&[game()], &cat, &mut cache, 1, false).unwrap();
        assert_eq!(
            (
                r.regression.unresolved,
                r.calibration.rounds,
                r.calibration.wins
            ),
            (2, 1, 0)
        );
        let fixtures = serde_json::to_string(&cache.cases).unwrap();
        assert!(!fixtures.contains("private"));
        let mut cache: Cache =
            serde_json::from_slice(&serde_json::to_vec(&cache).unwrap()).unwrap();
        let r = audit(&[], &cat, &mut cache, 2, false).unwrap();
        assert_eq!(
            (r.games, r.regression.unresolved, r.regression.regressed),
            (0, 2, 0)
        );
        for saved in cache.cases.values_mut() {
            match &mut saved.input {
                Case::Team { won, .. } => *won = true,
                Case::Handoff { wave, .. } => wave.left.board[0].deathrattle = true,
            }
        }
        let r = audit(&[], &cat, &mut cache, 2, true).unwrap();
        assert_eq!((r.regression.passed, r.regression.blocked), (1, 1));
        for saved in cache.cases.values_mut() {
            if let Case::Team { won, .. } = &mut saved.input {
                *won = false;
            }
        }
        assert_eq!(
            audit(&[], &cat, &mut cache, 3, false)
                .unwrap()
                .regression
                .regressed,
            1
        );
    }
    #[test]
    fn repeated_saves_reuse_only_unchanged_combat_inputs() {
        let cat = Catalog::default();
        let mut cache = Cache::default();
        let mut games = vec![game()];
        let run = |entries: &[(String, Tape)], cache: &mut Cache, revision| {
            audit(entries, &cat, cache, revision, false).unwrap()
        };
        assert_eq!(run(&games, &mut cache, 1).regression.reused, 0);
        games[0].1.steps.clear();
        assert_eq!(run(&games, &mut cache, 1).regression.reused, 1);
        let mut second = game();
        second.0 = "different".into();
        games.push(second);
        let r = run(&games, &mut cache, 1);
        assert_eq!(
            (
                r.regression.reused,
                r.regression.unresolved,
                r.flags.len(),
                r.calibration.rounds
            ),
            (1, 2, 4, 2)
        );
        games[0].1.fights.insert(3, "Win".into());
        let r = run(&games, &mut cache, 1);
        assert_eq!((r.regression.reused, r.calibration.wins), (1, 1));
        assert_eq!(run(&games, &mut cache, 2).regression.reused, 0);
    }
    #[test]
    fn newly_failing_hand_off_and_team_are_regressions() {
        let cat = Catalog::default();
        let mut cache = Cache::default();
        let games = [game()];
        audit(&games, &cat, &mut cache, 1, false).unwrap();
        // Model the same inputs succeeding under the previous engine.
        let previous = cache.games.values_mut().next().unwrap();
        previous.flags.clear();
        previous.reproduced = vec![(3, Some(1)), (3, None)];
        cache.cases.clear();
        let r = audit(&games, &cat, &mut cache, 2, false).unwrap();
        assert_eq!(r.regression.regressed, 2);
    }
}
