//! Incremental GameState reader. Ignore duplicate PowerTaskList events.
use crate::model::*;
use anyhow::Result;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
#[derive(Clone, Default)]
struct Entity {
    id: i32,
    key: String,
    tags: HashMap<String, String>,
}
impl Entity {
    fn s(&self, k: &str) -> &str {
        self.tags.get(k).map_or("", String::as_str)
    }
    fn n(&self, k: &str) -> i32 {
        int(self.s(k))
    }
    fn yes(&self, k: &str) -> bool {
        self.n(k) > 0
    }
    fn hp(&self) -> i32 {
        self.n("HEALTH") - self.n("DAMAGE")
    }
    fn gems(&self) -> Gems {
        (
            1 + self.n("BACON_BLOODGEMBUFFATKVALUE"),
            1 + self.n("BACON_BLOODGEMBUFFHEALTHVALUE"),
        )
    }
}
fn int(s: &str) -> i32 {
    s.parse().unwrap_or(0)
}
fn field<'a>(s: &'a str, k: &str) -> &'a str {
    s.split_once(k)
        .map_or("", |(_, v)| v.split(' ').next().unwrap_or(""))
}
#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Seen {
    // A Combat Lab assumption only. Never restored into a live forecast.
    #[serde(skip)]
    pub creation: Option<Box<Card>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reanimation: Option<Box<Card>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deity: Option<Deity>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unopposed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whelp: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<FightPower>,
    pub turn: i32,
    pub hero: String,
    pub tier: i32,
    pub board: Vec<Card>,
    pub gems: Gems,
    /// Set while planning for a fight that comes after this sighting. Recorded
    /// boards never have it.
    #[serde(skip)]
    pub drift: Option<crate::drift::Drift>,
}
#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Wave {
    pub ours: bool,
    pub left: Seen,
    pub right: Seen,
}
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Attack {
    pub turn: i32,
    pub wave: usize,
    pub ours: bool,
    pub friendly: bool,
    pub attacker: String,
    pub defender: String,
    pub after: Option<(i32, i32)>,
}
struct PositionCache {
    inputs: Vec<u8>,
    result: Option<crate::combat::Placement>,
}
#[derive(Default)]
pub struct Parser {
    position_cache: std::sync::Mutex<Option<PositionCache>>,
    entities: BTreeMap<i32, Entity>,
    players: BTreeMap<i32, i32>,
    names: HashMap<String, i32>,
    combat_aliases: HashMap<String, i32>,
    game: i32,
    kind: String,
    current: i32,
    /// The game has said what can be done now.
    pub(crate) ready: bool,
    picking: bool,
    choices: Vec<i32>,
    usable: HashMap<i32, i32>,
    blocked: HashMap<i32, HandRestriction>,
    source: i32,
    targets: HashMap<i32, Vec<i32>>,
    shop_tribes: std::collections::BTreeSet<String>,
    recruit_boards: BTreeMap<i32, Vec<Card>>,
    pub scouted: HashMap<i32, Seen>,
    pub prior: HashMap<i32, Seen>,
    pub ally: Option<Seen>,
    /// Live snapshot from Duos Link. Never recorded as an observed board.
    pub linked: Option<crate::link::Live>,
    pub wave: Option<Wave>,
    // Server state can be a whole combat ahead of the on-screen animation.
    playback: Option<State>,
    animating: bool,
    /// The first shop is ready, but the player still watches the heroes arrive.
    arriving: bool,
    /// The server has made an offer, and the game still works on something else.
    offering: bool,
    /// The same fight as the game acts it out, one blow at a time.
    acted: Option<Box<Parser>>,
    opening: Option<Wave>,
    second: Option<Wave>,
    wave_key: (i32, i32, i32),
    pub history: Vec<Wave>,
    pub teams: BTreeMap<i32, [Seen; 4]>,
    first_boards: [Vec<(i32, Seen)>; 2],
    pub results: Vec<(String, i32, i32, String)>,
    pub recording: bool,
    last_tavern_spell: Option<String>,
    oil: i32,
    investment: (i32, i32),
    options: HashMap<i32, (i32, String)>,
    tape: crate::coach::Tape,
    attacking: Option<i32>,
    exchange: Option<(i32, i32)>,
    fight_start: Option<(i32, i32, i32)>,
    starting_turn: Option<i32>,
    started: String,
    pub completed: Vec<crate::history::Finish>,
    finished: bool,
    pub changes: u64,
    pub games: u32,
    /// Only the live tail keeps this. It starts when the shop is on screen.
    pub clock: crate::moment::Clock,
}
impl Parser {
    pub fn displayed_state(&self, cat: &Catalog) -> Option<State> {
        if self.animating
            && let Some(state) = &self.playback
        {
            return Some(state.clone());
        }
        self.snapshot(cat)
    }
    /// The cards to choose from are known, but not on the table yet.
    pub fn early(&self) -> bool {
        self.arriving || self.offering
    }
    /// The table on screen. Its health and its minions change when the player
    /// sees it, not when the server has decided the fight.
    pub fn screen(&self) -> &Parser {
        self.acted.as_deref().unwrap_or(self)
    }
    /// A copy that follows a fight on screen. The dead stay behind.
    fn follower(&self) -> Self {
        let there = |e: &&Entity| !matches!(e.s("ZONE"), "GRAVEYARD" | "REMOVEDFROMGAME");
        let entities = self.entities.values().filter(there);
        Self {
            entities: entities.map(|e| (e.id, e.clone())).collect(),
            players: self.players.clone(),
            names: self.names.clone(),
            combat_aliases: self.combat_aliases.clone(),
            game: self.game,
            kind: self.kind.clone(),
            ..Default::default()
        }
    }
    pub fn displayed_wave(&self) -> Option<&Wave> {
        self.opening.as_ref()
    }
    pub fn second_wave(&self) -> Option<&Wave> {
        self.second.as_ref()
    }
    fn clear_playback(&mut self) {
        self.animating = false;
        self.playback = None;
        self.acted = None;
        self.opening = None;
        self.second = None;
    }
    /// Only the live tail consumes playback markers. Never apply a second
    /// copy of GameState entity mutations or change recording boundaries.
    pub fn feed_live(&mut self, line: &str, cat: &Catalog) {
        const PHASE: &str = "TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=";
        const VISIT: &str = "TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=1";
        const FIRST: &str = "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_ACTION";
        if let Some((time, msg)) = line.split_once("PowerTaskList.DebugPrintPower() - ") {
            if self.arriving && msg.trim() == FIRST {
                self.arriving = false;
                self.changes += 1;
            }
            if let Some(acted) = self.acted.as_mut().filter(|_| self.animating) {
                let line = format!("{time}GameState.DebugPrintPower() - {msg}");
                acted.feed(&line, cat);
            }
            if let Some(val) = msg.trim().strip_prefix(PHASE) {
                self.animating = val.trim() == "1";
                if !self.animating {
                    self.clear_playback();
                    self.open_clock(line);
                }
                self.changes += 1;
            } else if self.animating && msg.trim().starts_with(VISIT) {
                // The Timewarped Tavern opens before the fight is over for the
                // server, and the player chooses there for up to half a minute.
                self.clear_playback();
                self.changes += 1;
            } else if self.animating
                && let Some((label, result)) = msg
                    .trim()
                    .strip_prefix("TAG_CHANGE Entity=")
                    .and_then(|line| line.split_once(" tag=PLAYSTATE value="))
                && matches!(result, "WON" | "LOST" | "CONCEDED" | "DISCONNECTED")
                && self
                    .local()
                    .is_some_and(|(_, player)| self.reference(label) == player.id)
            {
                // Game-ending rounds may have no phase-off event.
                self.clear_playback();
                self.changes += 1;
            }
            return;
        }
        if let Some((_, msg)) = line.split_once("ChoiceCardMgr.WaitThenShowChoices() - ") {
            let wait = msg.contains(" WAIT ");
            if wait || msg.trim_end().ends_with(" BEGIN") {
                self.changes += u64::from(self.offering != wait);
                self.offering = wait;
            }
            return;
        }
        if line.contains("GameState.SendChoices()") {
            self.offering = false;
        }
        let waiting = self.opening.is_none();
        self.feed(line, cat);
        self.follow_clock(line);
        if line.trim_end().ends_with(FIRST) {
            self.arriving = self.turn() == 1;
        }
        if line.contains("GameState.SendOption()") {
            self.arriving = false;
            self.clear_playback();
        } else if line.contains("GameState.DebugPrintPower()") {
            if line.contains(PHASE) && line.trim_end().ends_with("value=1") {
                self.playback = self.snapshot(cat).filter(|s| s.phase == "combat");
                self.acted = Some(Box::new(self.follower()));
                self.opening = None;
                self.second = None;
            } else if line.contains(PHASE) && !self.animating {
                // Nobody acted this fight out.
                self.acted = None;
            } else if waiting
                && line.contains("BLOCK_START BlockType=ATTACK")
                && let Some(w) = self.opening.as_ref()
                && let Some(state) = self.playback.as_mut().filter(|s| s.turn == w.left.turn)
            {
                state.board = w.left.board.clone();
                state.opponent_board = w.right.board.clone();
                state.deity = w.left.deity;
                state.gems = w.left.gems;
                state.enemy_gems = w.right.gems;
            }
        }
    }
    pub(crate) fn open_clock(&mut self, line: &str) {
        let limit = self.local().map_or(0, |(_, p)| p.n("TIMEOUT"));
        if let Some(at) = crate::moment::stamp(line) {
            self.clock.open(at, limit);
        }
    }
    pub(crate) fn follow_clock(&mut self, line: &str) {
        const VISIT: &str = "Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=";
        if line.contains("GameState.Send") {
            if let Some(at) = crate::moment::stamp(line) {
                self.clock.act(at);
            }
        } else if !line.contains(" Entity=GameEntity tag=") {
        } else if line.contains("tag=BACON_IN_COMBAT_PHASE value=1") {
            self.clock.close();
        } else if line.contains("tag=STEP value=MAIN_ACTION") && self.turn() == 1 {
            // Nothing is fought before the first shop, so no fight ends to open it.
            self.open_clock(line);
        } else if let Some((_, val)) = line.split_once(VISIT) {
            self.clock.visit(val.trim() == "1");
        }
    }
    /// The player is watching a fight.
    pub fn fighting(&self) -> bool {
        let phase =
            |g: &Entity| g.yes("BACON_IN_COMBAT_PHASE") && !g.yes("BACON_ALT_TAVERN_IN_PROGRESS");
        self.animating || self.entities.get(&self.game).is_some_and(phase)
    }
    pub fn decision_count(&self) -> usize {
        self.tape.steps.len()
    }
    fn local(&self) -> Option<(i32, &Entity)> {
        self.players.iter().find_map(|(&pid, id)| {
            self.entities
                .get(id)
                .filter(|e| !e.yes("BACON_DUMMY_PLAYER"))
                .map(|e| (pid, e))
        })
    }
    fn dummy(&self) -> i32 {
        self.players
            .iter()
            .find_map(|(&pid, id)| self.entities[id].yes("BACON_DUMMY_PLAYER").then_some(pid))
            .unwrap_or(-1)
    }
    fn reference(&self, s: &str) -> i32 {
        if s == "GameEntity" {
            self.game
        } else if s.starts_with('[') {
            int(field(s, " id="))
        } else {
            self.names.get(s).copied().unwrap_or_else(|| int(s))
        }
    }
    fn turn(&self) -> i32 {
        let n = self.local().map_or(0, |(_, p)| p.n("TURN"));
        if n > 0 {
            n
        } else {
            self.entities
                .get(&self.game)
                .map_or(0, |e| (e.n("TURN") + 1) / 2)
        }
    }
    fn clear_pick(&mut self) {
        self.picking = false;
        self.choices.clear()
    }
    pub fn feed(&mut self, line: &str, cat: &Catalog) {
        let Some((_, rest)) = line.split_once("GameState.") else {
            return;
        };
        let Some((method, msg)) = rest.split_once("() - ") else {
            return;
        };
        let msg = msg.trim();
        let timestamp = || {
            line.split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_string()
        };
        match method {
            "DebugPrintPower" => {
                self.power(msg, cat);
                if msg == "CREATE_GAME" {
                    self.started = line
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or_default()
                        .to_owned();
                }
            }
            "DebugPrintGame" => {
                if let Some(v) = msg.strip_prefix("GameType=") {
                    self.kind = v.into()
                } else if let Some((p, name)) = msg
                    .strip_prefix("PlayerID=")
                    .and_then(|x| x.split_once(", PlayerName="))
                    && let Some(&id) = self.players.get(&int(p))
                {
                    self.names.insert(name.into(), id);
                }
            }
            "DebugPrintOptions" => self.option(msg),
            "SendOption" => {
                if let Some(s) = self.snapshot(cat).filter(|s| s.phase == "recruit") {
                    self.shop_tribes.extend(s.observed_tribes.iter().cloned());
                    self.recruit_boards
                        .entry(s.turn)
                        .or_insert_with(|| s.board.clone());
                    if self.recording {
                        let n = int(field(msg, "selectedOption="));
                        let t = int(field(msg, "selectedTarget="));
                        let (id, key) = self.options.get(&n).cloned().unwrap_or_default();
                        let (kind, played, target) = match key.as_str() {
                            k if k.contains("DragBuy") => ("BUY", t, 0),
                            k if k.contains("DragSell")
                                && s.board.iter().any(|c| c.entity_id == t) =>
                            {
                                ("SELL", t, 0)
                            }
                            k if k.contains("DragSell") => ("UNKNOWN", t, 0),
                            k if k.contains("Reroll_Button") => ("ROLL", 0, 0),
                            k if k.contains("TechUp") => ("LEVEL", 0, 0),
                            k if k.contains("LockAll_Button") => ("FREEZE", 0, 0),
                            _ if s.hand.iter().any(|c| c.entity_id == id) => ("PLAY", id, t),
                            // Purchases always use DragBuy. This card only moved.
                            _ if s.shop.iter().any(|c| c.entity_id == id) => ("MOVE", id, 0),
                            _ if s.hero_power.as_ref().is_some_and(|c| c.entity_id == id) => {
                                ("POWER", id, t)
                            }
                            _ if s.board.iter().any(|c| c.entity_id == id) => ("BOARD", id, t),
                            _ => ("UNKNOWN", id, t),
                        };
                        if kind != "MOVE" {
                            let mut step =
                                crate::coach::Step::new(s, self, cat, kind, played, target);
                            step.time = timestamp();
                            step.position = int(field(msg, "selectedPosition="));
                            self.tape.steps.push(step);
                        }
                    }
                }
                self.ready = false;
            }
            "DebugPrintEntityChoices" => {
                if msg.starts_with("id=") {
                    if let Some((label, _)) = msg
                        .split_once(" Player=")
                        .and_then(|(_, x)| x.split_once(" TaskList="))
                        && self
                            .local()
                            .is_some_and(|(_, p)| p.id == self.reference(label))
                    {
                        self.clear_pick();
                        self.picking = true;
                        self.ready = false
                    }
                } else if self.picking && msg.starts_with("Entities[") {
                    let id = self.reference(msg.split_once('=').map_or("", |x| x.1));
                    if id != 0 && !self.choices.contains(&id) {
                        self.choices.push(id)
                    }
                }
            }
            "DebugPrintEntitiesChosen" if msg.starts_with("id=") => {
                if self.recording
                    && let Some(s) = self.snapshot(cat).filter(|s| !s.choices.is_empty())
                {
                    let mut step = crate::coach::Step::new(s, self, cat, "UNKNOWN", 0, 0);
                    step.time = timestamp();
                    self.tape.steps.push(step)
                }
                self.clear_pick()
            }
            "DebugPrintEntitiesChosen" if msg.starts_with("Entities[0]=") && self.recording => {
                let id = self.reference(msg.trim_start_matches("Entities[0]="));
                if let Some(step) = self.tape.steps.last_mut()
                    && step.state.choices.iter().any(|c| c.entity_id == id)
                {
                    step.action = "PICK".into();
                    step.played = id
                }
            }
            _ => return,
        }
        self.changes += 1
    }
    fn option(&mut self, msg: &str) {
        if msg.starts_with("id=") {
            self.ready = true;
            self.clear_pick();
            self.options.clear();
            self.usable.clear();
            self.blocked.clear();
            self.targets.clear();
            self.source = 0;
            return;
        }
        let err = field(msg, " error=");
        if msg.starts_with("option ") {
            self.source = 0;
            let Some((_, s)) = msg.split_once("mainEntity=") else {
                return;
            };
            let id = self.reference(s.split(" error=").next().unwrap_or(""));
            if self.recording {
                self.options.insert(
                    int(field(msg, "option ")),
                    (id, field(msg, "cardId=").into()),
                );
            }
            if err == "NONE" && msg.contains(" type=POWER ") {
                *self.usable.entry(id).or_default() += 1;
                self.source = id;
            }
            match err {
                "REQ_LITERALLY_UNPLAYABLE" => {
                    self.blocked.insert(id, HandRestriction::Locked);
                }
                "REQ_TARGET_TO_PLAY" => {
                    self.blocked.entry(id).or_insert(HandRestriction::NoTarget);
                }
                _ => {}
            }
        } else if msg.starts_with("target ") && self.source > 0 {
            let target = self.reference(
                msg.split_once("entity=")
                    .map_or("", |x| x.1)
                    .split(" error=")
                    .next()
                    .unwrap_or(""),
            );
            let targets = self.targets.entry(self.source).or_default();
            if err == "NONE" && target > 0 && !targets.contains(&target) {
                targets.push(target)
            }
        }
    }
    fn power(&mut self, msg: &str, cat: &Catalog) {
        if msg.starts_with("tag=") {
            self.set(self.current, field(msg, "tag="), field(msg, " value="), cat);
            return;
        }
        self.current = 0;
        if msg == "CREATE_GAME" {
            *self = Self {
                recording: self.recording,
                completed: std::mem::take(&mut self.completed),
                results: std::mem::take(&mut self.results),
                games: self.games + 1,
                changes: self.changes,
                ..Default::default()
            };
            return;
        }
        if let Some(play) = msg.strip_prefix("BLOCK_START BlockType=PLAY Entity=[") {
            let source = play.split(']').next().unwrap_or_default();
            if field(source, " zone=") == "HAND"
                && self
                    .local()
                    .is_some_and(|(id, _)| id > 0 && id == int(field(source, " player=")))
                && let Some(d) = cat
                    .cards
                    .get(field(source, " cardId="))
                    .filter(|d| d.is_pool_spell)
            {
                self.last_tavern_spell = Some(d.name.clone());
                match field(source, " cardId=") {
                    "BG28_805" => self.oil += 1,
                    "BG28_800" => {
                        let turn = self.turn();
                        if self.investment.0 != turn {
                            self.investment = (turn, 0);
                        }
                        self.investment.1 += 2;
                    }
                    _ => {}
                }
            }
            return;
        }
        if msg.starts_with("BLOCK_START BlockType=ATTACK") {
            self.attacking = None;
            self.exchange = None;
            if self.recording && self.fight_start.is_some() {
                let source = msg
                    .split_once(" Entity=")
                    .map(|(_, v)| v.split(" EffectCardId=").next().unwrap_or(v))
                    .unwrap_or("");
                let id = self.reference(source);
                if self
                    .entities
                    .get(&id)
                    .is_some_and(|e| e.s("CARDTYPE") == "HERO" && e.s("ZONE") == "PLAY")
                {
                    self.capture_pair(cat, false);
                }
            }
            self.scout(cat);
            return;
        }
        if msg.starts_with("TAG_CHANGE ") || msg.starts_with("HIDE_ENTITY ") {
            if let Some((label, tags)) = msg
                .split_once("Entity=")
                .and_then(|x| x.1.split_once(" tag="))
                && let Some((tag, value)) = tags.split_once(" value=")
            {
                // The two combat slots are reused under the active heroes' player names.
                // Resolve only combat stats through these aliases, never recruit actions.
                if tag == "BACON_CURRENT_COMBAT_PLAYER_ID" {
                    let pid = int(value.split_whitespace().next().unwrap_or(""));
                    if pid == 0 {
                        self.combat_aliases.remove(label);
                    } else if let Some((ours, p)) = self.local() {
                        let slot = if pid == ours || pid == p.n("BACON_DUO_TEAMMATE_PLAYER_ID") {
                            ours
                        } else {
                            self.dummy()
                        };
                        if let Some(id) = self.players.get(&slot) {
                            self.combat_aliases.insert(label.to_owned(), *id);
                        }
                    }
                }
                let id = if matches!(
                    tag,
                    "BACON_BLOODGEMBUFFATKVALUE" | "BACON_BLOODGEMBUFFHEALTHVALUE"
                ) {
                    self.combat_aliases
                        .get(label)
                        .copied()
                        .unwrap_or_else(|| self.reference(label))
                } else {
                    self.reference(label)
                };
                self.set(id, tag, value.split(' ').next().unwrap_or(""), cat)
            }
            return;
        }
        let mut key = "";
        if msg.starts_with("GameEntity EntityID=") {
            self.game = int(field(msg, "EntityID="));
            self.current = self.game
        } else if msg.starts_with("Player EntityID=") {
            self.current = int(field(msg, "EntityID="));
            self.players
                .insert(int(field(msg, "PlayerID=")), self.current);
        } else if msg.starts_with("FULL_ENTITY ")
            || msg.starts_with("SHOW_ENTITY ")
            || msg.starts_with("CHANGE_ENTITY ")
        {
            let Some((_, s)) = msg.split_once(" - ") else {
                return;
            };
            let Some((label, v)) = s.split_once(" CardID=") else {
                return;
            };
            let label = label
                .strip_prefix("Creating ID=")
                .or_else(|| label.strip_prefix("Updating "))
                .unwrap_or(label);
            self.current = self.reference(label.strip_prefix("Entity=").unwrap_or(label));
            key = v.split(' ').next().unwrap_or("");
        }
        if self.current > 0 {
            let e = self.entities.entry(self.current).or_default();
            e.id = self.current;
            e.key = key.into();
        }
    }
    // ATTACK blocks often specify Target=0. Record the confirmed participants
    // rather than inferring a target from the proposed attack or the board.
    fn attack_event(&mut self, id: i32, tag: &str, val: &str, cat: &Catalog) {
        match (tag, val) {
            ("ATTACKING", "1") => {
                self.attacking = Some(id);
                self.exchange = None;
            }
            ("ATTACKING", "0") => {
                if self.attacking == Some(id) {
                    self.attacking = None;
                }
                if let Some((a, b)) = self.exchange
                    && a == id
                {
                    self.exchange = None;
                    if let (Some(a), Some(b), Some(hit)) = (
                        self.entities.get(&a),
                        self.entities.get(&b),
                        self.tape.attacks.last_mut(),
                    ) {
                        hit.after = Some((a.hp(), b.hp()));
                    }
                }
            }
            ("DEFENDING", "1") => {
                let Some(src) = self.attacking.take() else {
                    return;
                };
                let (Some(a), Some(b), Some(wave), Some((local, _))) = (
                    self.entities.get(&src),
                    self.entities.get(&id),
                    self.tape.waves.last(),
                    self.local(),
                ) else {
                    return;
                };
                let turn = self.turn();
                if wave.left.turn != turn
                    || self.fight_start.is_none()
                    || a.s("CARDTYPE") != "MINION"
                    || b.s("CARDTYPE") != "MINION"
                {
                    return;
                }
                let friendly = a.n("CONTROLLER") == local;
                if friendly == (b.n("CONTROLLER") == local)
                    || !a.yes("CONTROLLER")
                    || !b.yes("CONTROLLER")
                {
                    return;
                }
                let describe = |e: &Entity| {
                    let c = self.card(e, cat);
                    format!(
                        "{} {} · {} {}",
                        if e.n("CONTROLLER") == local {
                            if wave.ours { "You" } else { "Ally" }
                        } else {
                            "Enemy"
                        },
                        c.zone_position,
                        c.name,
                        c.stats()
                    )
                };
                let hit = Attack {
                    turn,
                    wave: self
                        .tape
                        .waves
                        .iter()
                        .rev()
                        .take_while(|w| w.left.turn == turn)
                        .count(),
                    ours: wave.ours,
                    friendly,
                    attacker: describe(a),
                    defender: describe(b),
                    after: None,
                };
                self.tape.attacks.push(hit);
                self.exchange = Some((src, id));
            }
            _ => {}
        }
    }
    fn set(&mut self, id: i32, tag: &str, val: &str, cat: &Catalog) {
        let Some(e) = self.entities.get_mut(&id) else {
            return;
        };
        let previous = e.s(tag) == "1";
        if e.s(tag) == val {
            return;
        }
        e.tags.insert(tag.into(), val.into());
        if self.recording && id == self.game && !self.finished {
            match (tag, val) {
                ("STEP", "MAIN_END") if !e.yes("BACON_IN_COMBAT_PHASE") && e.n("TURN") % 2 == 1 => {
                    if let Some(s) = self
                        .snapshot(cat)
                        .filter(|s| s.turn > 0 && s.valid() && s.health > 0)
                    {
                        let effects = self.attachments(s.board.iter().chain(&s.hand));
                        let stages = self.tape.stages.entry(s.turn).or_default();
                        if stages.recruit.is_none() {
                            stages.recruit = Some(crate::coach::RecruitEnd {
                                board: s.board,
                                hand: s.hand,
                            });
                            stages.effects.insert("recruit".into(), effects);
                        }
                    }
                }
                ("2022" | "BG_BATTLE_STARTING", "1") => {
                    self.starting_turn = self.fight_start.map(|f| f.0);
                }
                ("2022" | "BG_BATTLE_STARTING", "0")
                    if previous && self.starting_turn.take() == Some(self.turn()) =>
                {
                    self.capture_pair(cat, true);
                }
                _ => {}
            }
        }
        if self.recording && matches!(tag, "ATTACKING" | "DEFENDING") {
            self.attack_event(id, tag, val, cat);
        }
        if self.recording
            && tag == "IS_USING_PASS_OPTION"
            && val == "1"
            && let Some(step) = self.tape.steps.last_mut()
            && step.state.hand.iter().any(|c| c.entity_id == id)
        {
            step.action = "PASS".into();
            step.played = id;
            step.target = 0;
        }
        if id == self.game && tag == "BACON_IN_COMBAT_PHASE" {
            if val == "1" {
                self.fight_start = self
                    .local()
                    .and_then(|(_, p)| self.entities.get(&p.n("HERO_ENTITY")))
                    .map(|h| (self.turn(), h.id, h.hp() + h.n("ARMOR")));
            } else {
                self.finish_fight()
            }
        }
        if id == self.game && matches!(tag, "TURN" | "STEP" | "BACON_IN_COMBAT_PHASE" | "STATE") {
            self.ready = false;
            if tag == "TURN" || tag == "STATE" || val == "MAIN_END" {
                self.clear_pick()
            }
        }
        // A loss is logged just before the leaderboard moves, so the place saved
        // with it can be too good. Losing the final used to count as first.
        if tag == "PLAYER_LEADERBOARD_PLACE"
            && self.finished
            && let Ok(place) = val.parse::<i32>()
            && self
                .local()
                .is_some_and(|(_, p)| p.s("PLAYSTATE") == "LOST" && p.n("HERO_ENTITY") == id)
            && let (Some(game), Some(result)) = (self.completed.last_mut(), self.results.last_mut())
            && place > game.place
        {
            game.place = place;
            result.1 = place;
            self.changes += 1;
        }
        if tag == "PLAYSTATE"
            && !self.finished
            && self.kind.contains("BATTLEGROUNDS")
            && matches!(val, "LOST" | "WON")
            && let Some((_, p)) = self.local().filter(|(_, p)| p.id == id)
            && let Some(h) = self.entities.get(&p.n("HERO_ENTITY"))
        {
            let place = if val == "WON" {
                1
            } else {
                h.n("PLAYER_LEADERBOARD_PLACE")
            };
            if place > 0 {
                let result = (
                    self.mode().to_string(),
                    place,
                    self.turn(),
                    self.card(h, cat).name,
                );
                let last = self.history.last().map(|w| &w.left);
                let build = last
                    .and_then(|b| crate::planner::fit(&b.board, cat))
                    .map(|(b, _)| b.name.clone())
                    .unwrap_or_default();
                let hero = last.map_or_else(|| result.3.clone(), |b| b.hero.clone());
                let board_turn = last.map_or(0, |b| b.turn);
                self.finish_fight();
                if self.recording {
                    self.tape.engine = env!("CARGO_PKG_VERSION").into();
                    self.tape.teams = self.teams.clone();
                }
                self.completed.push(crate::history::Finish {
                    tape: std::mem::take(&mut self.tape),
                    start: self.started.clone(),
                    mode: result.0.clone(),
                    place,
                    turn: result.2,
                    hero,
                    build,
                    board_turn,
                });
                self.results.push(result);
                self.finished = true
            }
        }
    }
    fn finish_fight(&mut self) {
        self.starting_turn = None;
        self.attacking = None;
        self.exchange = None;
        if let Some((turn, id, hp)) = self.fight_start.take()
            && let Some(h) = self.entities.get(&id)
        {
            let result = if h.hp() + h.n("ARMOR") < hp {
                "Loss"
            } else if self
                .local()
                .is_some_and(|(_, p)| p.yes("BACON_WON_LAST_COMBAT"))
            {
                "Win"
            } else {
                "Unresolved"
            };
            if self.recording && h.yes("HEALTH") {
                self.tape.stages.entry(turn).or_default().damage_taken =
                    Some((hp - h.hp() - h.n("ARMOR")).max(0));
            }
            self.tape.fights.insert(turn, result.into());
        }
    }
    fn mode(&self) -> &str {
        if self.kind.contains("DUO")
            || self
                .local()
                .is_some_and(|(_, p)| p.yes("BACON_DUO_TEAMMATE_PLAYER_ID"))
        {
            "duos"
        } else {
            "solo"
        }
    }
    fn card(&self, e: &Entity, cat: &Catalog) -> Card {
        let mut c = Card {
            entity_id: e.id,
            card_id: e.key.clone(),
            card_type: e.s("CARDTYPE").into(),
            zone_position: e.n("ZONE_POSITION"),
            attack: e.n("ATK"),
            health: e.hp(),
            tier: e.n("TECH_LEVEL"),
            cost: e.n("COST").max(0),
            deathrattle: e.yes("DEATHRATTLE"),
            resilient: e
                .tags
                .get("KEYWORD_RESILIENT")
                .map(|_| e.yes("KEYWORD_RESILIENT")),
            immune_while_attacking: e
                .tags
                .get("IMMUNE_WHILE_ATTACKING")
                .map(|_| e.yes("IMMUNE_WHILE_ATTACKING")),
            stealth: e.tags.get("STEALTH").map(|_| e.yes("STEALTH")),
            script_stats: match (e.n("TAG_SCRIPT_DATA_NUM_1"), e.n("TAG_SCRIPT_DATA_NUM_2")) {
                (a @ 1..=100000, h @ 1..=100000) => Some((a, h)),
                _ => None,
            },
            golden: e.yes("PREMIUM") || e.key.ends_with("_G"),
            taunt: e.yes("TAUNT"),
            divine_shield: e.yes("DIVINE_SHIELD"),
            reborn: e.yes("REBORN"),
            windfury: e.yes("WINDFURY"),
            venomous: e.yes("VENOMOUS"),
            poisonous: e.yes("POISONOUS"),
            frozen: e.yes("FROZEN"),
            passable: e.yes("BACON_DUO_PASSABLE") && !e.yes("BACON_DUO_NOTPASSABLE"),
            pair: e.yes("BACON_PAIR_CANDIDATE"),
            ally_triple: e.yes("BACON_DUO_TRIPLE_CANDIDATE_TEAMMATE"),
            ally_pair: e.yes("BACON_DUO_PAIR_CANDIDATE_TEAMMATE"),
            active: e.yes("INTERACTABLE_OBJECT")
                && self.usable.get(&e.id).copied().unwrap_or(0) > 1,
            targets: self.targets.get(&e.id).cloned().unwrap_or_default(),
            ..Default::default()
        };
        c.combat.extra_shields =
            (e.n("DIVINE_SHIELD") - e.n("DIVINE_SHIELD_DAMAGE") - 1).clamp(0, 255) as u8;
        if c.active {
            c.cost = e.n("INTERACTABLE_OBJECT_COST")
        }
        if let Some(d) = cat.cards.get(&e.key) {
            d.enrich(&mut c)
        }
        if c.name == "Tainted Tormentor" && e.yes("TAG_SCRIPT_DATA_NUM_1") {
            c.script_stats = Some((e.n("TAG_SCRIPT_DATA_NUM_1"), 0));
        }
        let threshold = match c.name.as_str() {
            "Merciless Warden" | "Deathly Striker" => 4,
            "Vindictive Preacher" | "Timewarped Cage Gnawer" => 3,
            "Timewarped Geomancer" => 5,
            _ => 0,
        };
        // A minion made of two carries the card of one and names both.
        let parts = ["MODULAR_ENTITY_PART_1", "MODULAR_ENTITY_PART_2"].map(|k| e.n(k));
        let own = |n: i32| cat.by_db.get(&n) == Some(&e.key);
        c.combat.half = match parts {
            [0, 0] => None,
            [a, b] if own(a) => Some(b),
            [a, b] if own(b) => Some(a),
            _ => Some(0),
        };
        let remaining = e.n("TAG_SCRIPT_DATA_NUM_1");
        if (1..=threshold).contains(&remaining) {
            c.combat.avenge_progress = (threshold - remaining) as u8;
        }
        if c.name == "Prototype Builder" && e.tags.contains_key("TRIGGER_VISUAL") {
            c.combat.builder_ready = Some(e.yes("TRIGGER_VISUAL"));
        }
        if c.name.is_empty() {
            c.name = e.key.clone()
        }
        if c.tribes.is_empty() && !matches!(e.s("CARDRACE"), "" | "INVALID") {
            c.tribes.push(e.s("CARDRACE").into())
        }
        if e.s("ZONE") == "HAND" {
            c.hand_restriction = if e.yes("LITERALLY_UNPLAYABLE") || e.yes("UNPLAYABLE_VISUALS") {
                Some(HandRestriction::Locked)
            } else if c.minion() && e.yes("IMMOLATING") {
                Some(HandRestriction::DiesOnPlay)
            } else {
                self.blocked.get(&e.id).copied()
            };
        }
        c
    }

