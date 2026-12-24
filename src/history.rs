//! Local summaries keyed by session and CREATE_GAME timestamp across log rotation.
use crate::{log::Parser, model::Catalog};
use anyhow::Result;
use rusqlite::{Connection, params};
use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};
#[derive(Clone, Default, serde::Serialize)]
pub struct Finish {
    #[serde(skip)]
    pub tape: crate::coach::Tape,
    pub start: String,
    pub mode: String,
    pub place: i32,
    pub turn: i32,
    pub hero: String,
    pub build: String,
    pub board_turn: i32,
}
fn enrich_board(saved: &mut serde_json::Value, b: &crate::log::Seen) -> bool {
    use serde_json::json;
    if saved["turn"] != b.turn
        || saved["hero"] != b.hero
        || saved["board"].as_array().is_none_or(|cards| {
            cards.len() != b.board.len()
                || cards
                    .iter()
                    .zip(&b.board)
                    .any(|(v, c)| v["entityId"] != c.entity_id || v["cardId"] != c.card_id)
        })
    {
        return false;
    }
    let mut changed = false;
    let incoming = json!(b);
    for key in ["whelp", "power", "secrets", "deity"] {
        if saved[key].is_null() && !incoming[key].is_null() {
            saved[key] = incoming[key].clone();
            changed = true;
        }
    }
    if saved["gems"] == json!([1, 1]) && b.gems != (1, 1) && b.gems.0 > 0 && b.gems.1 > 0 {
        saved["gems"] = incoming["gems"].clone();
        changed = true;
    }
    for i in 0..b.board.len() {
        if let Some(cruiser) = b.board[i].combat.cruiser
            && let Some(tags) = saved["board"][i].get_mut("combat")
            && tags.is_object()
            && tags["cruiser"].is_null()
        {
            tags["cruiser"] = json!(cruiser);
            changed = true;
        }
        if let Some(tags) = saved["board"][i].get_mut("combat")
            && tags.is_object()
        {
            let fresh = &incoming["board"][i]["combat"];
            for key in ["earth", "rebuilt", "half"] {
                if tags[key].is_null() && !fresh[key].is_null() {
                    tags[key] = fresh[key].clone();
                    changed = true;
                }
            }
            if tags["cruiser"].is_object()
                && tags["cruiser"]["twice"].is_null()
                && !fresh["cruiser"]["twice"].is_null()
            {
                tags["cruiser"]["twice"] = fresh["cruiser"]["twice"].clone();
                changed = true;
            }
        }
        for key in [
            "combat",
            "scriptStats",
            "immuneWhileAttacking",
            "rituals",
            "undeadBonus",
            "automatonCount",
        ] {
            let value = &incoming["board"][i][key];
            if !value.is_null() && saved["board"][i][key].is_null() {
                saved["board"][i][key] = value.clone();
                changed = true;
            }
        }
    }
    changed
}
fn enrich_tape(saved: &mut serde_json::Value, t: &crate::coach::Tape) -> bool {
    let mut changed = false;
    if let Some(waves) = saved.get_mut("waves").and_then(|v| v.as_array_mut()) {
        for (old, new) in waves.iter_mut().zip(&t.waves) {
            if old["ours"] == new.ours {
                changed |= enrich_board(&mut old["left"], &new.left);
                changed |= enrich_board(&mut old["right"], &new.right);
            }
        }
    }
    for (turn, boards) in &t.teams {
        let key = turn.to_string();
        if let Some(old) = saved["teams"].get_mut(&key).and_then(|v| v.as_array_mut()) {
            for (b, fresh) in old.iter_mut().zip(boards) {
                changed |= enrich_board(b, fresh);
            }
        } else if saved["teams"][&key].is_null()
            && boards.iter().any(|b| b.unopposed)
            && boards
                .iter()
                .all(|b| b.turn == *turn && !b.board.is_empty())
            && saved["waves"].as_array().is_some_and(|waves| {
                waves.iter().any(|w| {
                    w["left"]["turn"] == *turn
                        && w["left"]["hero"] == boards[0].hero
                        && w["right"]["hero"] == boards[2].hero
                })
            })
        {
            saved["teams"][&key] = serde_json::json!(boards);
            changed = true;
        }
    }
    for (turn, stages) in &t.stages {
        let key = turn.to_string();
        // Keep attachment indices paired with the original wave entities. A
        // partial log can start after a handoff and number the waves differently.
        let Some(old_waves) = saved["waves"].as_array() else {
            continue;
        };
        let mut old = old_waves.iter().filter(|w| w["left"]["turn"] == *turn);
        let fresh = t.waves.iter().filter(|w| w.left.turn == *turn);
        if fresh.clone().count() != old.clone().count()
            || !fresh.zip(&mut old).all(|(w, v)| {
                v["ours"] == w.ours
                    && [("left", &w.left), ("right", &w.right)]
                        .iter()
                        .all(|(side, b)| {
                            v[*side]["hero"] == b.hero
                                && v[*side]["board"].as_array().is_some_and(|cards| {
                                    cards.len() == b.board.len()
                                        && cards.iter().zip(&b.board).all(|(a, c)| {
                                            a["entityId"] == c.entity_id && a["cardId"] == c.card_id
                                        })
                                })
                        })
            })
        {
            continue;
        }
        let dst = &mut saved["stages"][&key];
        let src = serde_json::json!(stages);
        for field in ["recruit", "opening", "finish", "damage_taken", "effects"] {
            if dst[field].is_null() && !src[field].is_null() {
                dst[field] = src[field].clone();
                changed = true;
            }
        }
    }
    if saved["attacks"].as_array().map_or(0, Vec::len) < t.attacks.len() {
        saved["attacks"] = serde_json::json!(&t.attacks);
        changed = true;
    }
    changed
}
/// Every match with its decisions, newest first.
const RECORDED: &str = "FROM matches
    LEFT JOIN detailed USING(session,started) LEFT JOIN recordings USING(session,started)
    WHERE detailed.tape IS NOT NULL OR recordings.tape IS NOT NULL
    ORDER BY session DESC,started DESC LIMIT 60";
