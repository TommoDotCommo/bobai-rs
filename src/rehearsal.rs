//! Plays a recorded game again, line by line, at its own pace.
//!
//! The overlay reads a rehearsal the way it reads Hearthstone: from a log that
//! grows while the game goes on. Nothing in here knows about windows, so the
//! same player also checks a whole game faster than anyone could watch it.
use crate::{
    cues::Mark,
    log::{Pace, Parser},
    model::{Card, Catalog, State},
    moment::{since, stamp},
    table::Spot,
    view::{Follow, Hold, View, live_view},
};
use anyhow::{Result, bail};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, BufWriter, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

/// A place in the game to jump to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stop {
    /// Zero while heroes are being chosen.
    pub turn: i32,
    pub fight: bool,
    /// Seconds since the game began.
    pub at: f64,
}
/// One Battlegrounds game inside a log.
#[derive(Clone, Debug, Default)]
pub struct Game {
    pub path: PathBuf,
    /// When it began, as the log writes it. Saved matches carry the same time.
    pub started: String,
    /// Every shop and every fight, in order.
    pub marks: Vec<Stop>,
    /// In seconds.
    pub length: f64,
    /// The time of day it began, in seconds.
    first: f64,
    /// Its place in the log.
    from: u64,
    to: u64,
}
impl Game {
    /// The session folder it was recorded in.
    pub fn session(&self) -> &str {
        let folder = self.path.parent().and_then(Path::file_name);
        folder.and_then(|s| s.to_str()).unwrap_or("local")
    }
    /// The shop or fight on screen at this moment.
    pub fn mark(&self, at: f64) -> Stop {
        let past = self.marks.iter().take_while(|m| m.at <= at + 0.001);
        past.last().copied().unwrap_or_default()
    }
    /// The next or previous shop. A step back first returns to the start of
    /// the turn on screen, like the button of a music player.
    pub fn shop(&self, at: f64, forward: bool) -> f64 {
        let mut shops = self.marks.iter().filter(|m| !m.fight).map(|m| m.at);
        if forward {
            shops.find(|t| *t > at + 0.5).unwrap_or(self.length)
        } else {
            shops.rfind(|t| *t < at - 3.).unwrap_or(0.)
        }
    }
    /// When the shop of a turn opens.
    pub fn turn(&self, turn: i32) -> Option<f64> {
        let shop = self.marks.iter().find(|m| m.turn == turn && !m.fight);
        shop.map(|m| m.at)
    }
    pub fn turns(&self) -> i32 {
        self.marks.last().map_or(0, |m| m.turn)
    }
}
fn has(line: &[u8], part: &str) -> bool {
    line.windows(part.len()).any(|w| w == part.as_bytes())
}
/// The number behind this part of the line.
fn number(line: &[u8], part: &str) -> Option<i32> {
    let text = std::str::from_utf8(line).ok()?;
    let (_, rest) = text.split_once(part)?;
    rest.split_whitespace().next()?.parse().ok()
}
/// Every Battlegrounds game in a log.
pub fn games(path: &Path) -> Result<Vec<Game>> {
    const PHASE: &str = "Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=";
    const TURN: &str = "Entity=GameEntity tag=TURN value=";
    let mut input = BufReader::with_capacity(1 << 20, File::open(path)?);
    let mut found: Vec<(Game, bool)> = vec![];
    let mut line = vec![];
    let mut offset = 0;
    let mut turn = 0;
    loop {
        line.clear();
        let size = input.read_until(b'\n', &mut line)? as u64;
        // A log can stop in the middle of a line.
        if size == 0 || line.last() != Some(&b'\n') {
            break;
        }
        let time = line.get(..18).and_then(|l| std::str::from_utf8(l).ok());
        let time = time.and_then(stamp);
        let rest = line.get(19..).unwrap_or_default();
        let state = rest.starts_with(b"GameState.");
        if state && has(rest, "DebugPrintPower() - CREATE_GAME") {
            turn = 0;
            let mut game = Game {
                path: path.into(),
                first: time.unwrap_or_default(),
                from: offset,
                ..Default::default()
            };
            let text = String::from_utf8_lossy(&line);
            game.started = text.split_whitespace().nth(1).unwrap_or("").into();
            game.marks.push(Stop::default());
            found.push((game, false));
        }
        if let Some((game, battlegrounds)) = found.last_mut() {
            let at = time.map_or(0., |t| since(game.first, t)).max(game.length);
            game.length = at;
            game.to = offset + size;
            if state && has(rest, "GameType=") {
                *battlegrounds = has(rest, "GameType=GT_BATTLEGROUNDS");
            } else if has(rest, "Entity=GameEntity tag=") {
                if let Some(n) = number(rest, TURN).filter(|_| state) {
                    turn = (n + 1) / 2;
                    // The first shop follows no fight.
                    if n == 1 {
                        game.marks.push(Stop {
                            turn,
                            at,
                            ..Default::default()
                        });
                    }
                }
                // The game has decided the fight long before the player sees it.
                // What opens the shop is the end of the animation.
                let fight = number(rest, PHASE).filter(|_| !state).map(|n| n == 1);
                if let Some(fight) = fight.filter(|f| *f || turn > 1) {
                    let turn = if fight {
                        game.marks.last().map_or(1, |m| m.turn)
                    } else {
                        turn
                    };
                    game.marks.push(Stop { turn, fight, at });
                }
            }
        }
        offset += size;
    }
    Ok(found
        .into_iter()
        .filter(|(g, battlegrounds)| *battlegrounds && g.marks.len() > 1)
        .map(|(g, _)| g)
        .collect())
}