    pub fn snapshot(&self, cat: &Catalog) -> Option<State> {
        let g = self.entities.get(&self.game)?;
        let (local, p) = self.local()?;
        if !self.kind.contains("BATTLEGROUNDS")
            || g.s("STATE") == "COMPLETE"
            || matches!(
                p.s("PLAYSTATE"),
                "WON" | "LOST" | "DISCONNECTED" | "CONCEDED" | "TIED"
            )
        {
            return None;
        }
        let blank = Entity::default();
        let hero = self.entities.get(&p.n("HERO_ENTITY")).unwrap_or(&blank);
        let dummy = self.dummy();
        let mut s = State {
            turn: self.turn(),
            mode: self.mode().into(),
            phase: "unknown".into(),
            last_tavern_spell: self.last_tavern_spell.clone(),
            income_bonus: [
                self.oil
                    + if self.investment.0 == self.turn() {
                        self.investment.1
                    } else {
                        0
                    },
                self.oil,
            ],
            gold: (p.n("RESOURCES") + p.n("TEMP_RESOURCES") - p.n("RESOURCES_USED")).max(0),
            health: hero.hp(),
            armor: hero.n("ARMOR"),
            tavern_tier: hero.n("PLAYER_TECH_LEVEL").max(p.n("PLAYER_TECH_LEVEL")),
            hero: Some(self.card(hero, cat).name),
            hero_card_id: Some(hero.key.clone()),
            partner: p.n("BACON_DUO_TEAMMATE_PLAYER_ID"),
            next: p.n("NEXT_OPPONENT_PLAYER_ID"),
            damage_cap: if g.yes("BACON_COMBAT_DAMAGE_CAP_ENABLED") {
                g.n("BACON_COMBAT_DAMAGE_CAP")
            } else {
                0
            },
            next_partner: p.n("NEXT_OPPONENT_TEAMMATE_PLAYER_ID"),
            alternate: g.yes("BACON_ALT_TAVERN_IN_PROGRESS"),
            slots: self.choices.len(),
            deity: self.deity(local),
            gems: p.gems(),
            enemy_gems: self
                .players
                .get(&dummy)
                .map_or((1, 1), |id| self.entities[id].gems()),
            ..Default::default()
        };
        if self.picking {
            for (i, id) in self.choices.iter().enumerate() {
                if let Some(e) = self
                    .entities
                    .get(id)
                    .filter(|e| !e.key.is_empty() && !e.yes("BACON_LOCKED_MULLIGAN_HERO"))
                {
                    let mut c = self.card(e, cat);
                    if c.zone_position == 0 {
                        c.zone_position = i as i32 + 1
                    }
                    s.choices.push(c)
                }
            }
            if !s.choices.is_empty() {
                s.phase = "pick".into()
            }
        } else if g.yes("BACON_IN_COMBAT_PHASE") {
            s.phase = "combat".into()
        } else if self.ready
            && !s.alternate
            && g.s("STEP") == "MAIN_ACTION"
            && p.yes("CURRENT_PLAYER")
            && dummy > 0
            && s.turn > 0
            && s.tavern_tier > 0
            && s.health > 0
            && p.tags.contains_key("RESOURCES")
        {
            s.phase = "recruit".into()
        }
        let button = format!("TB_BaconShopTechUp{:02}_Button", s.tavern_tier + 1);
        let mut immune = HashSet::new();
        let mut tomb_turned = HashSet::new();
        let mut locks = HashSet::new();
        let mut attachments = HashMap::<i32, CombatTags>::new();
        let mut rituals = HashMap::<i32, u16>::new();
        let mut army = HashMap::new();
        let mut automata = HashMap::new();
        let mut price = 0;
        let mut reduction = 0;
        for e in self
            .entities
            .values()
            .filter(|e| matches!(e.s("ZONE"), "PLAY" | "HAND"))
        {
            let active = e.s("ZONE") == "PLAY";
            let kind = e.s("CARDTYPE");
            let owner = e.n("CONTROLLER");
            if active && kind == "ENCHANTMENT" && e.yes("ATTACHED") {
                let id = e.n("ATTACHED");
                match e.key.as_str() {
                    "BG31_HERO_801ptce" | "BG31_HERO_801ptde" | "BG31_HERO_801ptee" => {
                        let upgrades = attachments
                            .entry(id)
                            .or_default()
                            .cruiser
                            .get_or_insert_default();
                        let slot = match e.key.as_str() {
                            "BG31_HERO_801ptce" => &mut upgrades.shot,
                            "BG31_HERO_801ptde" => &mut upgrades.rally,
                            _ => &mut upgrades.death,
                        };
                        // Each enchantment holds the cumulative upgrade value.
                        // Duplicate or unresolved values cannot be added safely.
                        let n = e.n("TAG_SCRIPT_DATA_NUM_1");
                        *slot = if *slot == 0 && (1..=100000).contains(&n) {
                            n
                        } else {
                            -1
                        };
                    }
                    "BG34_888e" => {
                        tomb_turned.insert(id);
                    }
                    "BG22_HERO_201pe"
                    | "BG26_350e2"
                    | "BG27_HERO_801p2e"
                    | "BG31_HERO_802pe"
                    | "BG34_MidGameEffect_066e"
                    | "BG34_MidGameEffect_067e"
                    | "BG36_HERO_101pe"
                    | "TB_BaconShop_HP_068e3"
                    | "BG35_MagicItem_838te_lock" => {
                        locks.insert(id);
                    }
                    "BG34_Giant_362e2" => attachments.entry(id).or_default().observe_beasts(
                        ["TAG_SCRIPT_DATA_NUM_1", "TAG_SCRIPT_DATA_NUM_2"]
                            .map(|k| e.s(k).parse().ok()),
                    ),
                    "TB_BaconShop_HP_069e" => attachments.entry(id).or_default().wingmen = true,
                    "BG20_HERO_282e2" => attachments.entry(id).or_default().sacrifice = true,
                    "BG22_HERO_001p_t1e" => {
                        let n = &mut attachments.entry(id).or_default().earth;
                        *n = n.saturating_add(1);
                    }
                    "BG31_HERO_801ptje" => attachments.entry(id).or_default().rebuilt = true,
                    "BG31_HERO_801ptie" => {
                        attachments
                            .entry(id)
                            .or_default()
                            .cruiser
                            .get_or_insert_default()
                            .twice = true
                    }
                    "BG32_172e" | "BG32_172_Ge" => {
                        let n = &mut attachments.entry(id).or_default().assemblers
                            [usize::from(e.key == "BG32_172_Ge")];
                        *n = n.saturating_add(1);
                    }
                    "BG36_MidGameEffect_000t16e" => {
                        attachments.entry(id).or_default().jaws_of_death = true
                    }
                    "BG36_MidGameEffect_000t60e" => {
                        immune.insert(id);
                    }
                    "BG_BOT_312e" | "BOT_312e" | "TB_BaconUps_032e" => {
                        let n = &mut attachments.entry(id).or_default().menace
                            [usize::from(e.key == "TB_BaconUps_032e")];
                        *n = n.saturating_add(1);
                    }
                    "BG36_MidGameEffect_000t61e" => attachments.entry(id).or_default().golem = true,
                    "BG37_900e" => {
                        let n = rituals.entry(id).or_default();
                        *n = n.saturating_add(1);
                    }
                    "BG25_011e2" if e.tags.contains_key("TAG_SCRIPT_DATA_NUM_1") => {
                        let n = e.n("TAG_SCRIPT_DATA_NUM_1");
                        if (0..=100000).contains(&n) {
                            army.insert(id, n);
                        }
                    }
                    _ => {}
                }
            }
            if active
                && e.key == "BG_TTN_401pe"
                && self.players.get(&owner) == Some(&e.n("ATTACHED"))
                && e.tags.contains_key("TAG_SCRIPT_DATA_NUM_1")
            {
                let count = e.n("TAG_SCRIPT_DATA_NUM_1");
                if (0..=10000).contains(&count) {
                    automata.insert(owner, count);
                }
            }
            if owner == local && active {
                if matches!(
                    kind,
                    "PLAYER" | "HERO" | "HERO_POWER" | "ENCHANTMENT" | "BATTLEGROUND_TRINKET"
                ) {
                    price = price.max(e.n("BACON_OVERRIDE_BG_COST"));
                    reduction = reduction.max(e.n("BACON_REDUCE_BUY_COST"))
                }
                if e.key == button
                    && e.tags.contains_key("COST")
                    && !p.yes("BACON_NO_TIER_UP_BUTTON")
                {
                    s.tavern_upgrade_cost = Some(e.n("COST").max(0))
                }
                if e.key.ends_with("_Reroll_Button") && e.n("COST") > 0 {
                    s.refresh_cost = Some(e.n("COST"))
                }
                if e.key.ends_with("_Reroll_Button") && e.s("COST") == "0" {
                    s.free_refreshes = s.free_refreshes.max(1)
                }
                s.free_refreshes = s.free_refreshes.max(e.n("BACON_FREE_REFRESH_COUNT"));
                if kind == "HERO_POWER" && self.usable.contains_key(&e.id) && !e.yes("EXHAUSTED") {
                    s.hero_power = Some(self.card(e, cat))
                }
            }
            if e.key.is_empty() {
                continue;
            }
            if owner == local && active && kind == "MINION" {
                s.board.push(self.card(e, cat))
            }
            if owner == local
                && !active
                && matches!(kind, "MINION" | "SPELL" | "BATTLEGROUND_SPELL")
            {
                s.hand.push(self.card(e, cat))
            }
            if owner == dummy && active {
                if s.phase == "combat" && kind == "MINION" {
                    s.opponent_board.push(self.card(e, cat))
                }
                if s.phase == "recruit" && matches!(kind, "MINION" | "BATTLEGROUND_SPELL") {
                    s.shop.push(self.card(e, cat))
                }
            }
        }
        for c in &mut s.hand {
            if locks.contains(&c.entity_id) {
                c.hand_restriction = Some(HandRestriction::Locked);
            } else if tomb_turned.contains(&c.entity_id)
                && c.restriction() != Some(HandRestriction::Locked)
            {
                c.hand_restriction = Some(HandRestriction::DiesOnPlay);
            }
        }
        for c in s
            .board
            .iter_mut()
            .chain(&mut s.opponent_board)
            .chain(&mut s.hand)
            .chain(&mut s.shop)
        {
            if let Some(tags) = attachments.get(&c.entity_id) {
                c.combat.assemblers = tags.assemblers;
                c.combat.golem = tags.golem;
                c.combat.sacrifice = tags.sacrifice;
                c.combat.earth = tags.earth;
                c.combat.rebuilt = tags.rebuilt;
                c.combat.wingmen = tags.wingmen;
                c.combat.beast_aura = tags.beast_aura;
                c.combat.cruiser = tags.cruiser;
                c.combat.jaws_of_death = tags.jaws_of_death;
                c.combat.menace = tags.menace;
            }
            if immune.contains(&c.entity_id) {
                c.immune_while_attacking.get_or_insert(true);
            }
            c.rituals = rituals.get(&c.entity_id).copied();
            c.undead_bonus = army.get(&c.entity_id).copied();
        }
        for c in &mut s.shop {
            if c.minion() {
                let e = &self.entities[&c.entity_id];
                c.cost = if e.yes("BACON_OVERRIDE_BG_COST") {
                    e.n("BACON_OVERRIDE_BG_COST")
                } else if price > 0 {
                    price
                } else {
                    (3 - reduction.max(e.n("BACON_REDUCE_BUY_COST"))).max(0)
                };
                if e.yes("BACON_COSTS_HEALTH_TO_BUY") {
                    c.cost = 999
                }
            }
        }
        for (owner, board) in [
            (local, &mut s.board),
            (dummy, &mut s.opponent_board),
            (local, &mut s.hand),
            (local, &mut s.shop),
        ] {
            for c in board.iter_mut().filter(|c| {
                matches!(
                    c.name.as_str(),
                    "Auto Assembler" | "Ancestral Automaton" | "Prototype Builder"
                ) || c.combat.assemblers != [0, 0]
            }) {
                c.automaton_count = automata.get(&owner).copied()
            }
        }
        for row in [
            &mut s.shop,
            &mut s.hand,
            &mut s.board,
            &mut s.opponent_board,
        ] {
            row.sort_by_key(|c| c.zone_position)
        }
        if s.phase == "recruit" && !s.valid() {
            s.phase = "unknown".into();
            s.shop.clear()
        }
        if s.phase == "recruit" {
            let mut tribes = self.shop_tribes.clone();
            for c in s.shop.iter().filter(|c| c.minion()) {
                if let Some(d) = cat
                    .description(c)
                    .filter(|d| d.is_pool_minion && d.tribes.len() == 1 && d.tribes[0] != "ALL")
                {
                    tribes.insert(d.tribes[0].clone());
                }
            }
            s.observed_tribes = tribes.into_iter().collect();
            // Every lobby has five types. Once five were in a shop, the rest are out.
            if s.observed_tribes.len() == crate::game::lobby::TYPES {
                s.available_tribes = s.observed_tribes.clone()
            }
            if let Some(past) = self.recruit_boards.get(&(s.turn - 1)) {
                let current = self.recruit_boards.get(&s.turn).unwrap_or(&s.board);
                for c in current {
                    if let Some(old) = past.iter().find(|o| {
                        o.entity_id == c.entity_id && o.card_id == c.card_id && o.golden == c.golden
                    }) {
                        let gain = i64::from(c.attack) + i64::from(c.health)
                            - i64::from(old.attack)
                            - i64::from(old.health);
                        if gain > 0 {
                            s.stat_growth.insert(c.entity_id, gain);
                        }
                    }
                }
            }
            let dead: HashSet<_> = self
                .lobby(cat)
                .into_iter()
                .filter(|x| x.4 == 0)
                .map(|x| x.1)
                .collect();
            for (id, seen) in self
                .scouted
                .iter()
                .map(|(&id, b)| (id, b))
                .chain(self.ally.as_ref().map(|b| (s.partner, b)))
            {
                if dead.contains(&id) || !(1..=2).contains(&(s.turn - seen.turn)) {
                    continue;
                }
                for c in &seen.board {
                    *s.scouted_copies.entry(c.name.clone()).or_default() +=
                        if c.golden { 3 } else { 1 };
                }
            }
        }
        if s.phase == "recruit" || hero.n("PLAYER_ID") == local {
            s.sync_shredder();
        }
        Some(s)
    }
    fn deity(&self, owner: i32) -> Option<Deity> {
        let sigil = self.entities.values().find(|e| {
            e.key == "BG_OldGod" && e.s("ZONE") == "SECRET" && e.n("CONTROLLER") == owner
        })?;
        Some(Deity {
            dbid: sigil.n("TAG_SCRIPT_DATA_NUM_6"),
            remaining: sigil.n("TAG_SCRIPT_DATA_NUM_1"),
            attack: sigil.n("TAG_SCRIPT_DATA_NUM_2"),
            health: sigil.n("TAG_SCRIPT_DATA_NUM_3"),
        })
    }
    // Rerolling the shop does not change combat. Retain one layout search
    // per parser until the board, scouts or risk inputs change.
    pub(crate) fn position_hint(
        &self,
        s: &State,
        cat: &Catalog,
        enemy: &Seen,
        partners: Option<(&Seen, &Seen)>,
    ) -> Option<crate::combat::Placement> {
        let us = self.recruit_board(s)?;
        let inputs = serde_json::to_vec(&(
            &us,
            enemy,
            partners,
            &s.mode,
            s.hp(),
            s.damage_cap,
            &s.hero_power,
        ))
        .ok()?;
        if let Ok(cache) = self.position_cache.lock()
            && let Some(old) = cache.as_ref()
            && old.inputs == inputs
        {
            return old.result.clone();
        }
        let result = crate::combat::live_position(s, cat, &us, enemy, partners);
        if let Ok(mut cache) = self.position_cache.lock() {
            *cache = Some(PositionCache {
                inputs,
                result: result.clone(),
            });
        }
        result
    }
    fn recruit_board(&self, s: &State) -> Option<Seen> {
        let (id, player) = self.local()?;
        let hero = self.entities.get(&player.n("HERO_ENTITY"))?;
        let board = s.board.clone();
        let mut name = s.hero.clone().unwrap_or_default();
        if hero.key.starts_with("BG22_HERO_305") {
            name = "Onyxia".into();
        }
        Some(Seen {
            board,
            hero: name,
            turn: s.turn,
            tier: s.tavern_tier,
            secrets: self.secrets(id),
            whelp: self.whelp(hero),
            // Placing your own minions must not wait for details that only the
            // fight will show.
            power: self
                .fight_power(hero, s.turn, None)
                .filter(|p| !matches!(p, FightPower::Shot | FightPower::Tentacle(0))),
            gems: s.gems,
            deity: s.deity,
            ..Default::default()
        })
    }
    fn secrets(&self, owner: i32) -> Vec<String> {
        let mut active: Vec<_> = self
            .entities
            .values()
            .filter(|e| {
                e.n("CONTROLLER") == owner
                    && e.s("ZONE") == "SECRET"
                    && (e.yes("SECRET")
                        || e.key.starts_with("TB_Bacon_Secrets_")
                        || (e.key.is_empty() && !e.yes("QUEST") && e.s("CARDTYPE") == "SPELL"))
            })
            .collect();
        active.sort_by_key(|e| (e.n("ZONE_POSITION"), e.id));
        active.into_iter().map(|e| e.key.clone()).collect()
    }
    fn whelp(&self, hero: &Entity) -> Option<i32> {
        if !hero.key.starts_with("BG22_HERO_305") {
            return None;
        }
        let mut powers = self.entities.values().filter(|e| {
            e.key == "BG22_HERO_305p"
                && e.s("ZONE") == "PLAY"
                && e.n("CONTROLLER") == hero.n("CONTROLLER")
        });
        let power = powers.next()?;
        let n = power.n("TAG_SCRIPT_DATA_NUM_1");
        (powers.next().is_none()
            && (1..=10000).contains(&n)
            && power.n("TAG_SCRIPT_DATA_NUM_3") == n - 1)
            .then_some(n)
    }
    /// What this fighter's Hero Power still has to do. `fighting` is the board
    /// once the fight has started, when a spent power shows as such.
    fn fight_power(
        &self,
        hero: &Entity,
        turn: i32,
        fighting: Option<&[Card]>,
    ) -> Option<FightPower> {
        let mut powers = self.entities.values().filter(|e| {
            matches!(
                e.key.as_str(),
                "BG22_HERO_002p"
                    | "BG22_HERO_003p"
                    | "BG23_HERO_201p"
                    | "BG22_HERO_000p_Alt"
                    | "TB_BaconShop_HP_107"
                    | "BG20_HERO_100p"
            ) && e.s("ZONE") == "PLAY"
                && e.n("CONTROLLER") == hero.n("CONTROLLER")
        });
        let e = powers.next()?;
        if powers.next().is_some() {
            return None;
        }
        // The log clears this mark when a waiting power goes off.
        let waits = fighting.is_none() || e.yes("TRIGGER_VISUAL");
        let n = e.n("TAG_SCRIPT_DATA_NUM_1");
        match e.key.as_str() {
            "TB_BaconShop_HP_107" => Some(FightPower::Sprout),
            "BG20_HERO_100p" => Some(FightPower::Glory),
            "BG22_HERO_002p" if waits && turn >= 7 => Some(FightPower::CopyAttack),
            "BG22_HERO_003p" if waits && turn >= 7 => Some(FightPower::CopyHealth),
            // A Tentacle that found space at once is on the board already.
            "BG23_HERO_201p" if waits && fighting.is_none_or(|b| b.len() >= 7) => {
                Some(FightPower::Tentacle(if (2..=10000).contains(&n) {
                    n
                } else {
                    0
                }))
            }
            "BG22_HERO_000p_Alt" if waits && n == 1 => Some(FightPower::Shot),
            _ => None,
        }
    }
    fn attachments<'a>(
        &self,
        cards: impl Iterator<Item = &'a Card>,
    ) -> Vec<crate::coach::Attachment> {
        let hosts = cards.map(|c| c.entity_id).collect::<HashSet<_>>();
        self.entities
            .values()
            .filter(|e| {
                !e.key.is_empty()
                    && e.s("ZONE") == "PLAY"
                    && e.s("CARDTYPE") == "ENCHANTMENT"
                    && hosts.contains(&e.n("ATTACHED"))
            })
            .map(|e| crate::coach::Attachment {
                host: e.n("ATTACHED"),
                card: e.key.clone(),
                values: ["TAG_SCRIPT_DATA_NUM_1", "TAG_SCRIPT_DATA_NUM_2"]
                    .map(|k| e.s(k).parse().ok()),
            })
            .collect()
    }
    fn fighters(&self) -> Option<(i32, &Entity, &Entity)> {
        let (local, p) = self.local()?;
        let hero = self.entities.get(&p.n("HERO_ENTITY"))?;
        let pid = hero.n("PLAYER_ID");
        if pid == 0 || !(pid == local || pid == p.n("BACON_DUO_TEAMMATE_PLAYER_ID")) {
            return None;
        }
        let dummy = self.dummy();
        let enemy = self.entities.values().find(|e| {
            e.s("CARDTYPE") == "HERO"
                && e.s("ZONE") == "PLAY"
                && e.n("CONTROLLER") == dummy
                && e.yes("PLAYER_ID")
        })?;
        Some((local, hero, enemy))
    }
    fn pair(
        &self,
        cat: &Catalog,
        s: State,
        fighters: (i32, &Entity, &Entity),
        reserve: bool,
    ) -> Wave {
        let (local, hero, e) = fighters;
        let dummy = self.dummy();
        let turn = s.turn;
        let left = Seen {
            drift: None,
            creation: None,
            reanimation: None,
            unopposed: reserve && !s.board.is_empty(),
            secrets: self.secrets(local),
            deity: s.deity,
            whelp: self.whelp(hero),
            power: self.fight_power(hero, turn, Some(&s.board)),
            turn,
            hero: self.card(hero, cat).name,
            tier: hero.n("PLAYER_TECH_LEVEL"),
            gems: s.gems,
            board: s.board,
        };
        let right = Seen {
            drift: None,
            creation: None,
            reanimation: None,
            unopposed: reserve && !s.opponent_board.is_empty(),
            secrets: self.secrets(dummy),
            deity: self.deity(dummy),
            whelp: self.whelp(e),
            power: self.fight_power(e, turn, Some(&s.opponent_board)),
            turn,
            hero: self.card(e, cat).name,
            tier: e.n("PLAYER_TECH_LEVEL"),
            gems: s.enemy_gems,
            board: s.opponent_board,
        };
        Wave {
            ours: hero.n("PLAYER_ID") == local,
            left,
            right,
        }
    }
    fn capture_pair(&mut self, cat: &Catalog, opening: bool) {
        let turn = self.turn();
        if self.fight_start.map(|v| v.0) != Some(turn)
            || self.tape.stages.get(&turn).is_some_and(|v| {
                if opening {
                    v.opening.is_some()
                } else {
                    v.finish.is_some()
                }
            })
        {
            return;
        }
        let Some(fighters) = self.fighters() else {
            return;
        };
        let Some(s) = self
            .snapshot(cat)
            .filter(|s| s.phase == "combat" && s.valid())
        else {
            return;
        };
        let wave = self.pair(cat, s, fighters, false);
        let effects = self.attachments(wave.left.board.iter().chain(&wave.right.board));
        let stages = self.tape.stages.entry(turn).or_default();
        let key = if opening {
            stages.opening = Some(wave);
            "opening"
        } else {
            stages.finish = Some(wave);
            "finish"
        };
        stages.effects.insert(key.into(), effects);
    }
    fn scout(&mut self, cat: &Catalog) {
        let Some((local, hero, e)) = self.fighters() else {
            return;
        };
        let pid = hero.n("PLAYER_ID");
        let turn = self.turn();
        let key = (turn, hero.id, e.id);
        if self.wave_key == key {
            return;
        }
        let Some(mut s) = self.snapshot(cat).filter(|s| s.phase == "combat") else {
            return;
        };
        // The final hero attack can reveal the fourth board without a minion
        // duel. Accept only a new reserve facing a previously recorded opponent.
        let enemy = e.n("PLAYER_ID");
        let reserve = s.board.is_empty() || s.opponent_board.is_empty();
        if reserve {
            let [ours, theirs] = &self.first_boards;
            let known =
                |team: &[(i32, Seen)], id| team.iter().any(|(n, b)| *n == id && b.turn == turn);
            if s.mode != "duos"
                || enemy <= 0
                || enemy == pid
                || s.board.is_empty() == s.opponent_board.is_empty()
                || known(ours, pid) != s.board.is_empty()
                || known(theirs, enemy) != s.opponent_board.is_empty()
                || ours
                    .iter()
                    .chain(theirs)
                    .filter(|(_, b)| b.turn == turn)
                    .count()
                    != 3
            {
                return;
            }
        }
        // scout is invoked at the first attack, after start-of-combat buffs.
        for c in s.board.iter_mut().chain(&mut s.opponent_board) {
            c.after_opening = true
        }
        let duos = s.mode == "duos";
        let Wave {
            mut left,
            mut right,
            ..
        } = self.pair(cat, s, (local, hero, e), reserve);
        if self.wave_key.0 != turn
            && let Some(stage) = self.tape.stages.get(&turn)
        {
            stage.pending_copy(&mut left, true);
            stage.pending_copy(&mut right, false);
        }
        for (boards, id, side) in [
            (&self.first_boards[0], pid, &mut left),
            (&self.first_boards[1], enemy, &mut right),
        ] {
            if boards.iter().any(|(p, b)| *p == id && b.turn == turn) {
                for c in &mut side.board {
                    c.combat.wingmen = false;
                }
            }
        }
        self.wave_key = key;
        self.changes += 1;
        if duos && enemy > 0 && enemy != pid {
            let [our, their] = &mut self.first_boards;
            for (team, id, board) in [(&mut *our, pid, &left), (&mut *their, enemy, &right)] {
                team.retain(|(_, b)| b.turn == turn);
                if !team.iter().any(|(pid, _)| *pid == id) {
                    team.push((id, board.clone()))
                }
            }
            if our.len() == 2
                && their.len() == 2
                && !our.iter().any(|(id, _)| their.iter().any(|(x, _)| id == x))
            {
                self.teams.entry(turn).or_insert_with(|| {
                    [
                        our[0].1.clone(),
                        our[1].1.clone(),
                        their[0].1.clone(),
                        their[1].1.clone(),
                    ]
                });
            }
        }
        if !self.scouted.get(&enemy).is_some_and(|x| x.turn == turn)
            && let Some(prev) = self.scouted.insert(enemy, right.clone())
        {
            self.prior.insert(enemy, prev);
        }
        if pid != local && !self.ally.as_ref().is_some_and(|x| x.turn == turn) {
            self.ally = Some(left.clone())
        }
        if reserve {
            // Keep the real second fight intact. There was no third 1v1.
            return;
        }
        let wave = Wave {
            ours: pid == local,
            left,
            right,
        };
        if wave.ours && !self.history.last().is_some_and(|w| w.left.turn == turn) {
            self.history.push(wave.clone())
        }
        if self.recording {
            let n = self
                .tape
                .waves
                .iter()
                .rev()
                .take_while(|w| w.left.turn == turn)
                .count()
                + 1;
            let effects = self.attachments(wave.left.board.iter().chain(&wave.right.board));
            self.tape
                .stages
                .entry(turn)
                .or_default()
                .effects
                .insert(format!("wave{n}"), effects);
            self.tape.waves.push(wave.clone());
        }
        // Later waves contain damaged survivors. Never label them as the opener.
        if self.opening.as_ref().is_none_or(|w| w.left.turn != turn) {
            self.opening = Some(wave.clone());
            self.second = None;
        } else if self.second.is_none() {
            self.second = Some(wave.clone());
        }
        self.wave = Some(wave);
    }
    /// A rival's last seen board as it may stand in this turn's fight.
    pub fn rival(&self, s: &State, id: i32, cat: &Catalog) -> Option<Seen> {
        Some(self.expected(s, id, self.scouted.get(&id)?, cat))
    }
    /// The same for the partner, unless Duos Link shares the live board.
    pub fn partner(&self, s: &State, cat: &Catalog) -> Option<Seen> {
        Some(self.expected(s, s.partner, self.ally.as_ref()?, cat))
    }
    /// Solo keeps the board as it was, because no recorded Solo game has checked
    /// the growth yet.
    fn expected(&self, s: &State, id: i32, seen: &Seen, cat: &Catalog) -> Seen {
        let mut b = seen.clone();
        if s.mode != "duos" || s.turn <= b.turn {
            return b;
        }
        // The newest one counts, as in the standings.
        let hero = self.entities.values().rev().find(|e| {
            e.s("CARDTYPE") == "HERO"
                && matches!(e.s("ZONE"), "PLAY" | "SETASIDE")
                && e.n("PLAYER_ID") == id
                && e.yes("PLAYER_LEADERBOARD_PLACE")
        });
        // Everyone can see a rival's Tavern Tier on the leaderboard. It decides the
        // damage. Notes about the partner name the turn their tier was seen.
        if id != s.partner {
            b.tier = b.tier.max(hero.map_or(0, |e| e.n("PLAYER_TECH_LEVEL")));
        }
        let out = hero.is_some_and(|e| e.hp() + e.n("ARMOR") <= 0);
        let idle = (self.prior.get(&id)).is_some_and(|old| crate::drift::stopped(old, seen));
        b.drift = if out || idle {
            Some(crate::drift::Drift::STOPPED)
        } else {
            crate::drift::Drift::between(cat, &s.mode, b.turn, s.turn).map(|d| {
                if id == s.partner {
                    d
                } else {
                    d.against(s.turn - b.turn)
                }
            })
        };
        b
    }
    pub fn lobby(&self, cat: &Catalog) -> Vec<(i32, i32, Card, i32, i32, String)> {
        let mut rows = BTreeMap::new();
        if let Some((local, p)) = self.local() {
            for e in self.entities.values().filter(|e| {
                e.s("CARDTYPE") == "HERO"
                    && matches!(e.s("ZONE"), "PLAY" | "SETASIDE")
                    && e.yes("PLAYER_ID")
                    && e.yes("PLAYER_LEADERBOARD_PLACE")
            }) {
                let id = e.n("PLAYER_ID");
                let role = if id == local {
                    "You"
                } else if id == p.n("BACON_DUO_TEAMMATE_PLAYER_ID") {
                    "Ally"
                } else if id == p.n("NEXT_OPPONENT_PLAYER_ID")
                    || id == p.n("NEXT_OPPONENT_TEAMMATE_PLAYER_ID")
                {
                    "Next"
                } else {
                    ""
                };
                rows.insert(
                    id,
                    (
                        e.n("PLAYER_LEADERBOARD_PLACE"),
                        id,
                        self.card(e, cat),
                        e.n("PLAYER_TECH_LEVEL"),
                        (e.hp() + e.n("ARMOR")).max(0),
                        role.into(),
                    ),
                );
            }
        }
        let mut v: Vec<_> = rows.into_values().collect();
        v.sort_by_key(|x| x.0);
        v
    }
}
#[derive(Default)]
pub struct Tail {
    pub parser: Parser,
    path: PathBuf,
    offset: u64,
    pub idle: bool,
    searched: Option<Instant>,
}
/// Decides when a change in the log is worth showing. The game writes one
/// action as many lines, and half an action is a wrong board.
#[derive(Default)]
pub struct Pace {
    since: Option<Instant>,
}
impl Pace {
    /// How often to look at the log. One look takes well under a millisecond.
    pub const LOOK: Duration = Duration::from_millis(20);
    /// Show an action at the latest after this, even if lines keep coming.
    const LATEST: Duration = Duration::from_millis(110);
    /// Fights write all the time and nobody acts on them.
    const COMBAT: Duration = Duration::from_millis(175);
    pub fn ready(&mut self, changed: bool, combat: bool, now: Instant) -> bool {
        if changed && self.since.is_none() {
            self.since = Some(now);
        }
        let Some(since) = self.since else {
            return false;
        };
        let age = now.saturating_duration_since(since);
        let done = if combat {
            age >= Self::COMBAT
        } else {
            !changed || age >= Self::LATEST
        };
        if done {
            self.since = None;
        }
        done
    }
}
impl Tail {
    /// The newest log. Looking through every past session is slow, so an open
    /// log is only checked against newer ones once a second.
    fn find(&mut self, dir: &Path) -> Option<PathBuf> {
        const AGAIN: Duration = Duration::from_secs(1);
        if self.searched.is_some_and(|t| t.elapsed() < AGAIN) && self.path.is_file() {
            return Some(self.path.clone());
        }
        self.searched = Some(Instant::now());
        crate::data::latest(dir)
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn poll(&mut self, dir: &Path, cat: &Catalog) -> Result<bool> {
        let Some(path) = self.find(dir) else {
            let change = !self.idle;
            self.idle = true;
            return Ok(change);
        };
        let mut file = File::open(&path)?;
        let m = file.metadata()?;
        let idle = m.modified()?.elapsed().is_ok_and(|d| d.as_secs() > 120);
        let mut changed = idle != self.idle;
        self.idle = idle;
        if self.path != path || m.len() < self.offset {
            self.parser = Parser {
                recording: self.parser.recording,
                results: std::mem::take(&mut self.parser.results),
                ..Default::default()
            };
            self.offset = 0;
            self.path = path;
            changed = true
        }
        if m.len() == self.offset {
            return Ok(changed);
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut input = BufReader::new(file.take(m.len() - self.offset));
        let mut line = vec![];
        let before = self.parser.changes;
        let finishes = self.parser.completed.len();
        while input.read_until(10, &mut line)? > 0 {
            if line.last() != Some(&10) {
                break;
            }
            self.offset += line.len() as u64;
            self.parser.feed_live(&String::from_utf8_lossy(&line), cat);
            line.clear()
        }
        Ok(changed || before != self.parser.changes || finishes != self.parser.completed.len())
    }
}

#[cfg(test)]
mod pace_tests {
    use super::*;
    #[test]
    fn an_action_is_shown_once_its_lines_stop() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut p = Pace::default();
        assert!(!p.ready(false, false, at(0)));
        assert!(!p.ready(true, false, at(20)));
        assert!(!p.ready(true, false, at(40)));
        assert!(p.ready(false, false, at(60)));
        assert!(!p.ready(false, false, at(80)));
    }
    #[test]
    fn a_long_burst_and_a_fight_still_get_through() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut p = Pace::default();
        let shown = |p: &mut Pace, combat| {
            (0..50)
                .filter(|i| p.ready(true, combat, at(i * 20)))
                .count()
        };
        assert_eq!(shown(&mut p, false), 7);
        assert!(shown(&mut Pace::default(), true) <= 6);
    }
}
#[cfg(test)]
mod attack_tests {
    use super::*;
    #[test]
    fn opponent_gems_follow_combat_alias_and_expire() {
        let cat = Catalog::default();
        let mut p = Parser::default();
        for line in [
            "Player EntityID=5 PlayerID=2",
            "tag=BACON_DUO_TEAMMATE_PLAYER_ID value=4",
            "Player EntityID=6 PlayerID=10",
            "tag=BACON_DUMMY_PLAYER value=1",
            "TAG_CHANGE Entity=temporary tag=BACON_CURRENT_COMBAT_PLAYER_ID value=8",
            "TAG_CHANGE Entity=temporary tag=BACON_BLOODGEMBUFFHEALTHVALUE value=6",
            "TAG_CHANGE Entity=temporary tag=BACON_CURRENT_COMBAT_PLAYER_ID value=0",
            "TAG_CHANGE Entity=temporary tag=BACON_BLOODGEMBUFFHEALTHVALUE value=7",
        ] {
            p.power(line, &cat);
        }
        assert_eq!(p.entities[&6].gems(), (1, 7));
        assert_eq!(p.entities[&5].gems(), (1, 1));
    }
    #[test]
    fn partially_spent_divine_shield_survives_roundtrip() {
        let p = Parser::default();
        let e = Entity {
            tags: HashMap::from([
                ("DIVINE_SHIELD".into(), "3".into()),
                ("DIVINE_SHIELD_DAMAGE".into(), "1".into()),
            ]),
            ..Default::default()
        };
        let c = p.card(&e, &Catalog::default());
        let saved: Card = serde_json::from_value(serde_json::json!(c)).unwrap();
        assert!(saved.divine_shield);
        assert_eq!(saved.combat.extra_shields, 1);
    }
    #[test]
    fn secrets_belong_to_the_active_controller_and_expire() {
        let mut p = Parser::default();
        let cat = Catalog::default();
        for (id, key, tag) in [
            (4, "TB_Bacon_Secrets_15", "SECRET"),
            (6, "BG27_Quest_802", "QUEST"),
            (8, "BG_OldGod", "OTHER"),
        ] {
            p.entities.insert(
                id,
                Entity {
                    id,
                    key: key.into(),
                    ..Default::default()
                },
            );
            p.set(id, "CONTROLLER", "5", &cat);
            p.set(id, "ZONE", "SECRET", &cat);
            p.set(id, tag, "1", &cat);
        }
        assert!(p.secrets(13).is_empty());
        assert_eq!(p.secrets(5), vec!["TB_Bacon_Secrets_15"]);
        p.set(4, "ZONE", "GRAVEYARD", &cat);
        assert!(p.secrets(5).is_empty());
    }
    #[test]
    fn a_rival_is_expected_to_have_grown_unless_nobody_plays() {
        let mut cat = Catalog::default();
        for (turn, stats) in [(6, 50), (7, 100), (8, 150), (9, 300), (10, 600)] {
            for mode in ["duos", "solo"] {
                cat.averages.insert((mode.into(), turn), stats);
            }
        }
        let seen = |turn, attack| Seen {
            turn,
            tier: 3,
            board: vec![Card {
                card_id: "A".into(),
                attack,
                health: 10,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut p = Parser::default();
        // Entity 1 is a hero the rival no longer plays.
        for (key, id, player, health) in [
            ("replaced", 1, "5", "0"),
            ("partner", 2, "2", "20"),
            ("rival", 5, "5", "20"),
        ] {
            let tags = [
                ("CARDTYPE", "HERO"),
                ("ZONE", "PLAY"),
                ("PLAYER_ID", player),
                ("PLAYER_LEADERBOARD_PLACE", "1"),
                ("PLAYER_TECH_LEVEL", "5"),
                ("HEALTH", health),
            ];
            let e = Entity {
                id,
                key: key.into(),
                tags: HashMap::from(tags.map(|(k, v)| (k.into(), v.into()))),
            };
            p.entities.insert(id, e);
        }
        p.scouted.insert(5, seen(7, 20));
        p.ally = Some(seen(9, 20));
        let mut s = State {
            mode: "duos".into(),
            turn: 10,
            partner: 2,
            ..Default::default()
        };
        // The leaderboard shows the tier of today. Stats grow with the averages.
        let b = p.rival(&s, 5, &cat).unwrap();
        assert_eq!((b.tier, b.turn, b.board[0].attack), (5, 7, 20));
        assert!(b.usable(10) && (100..150).contains(&b.likely().unwrap()));
        let ally = p.partner(&s, &cat).unwrap();
        assert_eq!(ally.tier, 3);
        assert!((45..60).contains(&ally.likely().unwrap()));
        assert!(p.rival(&s, 6, &cat).is_none());
        // Without an average the old rule holds.
        s.turn = 11;
        assert!(!p.rival(&s, 5, &cat).unwrap().usable(11));
        s.turn = 10;
        s.mode = "solo".into();
        let solo = p.rival(&s, 5, &cat).unwrap();
        assert!(solo.drift.is_none() && !solo.usable(10) && solo.tier == 3);
        s.mode = "duos".into();
        // The same board twice means that the player has left.
        p.prior.insert(5, seen(4, 20));
        let left = p.rival(&s, 5, &cat).unwrap();
        assert!(left.usable(10) && left.likely().is_none());
        p.prior.clear();
        assert!(p.rival(&s, 5, &cat).unwrap().likely().is_some());
        p.set(5, "DAMAGE", "20", &cat);
        assert!(p.rival(&s, 5, &cat).unwrap().likely().is_none());
        // The recording itself stays as it was seen.
        assert!(p.scouted[&5].drift.is_none() && p.scouted[&5].tier == 3);
    }
    #[test]
    fn phase_end_clears_both_fights() {
        let mut p = Parser {
            opening: Some(Wave::default()),
            second: Some(Wave::default()),
            ..Default::default()
        };
        p.feed_live("PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_IN_COMBAT_PHASE value=0",&Catalog::default());
        assert!(p.displayed_wave().is_none() && p.second_wave().is_none());
    }
    #[test]
    fn whelp_requires_matching_active_power_and_consistent_tags() {
        let mut p = Parser::default();
        let hero = Entity {
            key: "BG22_HERO_305_SKIN_D".into(),
            tags: HashMap::from([("CONTROLLER".into(), "11".into())]),
            ..Default::default()
        };
        let power = Entity {
            key: "BG22_HERO_305p".into(),
            tags: HashMap::from([
                ("CONTROLLER".into(), "11".into()),
                ("ZONE".into(), "PLAY".into()),
                ("TAG_SCRIPT_DATA_NUM_1".into(), "12".into()),
                ("TAG_SCRIPT_DATA_NUM_3".into(), "11".into()),
            ]),
            ..Default::default()
        };
        p.entities.insert(1, power);
        assert_eq!(p.whelp(&hero), Some(12));
        let cat = Catalog::default();
        p.set(1, "TAG_SCRIPT_DATA_NUM_3", "10", &cat);
        assert_eq!(p.whelp(&hero), None);
        p.set(1, "TAG_SCRIPT_DATA_NUM_3", "11", &cat);
        p.set(1, "ZONE", "SETASIDE", &cat);
        assert_eq!(p.whelp(&hero), None);
        p.set(1, "ZONE", "PLAY", &cat);
        p.set(1, "CONTROLLER", "2", &cat);
        assert_eq!(p.whelp(&hero), None);
    }
    #[test]
    fn a_hero_power_is_read_only_while_it_still_has_something_to_do() {
        let cat = Catalog::default();
        let hero = Entity {
            tags: HashMap::from([("CONTROLLER".into(), "11".into())]),
            ..Default::default()
        };
        let read = |key: &str, n: &str, ready: &str, turn, board: Option<&[Card]>| {
            let mut p = Parser::default();
            let power = Entity {
                key: key.into(),
                tags: HashMap::from([
                    ("CONTROLLER".into(), "11".into()),
                    ("ZONE".into(), "PLAY".into()),
                    ("TRIGGER_VISUAL".into(), ready.into()),
                    ("TAG_SCRIPT_DATA_NUM_1".into(), n.into()),
                ]),
                ..Default::default()
            };
            p.entities.insert(1, power);
            let found = p.fight_power(&hero, turn, board);
            p.set(1, "CONTROLLER", "2", &cat);
            assert_eq!(p.fight_power(&hero, turn, board), None);
            found
        };
        let full = vec![Card::default(); 7];
        let (full, some) = (Some(&full[..]), Some(&full[..5]));
        let drek = "BG22_HERO_002p";
        assert_eq!(read(drek, "1", "1", 7, full), Some(FightPower::CopyAttack));
        assert_eq!(read(drek, "1", "1", 6, full), None);
        assert_eq!(read(drek, "0", "0", 9, full), None);
        assert_eq!(read(drek, "1", "0", 9, None), Some(FightPower::CopyAttack));
        let vann = "BG22_HERO_003p";
        assert_eq!(read(vann, "1", "1", 8, full), Some(FightPower::CopyHealth));
        let ozumat = "BG23_HERO_201p";
        assert_eq!(
            read(ozumat, "9", "1", 5, full),
            Some(FightPower::Tentacle(9))
        );
        assert_eq!(
            read(ozumat, "0", "1", 5, full),
            Some(FightPower::Tentacle(0))
        );
        assert_eq!(read(ozumat, "9", "1", 5, some), None);
        let tavish = "BG22_HERO_000p_Alt";
        assert_eq!(read(tavish, "1", "1", 4, some), Some(FightPower::Shot));
        assert_eq!(read(tavish, "0", "0", 4, some), None);
        let always = [
            ("TB_BaconShop_HP_107", FightPower::Sprout),
            ("BG20_HERO_100p", FightPower::Glory),
        ];
        for (key, power) in always {
            assert_eq!(read(key, "0", "0", 2, some), Some(power));
        }
    }
    #[test]
    fn confirmed_pair_records_both_sides_once_and_excludes_hero_hits() {
        let mut p = Parser {
            recording: true,
            game: 1,
            fight_start: Some((3, 5, 20)),
            ..Default::default()
        };
        let cat = Catalog::default();
        p.players.insert(1, 2);
        p.tape.waves.push(Wave {
            left: Seen {
                turn: 3,
                ..Default::default()
            },
            ..Default::default()
        });
        for id in 1..=5 {
            p.entities.insert(
                id,
                Entity {
                    id,
                    key: format!("unit{id}"),
                    ..Default::default()
                },
            );
        }
        p.set(2, "TURN", "3", &cat);
        for id in 3..=5 {
            p.set(
                id,
                "CARDTYPE",
                if id == 5 { "HERO" } else { "MINION" },
                &cat,
            );
            p.set(id, "CONTROLLER", if id == 3 { "1" } else { "9" }, &cat);
            p.set(id, "HEALTH", "5", &cat);
        }
        for msg in [
            "Entity=3 tag=ATTACKING value=1",
            "Entity=4 tag=DEFENDING value=1",
            "Entity=4 tag=DEFENDING value=1",
            "Entity=3 tag=DAMAGE value=2",
            "Entity=3 tag=ATTACKING value=0",
            "Entity=3 tag=ATTACKING value=1",
            "Entity=5 tag=DEFENDING value=1",
        ] {
            p.power(&format!("TAG_CHANGE {msg}"), &cat);
        }
        assert_eq!(p.tape.attacks.len(), 1);
        let a = &p.tape.attacks[0];
        assert!(a.attacker.starts_with("Ally") && a.defender.starts_with("Enemy"));
        assert_eq!(a.after, Some((3, 5)));
    }
}
