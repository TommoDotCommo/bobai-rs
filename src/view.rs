use crate::{
    combat,
    drift::OLDEST,
    log::{Parser, Seen},
    model::*,
    planner::*,
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
#[derive(Default, Clone, Debug)]
pub enum TrackerRow {
    #[default]
    Text,
    Budget {
        gold: i32,
        refresh: i32,
        free: i32,
        rolls: i32,
        reserve: i32,
    },
    Level {
        cost: i32,
        remaining: i32,
        reserve: i32,
    },
    Ranking {
        rank: usize,
        avg: f64,
        games: i32,
    },
    Results {
        mode: String,
        placements: Vec<i32>,
    },
    BuildRecord {
        name: String,
        played: usize,
        wins: usize,
        average: f64,
        first: bool,
    },
    Section(String),
    Match {
        place: i32,
        hero: String,
        turn: i32,
        mode: String,
        date: String,
        build: String,
    },
    BuildCard {
        compact: String,
        triple: bool,
    },
    RefreshEstimate {
        headline: String,
        budget: String,
    },
    Standing {
        scout: Option<Box<Seen>>,
        age: i32,
        place: i32,
        hero: String,
        role: String,
        tier: i32,
        hp: i32,
        tribe: String,
    },
}
#[derive(Default, Clone, Serialize, Debug)]
pub struct Row {
    pub name: String,
    pub detail: String,
    pub art: String,
    #[serde(skip)]
    pub display: TrackerRow,
    #[serde(skip)]
    pub target: Option<(i32, bool, String, bool)>,
    #[serde(skip)]
    pub progress: Option<(usize, usize)>,
}
fn row(a: impl Into<String>, b: impl Into<String>, c: impl Into<String>) -> Row {
    Row {
        name: a.into(),
        detail: b.into(),
        art: c.into(),
        ..Default::default()
    }
}
#[derive(Clone, Default, Serialize)]
pub struct Page {
    pub title: String,
    pub rows: Vec<Row>,
}
fn page(t: impl Into<String>, rows: Vec<Row>) -> Page {
    Page {
        title: t.into(),
        rows,
    }
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum BuildRole {
    Key,
    Support,
}

impl BuildRole {
    pub fn for_card(b: &Build, c: &Card) -> Option<Self> {
        if !c.minion() {
            return None;
        }
        if b.engines.contains(&c.name) {
            Some(Self::Key)
        } else if b.support.contains(&c.name) {
            Some(Self::Support)
        } else {
            None
        }
    }
}

// Pinning is a visual preference. Planner actions and partner choices stay intact.
pub fn build_badges(s: &State, cat: &Catalog, pin: Option<&Build>, base: &[Badge]) -> Vec<Badge> {
    let mut badges = base.to_vec();
    let (zone, count, cards) = match s.phase.as_str() {
        "recruit" if !s.alternate && s.choices.is_empty() => (0, s.shop.len(), &s.shop),
        "pick" if !s.alternate && (2..=4).contains(&s.slots) => (3, s.slots, &s.choices),
        "pick" if s.alternate && s.slots == 5 => (WARP_ZONE, s.slots, &s.choices),
        _ => return badges,
    };
    for mark in badges
        .iter_mut()
        .filter(|m| m.zone == zone && pin.is_some())
    {
        mark.label = mark
            .label
            .split(" · ")
            .filter(|v| !matches!(*v, "CORE" | "SUPPORT"))
            .collect::<Vec<_>>()
            .join(" · ");
        if mark.note.starts_with("Fit ") {
            mark.note.clear();
        }
        if mark
            .outlook
            .as_ref()
            .is_some_and(|o| matches!(o.later.as_str(), "Engine" | "Support" | "Build core"))
        {
            mark.outlook = None;
        }
    }
    for c in cards {
        let role = if let Some(b) = pin {
            BuildRole::for_card(b, c)
        } else {
            cat.builds
                .iter()
                .any(|b| BuildRole::for_card(b, c) == Some(BuildRole::Key))
                .then_some(BuildRole::Key)
        };
        let Some(role) = role else {
            continue;
        };
        if c.zone_position < 1 || c.zone_position as usize > count {
            continue;
        }
        if let Some(mark) = badges
            .iter_mut()
            .find(|m| m.zone == zone && m.slot == c.zone_position)
        {
            mark.role = Some(role);
            if mark.label == "CORE" || mark.label == "SUPPORT" {
                mark.label.clear();
            }
            if let Some(action) = mark.label.strip_suffix(" · CORE") {
                mark.label = action.to_string();
            }
        } else {
            badges.push(Badge {
                zone,
                count,
                slot: c.zone_position,
                role: Some(role),
                ..Default::default()
            });
        }
    }
    badges
}
pub fn build_locations(s: &State, name: &str) -> String {
    let mut parts = Vec::new();
    for (label, zone) in [
        ("Board", &s.board),
        ("Hand", &s.hand),
        ("Shop", &s.shop),
        ("Offer", &s.choices),
    ] {
        for c in zone
            .iter()
            .filter(|c| c.name == name && c.zone_position > 0)
        {
            let label = match c.restriction() {
                Some(HandRestriction::Locked) if label == "Hand" => "Locked H",
                Some(HandRestriction::DiesOnPlay) if label == "Hand" => "Hold H",
                _ => label,
            };
            parts.push(format!("{label} {}", c.zone_position));
        }
    }
    parts.join(" · ")
}
pub fn pinned_guide(s: &State, cat: &Catalog, b: &Build) -> Page {
    build_guide(s, cat, Some(b), true)
}
pub fn build_on_page<'a>(cat: &'a Catalog, page: &Page) -> Option<&'a Build> {
    let name = pin_target(page)?;
    cat.builds.iter().find(|b| b.name == name)
}
pub fn pin_target(page: &Page) -> Option<&str> {
    if page.title == "Build guide" {
        Some(&page.rows.first().filter(|r| r.progress.is_some())?.name)
    } else if page.rows.iter().any(|r| r.name == "How to play") {
        Some(&page.title)
    } else {
        None
    }
}