/// The logs of one session, in the order they were written.
fn written(session: &Path) -> Vec<PathBuf> {
    let names = ["Power_old.log", "Power.log"].map(|n| session.join(n));
    names.into_iter().filter(|p| p.is_file()).collect()
}
/// The folder of a session, as long as Hearthstone keeps its log.
pub fn kept(logs: &Path, session: &str) -> Option<PathBuf> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let folder = logs.join(session);
    (!session.is_empty() && session.chars().all(plain) && !written(&folder).is_empty())
        .then_some(folder)
}
/// One game out of a log, a session or all sessions: the one that began at
/// this time, or else the last one.
pub fn find(path: &Path, started: Option<&str>) -> Result<Game> {
    let mut files = vec![path.to_owned()];
    if path.is_dir() {
        files = written(path);
        if files.is_empty() {
            let folders = fs::read_dir(path)?.flatten().map(|f| f.path());
            let mut folders: Vec<_> = folders.filter(|f| f.is_dir()).collect();
            // Their names begin with the date.
            folders.sort();
            files = folders.iter().flat_map(|f| written(f)).collect();
        }
    }
    for file in files.iter().rev() {
        let mut found = games(file)?;
        let at = match started {
            Some(time) => found.iter().position(|g| g.started == time),
            None => found.len().checked_sub(1),
        };
        if let Some(at) = at {
            return Ok(found.swap_remove(at));
        }
    }
    bail!("Hearthstone has no log of this game any more. It keeps only the last sessions.")
}