pub struct History(Connection, bool);
impl History {
    pub fn open(cache: &Path) -> Result<Self> {
        std::fs::create_dir_all(cache)?;
        Self::init(Connection::open(cache.join("matches.sqlite3"))?)
    }
    fn init(db: Connection) -> Result<Self> {
        db.busy_timeout(std::time::Duration::from_millis(500))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS matches(
        session TEXT, started TEXT, mode TEXT, place INTEGER, turn INTEGER, hero TEXT,
        build TEXT, board_turn INTEGER, PRIMARY KEY(session,started));
        CREATE TABLE IF NOT EXISTS detailed(session TEXT,started TEXT,tape TEXT,PRIMARY KEY(session,started));
        CREATE TABLE IF NOT EXISTS scanned(session TEXT,name TEXT,stamp TEXT,PRIMARY KEY(session,name));
        CREATE TABLE IF NOT EXISTS recordings(session TEXT,started TEXT,tape TEXT,PRIMARY KEY(session,started))",
        )?;
        Ok(Self(db, false))
    }
    pub fn take_review_request(&mut self) -> bool {
        std::mem::take(&mut self.1)
    }
    pub fn save(&mut self, path: &Path, records: &[Finish]) -> Result<usize> {
        if records.is_empty() {
            return Ok(0);
        }
        let session = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .unwrap_or("local");
        let before = self.0.total_changes();
        let tx = self.0.transaction()?;
        let mut count = 0;
        for r in records {
            if r.start.is_empty() || r.place < 1 {
                continue;
            }
            count+=tx.execute("INSERT INTO matches VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(session,started) DO NOTHING",
                params![session,r.start,r.mode,r.place,r.turn,r.hero,r.build,r.board_turn])?;
            // Correct games saved before the final leaderboard update arrived.
            tx.execute(
                "UPDATE matches SET place=? WHERE session=? AND started=? AND place<?",
                params![r.place, session, r.start, r.place],
            )?;
            if !r.tape.steps.is_empty() {
                let sql = if r.tape.engine.is_empty() {
                    "INSERT INTO recordings VALUES(?,?,?) ON CONFLICT(session,started) DO NOTHING"
                } else {
                    "INSERT INTO detailed VALUES(?,?,?) ON CONFLICT(session,started) DO UPDATE SET tape=CASE
                     WHEN json_array_length(detailed.tape,'$.attacks')>json_array_length(excluded.tape,'$.attacks')
                     THEN json_set(excluded.tape,'$.attacks',json_extract(detailed.tape,'$.attacks'))
                     ELSE excluded.tape END
                     WHERE json_array_length(excluded.tape,'$.steps')>json_array_length(detailed.tape,'$.steps')"
                };
                let changed = tx.execute(
                    sql,
                    params![session, r.start, serde_json::to_string(&r.tape)?],
                )?;
                if changed == 0 && !r.tape.engine.is_empty() {
                    // Backfill Tomb Turning only when the exact decision and hand
                    // entity match. Preserve the original advice and numeric precision.
                    for (i, step) in r.tape.steps.iter().enumerate() {
                        for (j, c) in step.state.hand.iter().enumerate() {
                            if c.restriction() != Some(crate::model::HandRestriction::DiesOnPlay)
                                || c.entity_id <= 0
                                || step.time.is_empty()
                                || c.card_id.is_empty()
                            {
                                continue;
                            }
                            tx.execute("UPDATE detailed SET tape=json_insert(tape,?1||'.handRestriction','diesOnPlay')
                                WHERE session=?2 AND started=?3
                                AND json_extract(tape,?4||'.time')=?5
                                AND json_extract(tape,?4||'.state.turn')=?6
                                AND json_extract(tape,?1||'.entityId')=?7
                                AND json_extract(tape,?1||'.cardId')=?8
                                AND json_type(tape,?1||'.handRestriction') IS NULL",
                                params![format!("$.steps[{i}].state.hand[{j}]"),session,r.start,
                                    format!("$.steps[{i}]"),step.time,step.state.turn,c.entity_id,c.card_id])?;
                        }
                    }
                    // Parse once per existing recording. Updating each card through
                    // json_set separately rewrote megabytes per combat in the live loop.
                    let original: String = tx.query_row(
                        "SELECT json_object('waves',COALESCE(tape->'$.waves',json('[]')),
                        'teams',COALESCE(tape->'$.teams',json('{}')),
                        'stages',COALESCE(tape->'$.stages',json('{}')),
                        'attacks',COALESCE(tape->'$.attacks',json('[]')))
                        FROM detailed WHERE session=? AND started=?",
                        params![session, r.start],
                        |row| row.get(0),
                    )?;
                    let mut saved: serde_json::Value = serde_json::from_str(&original)?;
                    if enrich_tape(&mut saved, &r.tape) {
                        tx.execute(
                            "UPDATE detailed SET tape=json_set(tape,'$.waves',json(?),'$.teams',json(?),'$.attacks',json(?),'$.stages',json(?))
                            WHERE session=? AND started=?",
                            params![saved["waves"].to_string(),saved["teams"].to_string(),saved["attacks"].to_string(),saved["stages"].to_string(),session,r.start],
                        )?;
                    }
                }
            }
        }
        tx.commit()?;
        self.1 |= self.0.total_changes() != before;
        Ok(count)
    }
    pub fn import(&mut self, path: &Path, cat: &Catalog) -> Result<usize> {
        self.scan(path, cat, false)
    }
    fn scan(&mut self, path: &Path, cat: &Catalog, changed_only: bool) -> Result<usize> {
        let meta = path.metadata()?;
        let session = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .unwrap_or("local");
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Power.log");
        // Raise the revision to read every remaining log once more after a parser fix.
        let stamp = format!("{}-{:?}-r3", meta.len(), meta.modified()?);
        if changed_only
            && self.0.query_row(
                "SELECT EXISTS(SELECT 1 FROM scanned WHERE session=? AND name=? AND stamp=?)",
                params![session, name, stamp],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Ok(0);
        }

        let mut p = Parser::default();
        p.recording = true;
        let mut lines = BufReader::new(File::open(path)?);
        let mut bytes = vec![];
        while lines.read_until(10, &mut bytes)? > 0 {
            p.feed(&String::from_utf8_lossy(&bytes), cat);
            bytes.clear();
        }
        let count = self.save(path, &p.completed)?;
        let after = path.metadata()?;
        if after.len() == meta.len() && after.modified()? == meta.modified()? {
            self.0.execute(
                "INSERT OR REPLACE INTO scanned VALUES(?,?,?)",
                params![session, name, stamp],
            )?;
        }
        Ok(count)
    }
    pub fn catch_up(&mut self, dir: &Path, cat: &Catalog) -> Result<usize> {
        let mut dirs = vec![dir.to_owned()];
        if dir.is_dir() {
            dirs.extend(
                std::fs::read_dir(dir)?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|d| d.is_dir()),
            );
        }
        dirs.sort();
        let mut count = 0;
        let mut failures = vec![];
        for d in dirs.into_iter().rev() {
            for name in ["Power_old.log", "Power.log"] {
                let path = d.join(name);
                if !path.is_file() {
                    continue;
                }
                if name == "Power.log"
                    && path
                        .metadata()?
                        .modified()?
                        .elapsed()
                        .is_ok_and(|age| age.as_secs() < 120)
                {
                    continue;
                }
                match self.scan(&path, cat, true) {
                    Ok(n) => count += n,
                    Err(e) => failures.push(format!("{} · {e}", path.display())),
                }
            }
        }
        anyhow::ensure!(failures.is_empty(), "{}", failures.join(", "));
        Ok(count)
    }
    /// The session and the time of every match, in the order of `recordings`.
    pub fn origins(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .0
            .prepare(&format!("SELECT session,started {RECORDED}"))?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn recordings(&self) -> Result<Vec<(String, crate::coach::Tape)>> {
        self.read_recordings(|raw| serde_json::from_str(raw))
    }
    pub(crate) fn combat_recordings(&self) -> Result<Vec<(String, crate::coach::Tape)>> {
        // Skip decisions and retain only the attached effects from each checkpoint.
        #[derive(serde::Deserialize, Default)]
        #[serde(default)]
        struct CombatOnly {
            stages: std::collections::BTreeMap<i32, Effects>,
            waves: Vec<crate::log::Wave>,
            teams: std::collections::BTreeMap<i32, [crate::log::Seen; 4]>,
            fights: std::collections::BTreeMap<i32, String>,
            attacks: Vec<crate::log::Attack>,
        }
        #[derive(serde::Deserialize, Default)]
        #[serde(default)]
        struct Effects {
            opening: Option<crate::log::Wave>,
            effects: std::collections::BTreeMap<String, Vec<crate::coach::Attachment>>,
        }
        self.read_recordings(|raw| {
            let t: CombatOnly = serde_json::from_str(raw)?;
            Ok(crate::coach::Tape {
                stages: t
                    .stages
                    .into_iter()
                    .map(|(turn, e)| {
                        (
                            turn,
                            crate::coach::CombatStages {
                                effects: e.effects,
                                opening: e.opening,
                                ..Default::default()
                            },
                        )
                    })
                    .collect(),
                waves: t.waves,
                teams: t.teams,
                fights: t.fights,
                attacks: t.attacks,
                ..Default::default()
            })
        })
    }
    fn read_recordings(
        &self,
        decode: impl Fn(&str) -> serde_json::Result<crate::coach::Tape>,
    ) -> Result<Vec<(String, crate::coach::Tape)>> {
        let mut stmt = self.0.prepare(&format!(
            "SELECT started,hero,place,COALESCE(detailed.tape,recordings.tape),session {RECORDED}"
        ))?;
        let mut rows = stmt.query([])?;
        let mut games = vec![];
        while let Some(r) = rows.next()? {
            let session: String = r.get(4)?;
            let time: String = r.get(0)?;
            let name = format!(
                "{} {} · #{} {}",
                session
                    .strip_prefix("Hearthstone_")
                    .and_then(|s| s.get(..10))
                    .unwrap_or("")
                    .replace('_', "-"),
                time.split('.').next().unwrap_or_default(),
                r.get::<_, i32>(2)?,
                r.get::<_, String>(1)?
            );
            let mut tape = decode(&r.get::<_, String>(3)?)?;
            tape.restore_effects();
            // Up to v0.44, moving a card inside the shop was saved as buying it.
            // Real purchases never have a position.
            tape.steps.retain(|s| s.action != "BUY" || s.position <= 0);
            games.push((name, tape));
        }
        Ok(games)
    }
    pub fn recent(&self) -> Result<Vec<Finish>> {
        let mut stmt=self.0.prepare("SELECT session,started,mode,place,turn,hero,build,board_turn FROM matches ORDER BY session DESC,started DESC LIMIT 30")?;
        let rows = stmt.query_map([], |r| {
            let session: String = r.get(0)?;
            let date = session
                .strip_prefix("Hearthstone_")
                .and_then(|x| x.get(..10))
                .unwrap_or("")
                .replace('_', "-");
            let time: String = r.get(1)?;
            Ok(Finish {
                tape: Default::default(),
                start: format!("{date} {}", time.split('.').next().unwrap_or_default()),
                mode: r.get(2)?,
                place: r.get(3)?,
                turn: r.get(4)?,
                hero: r.get(5)?,
                build: r.get(6)?,
                board_turn: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_and_rotated_logs() {
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        let mut r = Finish {
            start: "13:05:04.002".into(),
            place: 1,
            ..Default::default()
        };
        let path = Path::new("Hearthstone_2026_12_01_13_00_00/Power.log");
        assert_eq!(db.save(path, &[r.clone(), r.clone()]).unwrap(), 1);
        assert!(db.take_review_request());
        assert!(!db.take_review_request());
        assert_eq!(
            db.save(&path.with_file_name("Power_old.log"), &[r.clone()])
                .unwrap(),
            0
        );
        assert!(!db.take_review_request());
        r.start = "14:00:00.010".into();
        assert_eq!(db.save(path, &[r]).unwrap(), 1);
        let games = db.recent().unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].start, "2026-12-01 14:00:00");
    }

    #[test]
    fn origins_come_in_the_order_of_the_recordings() {
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        for (session, start, turns) in [
            ("Hearthstone_2026_12_01_13_00_00", "13:05:04.002", 1),
            ("Hearthstone_2026_12_02_13_00_00", "14:00:00.000", 3),
            ("Hearthstone_2026_12_02_13_00_00", "15:00:00.000", 2),
            // A match without decisions has no replay and no place in the list.
            ("Hearthstone_2026_12_03_13_00_00", "14:00:00.000", 0),
        ] {
            let mut r = Finish {
                start: start.into(),
                place: 1,
                ..Default::default()
            };
            r.tape.steps = vec![Default::default(); turns];
            db.save(&Path::new(session).join("Power.log"), &[r])
                .unwrap();
        }
        let origins = db.origins().unwrap();
        let steps = |t: &crate::coach::Tape| t.steps.len();
        let turns: Vec<_> = db
            .recordings()
            .unwrap()
            .iter()
            .map(|r| steps(&r.1))
            .collect();
        assert_eq!(turns, [2, 3, 1]);
        let short: Vec<_> = origins.iter().map(|(s, t)| (&s[20..22], &t[..2])).collect();
        assert_eq!(short, [("02", "15"), ("02", "14"), ("01", "13")]);
    }
    #[test]
    fn unopposed_board_can_complete_an_existing_recording() {
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        let path = Path::new("session/Power.log");
        let mut r = Finish {
            start: "10:00".into(),
            place: 1,
            ..Default::default()
        };
        r.tape.engine = "old".into();
        r.tape.steps.push(Default::default());
        let side = crate::log::Seen {
            turn: 1,
            hero: "Hero".into(),
            board: vec![Default::default()],
            ..Default::default()
        };
        r.tape.waves.push(crate::log::Wave {
            ours: true,
            left: side.clone(),
            right: side.clone(),
        });
        db.save(path, std::slice::from_ref(&r)).unwrap();
        let mut team = std::array::from_fn(|_| side.clone());
        team[1].unopposed = true;
        r.tape.teams.insert(1, team);
        db.save(path, &[r]).unwrap();
        assert!(db.recordings().unwrap()[0].1.teams[&1][1].unopposed);
    }
    #[test]
    fn stage_import_requires_matching_wave_order_and_preserves_history() {
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        let path = Path::new("session/Power.log");
        let mut r = Finish {
            start: "13:31".into(),
            place: 2,
            ..Default::default()
        };
        r.tape.engine = "old".into();
        r.tape.steps.push(Default::default());
        let mut wave = crate::log::Wave::default();
        wave.left.turn = 1;
        wave.right.turn = 1;
        wave.left.board.push(crate::model::Card {
            entity_id: 33,
            card_id: "test".into(),
            ..Default::default()
        });
        r.tape.waves.push(wave.clone());
        db.save(path, std::slice::from_ref(&r)).unwrap();
        r.tape.engine = "new".into();
        let stages = r.tape.stages.entry(1).or_default();
        stages.opening = Some(wave);
        stages.damage_taken = Some(6);
        r.tape.waves[0].left.board[0].entity_id = 34;
        db.save(path, std::slice::from_ref(&r)).unwrap();
        assert!(db.recordings().unwrap()[0].1.stages.is_empty());
        r.tape.waves[0].left.board[0].entity_id = 33;
        db.save(path, std::slice::from_ref(&r)).unwrap();
        r.tape.stages.get_mut(&1).unwrap().damage_taken = Some(7);
        db.save(path, &[r]).unwrap();
        let records = db.recordings().unwrap();
        assert_eq!(records[0].1.engine, "old");
        assert_eq!(records[0].1.stages[&1].damage_taken, Some(6));
    }
    #[test]
    fn combat_backfill_is_idempotent_and_rejects_changed_entities() {
        let mut b = crate::log::Seen {
            turn: 3,
            gems: (1, 1),
            board: vec![crate::model::Card {
                entity_id: 40,
                card_id: "card".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut old = serde_json::json!(&b);
        b.board[0].combat.extra_shields = 2;
        b.deity = Some(crate::model::Deity {
            dbid: 132532,
            remaining: 3,
            attack: 57,
            health: 40,
        });
        b.gems = (2, 7);
        b.board[0].entity_id = 42;
        assert!(!enrich_board(&mut old, &b));
        b.board[0].entity_id = 40;
        assert!(enrich_board(&mut old, &b));
        assert!(!enrich_board(&mut old, &b));
        let saved: crate::log::Seen = serde_json::from_value(old).unwrap();
        assert_eq!(saved.gems, (2, 7));
        assert_eq!(saved.deity, b.deity);
        assert_eq!(saved.board[0].combat.extra_shields, 2);
    }
    #[test]
    fn backfill_power_only_on_matching_turn_and_hero() {
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        let mut r = Finish {
            start: "13:00".into(),
            place: 1,
            ..Default::default()
        };
        let path = Path::new("session/Power.log");
        r.tape.engine = "old".into();
        r.tape.steps.push(Default::default());
        r.tape.waves.push(Default::default());
        r.tape.waves[0].left.board.push(Default::default());
        r.tape.teams.insert(5, Default::default());
        db.save(path, std::slice::from_ref(&r)).unwrap();
        r.tape.engine = "new".into();
        r.tape.waves[0].left.board[0].immune_while_attacking = Some(true);
        r.tape.waves[0].left.whelp = Some(9);
        r.tape.waves[0].left.power = Some(crate::model::FightPower::CopyAttack);
        r.tape.waves[0].left.board[0].combat.half = Some(99116);
        r.tape.waves[0]
            .left
            .secrets
            .push("TB_Bacon_Secrets_15".into());
        let boards = r.tape.teams.get_mut(&5).unwrap();
        boards[1].whelp = Some(5);
        boards[2].hero = "different".into();
        boards[2].whelp = Some(7);
        db.save(path, &[r]).unwrap();
        let saved = db.recordings().unwrap();
        let t = &saved[0].1;
        assert_eq!(t.engine, "old");
        assert_eq!(t.waves[0].left.board[0].immune_while_attacking, Some(true));
        assert_eq!(t.waves[0].left.whelp, Some(9));
        assert_eq!(
            t.waves[0].left.power,
            Some(crate::model::FightPower::CopyAttack)
        );
        assert_eq!(t.waves[0].left.board[0].combat.half, Some(99116));
        assert_eq!(t.waves[0].left.secrets, ["TB_Bacon_Secrets_15"]);
        assert_eq!(t.teams[&5][1].whelp, Some(5));
        assert_eq!(t.teams[&5][2].whelp, None);
    }
    #[test]
    fn tomb_turning_backfill_requires_the_original_entity_and_preserves_advice() {
        use crate::model::{Card, HandRestriction};
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        let path = Path::new("session/Power.log");
        let mut r = Finish {
            start: "12:01".into(),
            place: 1,
            ..Default::default()
        };
        r.tape.engine = "old".into();
        let mut step = crate::coach::Step {
            time: "12:03".into(),
            suggested: "historical".into(),
            ..Default::default()
        };
        step.state.turn = 10;
        step.state.hand = vec![Card {
            entity_id: 42,
            card_id: "test".into(),
            ..Default::default()
        }];
        r.tape.steps.push(step);
        db.save(path, std::slice::from_ref(&r)).unwrap();
        r.tape.steps[0].suggested = "new".into();
        r.tape.steps[0].state.hand[0].hand_restriction = Some(HandRestriction::DiesOnPlay);
        r.tape.steps[0].state.hand[0].entity_id = 43;
        db.save(path, std::slice::from_ref(&r)).unwrap();
        assert!(db.recordings().unwrap()[0].1.steps[0].state.hand[0].safe_to_play());
        r.tape.steps[0].state.hand[0].entity_id = 42;
        for _ in 0..2 {
            db.save(path, std::slice::from_ref(&r)).unwrap();
        }
        let games = db.recordings().unwrap();
        let saved = &games[0].1.steps[0];
        assert_eq!(saved.suggested, "historical");
        assert_eq!(
            saved.state.hand[0].restriction(),
            Some(HandRestriction::DiesOnPlay)
        );
    }
    #[test]
    fn cards_moved_inside_the_shop_are_not_purchases() {
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        let mut r = Finish {
            start: "12:01".into(),
            place: 1,
            ..Default::default()
        };
        r.tape.engine = "old".into();
        r.tape.steps = [("BUY", 0), ("BUY", 3), ("PLAY", 3)]
            .map(|(action, position)| crate::coach::Step {
                action: action.into(),
                position,
                ..Default::default()
            })
            .into();
        db.save(Path::new("session/Power.log"), &[r]).unwrap();
        let games = db.recordings().unwrap();
        let steps = &games[0].1.steps;
        let kept: Vec<_> = steps.iter().map(|s| (&*s.action, s.position)).collect();
        assert_eq!(kept, [("BUY", 0), ("PLAY", 3)]);
    }
    #[test]
    fn attack_backfill_preserves_original_advice_and_richer_timeline() {
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        let path = Path::new("session/Power.log");
        let mut r = Finish {
            start: "12:01".into(),
            place: 1,
            ..Default::default()
        };
        r.tape.engine = "old".into();
        r.tape.steps.push(Default::default());
        db.save(path, std::slice::from_ref(&r)).unwrap();
        db.0.execute("UPDATE detailed SET tape=json_set(json_remove(tape,'$.attacks'),'$.steps[0].score',json('1.23400000000000001234'))", [])
            .unwrap();
        r.tape.engine = "new".into();
        r.tape.attacks.push(crate::log::Attack {
            turn: 1,
            ..Default::default()
        });
        db.save(path, std::slice::from_ref(&r)).unwrap();
        let saved = db.recordings().unwrap();
        let original: String =
            db.0.query_row("SELECT tape->'$.steps[0].score' FROM detailed", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(original, "1.23400000000000001234");
        assert_eq!(saved[0].1.engine, "old");
        assert_eq!(saved[0].1.attacks.len(), 1);
        r.tape.attacks.clear();
        r.tape.steps.push(Default::default());
        db.save(path, &[r]).unwrap();
        let saved = db.recordings().unwrap();
        assert_eq!(saved[0].1.attacks.len(), 1);
        assert_eq!(saved[0].1.steps.len(), 2);
    }
    #[test]
    fn backfill_preserves_legacy_and_longer_tape() {
        let mut db = History::init(Connection::open_in_memory().unwrap()).unwrap();
        let path = Path::new("session/Power.log");
        let mut r = Finish {
            start: "13:14".into(),
            place: 3,
            ..Default::default()
        };
        r.tape.steps.push(Default::default());
        db.save(path, std::slice::from_ref(&r)).unwrap();
        r.tape.engine = "new".into();
        r.tape.steps.push(Default::default());
        assert_eq!(db.save(path, std::slice::from_ref(&r)).unwrap(), 0);
        r.tape.steps.pop();
        db.save(path, &[r]).unwrap();
        let games = db.recordings().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].1.steps.len(), 2);
        assert_eq!(
            db.0.query_row("SELECT COUNT(*) FROM recordings", [], |r| r
                .get::<_, i32>(0))
                .unwrap(),
            1
        );
    }
}