/// Marker row for the five-card Timewarped Tavern.
pub const WARP_ZONE: usize = 5;
pub const TABS: [&str; 6] = ["Lobby", "Shop", "Cards", "Builds", "Meta", "Runs"];
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Badge {
    pub zone: usize,
    pub count: usize,
    pub slot: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grade: Option<char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<BuildRole>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outlook: Option<Outlook>,
    pub label: String,
    pub note: String,
}
#[derive(Clone, Default, Serialize)]
pub struct FightSummary {
    pub title: &'static str,
    pub matchup: String,
    pub odds: [i32; 3],
}
#[derive(Clone, Default, Serialize)]
pub struct View {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prior_fights: Vec<FightSummary>,
    #[serde(skip)]
    pub counters: Vec<(&'static str, String)>,
    #[serde(skip)]
    pub stale_odds: bool,
    #[serde(skip)]
    pub survival_warning: bool,
    pub status: String,
    pub strength: String,
    pub share: Option<i32>,
    pub context: String,
    pub advice: Row,
    pub notes: Vec<(String, String)>,
    pub matchup: String,
    pub stress_odds: Option<[i32; 3]>,
    pub team_odds: bool,
    #[serde(skip)]
    pub in_combat: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<crate::replacement::PassTrial>,
    pub odds: Option<[i32; 3]>,
    pub plan: Vec<Action>,
    #[serde(skip)]
    pub plan_art: Vec<String>,
    pub badges: Vec<Badge>,
    #[serde(skip)]
    pub build_state: Option<Box<State>>,
    /// The Timewarped Tavern. Its cards lie elsewhere, so nothing is drawn on it.
    #[serde(skip)]
    pub visit: Option<Box<State>>,
    pub picking: bool,
    #[serde(skip)]
    pub tabs: [Vec<Page>; 6],
    /// Opening moves the planner ranked right behind its first choice.
    #[serde(skip)]
    pub others: Vec<Action>,
    /// Board positions to trade, counted from zero, once the turn is spent.
    #[serde(skip)]
    pub swap: Option<(usize, usize)>,
    #[serde(skip)]
    pub cues: Vec<crate::cues::Cue>,
    #[serde(skip)]
    pub answers: Vec<crate::answer::Answer>,
    #[serde(skip)]
    pub loose: Vec<crate::moment::Loose>,
    #[serde(skip)]
    pub clock: crate::moment::Clock,
    #[serde(skip)]
    pub rivals: Vec<Rival>,
    #[serde(skip)]
    pub story: Option<crate::story::Story>,
    /// The player's own notes for this moment.
    #[serde(skip)]
    pub reminders: Vec<String>,
    /// The player's board beside the average one of this turn.
    #[serde(skip)]
    pub pace: Option<crate::pace::Pace>,
    /// The partner's board as the plan saw it.
    #[serde(skip)]
    pub ally: Vec<Card>,
    /// What looking ahead says about the plan, if the player wants to know.
    #[serde(skip)]
    pub second: Option<crate::second::Second>,
    /// The game is still working on the last move.
    #[serde(skip)]
    pub between: bool,
    /// The cards are not where the state says, so nothing may be drawn on them.
    #[serde(skip)]
    pub bare: bool,
}
/// Keeps the advice in place while the game works on a move.
///
/// Hearthstone takes about half a second to answer, and until then nobody knows
/// what can be done next. An empty panel after every single move only flickers.
#[derive(Default)]
pub struct Hold {
    last: Option<(u32, View)>,
    since: Option<Instant>,
}
impl Hold {
    /// After this long something else is going on.
    pub const LONGEST: Duration = Duration::from_millis(1500);
    /// What to show instead of this view, if it has nothing to say yet.
    pub fn instead(&mut self, game: u32, v: &View, now: Instant) -> Option<View> {
        if !v.between {
            return None;
        }
        let since = *self.since.get_or_insert(now);
        if now.saturating_duration_since(since) >= Self::LONGEST {
            self.last = None;
        }
        let (_, last) = self.last.as_ref().filter(|(g, _)| *g == game)?;
        // Cards on the table are moving. Marks would point at the wrong ones.
        let mut held = View {
            clock: v.clock,
            between: true,
            ..last.clone()
        };
        held.unmark();
        Some(held)
    }
    /// Remembers what the player sees now.
    pub fn keep(&mut self, game: u32, v: &View) {
        if v.between {
            return;
        }
        self.since = None;
        self.last = (!v.plan.is_empty()).then(|| (game, v.clone()));
    }
    pub fn waiting(&self) -> bool {
        self.last.is_some() && self.since.is_some()
    }
    /// The old advice has stood for too long. Time to look again.
    pub fn stale(&self, now: Instant) -> bool {
        let long = |t| now.saturating_duration_since(t) >= Self::LONGEST;
        self.last.is_some() && self.since.is_some_and(long)
    }
}
/// The most dangerous minions of the opponent, where they stand on screen now.
pub fn threats(p: &Parser, cat: &Catalog) -> Vec<Badge> {
    let table = p.screen().snapshot(cat).filter(|s| s.phase == "combat");
    let board = table.map_or_else(Vec::new, |s| s.opponent_board);
    let mut threats: Vec<_> = board
        .iter()
        .filter(|c| {
            c.health > 0
                && (c.attack >= 10
                    || c.venomous
                    || c.poisonous
                    || c.windfury
                    || combat::splash_attacker(c)
                    || c.name == "Leeroy the Reckless")
        })
        .collect();
    threats.sort_by_key(|c| std::cmp::Reverse((c.venomous || c.poisonous, c.windfury, c.attack)));
    let mut v = View::default();
    for c in threats.into_iter().take(2) {
        let label = if combat::splash_attacker(c) {
            "CLEAVE".into()
        } else if c.venomous || c.poisonous {
            "POISON".into()
        } else if c.windfury {
            "WIND ×2".into()
        } else if c.name == "Leeroy the Reckless" {
            "LEEROY".into()
        } else {
            format!("{} ATK", c.attack)
        };
        v.badge(0, board.len(), c, label, "enemy".into());
    }
    v.badges
}
/// Moves the marks of a fight along with the minions they belong to.
///
/// Working out the whole panel again would simulate the same fight again.
#[derive(Default)]
pub struct Follow {
    view: Option<(u32, View)>,
    seen: u64,
    last: Option<Instant>,
}
impl Follow {
    const OFTEN: Duration = Duration::from_millis(150);
    /// Remembers what the panel says about this fight.
    pub fn keep(&mut self, game: u32, v: &View) {
        self.view = v.in_combat.then(|| (game, v.clone()));
    }
    pub fn waiting(&self, p: &Parser) -> bool {
        self.view.is_some() && self.seen != p.screen().changes
    }
    /// The same panel with its marks in new places, if they moved.
    pub fn moved(&mut self, p: &Parser, cat: &Catalog, now: Instant) -> Option<View> {
        let (_, v) = self.view.as_mut().filter(|(game, _)| *game == p.games)?;
        let changes = p.screen().changes;
        let early = |t: Instant| now.saturating_duration_since(t) < Self::OFTEN;
        if changes == self.seen || self.last.is_some_and(early) {
            return None;
        }
        (self.seen, self.last) = (changes, Some(now));
        let badges = threats(p, cat);
        (badges != v.badges).then(|| {
            v.badges = badges;
            v.clone()
        })
    }
}
/// Who the next fight is against, and how fresh our picture of them is.
#[derive(Clone, Debug, Default)]
pub struct Rival {
    /// The partner's opponent in Duos.
    pub partner: bool,
    pub hero: String,
    pub card_id: String,
    pub tier: i32,
    pub hp: i32,
    pub tribe: String,
    pub board: Vec<Card>,
    /// Turns since that board was seen. Empty when they are new.
    pub age: Option<i32>,
    /// Attack plus Health it has probably grown to, if that is worth a mention.
    pub likely: Option<i64>,
}
impl Rival {
    /// Boards change too much after two turns to plan around.
    pub fn stale(&self) -> bool {
        self.age.is_none_or(|n| n > 2)
    }
    pub fn seen(&self) -> String {
        if let (Some(n), Some(stats)) = (self.age, self.likely) {
            let ago = match n {
                1 => "Last turn".into(),
                n => format!("{n} turns ago"),
            };
            return format!("{ago}, now ~{}", about(stats));
        }
        match self.age {
            None => "Not met yet".into(),
            Some(0) => "Seen this turn".into(),
            Some(1) => "Seen last turn".into(),
            Some(n) if n > 2 => format!("Old board · {n} turns ago"),
            Some(n) => format!("Seen {n} turns ago"),
        }
    }
}
/// An estimate in two digits, so that it does not look measured.
fn about(n: i64) -> String {
    let step = 10_i64.pow(n.max(1).ilog10().saturating_sub(1));
    let n = (n + step / 2) / step * step;
    if n >= 10_000 {
        format!("{}k", n / 1000)
    } else {
        n.to_string()
    }
}
impl View {
    /// The shop is spent. Only the order of the board is left to think about.
    pub fn ready(&self) -> bool {
        !self.in_combat && !self.picking && self.plan.first().is_some_and(|a| a.kind == "END_TURN")
    }
    pub fn focus_hint(&self) -> Option<&(String, String)> {
        if self.survival_warning {
            return self.notes.iter().find(|(k, _)| k == "RISK");
        }
        [
            "LESSON", "DIP", "CLEAVE", "ORDER", "GROWTH", "TEAM", "ODDS", "VS", "POWER", "ALLY",
            "DUOS", "PLAN",
        ]
        .iter()
        .find_map(|label| self.notes.iter().find(|(k, _)| k == label))
    }
    fn note(&mut self, label: &str, value: impl Into<String>) {
        let v = value.into();
        if !v.is_empty() {
            self.notes.push((label.into(), v))
        }
    }
    /// Takes every mark off the cards.
    fn unmark(&mut self) {
        self.bare = true;
        self.cues.clear();
        self.badges.clear();
        self.answers.clear();
    }
    fn badge(
        &mut self,
        zone: usize,
        count: usize,
        c: &Card,
        label: impl Into<String>,
        note: String,
    ) {
        if zone == 2 || count == 0 || c.zone_position < 1 || c.zone_position as usize > count {
            return;
        }
        let label = label.into();
        if label.is_empty() && note.is_empty() {
            return;
        }
        self.badges.push(Badge {
            zone,
            count,
            slot: c.zone_position,
            grade: None,
            role: None,
            outlook: None,
            label,
            note,
        })
    }
    fn fight(
        &mut self,
        a: &[Card],
        g: Gems,
        own: Option<&Seen>,
        enemy: &Seen,
        cat: &Catalog,
        label: &str,
    ) {
        if a.is_empty() || enemy.board.is_empty() {
            return;
        }
        self.matchup = format!("{label} vs {} · T{}", enemy.hero, enemy.turn);
        if let Some(name) = own
            .and_then(|x| combat::wave_blockers(x).next())
            .or_else(|| combat::wave_blockers(enemy).next())
            .or_else(|| combat::omitted(a, &enemy.board))
        {
            self.note(
                "ODDS",
                format!(
                    "1v1 unavailable vs {} · T{} · {}",
                    enemy.hero,
                    enemy.turn,
                    combat::blocker_detail(name)
                ),
            );
            return;
        }
        for (side, b) in [(label, own), ("Rival", Some(enemy))] {
            if let Some(b) = b {
                for secret in &b.secrets {
                    self.matchup += &format!(" · {side}: {}", combat::secret_name(secret));
                }
            }
        }
        self.odds = Some(combat::wave_odds(
            a,
            &enemy.board,
            cat,
            (g, enemy.gems),
            320,
            (own, Some(enemy)),
        ))
    }
    pub fn duos_combat(
        &mut self,
        s: &State,
        cat: &Catalog,
        first: Option<&crate::log::Wave>,
        team: Option<&[Seen; 4]>,
        second: Option<&crate::log::Wave>,
    ) {
        let current = |b: &Seen| {
            b.turn == s.turn
                && !b.board.is_empty()
                && b.board.iter().all(|c| c.health > 0 && !c.name.is_empty())
        };
        self.advice.detail.clear();
        self.prior_fights.clear();
        self.odds = None;
        self.team_odds = false;
        self.matchup.clear();
        for (title, wave) in [
            ("First fight simulation", first),
            ("Second fight simulation", second),
        ] {
            let Some(w) = wave.filter(|w| current(&w.left) && current(&w.right)) else {
                continue;
            };
            let mut result = Self::default();
            result.fight(
                &w.left.board,
                w.left.gems,
                Some(&w.left),
                &w.right,
                cat,
                if w.ours { "You" } else { "Partner" },
            );
            if let Some(odds) = result.odds {
                self.prior_fights.push(FightSummary {
                    title,
                    matchup: result.matchup,
                    odds,
                });
            }
        }
        if let Some(boards) = team.filter(|boards| {
            boards.iter().all(current) && combat::team_blocker(boards.each_ref(), true).is_none()
        }) {
            self.team(boards.each_ref(), cat, true, s);
            if self.team_odds {
                self.advice.name = "Final fight simulation".into();
                return;
            }
        }
        if let Some(fight) = self.prior_fights.pop() {
            self.advice.name = fight.title.into();
            self.odds = Some(fight.odds);
            self.matchup = format!("1v1 · {}", fight.matchup);
        }
    }
    fn risk(&mut self, e: &combat::Estimate, s: &State, recent: bool) {
        let mut detail = format!(
            "~{:.1} average damage · ~{}% lethal · {} trials",
            e.damage, e.lethal, e.samples
        );
        if !recent {
            return;
        } else if s.turn >= 9 {
            if s.damage_cap > 0 && s.damage_cap < s.hp() {
                detail += &format!(
                    " · At least {} HP left at the damage cap",
                    s.hp() - s.damage_cap
                );
            } else if e.lethal >= 25 {
                self.survival_warning = true;
                self.notes.insert(
                    0,
                    (
                        "RISK".into(),
                        format!("{detail}. Check survival before leveling."),
                    ),
                );
                return;
            }
        }
        self.note("RISK", detail)
    }
    fn team(&mut self, boards: [&Seen; 4], cat: &Catalog, known: bool, s: &State) {
        if let Some(reason) = combat::team_blocker(boards, known) {
            self.note(
                "TEAM",
                format!("Duos odds unavailable · {}", combat::blocker_detail(reason)),
            );
            return;
        }
        if let Some(e) = combat::team_forecast(boards, cat, known, 800, s.hp(), s.damage_cap) {
            let odds = e.odds;
            self.stale_odds = !known && boards[1..].iter().any(|v| !v.usable(s.turn));
            if !known && boards[2].tier > 0 && boards[3].tier > 0 {
                self.risk(&e, s, !self.stale_odds);
            }
            self.notes.retain(|(label, _)| label != "ODDS");
            self.team_odds = true;
            self.odds = Some(odds);
            self.matchup = if known {
                {
                    let mut label = format!("Both teams · All four boards · T{}", boards[0].turn);
                    for (i, b) in boards.into_iter().enumerate() {
                        if b.unopposed {
                            let side = if i < 2 { "Friendly" } else { "Enemy" };
                            label += &format!(" · {side} reserve included");
                        }
                        for key in &b.secrets {
                            label += &format!(" · {}", combat::secret_name(key));
                        }
                    }
                    label
                }
            } else if boards[2..].iter().any(|b| b.drift.is_some()) {
                format!(
                    "Estimate · rivals seen T{}/T{}, grown to T{}",
                    boards[2].turn, boards[3].turn, s.turn
                )
            } else {
                format!(
                    "Duos · ally T{} · rivals T{}/T{} · mixed leads",
                    boards[1].turn, boards[2].turn, boards[3].turn
                )
            };
        }
    }
}
pub fn library(cat: &Catalog) -> [Vec<Page>; 6] {
    let mut tabs: [Vec<Page>; 6] = Default::default();
    let mut groups = BTreeMap::<String, Vec<Row>>::new();
    for d in cat
        .cards
        .values()
        .filter(|d| d.is_pool_minion || d.is_pool_spell)
    {
        let family = if d.is_pool_spell {
            "Spells".into()
        } else if d.tribes.is_empty() {
            "Neutral".into()
        } else {
            d.tribes.join("/")
        };
        let stats = if d.is_pool_spell {
            format!("{}g", d.cost)
        } else {
            format!("{}/{}", d.attack, d.health)
        };
        groups
            .entry(format!("Tier {} · {family}", d.tier))
            .or_default()
            .push(row(format!("{} · {stats}", d.name), &d.text, &d.card_id))
    }
    for (title, mut rows) in groups {
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        for (i, chunk) in rows.chunks(4).enumerate() {
            tabs[2].push(page(format!("{title} · {}", i + 1), chunk.to_vec()))
        }
    }
    for b in &cat.builds {
        let mut rows = vec![];
        for name in b.engines.iter().chain(&b.support) {
            if let Some(d) = cat
                .cards
                .values()
                .find(|d| d.is_pool_minion && d.name == *name)
            {
                let key = b.engines.contains(name);
                let mut entry = row(
                    name,
                    format!(
                        "{} · Tier {}",
                        if key { "Key card" } else { "Support" },
                        d.tier
                    ),
                    &d.card_id,
                );
                entry.target = Some((d.tier, key, String::new(), false));
                rows.push(entry);
            } else {
                let mut entry = row(name, "Outside pool", "");
                entry.target = Some((0, b.engines.contains(name), "Outside pool".into(), false));
                rows.push(entry);
            }
        }
        rows.push(row("How to play", &b.tactic, ""));
        if let Some((grade, names)) = cat.guides.get(&b.guide) {
            rows.push(row(format!("Firestone · {grade}"), names.join(", "), ""))
        }
        tabs[3].push(page(&b.name, rows))
    }
    for (title, mode) in [
        ("Duos heroes", "duos"),
        ("Solo heroes", "solo"),
        ("Solo tribes", "tribes"),
    ] {
        let mut ranked = if mode == "tribes" {
            cat.tribes
                .iter()
                .filter(|(name, avg, n)| !name.is_empty() && (1.0..=8.0).contains(avg) && *n >= 30)
                .map(|(name, avg, n)| {
                    let label = if name == "MECHANICAL" {
                        "Mech".to_owned()
                    } else {
                        let mut t = name.to_ascii_lowercase();
                        if let Some(c) = t.get_mut(..1) {
                            c.make_ascii_uppercase();
                        }
                        t
                    };
                    (label, String::new(), *avg, *n)
                })
                .collect::<Vec<_>>()
        } else {
            cat.heroes
                .iter()
                .filter(|((m, _), _)| m == mode)
                .filter_map(|((_, key), (avg, n))| {
                    let card = cat.cards.get(key)?;
                    Some((card.name.clone(), key.clone(), *avg, *n))
                })
                .collect()
        };
        ranked.sort_by(|a, b| {
            a.2.total_cmp(&b.2)
                .then_with(|| b.3.cmp(&a.3))
                .then_with(|| a.0.cmp(&b.0))
                .then_with(|| a.1.cmp(&b.1))
        });
        let rows = ranked
            .into_iter()
            .enumerate()
            .map(|(i, (name, key, avg, games))| Row {
                name,
                art: key,
                display: TrackerRow::Ranking {
                    rank: i + 1,
                    avg,
                    games,
                },
                ..Default::default()
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            tabs[4].push(page(title, vec![]));
        }
        for group in rows.chunks(8) {
            tabs[4].push(page(title, group.to_vec()));
        }
    }
    tabs
}
pub fn composition(cards: &[Card]) -> String {
    let mut counts = BTreeMap::new();
    for t in cards.iter().flat_map(|c| &c.tribes).filter(|t| *t != "ALL") {
        *counts.entry(t).or_insert(0) += 1
    }
    counts
        .into_iter()
        .max_by_key(|x| x.1)
        .map_or_else(|| "Mixed".into(), |(t, n)| format!("{n} {t}"))
}
pub fn scout_keywords(c: &Card) -> String {
    [
        (c.golden, "Golden"),
        (c.taunt, "Taunt"),
        (c.divine_shield, "Shield"),
        (
            c.immune_while_attacking == Some(true),
            "Immune while attacking",
        ),
        (c.reborn, "Reborn"),
        (c.windfury, "Windfury"),
        (c.venomous, "Venomous"),
        (c.poisonous, "Poisonous"),
        (c.deathrattle, "Deathrattle"),
        (c.stealth == Some(true), "Stealth"),
        (c.resilient == Some(true), "Resilient"),
    ]
    .into_iter()
    .filter_map(|(yes, name)| yes.then_some(name))
    .collect::<Vec<_>>()
    .join(" · ")
}
fn board_page(seen: &Seen) -> Page {
    page(
        format!("{} · seen T{}", seen.hero, seen.turn),
        seen.board
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut detail = format!("{} ATK  /  {} HP", c.attack, c.health);
                let keywords = scout_keywords(c);
                if !keywords.is_empty() {
                    detail += &format!("\n{keywords}");
                }
                row(format!("{}  {}", i + 1, c.name), detail, &c.card_id)
            })
            .collect(),
    )
}
pub fn board_meter(cards: &[Card], seen: Option<&Seen>) -> (String, Option<i32>) {
    let sum = |board: &[Card]| {
        board.iter().fold((0i64, 0i64), |(a, h), c| {
            (
                a + i64::from(c.attack.max(0)),
                h + i64::from(c.health.max(0)),
            )
        })
    };
    let (a, h) = sum(cards);
    let mut text = format!(
        "Board {}/7  ·  {a} ATK  /  {h} HP  ·  {} shields",
        cards.len(),
        cards.iter().filter(|c| c.divine_shield).count()
    );
    let share = seen.filter(|e| !e.board.is_empty()).and_then(|e| {
        let (x, y) = sum(&e.board);
        if a + h + x + y == 0 {
            return None;
        }
        text += &format!("  ·  vs T{} {x}/{y}", e.turn);
        Some(((a + h) * 100 / (a + h + x + y)) as i32)
    });
    (text, share)
}