/// The lines of one game with the moment each was written.
struct Lines {
    input: BufReader<File>,
    first: f64,
    left: u64,
    at: f64,
    line: Vec<u8>,
}
impl Lines {
    fn new(game: &Game) -> Result<Self> {
        let mut file = File::open(&game.path)?;
        file.seek(SeekFrom::Start(game.from))?;
        let mut out = Self {
            input: BufReader::with_capacity(1 << 20, file),
            first: game.first,
            left: game.to - game.from,
            at: 0.,
            line: vec![],
        };
        out.fetch()?;
        Ok(out)
    }
    /// Reads the next line. An empty one means the game is over.
    fn fetch(&mut self) -> Result<()> {
        self.line.clear();
        if self.left > 0 {
            let size = self.input.read_until(b'\n', &mut self.line)? as u64;
            self.left = self.left.saturating_sub(size.max(1));
            let time = self
                .line
                .get(..18)
                .and_then(|l| std::str::from_utf8(l).ok());
            if let Some(t) = time.and_then(stamp) {
                self.at = since(self.first, t).max(self.at);
            }
        }
        Ok(())
    }
    /// Hands over every line written up to this moment.
    fn until(&mut self, at: f64, mut take: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        while !self.line.is_empty() && self.at <= at {
            take(&self.line)?;
            self.fetch()?;
        }
        Ok(())
    }
    /// When the next line is due.
    fn next(&self) -> Option<f64> {
        (!self.line.is_empty()).then_some(self.at)
    }
}

/// Writes a growing log for the overlay to follow.
pub struct Player {
    pub game: Game,
    pub speed: f64,
    pub paused: bool,
    at: f64,
    lines: Lines,
    log: PathBuf,
    out: File,
    touched: Instant,
}
impl Player {
    pub const SPEEDS: [f64; 4] = [1., 2., 4., 8.];
    /// The log goes into this folder, which belongs to the player.
    pub fn new(game: Game, folder: &Path) -> Result<Self> {
        fs::create_dir_all(folder)?;
        let log = folder.join("Power.log");
        Ok(Self {
            lines: Lines::new(&game)?,
            out: File::create(&log)?,
            log,
            game,
            speed: 1.,
            paused: false,
            at: 0.,
            touched: Instant::now(),
        })
    }
    /// The file the overlay reads.
    pub fn log(&self) -> &Path {
        &self.log
    }
    /// Seconds since the game began.
    pub fn at(&self) -> f64 {
        self.at
    }
    pub fn over(&self) -> bool {
        self.lines.next().is_none()
    }
    /// What a clock on the wall showed at this moment of the game.
    pub fn clock(&self) -> f64 {
        (self.game.first + self.at) % 86_400.
    }
    /// Writes every line up to this moment and shows each to `see`.
    fn write(&mut self, to: f64, see: &mut dyn FnMut(&str)) -> Result<()> {
        self.at = to.min(self.game.length);
        let mut out = BufWriter::with_capacity(1 << 20, &self.out);
        let mut fresh = false;
        self.lines.until(self.at, |line| {
            fresh = true;
            see(&String::from_utf8_lossy(line));
            Ok(out.write_all(line)?)
        })?;
        out.flush()?;
        // A log nobody writes to means that no game is on.
        if fresh {
            self.touched = Instant::now();
        } else if self.touched.elapsed() >= Duration::from_secs(30) {
            self.touched = Instant::now();
            self.out.set_modified(SystemTime::now())?;
        }
        Ok(())
    }
    /// Lets this much real time go by.
    pub fn tick(&mut self, seconds: f64, see: &mut dyn FnMut(&str)) -> Result<()> {
        let step = if self.paused {
            0.
        } else {
            seconds * self.speed
        };
        self.write(self.at + step, see)
    }
    /// Goes to another moment. Going back means starting over: `restart` runs
    /// before the first line comes again.
    pub fn seek(
        &mut self,
        to: f64,
        restart: impl FnOnce(),
        see: &mut dyn FnMut(&str),
    ) -> Result<()> {
        let to = to.clamp(0., self.game.length);
        if to < self.at {
            restart();
            // A log that gets shorter makes its reader start again.
            self.out.set_len(0)?;
            self.out.seek(SeekFrom::Start(0))?;
            self.lines = Lines::new(&self.game)?;
        }
        self.write(to, see)
    }
}
impl Drop for Player {
    /// Other players' names are in there. It goes when the rehearsal ends.
    fn drop(&mut self) {
        let _ = self.out.set_len(0);
        let _ = fs::remove_file(&self.log);
        // Only an empty folder goes with it.
        let _ = self.log.parent().map(fs::remove_dir);
    }
}

