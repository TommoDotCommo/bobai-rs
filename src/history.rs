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
pub struct History(Connection);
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
        Ok(Self(db))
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
        let tx = self.0.transaction()?;
        let mut count = 0;
        for r in records {
            if r.start.is_empty() || r.place < 1 {
                continue;
            }
            count+=tx.execute("INSERT INTO matches VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(session,started) DO NOTHING",
                params![session,r.start,r.mode,r.place,r.turn,r.hero,r.build,r.board_turn])?;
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
                tx.execute(
                    sql,
                    params![session, r.start, serde_json::to_string(&r.tape)?],
                )?;
                // Enrich older replays only when the original wave identity matches.
                let enrich = |base: String, b: &crate::log::Seen| -> Result<()> {
                    for (i, c) in b.board.iter().enumerate() {
                        for (key, value) in [
                            (
                                "immuneWhileAttacking",
                                c.immune_while_attacking.map(serde_json::Value::from),
                            ),
                            ("rituals", c.rituals.map(serde_json::Value::from)),
                            ("undeadBonus", c.undead_bonus.map(serde_json::Value::from)),
                        ] {
                            if let Some(n) = value {
                                tx.execute("UPDATE detailed SET tape=json_set(tape,?1,json(?2))
                                WHERE session=?3 AND started=?4 AND json_extract(tape,?5||'.turn')=?6
                                AND json_extract(tape,?5||'.hero')=?7 AND json_extract(tape,?8||'.entityId')=?9
                                AND json_extract(tape,?1) IS NULL",params![format!("{base}.board[{i}].{key}"),n.to_string(),session,r.start,base,b.turn,b.hero,format!("{base}.board[{i}]"),c.entity_id])?;
                            }
                        }
                    }
                    if !b.secrets.is_empty() {
                        tx.execute("UPDATE detailed SET tape=json_set(tape,?1||'.secrets',json(?2))
                            WHERE session=?3 AND started=?4 AND json_extract(tape,?1||'.hero')=?5
                            AND json_extract(tape,?1||'.turn')=?6 AND json_extract(tape,?1||'.secrets') IS NULL",
                            params![base,serde_json::to_string(&b.secrets)?,session,r.start,b.hero,b.turn])?;
                    }
                    if let Some(size) = b.whelp {
                        tx.execute("UPDATE detailed SET tape=json_set(tape,?1||'.whelp',?2)
                            WHERE session=?3 AND started=?4 AND json_extract(tape,?1||'.hero')=?5
                            AND json_extract(tape,?1||'.turn')=?6 AND json_extract(tape,?1||'.whelp') IS NULL",
                            params![base,size,session,r.start,b.hero,b.turn])?;
                    }
                    Ok(())
                };
                for (i, w) in r.tape.waves.iter().enumerate() {
                    enrich(format!("$.waves[{i}].left"), &w.left)?;
                    enrich(format!("$.waves[{i}].right"), &w.right)?;
                }
                for (turn, boards) in &r.tape.teams {
                    if boards.iter().any(|b| b.unopposed)
                        && boards
                            .iter()
                            .all(|b| b.turn == *turn && !b.board.is_empty())
                    {
                        tx.execute("UPDATE detailed SET tape=json_set(tape,?1,json(?2))
                            WHERE session=?3 AND started=?4 AND json_extract(tape,?1) IS NULL
                            AND EXISTS (SELECT 1 FROM json_each(tape,'$.waves') w
                              WHERE json_extract(w.value,'$.left.turn')=?5
                              AND json_extract(w.value,'$.left.hero')=?6 AND json_extract(w.value,'$.right.hero')=?7)",
                            params![format!("$.teams.\"{turn}\""),serde_json::to_string(boards)?,session,r.start,turn,boards[0].hero,boards[2].hero])?;
                    }
                    for (i, b) in boards.iter().enumerate() {
                        enrich(format!("$.teams.\"{turn}\"[{i}]"), b)?;
                    }
                }
                // Backfill the observed timeline without replacing historical advice.
                if !r.tape.attacks.is_empty() {
                    tx.execute("UPDATE detailed SET tape=json_set(tape,'$.attacks',json(?))
                        WHERE session=? AND started=? AND COALESCE(json_array_length(tape,'$.attacks'),0)<?",
                        params![serde_json::to_string(&r.tape.attacks)?,session,r.start,r.tape.attacks.len()])?;
                }
            }
        }
        tx.commit()?;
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
        let stamp = format!("{}-{:?}", meta.len(), meta.modified()?);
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
    pub fn recordings(&self) -> Result<Vec<(String, crate::coach::Tape)>> {
        let mut stmt=self.0.prepare("SELECT started,hero,place,COALESCE(detailed.tape,recordings.tape),session FROM matches
        LEFT JOIN detailed USING(session,started) LEFT JOIN recordings USING(session,started)
        WHERE detailed.tape IS NOT NULL OR recordings.tape IS NOT NULL ORDER BY session DESC,started DESC LIMIT 60")?;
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
            games.push((name, serde_json::from_str(&r.get::<_, String>(3)?)?));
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
        assert_eq!(
            db.save(&path.with_file_name("Power_old.log"), &[r.clone()])
                .unwrap(),
            0
        );
        r.start = "14:00:00.010".into();
        assert_eq!(db.save(path, &[r]).unwrap(), 1);
        let games = db.recent().unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].start, "2026-12-01 14:00:00");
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
        assert_eq!(t.waves[0].left.secrets, ["TB_Bacon_Secrets_15"]);
        assert_eq!(t.teams[&5][1].whelp, Some(5));
        assert_eq!(t.teams[&5][2].whelp, None);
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
        db.0.execute("UPDATE detailed SET tape=json_remove(tape,'$.attacks')", [])
            .unwrap();
        r.tape.engine = "new".into();
        r.tape.attacks.push(crate::log::Attack {
            turn: 1,
            ..Default::default()
        });
        db.save(path, std::slice::from_ref(&r)).unwrap();
        let saved = db.recordings().unwrap();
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