pub fn view(p: &Parser, cat: &Catalog, idle: bool, manual: Option<usize>) -> View {
    build_view(p, cat, idle, manual, None, false)
}
pub fn live_view(
    p: &Parser,
    cat: &Catalog,
    idle: bool,
    manual: Option<usize>,
    profile: Option<&crate::endgame::Profile>,
) -> View {
    let mut v = build_view(p, cat, idle, manual, profile, false);
    if p.early() {
        // The advice is there early. Its cards are not on the table yet.
        v.unmark();
    }
    v
}
/// Keep hypothetical scouting forecasts available to offline calibration only.
pub fn calibration_view(p: &Parser, cat: &Catalog) -> View {
    build_view(p, cat, false, None, None, true)
}
fn build_view(
    p: &Parser,
    cat: &Catalog,
    idle: bool,
    manual: Option<usize>,
    profile: Option<&crate::endgame::Profile>,
    calibration: bool,
) -> View {
    let mut v = View::default();
    let mut runs = vec![];
    for mode in ["duos", "solo"] {
        let places = p
            .results
            .iter()
            .rev()
            .filter(|r| r.0 == mode)
            .map(|r| r.1)
            .collect::<Vec<_>>();
        if !places.is_empty() {
            runs.push(results(mode, places));
        }
    }
    for (mode, place, turn, hero) in p.results.iter().rev().take(6) {
        runs.push(match_row(
            &crate::history::Finish {
                mode: mode.clone(),
                place: *place,
                turn: *turn,
                hero: hero.clone(),
                ..Default::default()
            },
            cat,
        ));
    }
    if runs.is_empty() {
        runs.push(row(
            "No games finished yet",
            "Your results will appear here after your first match.",
            "",
        ));
    }
    v.tabs[5].push(page("This session", runs));
    let Some(s) = p.displayed_state(cat).filter(|_| !idle) else {
        v.advice = row(
            "Ready for Battlegrounds",
            "Waiting for a live Solo or Duos game.",
            "",
        );
        return v;
    };
    v.context = format!(
        "{} · T{} · Tier {} · {}g · {} HP",
        s.mode,
        s.turn,
        s.tavern_tier,
        s.gold,
        s.hp()
    );
    if s.turn > 0 {
        v.counters = vec![
            ("TURN", s.turn.to_string()),
            ("TIER", s.tavern_tier.to_string()),
            ("HP", s.hp().to_string()),
        ];
        if s.phase == "recruit" {
            v.counters.extend([
                ("GOLD", s.gold.to_string()),
                ("HAND", format!("{}/10", s.hand.len())),
            ]);
            if let Some(c) = s.tavern_upgrade_cost {
                v.counters.push(("LEVEL", format!("{c}g")));
            }
            if s.free_refreshes > 0 {
                v.counters.push(("FREE", s.free_refreshes.to_string()));
            }
            if s.gems != (1, 1) {
                v.counters
                    .push(("GEMS", format!("+{}/+{}", s.gems.0, s.gems.1)));
            }
        }
        v.status = if s.phase == "combat" {
            format!("TURN {}     ·     COMBAT", s.turn)
        } else {
            format!(
                "{}   ·   Hand {}/10   ·   Gems +{}/+{}",
                v.context,
                s.hand.len(),
                s.gems.0,
                s.gems.1
            )
        };
        if s.phase == "recruit" {
            if let Some(c) = s.tavern_upgrade_cost {
                v.status += &format!("   ·   Level {c}g")
            }
            if s.free_refreshes > 0 {
                v.status += &format!("   ·   {} free refreshes", s.free_refreshes)
            }
        }
    }
    let mut standings = vec![];
    v.clock = p.clock;
    v.between = s.phase == "unknown" && s.turn > 0;
    for (place, pid, c, t, hp, role) in p.screen().lobby(cat) {
        let obs = if role == "Ally" {
            p.ally.as_ref()
        } else {
            p.scouted.get(&pid)
        };
        let obs = obs.filter(|seen| seen.turn > 0 && seen.turn <= s.turn && !seen.board.is_empty());
        let tribe = if let Some(seen) = obs {
            v.tabs[0].push(board_page(seen));
            format!("{} · T{}", composition(&seen.board), seen.turn)
        } else if role == "You" {
            // The board of a fight can be the partner's.
            if s.phase == "combat" {
                "In the fight".into()
            } else {
                composition(&s.board)
            }
        } else {
            "Unseen".into()
        };
        if pid > 0 && (pid == s.next || s.mode == "duos" && pid == s.next_partner) {
            v.rivals.push(Rival {
                partner: pid != s.next,
                hero: c.name.clone(),
                card_id: c.card_id.clone(),
                tier: t,
                hp,
                tribe: obs.map_or_else(String::new, |seen| composition(&seen.board)),
                board: obs.map_or_else(Vec::new, |seen| seen.board.clone()),
                age: obs.map(|seen| s.turn - seen.turn),
                likely: p
                    .rival(&s, pid, cat)
                    .filter(|b| b.usable(s.turn))
                    .and_then(|b| b.likely()),
            });
        }
        let mut entry = row(
            format!("{place}  {}  {role}", c.name),
            format!("Tier {t} · {hp} HP · {tribe}"),
            c.card_id,
        );
        entry.display = TrackerRow::Standing {
            scout: obs.cloned().map(Box::new),
            age: obs.map_or(0, |seen| s.turn - seen.turn),
            place,
            hero: c.name,
            role,
            tier: t,
            hp,
            tribe,
        };
        standings.push(entry);
    }
    v.tabs[0].insert(0, page("Standings · last seen", standings));
    v.rivals.sort_by_key(|r| r.partner);
    let [next, other] = [s.next, s.next_partner].map(|id| p.rival(&s, id, cat));
    let seen = next
        .as_ref()
        .filter(|e| (1..=OLDEST).contains(&(s.turn - e.turn)));
    let teammate = p
        .lobby(cat)
        .into_iter()
        .find(|r| r.5 == "Ally")
        .map(|r| r.2);
    let live = p
        .linked
        .as_ref()
        .zip(teammate.as_ref())
        .filter(|(l, hero)| {
            matches!(s.phase.as_str(), "recruit" | "pick") && l.matches(&s, &hero.card_id)
        });
    let live_board = live
        .filter(|(l, _)| !l.board.is_empty())
        .map(|(l, hero)| l.seen(&s, &hero.name));
    let live = live.map(|(l, _)| l);
    // A shared board is up to date. One from the last fight has grown since.
    let ally = live_board.or_else(|| p.partner(&s, cat));
    let mut partner = Partner::new(&s, cat, ally.as_ref(), manual).with_live(cat, live, manual);
    v.ally = ally.as_ref().map_or_else(Vec::new, |b| b.board.clone());
    if let Some(l) = live {
        let wanted = l.wanted();
        let mut text = format!("Live · {}g · hand {}/10", l.gold, l.hand.len());
        if !wanted.is_empty() {
            text += &format!(" · needs {}", wanted.join(", "));
        }
        if !l.plan.is_empty() {
            text += &format!(" · next: {}", l.plan);
        }
        v.note("ALLY", &text);
        let mut rows = vec![row(text, "Shared by your partner through Duos Link.", "")];
        for (place, cards) in [("Board", &l.board), ("Hand", &l.hand)] {
            for c in cards {
                rows.push(row(
                    &c.name,
                    format!(
                        "{place} · {}{}",
                        c.stats(),
                        if c.golden { " · Golden" } else { "" }
                    ),
                    &c.card_id,
                ));
            }
        }
        v.tabs[1].push(page("Partner live", rows));
    }
    if s.next_partner > 0 && s.next_partner != s.next {
        partner.rival = other.as_ref()
    }
    let mut alternatives = vec![];
    let model = profile.map(|prof| &prof.models[usize::from(s.mode == "solo")]);
    v.plan = advise_with_model(&s, cat, seen, &partner, &mut alternatives, model);
    if s.phase == "recruit" && !s.alternate && s.choices.is_empty() {
        let b = crate::economy::Budget::new(&s);
        let mut rows = vec![row(
            b.hint(),
            format!(
                "{}g now · {}g next refresh · {} free. Assumes standard buys and no sales.",
                s.gold,
                refresh_price(&s),
                s.free_refreshes
            ),
            "",
        )];
        rows[0].display = TrackerRow::Budget {
            gold: s.gold,
            refresh: refresh_price(&s),
            free: s.free_refreshes,
            rolls: b.rolls,
            reserve: b.reserve,
        };
        if let Some(level) = s
            .tavern_upgrade_cost
            .filter(|cost| *cost > 0 && *cost <= s.gold)
        {
            rows.push(row(
                format!("Level for {level}g · {}g left", s.gold - level),
                if s.gold - level >= b.reserve {
                    "Enough for a standard minion"
                } else {
                    "Buying a standard minion would require more gold"
                },
                "",
            ));
            rows[1].display = TrackerRow::Level {
                cost: level,
                remaining: s.gold - level,
                reserve: b.reserve,
            };
        }
        v.tabs[1].push(page("Gold budget", rows));
    }
    if !alternatives.is_empty() {
        let rows = v
            .plan
            .first()
            .into_iter()
            .chain(&alternatives)
            .enumerate()
            .map(|(i, a)| {
                row(
                    format!("{}. {}", i + 1, a.text),
                    &a.detail,
                    s.get(a.target_entity_id).map_or("", |c| &c.card_id),
                )
            })
            .collect();
        v.tabs[1].push(page("Ranked opening moves", rows));
    }
    v.others = alternatives;
    v.plan_art = v
        .plan
        .iter()
        .take(3)
        .map(|a| {
            s.get(a.target_entity_id)
                .map_or_else(String::new, |c| c.card_id.clone())
        })
        .collect();
    if let Some(a) = v.plan.first() {
        v.advice = row(
            &a.text,
            &a.detail,
            s.get(a.target_entity_id).map_or("", |c| &c.card_id),
        )
    } else {
        v.advice = row(
            if s.phase == "combat" {
                "Combat"
            } else if s.phase == "pick" {
                "Check the offer"
            } else {
                "Waiting for the Tavern"
            },
            "Advice updates at the next decision.",
            "",
        )
    }
    if s.phase == "pick" {
        v.picking = true;
        let mut rows = vec![];
        let choices = ranked_offers(&s, cat);
        // Only the full five-card shop has a known layout. A second purchase
        // renumbers the remaining offers, so the panel carries that step.
        let warp = s.alternate && s.slots == 5;
        let basket = v
            .plan
            .iter()
            .map(|a| a.target_entity_id)
            .collect::<Vec<_>>();
        for (i, offer) in choices.iter().enumerate() {
            let c = offer.card;
            let text = cat.description(c).map_or("", |d| d.text.as_str());
            let mut name = c.name.clone();
            if let Some((avg, n)) = cat.hero_stats(c, &s.mode) {
                name += &format!(" · {avg:.2} ({n})")
            } else if s.alternate {
                name += &format!(" · {} Chronum", c.cost)
            } else if c.card_type == "BATTLEGROUND_TRINKET" {
                name += &format!(" · {}g", c.cost)
            }
            let detail = if c.card_type == "HERO" || offer.reason.is_empty() {
                text.into()
            } else {
                format!("{} · {text}", offer.reason)
            };
            rows.push(row(name, detail, &c.card_id));
            if warp && basket.contains(&c.entity_id) {
                v.badge(
                    WARP_ZONE,
                    s.slots,
                    c,
                    if basket.len() > 1 {
                        format!("BUY {}", c.cost)
                    } else {
                        "BUY".into()
                    },
                    String::new(),
                )
            }
            if !s.alternate && (2..=4).contains(&s.slots) {
                v.badge(
                    if c.card_type == "HERO" { 4 } else { 3 },
                    s.slots,
                    c,
                    if i == 0 {
                        "PICK #1".into()
                    } else {
                        format!("Rank {}", i + 1)
                    },
                    String::new(),
                )
            }
        }
        for c in &s.choices {
            if !choices.iter().any(|v| v.card.entity_id == c.entity_id) {
                rows.push(row(&c.name, "Over budget", &c.card_id))
            }
        }
        v.tabs[1].push(page("Offers · advisor order", rows));
    } else if s.phase == "combat" {
        v.in_combat = true;
        if s.mode == "duos" {
            v.duos_combat(
                &s,
                cat,
                p.displayed_wave(),
                p.teams.get(&s.turn),
                p.second_wave(),
            );
        } else {
            if let Some(w) = p.displayed_wave().filter(|w| w.left.turn == s.turn) {
                v.fight(
                    &w.left.board,
                    w.left.gems,
                    Some(&w.left),
                    &w.right,
                    cat,
                    "You",
                );
            }
            if v.odds.is_none() {
                v.advice.detail = v
                    .notes
                    .iter()
                    .find(|(k, _)| k == "ODDS")
                    .map(|(_, msg)| msg.clone())
                    .unwrap_or_else(|| "Waiting for the opening boards".into());
            }
        }
        v.badges.extend(threats(p, cat));
    } else if s.phase == "recruit" {
        (v.strength, v.share) = board_meter(&s.board, seen.filter(|e| s.turn - e.turn <= 2));
        v.pace = crate::pace::Pace::new(&s, cat);
        v.tabs[3].push(dashboard(&s, cat));
        let mut dash = planning(&s, cat, &partner);
        if let Some(tip) = hero_tip(&s) {
            dash.rows.push(row("Hero plan", tip, ""))
        }
        if let Some((a, _)) = power_option(&s, cat, seen)
            && s.hero_power.as_ref().is_some_and(|p| {
                matches!(p.name.as_str(), "I Spy" | "Imprison" | "The Galaxy's Lens")
            })
        {
            dash.rows.insert(
                0,
                row(
                    a.text,
                    a.detail,
                    s.hero_power.as_ref().map_or("", |p| &p.card_id),
                ),
            );
        }
        let mut rivals = vec![s.next];
        if s.mode == "duos" && s.next_partner != s.next {
            rivals.push(s.next_partner);
        }
        for id in rivals {
            if let Some((past, now)) = p.prior.get(&id).zip(p.scouted.get(&id))
                && let Some(trend) = crate::strategy::growth(s.turn, past, now)
            {
                if s.turn >= 9 {
                    v.note("SCOUT", &trend);
                }
                dash.rows.push(row("Scouting · attack + health", trend, ""));
            }
        }
        if !dash.rows.is_empty() {
            v.tabs[3].insert(1, dash);
        }
        recruit(&mut v, &s, cat, seen, &partner, manual, p);
        v.cues = crate::cues::cues(&s, &v.plan, v.swap);
        if let Some(team) = crate::decision::team_plan(&s, &partner) {
            v.note("ALLY", &team);
            v.tabs[1].push(page(
                "Partner coordination",
                vec![row(
                    team,
                    "Last seen board. Confirm partner plans before passing.",
                    "",
                )],
            ));
        }
        shop_grades(&mut v, &s, cat);
        shop_outlook(&mut v, &s, cat, partner.build);
        // Before a fight, all that is left to know is how it may go.
        if (calibration || v.ready())
            && let (Some(ally), Some(enemy), Some(other)) = (partner.seen, seen, partner.rival)
            && s.next != s.next_partner
            && (1..=OLDEST).contains(&(s.turn - other.turn))
        {
            let us = Seen {
                board: s.board.clone(),
                deity: s.deity,
                gems: s.gems,
                turn: s.turn,
                ..Default::default()
            };
            v.team([&us, ally, enemy, other], cat, false, &s);
        }
        // Boards that already grew with the public averages need no second guess.
        if !v.stale_odds
            && v.odds.is_some()
            && let Some(enemy) = seen.filter(|e| e.drift.is_none())
        {
            let projected = |id, now: &Seen| {
                p.prior
                    .get(&id)
                    .and_then(|past| crate::decision::project(s.turn, past, now))
            };
            let strong = projected(s.next, enemy);
            if s.mode == "solo" {
                if let Some(next) = strong {
                    v.stress_odds = Some(combat::solo_forecast(&s, &next, cat).odds);
                }
            } else if v.team_odds
                && let (Some(ally), Some(other)) = (partner.seen, partner.rival)
            {
                let second = projected(s.next_partner, other);
                if strong.is_some() || second.is_some() {
                    let us = Seen {
                        board: s.board.clone(),
                        deity: s.deity,
                        gems: s.gems,
                        turn: s.turn,
                        ..Default::default()
                    };
                    v.stress_odds = combat::team_forecast(
                        [
                            &us,
                            ally,
                            strong.as_ref().unwrap_or(enemy),
                            second.as_ref().unwrap_or(other),
                        ],
                        cat,
                        false,
                        800,
                        s.hp(),
                        s.damage_cap,
                    )
                    .map(|x| x.odds);
                }
            }
            if let Some([w, _, l]) = v.stress_odds {
                v.note(
                    "GROWTH",
                    format!("If scouted growth continues · {w}% win · {l}% loss"),
                );
            }
        }
    }
    if matches!(s.phase.as_str(), "recruit" | "pick") {
        v.loose = crate::moment::loose_ends(&s, &v.plan);
    }
    if !calibration && matches!(s.phase.as_str(), "recruit" | "pick") {
        let place = if s.alternate {
            &mut v.visit
        } else {
            &mut v.build_state
        };
        *place = Some(Box::new(s));
    }
    v
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Outlook {
    pub now: String,
    pub later: String,
    pub reason: String,
}
/// Name a known route to future value. A body alone is not proof of scaling.
pub fn outlook(c: &Card, cat: &Catalog, own: Option<&Build>, ally: Option<&Build>) -> Outlook {
    let now = c.stats();
    let result = |later: &str, reason: String| Outlook {
        now: now.clone(),
        later: later.into(),
        reason,
    };
    let role = |b: &Build| synergy(c, b);
    for (build, who, score, tag) in [
        (own, "Your", 5, "Engine"),
        (ally, "Ally", 5, "Ally core"),
        (own, "Your", 3, "Support"),
        (ally, "Ally", 3, "Ally help"),
    ] {
        if let Some(b) = build
            && role(b) == score
        {
            return result(tag, format!("{who} build · {} · {}", b.name, b.tactic));
        }
    }
    let text = cat.description(c).map_or("", |d| d.text.as_str());
    let lower = text.to_ascii_lowercase();
    if let Some(tail) = lower.strip_prefix("at the end of your turn, gain +")
        && let Some((a, h)) = tail.trim_end_matches('.').split_once("/+")
        && let (Ok(a), Ok(h)) = (a.parse::<u16>(), h.parse::<u16>())
    {
        return result(&format!("+{a}/+{h}"), text.into());
    }
    if let Some(b) = cat.builds.iter().find(|b| role(b) == 5) {
        return result(
            "Build core",
            format!("Possible build · {} · {}", b.name, b.tactic),
        );
    }
    if lower.contains("at the end of your turn") || lower.contains("at the start of your turn") {
        return result("Per turn", text.into());
    }
    if lower.contains("permanently")
        || lower.contains("this game") && lower.contains("for the rest of")
    {
        return result("Lasting", text.into());
    }
    if [
        "whenever ",
        "after you ",
        "after a friendly ",
        "every time ",
    ]
    .iter()
    .any(|s| lower.contains(s))
        && ["gain +", "give ", "get a ", "get an ", "play a blood gem"]
            .iter()
            .any(|s| lower.contains(s))
        && ![
            "in combat",
            "this combat",
            "until next turn",
            "until your next turn",
        ]
        .iter()
        .any(|s| lower.contains(s))
    {
        return result("Trigger", text.into());
    }
    result(
        "?",
        if text.is_empty() {
            "No known scaling trigger".into()
        } else {
            text.into()
        },
    )
}
fn shop_outlook(v: &mut View, s: &State, cat: &Catalog, ally: Option<&Build>) {
    if !s.valid() || s.alternate || !s.choices.is_empty() || s.phase != "recruit" {
        return;
    }
    let own = fit(&s.board, cat).map(|x| x.0);
    let mut rows = vec![];
    for c in s.shop.iter().filter(|c| c.minion()) {
        let info = outlook(c, cat, own, ally);
        rows.push(row(
            format!("{} · {} · {}", c.zone_position, c.name, info.later),
            format!("Now {} · {}", info.now, info.reason),
            &c.card_id,
        ));
        if let Some(b) = v
            .badges
            .iter_mut()
            .find(|b| b.zone == 0 && b.slot == c.zone_position)
        {
            b.outlook = Some(info);
        } else {
            v.badges.push(Badge {
                zone: 0,
                count: s.shop.len(),
                slot: c.zone_position,
                outlook: Some(info),
                ..Default::default()
            });
        }
    }
    if !rows.is_empty() {
        v.tabs[1].push(page("Now and later · Shop", rows));
    }
}
fn shop_grades(v: &mut View, s: &State, cat: &Catalog) {
    if !s.valid() || s.alternate || !s.choices.is_empty() || s.phase != "recruit" {
        return;
    }
    for c in &s.shop {
        let Some(grade) = cat.turns.shop(s, c).and_then(|sample| sample.grade()) else {
            continue;
        };
        if let Some(b) = v
            .badges
            .iter_mut()
            .find(|b| b.zone == 0 && b.slot == c.zone_position)
        {
            b.grade = Some(grade);
        } else {
            v.badges.push(Badge {
                zone: 0,
                count: s.shop.len(),
                slot: c.zone_position,
                grade: Some(grade),
                ..Default::default()
            });
        }
    }
}
fn recruit(
    v: &mut View,
    s: &State,
    cat: &Catalog,
    seen: Option<&Seen>,
    partner: &Partner,
    manual: Option<usize>,
    p: &Parser,
) {
    for (reason, label) in [
        (HandRestriction::DiesOnPlay, "Hold"),
        (HandRestriction::Locked, "Locked"),
    ] {
        let names = s
            .hand
            .iter()
            .filter(|c| c.restriction() == Some(reason))
            .map(|c| format!("{} (H{})", c.name, c.zone_position))
            .collect::<Vec<_>>();
        if !names.is_empty() {
            let mut message = names.join(", ");
            if reason == HandRestriction::DiesOnPlay {
                message.push_str(" · Dies if played this turn");
            }
            v.note(label, message);
        }
    }
    let Some(first) = v.plan.first().cloned() else {
        return;
    };
    v.note(
        "NEXT",
        v.plan
            .iter()
            .skip(1)
            .take(2)
            .map(|x| x.text.as_str())
            .collect::<Vec<_>>()
            .join(" · "),
    );
    if let Some(timing) = power_timing(s, &v.plan, cat) {
        v.note("POWER", timing);
    }
    let mut label = partner.build.map_or_else(
        || {
            partner
                .seen
                .map_or_else(String::new, |a| composition(&a.board))
        },
        |b| b.name.clone(),
    );
    if !label.is_empty() {
        if manual.is_some() {
            label += " · manual"
        } else if let Some(a) = partner.seen {
            label += &format!(" · T{}", a.turn)
        }
    }
    let pass_id = v
        .plan
        .iter()
        .find(|a| a.kind == "PASS")
        .map_or(0, |a| a.target_entity_id);
    let strategy = crate::strategy::Strategy::new(s, cat, partner);
    if !strategy.strength_note.is_empty() {
        label = format!("{} · {}", strategy.focus(), strategy.strength_note);
    }
    v.note("DUOS", label);
    if let Some((id, b, name)) = &strategy.pivot
        && v.plan
            .iter()
            .any(|a| a.kind == "PLAY" && a.target_entity_id == *id)
    {
        v.note(
            "PIVOT",
            format!("{name} opens {b} with support already on board."),
        );
    }
    let build = fit(&s.board, cat).map(|x| x.0);
    if let Some(b) = build {
        let evidence = crate::strategy::commitment(&s.board, b);
        let stage = if strategy.urgent {
            "Stabilize"
        } else if evidence.committed {
            "Commit"
        } else if evidence.cores > 0 {
            "Develop"
        } else {
            "Explore"
        };
        v.note(
            "PLAN",
            format!(
                "{stage} · {} · {} core, {} support. {}",
                b.name, evidence.cores, evidence.support, b.tactic
            ),
        )
    }
    let routes = projected_routes(s, &v.plan, cat);
    if let Some((_, detail)) = routes.first() {
        v.note("AHEAD", detail);
    }
    if routes.len() > 1 {
        let mut rows = routes
            .into_iter()
            .enumerate()
            .map(|(i, (label, detail))| {
                row(
                    if i == 0 {
                        format!("Best estimate · {label}")
                    } else {
                        label
                    },
                    detail,
                    "",
                )
            })
            .collect::<Vec<_>>();
        rows.push(row("Estimates after this plan","Assumes normal income and minion prices. Shop contents and future triggers are unknown.",""));
        v.tabs[3].push(page("Compare the next two turns", rows));
    }
    if s.board.len() == 7 {
        let mut options = s
            .board
            .iter()
            .map(|c| {
                let guard = sale_guard(s, c, build);
                let label = guard.unwrap_or("Compare for replacement");
                let score = value(c, &s.board, cat);
                (
                    guard.is_some(),
                    score,
                    row(
                        format!("{} · {}", c.zone_position, c.name),
                        format!("{label} · {}", c.stats()),
                        &c.card_id,
                    ),
                )
            })
            .collect::<Vec<_>>();
        options.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        v.tabs[1].push(page(
            "Board slots · lowest value first",
            options.into_iter().map(|v| v.2).collect(),
        ));
    }
    if s.mode == "solo"
        && let Some(e) = seen
    {
        v.fight(&s.board, s.gems, None, e, cat, "You");
        v.stale_odds = !(1..=2).contains(&(s.turn - e.turn));
        if v.odds.is_some() {
            let risk = combat::solo_forecast(s, e, cat);
            v.odds = Some(risk.odds);
            if e.tier > 0 {
                v.risk(&risk, s, !v.stale_odds)
            }
        }
    }
    let mut rivals = seen
        .into_iter()
        .chain(partner.rival.filter(|_| s.next != s.next_partner));
    let mut exposed = vec![];
    let mut counters = vec![];
    let mut scouting = vec![];
    let mut warnings = vec![];
    for foe in &mut rivals {
        if let Some(threat) = crate::strategy::exposure(s, foe) {
            exposed.extend_from_slice(&threat.slots);
            scouting.push(row("Cleave risk", &threat.detail, ""));
            warnings.push(threat);
        }
        if let Some(counter) = crate::strategy::counter(s, foe) {
            scouting.push(row(
                "Counter option",
                &counter.detail,
                counter.shop_slot.map_or("", |i| &s.shop[i].card_id),
            ));
            counters.push(counter);
        }
    }
    if !scouting.is_empty() {
        v.tabs[0].insert(
            usize::from(!v.tabs[0].is_empty()),
            page("Upcoming opponents", scouting),
        );
    }
    if let Some(threat) = warnings.iter().max_by_key(|w| w.slots.len()) {
        v.note("CLEAVE", &threat.detail);
    }
    if let Some(hint) = counters.iter().max_by_key(|c| c.shop_slot.is_some()) {
        v.note("VS", &hint.detail);
    }
    let mut order = None;
    let ready = matches!(first.kind, "END_TURN" | "FREEZE");
    if s.board.len() > 1 && !s.alternate && s.choices.is_empty() {
        if let Some(e) = seen.filter(|e| e.usable(s.turn)) {
            let partners = partner
                .seen
                .zip(partner.rival)
                .filter(|(_, other)| s.next != s.next_partner && other.usable(s.turn));
            order = p.position_hint(s, cat, e, partners);
        } else if ready && warnings.is_empty() && !combat::position_sensitive(&s.board, cat) {
            if let Some(i) = s.board.iter().position(|c| {
                c.name == "Titus Rivendare" && c.zone_position != s.board.len() as i32
            }) {
                order = Some((
                    i,
                    s.board.len() - 1,
                    "Protect Titus at the right end.".into(),
                ))
            } else if let Some(i) = s
                .board
                .iter()
                .position(|c| {
                    cat.description(c)
                        .is_some_and(|d| d.text.contains("Rally:"))
                })
                .filter(|i| *i > 0)
            {
                order = Some((
                    i,
                    0,
                    format!("Lead with {} for an early Rally.", s.board[i].name),
                ))
            }
        }
    }
    if let Some((_, _, ref hint)) = order {
        v.note("ORDER", hint);
        if !ready {
            order = None;
        }
    }
    v.swap = order.as_ref().map(|o| (o.0, o.1));
    let mut rows = vec![];
    let crate::replacement::Comparisons { swaps, passes } = seen
        .map(|e| crate::replacement::analyze(s, cat, e, partner))
        .unwrap_or_default();
    if !swaps.is_empty() {
        let mut comparisons = vec![];
        for swap in &swaps {
            let c = &s.shop[swap.shop];
            let location = swap
                .outgoing
                .map(|i| format!("Replace B{} · {}", i + 1, s.board[i].name))
                .unwrap_or_else(|| "Play at right end".into());
            let mode = if swap.team { "Duos" } else { "1v1" };
            comparisons.push(row(
                format!("Shop {} · {} · {:+}pp", swap.shop + 1, c.name, swap.delta()),
                format!(
                    "{location} · {mode} win {}% → {}% · loss {}% → {}%",
                    swap.before[0], swap.after[0], swap.before[2], swap.after[2]
                ),
                &c.card_id,
            ));
        }
        comparisons.push(row("Combat estimates only","One buy and play. Excludes Battlecries, future scaling and sale triggers. B is your board slot.",""));
        v.tabs[1].insert(0, page("Compare shop minions", comparisons));
    }
    if !passes.is_empty()
        && let (Some(ally), Some(enemy), Some(other)) = (partner.seen, seen, partner.rival)
    {
        let pages = passes.len().div_ceil(3);
        for (i, chunk) in passes.chunks(3).enumerate() {
            let mut rows = vec![row(
                format!(
                    "Ally T{} · Rivals T{} / T{}",
                    ally.turn, enemy.turn, other.turn
                ),
                if chunk.iter().all(|r| r.close()) {
                    "No clear combat edge. Pass costs 1g extra. 400 trials per option, assuming immediate play. Excludes Battlecries, sale triggers and scaling."
                } else {
                    "400 trials each. Assumes portal and immediate play. Excludes Battlecries, sale triggers and scaling. Small gaps can be noise."
                },
                "",
            )];
            for r in chunk {
                let card = &s.shop[r.shop];
                rows.push(row(
                    format!("#{} · {}", r.shop + 1, card.name),
                    format!("{}\n{}", r.summary(), r.detail(card.cost)),
                    &card.card_id,
                ));
            }
            let title = format!("Keep or pass · {}/{pages}", i + 1);
            if passes.iter().all(|r| r.close()) {
                v.tabs[1].push(page(title, rows));
            } else {
                v.tabs[1].insert(i, page(title, rows));
            }
        }
        v.passes = passes;
    }
    v.answers = crate::answer::answers(
        s,
        cat,
        &crate::answer::Known {
            plan: &v.plan,
            others: &v.others,
            swaps: &swaps,
            build,
            exposed: &exposed,
        },
    );
    for (zone, cards) in [&s.shop, &s.board].into_iter().enumerate() {
        for (idx, c) in cards.iter().enumerate() {
            let mut mark = if zone == 0 && pass_id > 0 && c.entity_id == pass_id {
                "BUY → PASS"
            } else if c.entity_id == first.target_entity_id {
                first.kind
            } else if c.entity_id == first.effect_target_entity_id {
                "TARGET"
            } else if c.entity_id == pass_id {
                "PASS"
            } else {
                ""
            }
            .to_string();
            if zone == 1
                && let Some((i, to, _)) = order
                && i == idx
            {
                mark = format!("MOVE → B{}", to + 1)
            }
            if mark.is_empty()
                && let Some((n, a)) = v
                    .plan
                    .iter()
                    .take(3)
                    .enumerate()
                    .skip(1)
                    .find(|(_, a)| a.target_entity_id == c.entity_id && c.entity_id > 0)
            {
                mark = format!("#{} {}", n + 1, a.kind);
            }
            if zone == 1 && mark.is_empty() && exposed.contains(&idx) {
                mark = "SPLASH".into();
            }
            let mut metric = String::new();
            if zone == 0 {
                let fit = build.map_or(0, |b| synergy(c, b));
                let tag = if s.copies(c) >= 2 {
                    "TRIPLE"
                } else if c.pair || s.copies(c) == 1 {
                    "PAIR"
                } else if c.ally_triple {
                    "ALLY TRIPLE"
                } else if c.ally_pair {
                    "ALLY PAIR"
                } else if counters.iter().any(|c| c.shop_slot == Some(idx)) {
                    "COUNTER"
                } else if fit >= 5 {
                    "CORE"
                } else {
                    ""
                };
                if mark.is_empty() {
                    mark = tag.into()
                } else if !tag.is_empty() && mark == "BUY" {
                    mark += &format!(" · {tag}")
                }
                if mark.is_empty()
                    && s.copies(c) == 0
                    && build.is_some_and(|b| b.support.contains(&c.name))
                {
                    mark = "SUPPORT".into()
                }
                if fit > 0 {
                    metric = format!("Fit {fit}/5")
                }
                if let Some(swap) = swaps.iter().find(|v| v.shop == idx) {
                    metric = swap.label();
                }
                let price = if c.cost == 999 {
                    "Health cost".into()
                } else {
                    format!("{}g", c.cost)
                };
                rows.push(row(
                    format!("{}  {}", c.zone_position, c.name),
                    format!("{price}  {tag}  {metric}"),
                    &c.card_id,
                ))
            }
            v.badge(zone, cards.len(), c, mark, metric)
        }
    }
    v.tabs[1].push(page("Shop · left to right", rows));
    let stats = s
        .shop
        .iter()
        .filter_map(|c| {
            let sample = cat.turns.shop(s, c)?;
            Some(row(&c.name, sample.graded_label(), &c.card_id))
        })
        .collect::<Vec<_>>();
    if !stats.is_empty() {
        v.tabs[1].push(page(
            format!("Firestone · Solo T{} · Top 10%", s.turn),
            stats,
        ));
    }
}
pub fn reviews(p: &Parser, cat: &Catalog) -> Page {
    let rows = p
        .history
        .iter()
        .rev()
        .take(5)
        .map(|w| {
            let hint = combat::seen_placement(&w.left, &w.right, cat)
                .map(|x| x.2)
                .unwrap_or_else(|| "No reliable change".into());
            let mut hint = hint;
            if let Some([w, t, l]) = p
                .teams
                .get(&w.left.turn)
                .and_then(|b| combat::duos(b.each_ref(), cat, true))
            {
                hint += &format!(" · Team W {w}% / T {t}% / L {l}%")
            }
            row(format!("T{} · {}", w.left.turn, w.right.hero), hint, "")
        })
        .collect();
    page("Combat review", rows)
}

fn results(mode: &str, placements: Vec<i32>) -> Row {
    let avg = placements.iter().sum::<i32>() as f64 / placements.len() as f64;
    let wins = placements.iter().filter(|&&n| n == 1).count();
    let mut item = row(
        format!("{mode} · {} games", placements.len()),
        format!("{wins} wins · {avg:.2} avg placement"),
        "",
    );
    item.display = TrackerRow::Results {
        mode: mode.into(),
        placements,
    };
    item
}
fn match_row(r: &crate::history::Finish, cat: &Catalog) -> Row {
    let id = cat
        .cards
        .values()
        .find(|d| d.card_type == "HERO" && d.name == r.hero)
        .map_or("", |d| &d.card_id);
    let mut entry = row(&r.hero, &r.build, id);
    entry.display = TrackerRow::Match {
        place: r.place,
        hero: r.hero.clone(),
        turn: r.turn,
        mode: r.mode.clone(),
        date: r.start.clone(),
        build: r.build.clone(),
    };
    entry
}
pub fn run_pages(records: &[crate::history::Finish], cat: &Catalog) -> Vec<Page> {
    let mut pages = vec![];
    if records.is_empty() {
        return pages;
    }
    let mut summary = vec![];
    for mode in ["duos", "solo"] {
        let games: Vec<_> = records.iter().filter(|r| r.mode == mode).collect();
        let n = games.len();
        if n == 0 {
            continue;
        }
        summary.push(results(mode, games.iter().map(|r| r.place).collect()));
        let mut groups = BTreeMap::new();
        for g in games.iter().filter(|r| !r.build.is_empty()) {
            let a = groups.entry(&g.build).or_insert((0, 0, 0));
            a.0 += 1;
            a.1 += g.place;
            a.2 += i32::from(g.place == 1);
        }
        let mut common = groups
            .into_iter()
            .filter(|(_, v)| v.0 >= 2)
            .collect::<Vec<_>>();
        common.sort_by_key(|(_, v)| std::cmp::Reverse(v.0));
        for (i, (name, (count, sum, wins))) in common.into_iter().take(3).enumerate() {
            let mut entry = row(name, "", "");
            entry.display = TrackerRow::BuildRecord {
                name: name.clone(),
                played: count,
                wins: wins as usize,
                average: sum as f64 / count as f64,
                first: i == 0,
            };
            summary.push(entry);
        }
    }
    summary.push(Row {
        display: TrackerRow::Section("Latest games".into()),
        ..Default::default()
    });
    summary.extend(records.iter().take(3).map(|r| match_row(r, cat)));
    pages.push(page("Overview", summary));
    for (i, chunk) in records.chunks(5).enumerate() {
        let first = i * 5 + 1;
        let title = if chunk.len() == 1 {
            format!("Game {first}")
        } else {
            format!("Games {first}–{}", first + chunk.len() - 1)
        };
        pages.push(page(
            title,
            chunk.iter().map(|r| match_row(r, cat)).collect(),
        ))
    }
    pages
}

fn dashboard(s: &State, cat: &Catalog) -> Page {
    build_guide(
        s,
        cat,
        ranked_builds(&s.board, cat).first().map(|x| x.0),
        false,
    )
}
struct BuildOffer {
    discover: bool,
    compact: String,
    full: String,
    triple: bool,
}

impl Page {
    pub fn build_summary(&self) -> Option<(&str, &str)> {
        let mut key_offer = None;
        let mut estimate = None;
        for row in &self.rows {
            match &row.display {
                TrackerRow::BuildCard { triple: true, .. } => {
                    return Some(("Triple available", &row.name));
                }
                TrackerRow::BuildCard { compact, .. }
                    if row.target.as_ref().is_some_and(|t| t.1) =>
                {
                    key_offer.get_or_insert(("Key card available", compact.as_str()));
                }
                TrackerRow::RefreshEstimate { headline, budget } => {
                    estimate = Some((headline.as_str(), budget.as_str()))
                }
                _ => {}
            }
        }
        key_offer.or(estimate)
    }
}

fn build_offer(s: &State, name: &str) -> Option<BuildOffer> {
    if s.alternate {
        return None;
    }
    let (zone, cards) = if s.phase == "pick" {
        ("Offer", &s.choices)
    } else if s.choices.is_empty() {
        ("Shop", &s.shop)
    } else {
        return None;
    };
    let mut matches = cards
        .iter()
        .filter(|c| c.name == name && c.zone_position > 0);
    let first = matches.next()?;
    let mut slots = vec![first.zone_position];
    slots.extend(matches.map(|c| c.zone_position));
    slots.sort_unstable();
    slots.dedup();
    let positions = slots
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let copies = s.copies(first);
    let suffix = match copies {
        1 => "Pair",
        2 => "Triple",
        _ => "",
    };
    let price = if zone == "Shop" && slots.len() == 1 {
        match first.cost {
            999 => " · HP".into(),
            0..=99 => format!(" · {}g", first.cost),
            _ => String::new(),
        }
    } else {
        String::new()
    };
    let location = format!("{zone} {positions}");
    let compact = if suffix.is_empty() {
        format!("{location}{price}")
    } else {
        format!("{location} · {suffix}")
    };
    let mut full = format!("{location}{price}");
    if !suffix.is_empty() {
        full += &format!(" · {suffix}");
    }
    Some(BuildOffer {
        discover: s.phase == "pick",
        compact,
        full,
        triple: copies == 2,
    })
}

fn refresh_estimate(s: &State, hits: usize, chance: f64) -> Row {
    let budget = crate::economy::Budget::new(s);
    let cost = refresh_price(s);
    let rolls = budget.rolls;
    let headline = if rolls > 1 {
        let cumulative = 100. * (1. - (1. - chance / 100.).powi(rolls));
        format!("~{cumulative:.1}% in {rolls} refreshes")
    } else {
        format!("~{chance:.1}% per refresh")
    };
    let summary = if rolls == 0 {
        format!("No spare roll · {}g buy", budget.reserve)
    } else {
        format!("Keep {}g to buy", budget.reserve)
    };
    let target = if hits == 1 {
        "a missing key card".into()
    } else {
        format!("one of {hits} missing key cards")
    };
    let mut entry = row(
        format!("~{chance:.1}% per refresh ({cost}g)"),
        format!("Estimated chance to find {target}. {}.", budget.hint()),
        "",
    );
    if rolls > 1 {
        entry.detail += &format!(" {headline} assuming an unchanged pool.");
    }
    entry.display = TrackerRow::RefreshEstimate {
        headline,
        budget: summary,
    };
    entry
}

fn build_guide(s: &State, cat: &Catalog, build: Option<&Build>, pinned: bool) -> Page {
    let mut rows = vec![];
    if let Some(b) = build {
        let owned = |name: &String| s.board.iter().any(|c| &c.name == name);
        let count = b.engines.iter().filter(|n| owned(n)).count();
        let total = b.engines.len();
        let matches = s.board.iter().filter(|c| c.is(&b.tribe)).count();
        let reason = if pinned {
            let keys = b
                .engines
                .iter()
                .filter(|n| !owned(n))
                .map(|n| n.as_str())
                .collect::<Vec<_>>();
            if total == 0 {
                "Look for the listed support cards.".into()
            } else if keys.is_empty() {
                "All key cards on board".into()
            } else {
                format!("Key cards needed · {}", keys.join(", "))
            }
        } else if count == 0 {
            let held = b
                .engines
                .iter()
                .filter(|n| s.hand.iter().any(|c| c.safe_to_play() && &c.name == *n))
                .count();
            if held > 0 {
                format!(
                    "Stay flexible. {matches} matching minions, {held} key {} in hand.",
                    if held == 1 { "card" } else { "cards" }
                )
            } else {
                format!("Stay flexible. {matches} matching minions, no key cards on board.")
            }
        } else {
            format!("{count} of {total} key cards on your board")
        };
        let mut lead = row(&b.name, format!("{reason}\n{}", b.tactic), "");
        lead.progress = Some((count, total));
        rows.push(lead);
        let mut goals: Vec<_> = b
            .engines
            .iter()
            .chain(&b.support)
            .map(|name| {
                let d = cat
                    .cards
                    .values()
                    .find(|d| d.is_pool_minion && &d.name == name);
                let tier = d.map_or(0, |d| d.tier);
                let board = s.board.iter().find(|c| &c.name == name);
                let held = s
                    .hand
                    .iter()
                    .filter(|c| &c.name == name)
                    .min_by_key(|c| !c.safe_to_play());
                let opportunity = build_offer(s, name);
                let (rank, loc) = if let Some(offer) = &opportunity {
                    let mut text = offer.full.clone();
                    if let Some(c) = board {
                        text += &format!(" · Board {}", c.zone_position);
                    }
                    if let Some(c) = held {
                        let status = match c.restriction() {
                            Some(HandRestriction::Locked) => "Locked H",
                            Some(HandRestriction::DiesOnPlay) => "Hold H",
                            Some(HandRestriction::NoTarget) => "No target H",
                            None => "Hand",
                        };
                        text += &format!(" · {status} {}", c.zone_position);
                    }
                    (if offer.discover { 0 } else { 1 }, text)
                } else if let Some(c) = board {
                    (4, format!("Board {}", c.zone_position))
                } else if let Some(c) = held.filter(|c| c.safe_to_play()) {
                    (0, format!("Hand {}", c.zone_position))
                } else if let Some(c) = held {
                    let label = if c.restriction() == Some(HandRestriction::Locked) {
                        "Locked"
                    } else {
                        "Hold"
                    };
                    (2, format!("{label} · H{}", c.zone_position))
                } else if d.is_none() {
                    (5, "Outside pool".into())
                } else if !s.available_tribes.is_empty()
                    && d.is_some_and(|d| {
                        !d.tribes.is_empty()
                            && !d
                                .tribes
                                .iter()
                                .any(|t| t == "ALL" || s.available_tribes.contains(t))
                    })
                {
                    (5, "Out of lobby".into())
                } else if tier > s.tavern_tier {
                    (
                        3,
                        format!(
                            "Upgrade {} more {}",
                            tier - s.tavern_tier,
                            if tier - s.tavern_tier == 1 {
                                "tier"
                            } else {
                                "tiers"
                            }
                        ),
                    )
                } else {
                    (2, "In your tier range".into())
                };
                let role = if b.engines.contains(name) {
                    "Core"
                } else {
                    "Support"
                };
                let mut item = row(
                    name,
                    if tier > 0 {
                        format!("{role} · Tier {tier} · {loc}")
                    } else {
                        format!("{role} · {loc}")
                    },
                    d.map_or("", |d| d.card_id.as_str()),
                );
                if let Some(offer) = opportunity {
                    item.display = TrackerRow::BuildCard {
                        compact: offer.compact,
                        triple: offer.triple,
                    };
                }
                item.target = Some((tier, role == "Core", loc, rank < 2));
                ((rank, role, tier), item)
            })
            .collect();
        if pinned {
            goals.sort_by_key(|((rank, role, tier), _)| (*rank >= 2, *role, *rank, *tier));
        } else {
            goals.sort_by_key(|x| x.0);
        }
        rows.extend(goals.into_iter().map(|x| x.1));
        if s.phase != "pick"
            && !s
                .shop
                .iter()
                .any(|c| b.engines.contains(&c.name) && !s.owned().any(|o| o.name == c.name))
            && let Some((hits, chance)) = roll_odds(s, cat, b)
        {
            rows.push(refresh_estimate(s, hits, chance));
        }
    } else {
        rows.push(row(
            "Stay flexible",
            format!(
                "{} · Look for a key card or two minions of the same type.",
                composition(&s.board)
            ),
            "",
        ))
    }
    page("Build guide", rows)
}
fn planning(s: &State, cat: &Catalog, partner: &Partner) -> Page {
    let mut rows = vec![];
    let ranked = ranked_builds(&s.board, cat);
    for (alt, _) in ranked.iter().skip(1).take(2) {
        let engines = s.board.iter().filter(|c| synergy(c, alt) == 5).count();
        let tribe = s.board.iter().filter(|c| c.is(&alt.tribe)).count();
        rows.push(row(
            format!("Pivot · {}", alt.name),
            format!("{tribe} tribe minions · {engines} core minions"),
            "",
        ))
    }
    let plan = crate::strategy::Strategy::new(s, cat, partner);
    if let Some((id, b, name)) = &plan.pivot {
        rows.insert(
            0,
            row(
                format!("Consider {b}"),
                format!("{name} fits at least two pieces already on board."),
                s.get(*id).map_or("", |c| &c.card_id),
            ),
        );
    }
    if let Some(budget) = crate::strategy::budget(s) {
        rows.push(row("Upgrade budget", budget, ""))
    }
    if !plan.strength_note.is_empty() {
        rows.push(row("Board comparison", &plan.strength_note, ""))
    }
    if let Some(b) = partner.build {
        rows.push(row(
            format!("Partner · {}", b.name),
            format!("Core · {}", b.engines.join(", ")),
            "",
        ))
    }
    page("Turn planning", rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_prefers_danger_to_routine_forecasts() {
        let mut v = View::default();
        v.note("NEXT", "Play");
        v.note("RISK", "~0% lethal");
        assert!(v.focus_hint().is_none());
        v.note("VS", "Shields");
        v.note("CLEAVE", "Protect");
        assert_eq!(v.focus_hint().unwrap().1, "Protect");
        v.survival_warning = true;
        v.notes
            .insert(0, ("RISK".into(), "Check survival before leveling.".into()));
        assert_eq!(v.focus_hint().unwrap().0, "RISK");
    }
    #[test]
    fn outlook_separates_body_and_growth_and_preserves_duos_estimate() {
        let mut s = crate::turn_stats::tests::state();
        s.mode = "duos".into();
        s.shop[0].divine_shield = true;
        let mut cat = Catalog::default();
        cat.cards.insert(
            "B".into(),
            Def {
                text: "At the end of your turn, gain +1/+1.".into(),
                ..Default::default()
            },
        );
        let b = Build {
            name: "Gems".into(),
            tribe: "QUILBOAR".into(),
            engines: vec!["A".into()],
            support: vec![],
            guide: String::new(),
            tactic: "Grow".into(),
        };
        let mut v = View::default();
        v.badge(0, 2, &s.shop[0], "BUY", "Duos +8pp".into());
        shop_outlook(&mut v, &s, &cat, Some(&b));
        assert_eq!(v.badges.len(), 2);
        let info = v.badges[0].outlook.as_ref().unwrap();
        assert_eq!(info.now, "3/3 S");
        assert_eq!(info.later, "+1/+1");
        assert_eq!(v.badges[0].note, "Duos +8pp");
        assert_eq!(v.badges[1].outlook.as_ref().unwrap().later, "Ally core");
        assert_eq!(outlook(&s.shop[1], &cat, None, None).later, "?");
        assert_eq!(outlook(&s.shop[1], &cat, Some(&b), None).later, "Engine");
    }
    #[test]
    fn outlook_ignores_choices_spells_and_combat() {
        let mut s = crate::turn_stats::tests::state();
        let cat = Catalog::default();
        let mut v = View::default();
        s.choices.push(s.shop[0].clone());
        shop_outlook(&mut v, &s, &cat, None);
        assert!(v.badges.is_empty());
        s.choices.clear();
        s.phase = "combat".into();
        shop_outlook(&mut v, &s, &cat, None);
        assert!(v.badges.is_empty());
        s.phase = "recruit".into();
        s.shop[0].card_type = "SPELL".into();
        shop_outlook(&mut v, &s, &cat, None);
        assert_eq!(v.badges.len(), 1);
        assert_eq!(v.badges[0].slot, 2);
    }
    #[test]
    fn grade_merges_by_shop_position_only() {
        let cat = Catalog {
            turns: crate::turn_stats::tests::feed(),
            ..Default::default()
        };
        let mut s = crate::turn_stats::tests::state();
        let mut v = View::default();
        v.badge(1, 2, &s.shop[1], "PLAY", "".into());
        v.badge(0, 2, &s.shop[1], "BUY", "Fit 4/5".into());
        shop_grades(&mut v, &s, &cat);
        assert_eq!(v.badges.len(), 2);
        assert_eq!(v.badges[0].grade, None);
        assert_eq!(v.badges[1].grade, Some('S'));
        assert_eq!(v.badges[1].label, "BUY");
        assert_eq!(v.badges[1].note, "Fit 4/5");
        v.badges.clear();
        shop_grades(&mut v, &s, &cat);
        assert_eq!(v.badges.len(), 1);
        assert_eq!(v.badges[0].slot, 2);
        v.badges.clear();
        s.mode = "duos".into();
        shop_grades(&mut v, &s, &cat);
        assert!(v.badges.is_empty());
        s.mode = "solo".into();
        s.turn = 3;
        shop_grades(&mut v, &s, &cat);
        assert!(v.badges.is_empty());
    }
    #[test]
    fn hand_is_clear_even_when_a_play_is_recommended() {
        let mut view = View::default();
        let c = Card {
            zone_position: 1,
            ..Default::default()
        };
        view.badge(2, 1, &c, "PLAY", String::new());
        assert!(view.badges.is_empty());
        view.badge(1, 1, &c, "TARGET", String::new());
        assert_eq!(view.badges.len(), 1);
    }
    fn pin_catalog() -> Catalog {
        let mut cat = Catalog::default();
        cat.builds.push(Build {
            name: "Test Mechs".into(),
            tribe: "MECHANICAL".into(),
            engines: vec!["Driver".into()],
            support: vec!["Helper".into()],
            guide: String::new(),
            tactic: String::new(),
        });
        cat.builds.push(Build {
            name: "Other".into(),
            tribe: "MECHANICAL".into(),
            engines: vec!["Other key".into()],
            support: vec![],
            guide: String::new(),
            tactic: String::new(),
        });
        cat
    }
    fn shop_card(name: &str, slot: i32) -> Card {
        Card {
            name: name.into(),
            zone_position: slot,
            card_type: "MINION".into(),
            tribes: vec!["MECHANICAL".into()],
            ..Default::default()
        }
    }
    #[test]
    fn pin_preserves_advice_and_handles_duplicates_golden_and_same_tribe() {
        let cat = pin_catalog();
        let mut s = State {
            phase: "recruit".into(),
            shop: vec![
                shop_card("Driver", 1),
                shop_card("Helper", 2),
                shop_card("Driver", 3),
                shop_card("Unrelated", 4),
                shop_card("Other key", 5),
            ],
            ..Default::default()
        };
        s.shop[2].golden = true;
        let base = [Badge {
            zone: 0,
            count: 5,
            slot: 1,
            label: "BUY · TRIPLE".into(),
            grade: Some('A'),
            note: "Duos +8pp".into(),
            ..Default::default()
        }];
        let result = build_badges(&s, &cat, Some(&cat.builds[0]), &base);
        assert_eq!(result.len(), 3);
        assert_eq!(
            result.iter().map(|b| b.role.unwrap()).collect::<Vec<_>>(),
            [BuildRole::Key, BuildRole::Support, BuildRole::Key]
        );
        assert_eq!(result[0].label, "BUY · TRIPLE");
        assert_eq!(result[0].grade, Some('A'));
        assert_eq!(result[0].note, "Duos +8pp");
        assert!(base[0].role.is_none());
        let auto = build_badges(&s, &cat, None, &[]);
        assert_eq!(auto.iter().map(|b| b.slot).collect::<Vec<_>>(), [1, 3, 5]);
        let other = build_badges(&s, &cat, Some(&cat.builds[1]), &[]);
        assert_eq!(other.len(), 1);
        assert_eq!(other[0].slot, 5);
    }
    #[test]
    fn discover_roles_never_cover_hand_heroes_or_combat() {
        let cat = pin_catalog();
        let mut s = State {
            phase: "pick".into(),
            slots: 3,
            choices: vec![shop_card("Driver", 2), shop_card("Helper", 3)],
            hand: vec![shop_card("Driver", 1)],
            ..Default::default()
        };
        let marks = |s: &State| build_badges(s, &cat, Some(&cat.builds[0]), &[]);
        s.choices[1].card_type = "HERO".into();
        let result = marks(&s);
        assert_eq!(result.len(), 1);
        assert_eq!((result[0].zone, result[0].slot), (3, 2));
        s.phase = "combat".into();
        assert!(marks(&s).is_empty());
        s.phase = "recruit".into();
        s.choices.clear();
        assert!(marks(&s).is_empty());
        assert_eq!(build_locations(&s, "Driver"), "Hand 1");
    }
    #[test]
    fn pin_survives_an_unrelated_board_and_only_counts_distinct_keys() {
        let cat = pin_catalog();
        let mut s = State {
            phase: "recruit".into(),
            board: vec![shop_card("Other key", 1)],
            ..Default::default()
        };
        let page = pinned_guide(&s, &cat, &cat.builds[0]);
        assert_eq!(page.rows[0].name, "Test Mechs");
        assert_eq!(page.rows[0].progress, Some((0, 1)));
        assert_eq!(pin_target(&page), Some("Test Mechs"));
        s.board
            .extend([shop_card("Driver", 2), shop_card("Driver", 3)]);
        assert_eq!(
            pinned_guide(&s, &cat, &cat.builds[0]).rows[0].progress,
            Some((1, 1))
        );
        assert_eq!(build_locations(&s, "Driver"), "Board 2 · Board 3");
    }
    #[test]
    fn pinned_roster_keeps_every_card_after_buying_and_playing() {
        let mut cat = pin_catalog();
        cat.builds[0]
            .support
            .extend(["One", "Two", "Three", "Four", "Five", "Six"].map(String::from));
        let b = &cat.builds[0];
        let s = State {
            board: vec![shop_card("Driver", 1)],
            hand: vec![shop_card("Helper", 2)],
            ..Default::default()
        };
        let page = pinned_guide(&s, &cat, b);
        for name in b.engines.iter().chain(&b.support) {
            assert_eq!(
                page.rows
                    .iter()
                    .filter(|r| &r.name == name && r.target.is_some())
                    .count(),
                1
            );
        }
        assert!(
            page.rows
                .iter()
                .any(|r| r.name == "Driver" && r.detail.contains("Board 1"))
        );
        assert!(
            page.rows
                .iter()
                .any(|r| r.name == "Helper" && r.detail.contains("Hand 2"))
        );
    }
    #[test]
    fn build_shows_the_available_copy_even_when_already_owned() {
        let cat = pin_catalog();
        let mut card = shop_card("Driver", 1);
        card.entity_id = 1;
        card.cost = 3;
        let mut s = State {
            phase: "recruit".into(),
            shop: vec![card.clone()],
            ..Default::default()
        };
        card.entity_id = 2;
        s.board.push(card.clone());
        let guide = |s: &State| pinned_guide(s, &cat, &cat.builds[0]);
        let page = guide(&s);
        assert_eq!(page.rows[0].progress, Some((1, 1)));
        assert!(page.rows[1].detail.contains("Shop 1 · 3g · Pair · Board 1"));
        card.entity_id = 3;
        s.hand.push(card.clone());
        assert_eq!(
            build_offer(&s, "Driver").unwrap().compact,
            "Shop 1 · Triple"
        );
        let mut page = guide(&s);
        page.rows.push(refresh_estimate(&s, 1, 10.));
        assert_eq!(page.build_summary(), Some(("Triple available", "Driver")));
        s.hand[0].hand_restriction = Some(HandRestriction::Locked);
        assert_eq!(build_offer(&s, "Driver").unwrap().compact, "Shop 1 · Pair");
        assert!(guide(&s).rows[1].detail.contains("Locked H 1"));
        s.board[0].golden = true;
        assert_eq!(build_offer(&s, "Driver").unwrap().compact, "Shop 1 · 3g");
        s.phase = "pick".into();
        card.zone_position = 3;
        s.choices.push(card);
        assert_eq!(build_offer(&s, "Driver").unwrap().compact, "Offer 3");
        assert!(build_offer(&s, "Helper").is_none());
    }
    #[test]
    fn simultaneous_shop_copies_are_alternatives_not_owned_cards() {
        let s = State {
            shop: vec![shop_card("Driver", 3), shop_card("Driver", 1)],
            ..Default::default()
        };
        assert_eq!(build_offer(&s, "Driver").unwrap().compact, "Shop 1,3");
    }
    #[test]
    fn key_card_chance_reserves_a_purchase_and_counts_free_refreshes() {
        let mut s = State {
            gold: 4,
            free_refreshes: 1,
            ..Default::default()
        };
        let row = refresh_estimate(&s, 1, 10.);
        assert!(row.detail.contains("~19.0% in 2 refreshes"));
        s.hero = Some("Millhouse Manastorm".into());
        s.gold = 6;
        let row = refresh_estimate(&s, 1, 10.);
        assert!(row.detail.contains("~27.1% in 3 refreshes"));
        assert!(row.detail.contains("keeping 2g"));
        s.gold = 1;
        let row = refresh_estimate(&s, 1, 10.);
        assert!(!row.detail.contains("in 3 refreshes"));
    }
    #[test]
    fn build_targets_prioritize_visible_cards() {
        let mut cat = Catalog::default();
        cat.builds.push(Build {
            name: "Engine".into(),
            tribe: "BEAST".into(),
            engines: vec!["A".into(), "B".into()],
            support: vec!["C".into(), "D".into()],
            guide: String::new(),
            tactic: String::new(),
        });
        for name in ["A", "B", "C", "D"] {
            cat.cards.insert(
                name.into(),
                Def {
                    card_id: name.into(),
                    name: name.into(),
                    tier: 4,
                    is_pool_minion: name != "D",
                    ..Default::default()
                },
            );
        }
        let card = |name: &str| Card {
            name: name.into(),
            zone_position: 1,
            cost: 3,
            ..Default::default()
        };
        let s = State {
            board: vec![card("A")],
            shop: vec![card("C")],
            tavern_tier: 2,
            ..Default::default()
        };
        let page = dashboard(&s, &cat);
        assert_eq!(page.rows[0].progress, Some((1, 2)));
        assert_eq!(page.rows.len(), 5);
        assert_eq!(page.rows[3].target.as_ref().unwrap().2, "Board 1");
        assert_eq!(page.rows[4].target.as_ref().unwrap().2, "Outside pool");
        assert_eq!(page.rows[1].art, "C");
        assert!(page.rows[1].detail.contains("Shop 1 · 3g"));
        assert!(page.rows[2].detail.contains("Upgrade 2 more tiers"));
        let mut s = s;
        s.board = vec![
            Card {
                tribes: vec!["BEAST".into()],
                ..Default::default()
            };
            2
        ];
        s.hand = vec![card("B")];
        s.available_tribes = vec!["BEAST".into()];
        cat.cards.get_mut("A").unwrap().tribes = vec!["DEMON".into()];
        let page = dashboard(&s, &cat);
        assert!(page.rows[0].detail.contains("2 matching minions"));
        assert!(page.rows[0].detail.starts_with("Stay flexible."));
        assert!(page.rows[0].detail.contains("1 key card in hand"));
        assert_eq!(page.rows[1].art, "B");
        assert!(page.rows[1].detail.contains("Hand 1"));
        assert!(
            page.rows
                .iter()
                .any(|r| r.art == "A" && r.detail.contains("Out of lobby"))
        );
    }
    #[test]
    fn last_board_keeps_order_and_combat_stats() {
        let seen = Seen {
            hero: "Rival".into(),
            turn: 3,
            board: vec![
                Card {
                    name: "First".into(),
                    attack: 42,
                    health: 17,
                    divine_shield: true,
                    venomous: true,
                    ..Default::default()
                },
                Card {
                    name: "Second".into(),
                    golden: true,
                    taunt: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let page = board_page(&seen);
        assert!(page.title.contains("T3"));
        assert_eq!(page.rows[0].name, "1  First");
        assert!(page.rows[0].detail.contains("42 ATK  /  17 HP"));
        assert!(page.rows[0].detail.contains("Shield · Venomous"));
        assert!(page.rows[1].detail.contains("Golden · Taunt"));
    }
    #[test]
    fn meta_separates_modes_and_sorts_by_placement() {
        let mut c = Catalog::default();
        for i in 0..9 {
            let id = format!("Hero {i}");
            c.cards.insert(
                id.clone(),
                Def {
                    name: id.clone(),
                    ..Default::default()
                },
            );
            c.heroes
                .insert(("duos".into(), id), (3. - i as f64 / 10., 100));
        }
        c.tribes = vec![("DEMON".into(), 3.5, 29), ("MECHANICAL".into(), 3.3, 40)];
        let pages = &library(&c)[4];
        assert_eq!(pages[0].rows[0].name, "Hero 8");
        assert!(matches!(
            pages[1].rows[0].display,
            TrackerRow::Ranking { rank: 9, .. }
        ));
        assert_eq!(pages[2].title, "Solo heroes");
        assert!(pages[2].rows.is_empty());
        assert_eq!(pages[3].rows.len(), 1);
        assert_eq!(pages[3].rows[0].name, "Mech");
    }
    #[test]
    fn summary_separates_modes() {
        let finish = |mode: &str, place| crate::history::Finish {
            mode: mode.into(),
            place,
            ..Default::default()
        };
        let pages = run_pages(
            &[finish("duos", 1), finish("solo", 8), finish("duos", 3)],
            &Catalog::default(),
        );
        assert!(pages[0].rows[0].detail.contains("2.00 avg"));
        assert!(pages[0].rows[1].detail.contains("8.00 avg"));
        assert_eq!(pages[1].rows.len(), 3);
        assert!(
            matches!(&pages[0].rows[0].display,TrackerRow::Results{placements,..} if placements==&[1,3])
        );
        assert_eq!(pages[1].title, "Games 1–3");
    }
    #[test]
    fn history_ranges_and_build_counts_follow_recent_games() {
        let games = (0..6)
            .map(|i| crate::history::Finish {
                mode: "duos".into(),
                place: 1 + i % 4,
                hero: format!("Hero {i}"),
                build: "Mechs".into(),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let pages = run_pages(&games, &Catalog::default());
        assert_eq!(pages[2].title, "Game 6");
        assert_eq!(pages[2].rows[0].name, "Hero 5");
        assert!(matches!(
            pages[0].rows[1].display,
            TrackerRow::BuildRecord {
                played: 6,
                wins: 2,
                ..
            }
        ));
        assert_eq!(pages[0].rows.last().unwrap().name, "Hero 2");
    }
    #[test]
    fn old_boards_grow_into_an_estimate_and_are_named_as_such() {
        let mut cat = Catalog::default();
        cat.averages.insert(("duos".into(), 7), 100);
        cat.averages.insert(("duos".into(), 10), 800);
        let s = State {
            turn: 10,
            mode: "duos".into(),
            health: 30,
            ..Default::default()
        };
        let side = |turn, stats| Seen {
            turn,
            tier: 4,
            board: vec![Card {
                name: "Minion".into(),
                attack: stats,
                health: stats,
                after_opening: turn < 10,
                ..Default::default()
            }],
            ..Default::default()
        };
        let (us, ally) = (side(10, 60), side(9, 60));
        let forecast = |grown: bool| {
            let mut foe = side(7, 10);
            if grown {
                foe.drift = crate::drift::Drift::between(&cat, "duos", 7, 10);
            }
            let mut v = View::default();
            v.team([&us, &ally, &foe, &foe], &cat, false, &s);
            v
        };
        let old = forecast(false);
        assert_eq!((old.stale_odds, old.odds), (true, Some([100, 0, 0])));
        assert!(old.matchup.contains("mixed leads"));
        let new = forecast(true);
        assert!(!new.stale_odds && new.team_odds);
        // Ten grows to about eighty, but nobody knows whether it is 40 or 160.
        let [win, _, loss] = new.odds.unwrap();
        assert!(win >= 10 && loss >= 40, "{win} {loss}");
        assert_eq!(new.matchup, "Estimate · rivals seen T7/T7, grown to T10");
        assert_eq!(new.odds, forecast(true).odds);
        // A minion added for a comparison is new and does not grow.
        let mut mixed = side(7, 1);
        mixed.board[0].after_opening = false;
        mixed.drift = crate::drift::Drift::between(&cat, "duos", 7, 10);
        let odds =
            crate::combat::team_forecast([&us, &ally, &mixed, &mixed], &cat, false, 80, 30, 0);
        assert_eq!(odds.unwrap().odds, [100, 0, 0]);
    }
    #[test]
    fn a_rival_line_tells_the_age_and_the_likely_size() {
        let line = |age, likely| {
            Rival {
                age,
                likely,
                ..Default::default()
            }
            .seen()
        };
        assert_eq!(line(Some(3), Some(637)), "3 turns ago, now ~640");
        assert_eq!(line(Some(1), Some(98)), "Last turn, now ~98");
        assert_eq!(line(Some(3), None), "Old board · 3 turns ago");
        assert_eq!(line(None, None), "Not met yet");
        assert_eq!(
            [0, 7, 104, 1_250, 9_960, 15_432].map(about),
            ["0", "7", "100", "1300", "10k", "15k"]
        );
    }
    #[test]
    fn duos_only_promotes_a_complete_current_simulation() {
        let cat = Catalog::default();
        let state = State {
            turn: 5,
            mode: "duos".into(),
            ..Default::default()
        };
        let side = |stats| Seen {
            turn: 5,
            hero: "Hero".into(),
            board: vec![Card {
                name: "Minion".into(),
                attack: stats,
                health: stats,
                ..Default::default()
            }],
            ..Default::default()
        };
        let opening = crate::log::Wave {
            ours: false,
            left: side(3),
            right: side(1),
        };
        let mut all = [side(3), side(1), side(1), side(10)];
        let simulate = |wave: Option<&crate::log::Wave>, team: Option<&[Seen; 4]>, second| {
            let mut v = View {
                advice: row("Combat", "placeholder", ""),
                ..Default::default()
            };
            v.duos_combat(&state, &cat, wave, team, second);
            v
        };
        let second = crate::log::Wave {
            ours: true,
            left: side(1),
            right: side(1),
        };
        let first = simulate(Some(&opening), None, None);
        assert!(first.prior_fights.is_empty());
        let two = simulate(Some(&opening), None, Some(&second));
        assert_eq!(two.advice.name, "Second fight simulation");
        assert_eq!(two.odds, Some([0, 100, 0]));
        assert!(!two.team_odds);
        assert_eq!(two.prior_fights[0].title, first.advice.name);
        assert_eq!(two.prior_fights[0].odds, first.odds.unwrap());
        assert_eq!(first.advice.name, "First fight simulation");
        assert!(first.matchup.contains("Partner"));
        assert_eq!(first.odds, Some([100, 0, 0]));
        assert!(!first.team_odds);
        let last = simulate(Some(&opening), Some(&all), Some(&second));
        assert_eq!(last.prior_fights.len(), 2);
        assert_eq!(last.prior_fights[1].odds, two.odds.unwrap());
        assert_eq!(last.advice.name, "Final fight simulation");
        assert!(last.team_odds);
        assert_eq!(last.odds, Some([0, 0, 100]));
        all[3].turn = 4;
        assert!(!simulate(Some(&opening), Some(&all), None).team_odds);
        all[3].turn = 5;
        all[3].board[0].name = "Auto Assembler".into();
        let blocked = simulate(Some(&opening), Some(&all), None);
        assert_eq!(blocked.odds, first.odds);
        assert_eq!(blocked.advice.name, first.advice.name);
        all[3].board.clear();
        let blank = simulate(None, Some(&all), None);
        assert!(blank.odds.is_none() && blank.advice.detail.is_empty() && blank.notes.is_empty());
        let mut unknown = opening;
        unknown.left.board[0].name = "Sneed's New Shredder".into();
        let missing = simulate(Some(&unknown), None, None);
        assert!(missing.odds.is_none() && missing.matchup.is_empty() && missing.notes.is_empty());
    }
    #[test]
    fn unsupported_effect_hides_single_wave_odds() {
        let mut v = View::default();
        let enemy = Seen {
            board: vec![Card {
                name: "U'cha the Mighty".into(),
                health: 2,
                ..Default::default()
            }],
            ..Default::default()
        };
        v.fight(
            &[Card {
                attack: 9,
                health: 9,
                ..Default::default()
            }],
            (1, 1),
            None,
            &enemy,
            &Catalog::default(),
            "You",
        );
        assert!(v.odds.is_none());
        assert!(v.notes.iter().any(|(_, msg)| msg.contains("U'cha")));
    }
}