/// The table as the player sees it.
///
/// The log has two voices. The server decides a whole fight at once, and the
/// game then acts it out line by line. This reader follows the second voice and
/// asks the first one only for what is never acted out, such as the choices.
#[derive(Default)]
pub struct Screen {
    parser: Parser,
    /// The kind of game and its players. They come before the first act.
    game: Vec<String>,
    /// Choices the server has sent, and the act after which they appear.
    offer: (i32, Vec<String>),
    act: i32,
    /// Who is attacking whom at this moment.
    pub attack: Option<(i32, Option<i32>)>,
}
impl Screen {
    pub fn feed(&mut self, line: &str, cat: &Catalog) {
        if let Some((head, rest)) = line.split_once("PowerTaskList.DebugPrintPower()") {
            if !self.game.is_empty() && rest.contains("FULL_ENTITY") {
                for line in std::mem::take(&mut self.game) {
                    self.parser.feed(&line, cat);
                }
            }
            let id = |tag| {
                let entity = rest.split_once(tag)?.0;
                number(entity.as_bytes(), " id=")
            };
            if let Some(id) = id(" tag=ATTACKING value=1") {
                self.attack = Some((id, None));
            } else if let Some(id) = id(" tag=DEFENDING value=1") {
                self.attack = self.attack.map(|(who, _)| (who, Some(id)));
            } else if rest.contains(" tag=ATTACKING value=0") {
                self.attack = None;
            }
            let line = format!("{head}GameState.DebugPrintPower(){rest}");
            self.parser.feed(&line, cat);
            // Cards lie on the table whether they can be played yet or not.
            self.parser.ready = true;
            self.parser.follow_clock(&line);
            if rest.contains("Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0") {
                self.parser.open_clock(&line);
            }
        } else if line.contains("GameState.DebugPrintGame()") {
            self.game.push(line.into());
        } else if line.contains("GameState.SendChoices()") {
            // Some offers are answered before anybody sees them.
            self.offer.1.clear();
            self.parser.feed(line, cat);
        } else if line.contains("GameState.DebugPrintEntityChoices()") {
            if let Some(act) = number(line.as_bytes(), " TaskList=") {
                self.offer = (act, vec![]);
            }
            if self.act < self.offer.0 {
                self.offer.1.push(line.into());
            } else {
                self.parser.feed(line, cat);
            }
        } else if let Some(act) = number(line.as_bytes(), "() - m_currentTaskList=") {
            self.act = act;
            if act >= self.offer.0 {
                for line in std::mem::take(&mut self.offer.1) {
                    self.parser.feed(&line, cat);
                }
            }
        } else if !line.contains("GameState.DebugPrintPower()") {
            self.parser.feed(line, cat);
            self.parser.follow_clock(line);
        }
    }
    pub fn state(&self, cat: &Catalog) -> Option<State> {
        let mut s = self.parser.snapshot(cat)?;
        // The game lists the possible moves before it acts out the new shop.
        if s.phase == "unknown" && s.turn > 0 && !s.alternate {
            s.phase = "recruit".into();
        }
        Some(s)
    }
    pub fn changes(&self) -> u64 {
        self.parser.changes
    }
    /// Seconds until the shop closes, as far as the log says.
    pub fn left(&self, now: f64) -> Option<f64> {
        self.parser.clock.left(now)
    }
    /// The hero on the other side of the next fight, or of this one.
    pub fn rival(&self, s: &State, cat: &Catalog) -> Option<Card> {
        let lobby = self.parser.lobby(cat);
        lobby.into_iter().find(|r| r.1 == s.next).map(|r| r.2)
    }
}

/// One time the overlay had something new to show.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub at: f64,
    /// Seconds it took to work out.
    pub took: f64,
    /// Seconds from the first line of the change until the answer was there.
    pub delay: f64,
    pub turn: i32,
    /// "pick", "recruit" or "combat", and empty between games.
    pub phase: String,
    pub advice: String,
    /// Changes when the player could do something else than before.
    pub table: String,
}
/// The panel and the screen were not in the same place.
#[derive(Clone, Debug, Default)]
pub struct Apart {
    pub at: f64,
    pub long: f64,
    pub panel: String,
    pub screen: String,
}
/// Marks lay on a place where the screen had another card, or none.
#[derive(Clone, Debug, Default)]
pub struct Amiss {
    pub at: f64,
    pub long: f64,
    pub turn: i32,
    pub fight: bool,
    /// No card at all was there.
    pub empty: bool,
}
/// Which card lies where, for every zone that can carry a mark.
type Layout = [Vec<i32>; 6];
fn layout(s: &State) -> Layout {
    let ids = |zone: &[Card]| zone.iter().map(|c| c.entity_id).collect::<Vec<_>>();
    let top = if s.phase == "combat" {
        &s.opponent_board
    } else {
        &s.shop
    };
    let offer = ids(&s.choices);
    [
        ids(top),
        ids(&s.board),
        ids(&s.hand),
        offer.clone(),
        offer.clone(),
        offer,
    ]
}
/// The zone and place of every mark on a card.
fn spots(v: &View) -> Vec<(usize, usize)> {
    let rings = v.cues.iter().filter_map(|c| match c.mark {
        Mark::Ring(Spot::Card { zone, slot, .. }, _) => Some((zone, slot as usize)),
        _ => None,
    });
    let badges = v.badges.iter().map(|b| (b.zone, b.slot as usize));
    rings.chain(badges).collect()
}
/// What a whole game looks like from the panel.
pub struct Checked {
    pub amiss: Vec<Amiss>,
    pub looks: Vec<Look>,
    /// Seconds from every opening shop to the first advice in it.
    pub openings: Vec<(i32, f64)>,
    /// Shops that never had any advice.
    pub silent: Vec<i32>,
    /// Advice that changed although nothing on the table did.
    pub restless: Vec<(Look, String)>,
    pub apart: Vec<Apart>,
    /// How long the panel was empty between two moves in the same shop.
    pub blinks: Vec<f64>,
}
/// Plays a game through the reader as the overlay would, without waiting.
/// Thinking takes as long as it really does.
pub fn check(game: &Game, cat: &Catalog) -> Result<Checked> {
    let mut lines = Lines::new(game)?;
    let mut p = Parser::default();
    let mut screen = Screen::default();
    let mut pace = Pace::default();
    let start = Instant::now();
    let look = Pace::LOOK.as_secs_f64();
    let mut marks: (Layout, Vec<(usize, usize)>) = Default::default();
    let mut lies = Layout::default();
    let mut out = Checked {
        amiss: vec![],
        looks: vec![],
        openings: vec![],
        silent: vec![],
        restless: vec![],
        apart: vec![],
        blinks: vec![],
    };
    let mut panel = String::new();
    let mut seen = (0, String::new());
    let mut hold = Hold::default();
    let mut follow = Follow::default();
    let (mut now, mut since) = (0., None);
    loop {
        let before = (p.changes, p.completed.len());
        lines.until(now, |line| {
            let line = String::from_utf8_lossy(line);
            p.feed_live(&line, cat);
            screen.feed(&line, cat);
            Ok(())
        })?;
        let changed = before != (p.changes, p.completed.len());
        if changed {
            since.get_or_insert(now);
        }
        let time = start + Duration::from_secs_f64(now);
        if pace.ready(changed, p.fighting(), time) || hold.stale(time) {
            let clock = Instant::now();
            let v = live_view(&p, cat, false, None, None);
            let held = hold.instead(p.games, &v, time);
            hold.keep(p.games, &v);
            follow.keep(p.games, &v);
            let v = held.unwrap_or(v);
            let took = clock.elapsed().as_secs_f64();
            now += took;
            let s = p.displayed_state(cat).unwrap_or_default();
            // While a move is worked on, the panel keeps its last advice.
            let phase = if v.between { "recruit" } else { &s.phase };
            panel = format!("turn {} {phase}", s.turn);
            let ids = |zone: &[Card]| zone.iter().map(|c| c.entity_id).collect::<Vec<_>>();
            marks = (layout(&s), spots(&v));
            let mut board = ids(&s.board);
            board.sort_unstable();
            let next = Look {
                at: now,
                took,
                delay: now - since.take().unwrap_or(now),
                turn: s.turn,
                phase: s.phase.clone(),
                advice: v.plan.first().map_or_else(String::new, |a| a.text.clone()),
                table: format!(
                    "{} {} {} {} {board:?} {:?} {:?} {:?}",
                    s.phase,
                    s.turn,
                    s.gold,
                    s.tavern_tier,
                    ids(&s.hand),
                    ids(&s.shop),
                    ids(&s.choices)
                ),
            };
            if let Some(last) = out.looks.last()
                && last.table == next.table
                && last.advice != next.advice
                && !last.advice.is_empty()
            {
                out.restless.push((next.clone(), last.advice.clone()));
            }
            out.looks.push(next);
        }
        if let Some(v) = follow.moved(&p, cat, time) {
            marks = (
                layout(&p.screen().snapshot(cat).unwrap_or_default()),
                spots(&v),
            );
        }
        if seen.0 != screen.changes() {
            let s = screen.state(cat).unwrap_or_default();
            seen = (screen.changes(), format!("turn {} {}", s.turn, s.phase));
            lies = layout(&s);
        }
        let there = |l: &Layout, (zone, slot): (usize, usize)| {
            l[zone.min(5)].get(slot.wrapping_sub(1)).copied()
        };
        let wrong = (marks.1.iter())
            .map(|m| (there(&marks.0, *m), there(&lies, *m)))
            .find(|(a, b)| a != b);
        let state = wrong.map(|(_, b)| b.is_none());
        let open = out.amiss.last_mut().filter(|a| a.long == 0.);
        if open.as_ref().map(|a| a.empty) != state {
            if let Some(a) = open {
                a.long = (now - a.at).max(0.001);
            }
            if let Some(empty) = state {
                let fight = panel.ends_with("combat");
                let turn = game.mark(now).turn;
                out.amiss.push(Amiss {
                    at: now,
                    long: 0.,
                    turn,
                    fight,
                    empty,
                });
            }
        }
        let open = out.apart.last_mut().filter(|a| a.long == 0.);
        match open {
            Some(a) if a.panel == panel && a.screen == seen.1 => {}
            open => {
                if let Some(a) = open {
                    a.long = now - a.at;
                }
                if seen.1 != panel {
                    out.apart.push(Apart {
                        at: now,
                        long: 0.,
                        panel: panel.clone(),
                        screen: seen.1.clone(),
                    });
                }
            }
        }
        now += look;
        if since.is_some() || hold.waiting() || follow.waiting(&p) {
            continue;
        }
        // Nothing to wait for: go on where something happens.
        match lines.next() {
            Some(at) => now = now.max(at),
            None => break,
        }
    }
    for l in out.looks.windows(3) {
        let [a, b, c] = l else { continue };
        let empty = |l: &Look| l.advice.is_empty() && l.phase != "combat";
        if a.turn == c.turn && !empty(a) && empty(b) && a.phase != "combat" {
            let end = out.looks.iter().find(|l| l.at > b.at && !empty(l));
            out.blinks.push(end.map_or(0., |l| l.at) - b.at);
        }
    }
    for m in game.marks.iter().filter(|m| m.turn > 0 && !m.fight) {
        let first = (out.looks.iter())
            .filter(|l| l.at >= m.at)
            .find(|l| l.turn == m.turn && !l.advice.is_empty());
        match first {
            Some(l) => out.openings.push((m.turn, l.at - m.at)),
            None => out.silent.push(m.turn),
        }
    }
    Ok(out)
}
