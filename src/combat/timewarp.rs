//! Fight effects that only Timewarped minions have.
use super::*;

const DEMON: u16 = 1 << 1;
const DRAGON: u16 = 1 << 2;
const MURLOC: u16 = 1 << 5;

/// Timewarped minions whose Deathrattle only leaves something for later.
pub(super) fn off_board(name: &str) -> bool {
    matches!(
        name,
        "Timewarped Hunter"
            | "Timewarped Sporebat"
            | "Timewarped Sapper"
            | "Timewarped Thorncaller"
            | "Timewarped Calligrapher"
            | "Timewarped Sweet Tooth"
            | "Timewarped Riplash"
            | "Timewarped Tony"
            | "Timewarped Plunderer"
            | "Timewarped Stormcloud"
            | "Timewarped Geist"
            | "Timewarped Radio Star"
    )
}
/// Timewarped minions whose Deathrattle changes the fight.
pub(super) fn deadly(name: &str) -> bool {
    matches!(
        name,
        "Timewarped Bassgill"
            | "Timewarped Scourfin"
            | "Timewarped Leapfrogger"
            | "Timewarped Spirit of Air"
            | "Timewarped Caretaker"
            | "Timewarped Icky Imp"
            | "Timewarped Amalgadon"
            | "Timewarped Nightmare"
            | "Timewarped Phalanx"
            | "Timewarped Trickster"
            | "Timewarped Goldrinn"
            | "Timewarped Sergeant"
            | "Timewarped Spawn of N'Zoth"
            | "Timewarped Warghoul"
    )
}
/// Everything else in a fight that this file and its parent follow.
fn followed(name: &str) -> bool {
    matches!(
        name.trim_start_matches("Timewarped "),
        "Alleycat"
            | "Arm"
            | "Assistant"
            | "Bonker"
            | "Bubblebot"
            | "Cage Gnawer"
            | "Chameleon"
            | "Chimera"
            | "Collector"
            | "Contortionist"
            | "Copter"
            | "Deadstomper"
            | "Deathswarmer"
            | "Deios"
            | "Dragonling"
            | "Duskmaw"
            | "Eye of Go'rath"
            | "Gemsplitter"
            | "Geomancer"
            | "Ghoul-acabra"
            | "Grease Bot"
            | "Guard"
            | "Hag"
            | "Hardlight"
            | "Hawkstrider"
            | "Hyena"
            | "Immortal"
            | "Jelly Belly"
            | "Jungle King"
            | "Karathress"
            | "Mecherel"
            | "Mothership"
            | "Mrrrglr"
            | "Murcules"
            | "Mythrax"
            | "Pagle"
            | "Pashmar"
            | "Piper"
            | "Poet"
            | "Promo-Drake"
            | "Ragnaros"
            | "Recycler"
            | "Sabercat"
            | "Saurolisk"
            | "Sea Glass"
            | "Stone Drake"
            | "Stoneshell"
            | "Tamuzo"
            | "Traveler"
            | "Ultralisk"
            | "Vaelastrasz"
            | "Viper"
            | "Whirl-O-Tron"
            | "Winner"
    )
}
/// Whether the simulator knows everything this Timewarped card does in a fight.
///
/// Fight text it was never taught makes a card unknown, so new cards start out
/// that way.
pub fn follows(d: &Def) -> bool {
    static FIGHTS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?x) Deathrattle(,\ and\ Rally)?: | Start\ of\ Combat | Rally: | Avenge
            | (in|this|each|per|last|during)\ combat | dies | takes\ damage | attack(s|ing|ed)\b
            | is\ Reborn | loses\ Divine | prevents\ damage | kills? \b | you\ summon
            | Deathrattles | permanently\ keep | keep\ Bonus",
        )
        .unwrap()
    });
    static MARKUP: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"<[^>]+>|\[x\]|\s+").unwrap());
    let text = MARKUP.replace_all(&d.text, |c: &regex::Captures| {
        if c[0].starts_with(['<', '[']) {
            ""
        } else {
            " "
        }
    });
    let hero = text.contains("your hero takes damage");
    d.card_type != "MINION"
        || scripted_death(&d.name)
        || followed(&d.name)
        || !FIGHTS.is_match(&text)
        || hero
}
/// Timewarped minions that leave a fight's outcome open on this board.
pub(super) fn unknown(c: &Card) -> bool {
    // Both numbers of these cards are the same, or the log shows something else.
    let unread = c.script_stats.is_none_or(|(a, h)| a != h);
    match c.name.as_str() {
        "Timewarped Promo-Drake" => !c.after_opening && unread,
        "Timewarped Phalanx" | "Timewarped Jungle King" => unread,
        "Timewarped Sergeant" => c.script_stats.is_none(),
        "Timewarped Red Whelp" => !c.after_opening,
        "Timewarped Mrrrglr" => !c.after_opening && c.shredder_hand.is_none(),
        "Timewarped Bassgill" | "Timewarped Scourfin" => {
            (c.shredder_hand.as_ref()).is_none_or(|hand| unsupported_hand(hand))
        }
        _ => false,
    }
}

impl<'a> Unit<'a> {
    fn alive(&self) -> bool {
        self.h > 0
    }
    /// The golden version of this very minion.
    pub(super) fn gild(&mut self) {
        if self.gold {
            return;
        }
        self.gold = true;
        self.a += self.base;
        self.h += self.base_health;
        self.base *= 2;
        self.base_health *= 2
    }
    /// The numbers of a card that improves, printed ones if nothing is known.
    fn numbers(&self, a: i32, h: i32) -> (i32, i32) {
        self.script.unwrap_or((a * self.mult(), h * self.mult()))
    }
    fn top(&self) -> i32 {
        self.last_health.max(self.h).max(1)
    }
}
impl<'a> Side<'a> {
    /// The value of the strongest living copy of a minion.
    fn strongest(&self, name: &str) -> i32 {
        let all = self.units.iter().filter(|u| u.name == name && u.alive());
        all.map(|u| u.mult()).max().unwrap_or(0)
    }
    fn sum(&self, name: &str) -> i32 {
        let all = self.units.iter().filter(|u| u.name == name && u.alive());
        all.map(|u| u.mult()).sum()
    }
    /// Extra triggers from Deios, on top of what Titus gives.
    pub(super) fn again(&self) -> i32 {
        if self.warped {
            self.strongest("Timewarped Deios")
        } else {
            0
        }
    }
    /// Raises living minions, for good.
    fn lift(&mut self, a: i32, h: i32, which: impl Fn(&Unit<'a>) -> bool) {
        if (a, h) == (0, 0) {
            return;
        }
        for u in self.units.iter_mut().filter(|u| u.alive() && which(u)) {
            u.a += a;
            u.h += h;
            u.keep(a, h)
        }
    }
    /// "Your Beasts have +n/+n this game."
    pub(super) fn bless(&mut self, n: i32) {
        self.beasts += n;
        for u in self.units.iter_mut().filter(|u| u.beast) {
            u.a += n;
            u.h += n
        }
    }
    fn haunt(&mut self, n: i32) {
        self.undead += n;
        for u in self.units.iter_mut().filter(|u| u.undead) {
            u.a += n
        }
    }
    /// What a captured board no longer shows of effects that already opened.
    pub(super) fn reopen(&mut self) {
        for i in 0..self.units.len() {
            if self.units[i].opened {
                self.attach(i)
            }
        }
    }
    /// Effects that attach something to minions without changing a stat.
    fn attach(&mut self, i: usize) {
        let source = self.units[i];
        match source.name {
            "Timewarped Hag" => {
                let left = i.checked_sub(1).filter(|_| source.gold);
                for k in [left, Some(i + 1)].into_iter().flatten() {
                    if let Some(u) = self.units.get_mut(k).filter(|u| u.undead)
                        && (u.reborn || !source.opened)
                    {
                        u.reborn = true;
                        u.tags.rebuilt = true
                    }
                }
            }
            "Timewarped Whirl-O-Tron" => {
                let from: Vec<Unit> = (self.units.iter())
                    .filter(|u| own_death(u) && u.name != source.name)
                    .take(2)
                    .copied()
                    .collect();
                for _ in 0..source.mult() {
                    self.learned
                        .extend(from.iter().map(|u| (source.serial, *u)))
                }
                self.units[i].taught = !from.is_empty()
            }
            "Timewarped Stoneshell" => {
                let from: Vec<Unit> = (self.units.iter())
                    .filter(|u| u.rally && u.name != source.name)
                    .copied()
                    .collect();
                for _ in 0..source.mult() {
                    self.rallies
                        .extend(from.iter().map(|u| (source.serial, *u)))
                }
                self.units[i].rally |= !from.is_empty()
            }
            _ => {}
        }
    }
    /// Start of Combat for one minion.
    pub(super) fn open(&mut self, i: usize, rng: &mut StdRng) {
        let source = self.units[i];
        let m = source.mult();
        let near = [i.checked_sub(1), Some(i + 1)];
        let near = near.into_iter().flatten().filter(|k| *k < self.units.len());
        let near: Vec<usize> = near.collect();
        let mut gain = (0, 0);
        match source.name {
            "Timewarped Dragonling" => {
                let n = m * self.tavern();
                for k in near.into_iter().chain([i]) {
                    self.units[k].a += n;
                    self.units[k].h += n
                }
            }
            "Timewarped Promo-Drake" => {
                let (a, h) = source.numbers(5, 5);
                for u in &mut self.units {
                    u.a += a;
                    u.h += h
                }
            }
            "Timewarped Mrrrglr" => {
                let hand = self.hand_stats.iter().filter(|c| c.minion());
                let (a, h) = hand.fold((0, 0), |t, c| (t.0 + c.attack, t.1 + c.health));
                for k in near {
                    if self.units[k].tribes & MURLOC != 0 {
                        self.units[k].a += m * a;
                        self.units[k].h += m * h
                    }
                }
            }
            "Timewarped Mythrax" => {
                let others = self.type_targets(rng).into_iter();
                let others = others.map(|k| self.units[k]);
                gain = (others.filter(|u| u.name != source.name).take(3))
                    .fold((0, 0), |t, u| (t.0 + m * u.a, t.1 + m * u.h))
            }
            "Timewarped Stone Drake" => {
                let (a, h) = source.script.unwrap_or_default();
                gain = (m * a, m * h)
            }
            "Timewarped Eye of Go'rath" => {
                if let Some(d) = self.deity {
                    gain = (m * d.attack, m * d.health)
                }
            }
            "Timewarped Ultralisk" => gain = (m * source.a, m * source.h),
            "Timewarped Chameleon" => {
                if let Some(k) = i.checked_sub(1) {
                    let mut copy = self.units[k];
                    if source.gold {
                        copy.gild()
                    }
                    (copy.serial, copy.opened, copy.kept) = (source.serial, true, (0, 0));
                    self.units[i] = copy
                }
            }
            "Timewarped Hawkstrider" => {
                let all: Vec<u32> = self.units.iter().map(|u| u.serial).collect();
                for serial in std::iter::repeat_n(all, m as usize).flatten() {
                    if let Some(k) = self.slot(serial).filter(|k| has_death(&self.units[*k])) {
                        let u = Unit {
                            reborn: false,
                            ..self.units[k]
                        };
                        self.trigger(k + 1, u, true, rng)
                    }
                }
            }
            _ => self.attach(i),
        }
        self.units[i].a += gain.0;
        self.units[i].h += gain.1
    }
    /// Damage at the start of a fight.
    pub(super) fn barrage(&mut self, other: &mut Self, rng: &mut StdRng) {
        for u in &self.units {
            if u.name == "Timewarped Ragnaros" && !u.opened {
                self.damage.push_back(DamageEvent {
                    source: DamageSource::Ragnaros,
                    actor: u.serial,
                    amount: u.a * u.mult(),
                })
            }
        }
        for i in 0..self.units.len() {
            let u = self.units[i];
            if u.name != "Timewarped Red Whelp" || u.opened {
                continue;
            }
            use rand::seq::SliceRandom;
            let mut all: Vec<usize> = (0..other.units.len()).collect();
            all.shuffle(rng);
            all.truncate(2 * u.mult() as usize);
            let amount = u.script.map_or(4 - u.mult(), |x| x.0);
            other.effect_damage(&all, amount, rng);
            other.resolve_fallen(rng)
        }
    }
    /// A Deathrattle, with the slot where its summons go.
    pub(super) fn rattle(
        &mut self,
        name: &str,
        i: &mut usize,
        c: &Unit<'a>,
        rally: bool,
        rng: &mut StdRng,
    ) {
        let m = c.mult();
        let token = |name: &'static str, a, h| Unit {
            name,
            a,
            h,
            base: a,
            base_health: h,
            tier: 1,
            ..Default::default()
        };
        match name {
            "Timewarped Scourfin" => {
                if !self.shredder.is_empty() {
                    let mut body = self.shredder[rng.gen_range(0..self.shredder.len())];
                    body.a += 10 * m;
                    body.h += 10 * m;
                    self.summon(rng, i, body, 1)
                }
            }
            "Timewarped Leapfrogger" => self.hop(c.gold, rng),
            "Timewarped Spirit of Air" => {
                for k in self.some(m as usize, c.serial, rng, |_| true) {
                    let u = &mut self.units[k];
                    (u.wind, u.shield, u.taunt) = (true, true, true)
                }
            }
            "Timewarped Caretaker" => {
                for _ in 0..5 * m {
                    let full = self.units.len() >= 7;
                    let bones = Unit {
                        undead: true,
                        ..token("Skeleton", 1, 1)
                    };
                    self.summon(rng, i, bones, 1);
                    if full {
                        self.haunt(1)
                    }
                }
            }
            "Timewarped Icky Imp" => {
                let imp = Unit {
                    tribes: DEMON,
                    ..token("Imp", c.a, c.top())
                };
                self.summon(rng, i, imp, 2 * m)
            }
            "Timewarped Amalgadon" => self.summon(rng, i, token("Plant", 1, 1), 2 * m),
            "Timewarped Nightmare" => {
                let to = self.some(1, c.serial, rng, |u| u.undead);
                for k in to {
                    let n = &mut self.units[k].nightmares[usize::from(c.gold)];
                    *n = n.saturating_add(1)
                }
            }
            "Timewarped Phalanx" => {
                let (a, h) = c.numbers(2, 2);
                for k in self.type_targets(rng) {
                    self.units[k].a += a;
                    self.units[k].h += h;
                    self.units[k].keep(a, h)
                }
            }
            "Timewarped Trickster" => {
                for _ in 0..m {
                    for k in self.some(1, c.serial, rng, |_| true) {
                        self.units[k].a += c.a;
                        self.units[k].h += c.top()
                    }
                }
            }
            "Timewarped Goldrinn" => self.bless(4 * m),
            "Timewarped Sergeant" => {
                let (_, h) = c.numbers(0, 3);
                for u in self.units.iter_mut().filter(|u| u.serial != c.serial) {
                    u.h += h
                }
            }
            "Timewarped Spawn of N'Zoth" => self.deity_buff(m * c.a, 0),
            "Timewarped Warghoul" => {
                // On death the source has left a gap. Otherwise it still stands
                // right before the slot for summons.
                let left = i.checked_sub(if rally { 2 } else { 1 });
                let near = [left, Some(*i)].into_iter().flatten();
                let mut near: Vec<u32> = near
                    .filter_map(|k| self.units.get(k))
                    .filter(|u| has_death(u) && u.name != name)
                    .map(|u| u.serial)
                    .collect();
                if !c.gold && near.len() > 1 {
                    near.swap_remove(rng.gen_range(0..2));
                }
                for serial in near {
                    let Some(k) = self.slot(serial) else { continue };
                    let before = self.units.len();
                    let u = Unit {
                        reborn: false,
                        ..self.units[k]
                    };
                    self.trigger(k + 1, u, true, rng);
                    if k < *i {
                        *i += self.units.len() - before
                    }
                }
            }
            _ => {}
        }
    }
    /// Deathrattles that other Timewarped minions handed to this one.
    pub(super) fn gifts(&mut self, i: &mut usize, c: &Unit<'a>, rng: &mut StdRng) {
        for (gold, n) in c.frogs.into_iter().enumerate() {
            for _ in 0..n {
                self.hop(gold == 1, rng)
            }
        }
        for (gold, n) in c.nightmares.into_iter().enumerate() {
            let k = 1 + gold as i32;
            let mare = Unit {
                name: "Timewarped Nightmare",
                gold: gold == 1,
                a: 8 * k,
                h: 5 * k,
                base: 8 * k,
                base_health: 5 * k,
                undead: true,
                tier: 5,
                ..Default::default()
            };
            self.summon(rng, i, mare, i32::from(n))
        }
    }
    /// Leapfrogger's Deathrattle passes itself on.
    fn hop(&mut self, gold: bool, rng: &mut StdRng) {
        let n = 1 + i32::from(gold);
        for k in self.some(1, 0, rng, |u| u.beast) {
            let u = &mut self.units[k];
            u.a += n;
            u.h += n;
            let frogs = &mut u.frogs[usize::from(gold)];
            *frogs = frogs.saturating_add(1)
        }
    }
    /// Up to `n` different living minions, without the one with this number.
    fn some(
        &self,
        n: usize,
        but: u32,
        rng: &mut StdRng,
        which: impl Fn(&Unit<'a>) -> bool,
    ) -> Vec<usize> {
        let fits = |u: &Unit<'a>| u.alive() && (but == 0 || u.serial != but) && which(u);
        let mut from: Vec<usize> = (0..self.units.len())
            .filter(|k| fits(&self.units[*k]))
            .collect();
        let mut out = vec![];
        while out.len() < n && !from.is_empty() {
            out.push(from.swap_remove(rng.gen_range(0..from.len())))
        }
        out
    }
    /// Someone's Deathrattle has just run.
    pub(super) fn rattled(&mut self) {
        if !self.warped {
            return;
        }
        for u in &mut self.units {
            if u.name == "Timewarped Saurolisk" && u.alive() {
                let (a, h) = (5 * u.mult(), 4 * u.mult());
                u.a += a;
                u.h += h;
                u.keep(a, h)
            }
        }
        let n = self.sum("Timewarped Ghoul-acabra");
        self.lift(4 * n, 3 * n, |_| true)
    }
    /// A friendly minion died.
    pub(super) fn mourn(&mut self, c: &Unit<'a>) {
        if !self.warped {
            return;
        }
        for u in &mut self.units {
            let m = u.mult();
            if u.name == "Timewarped Hyena" && c.beast && u.alive() {
                u.a += 3 * m;
                u.h += 4 * m;
                u.keep(3 * m, 4 * m)
            }
            if u.name == "Timewarped Geomancer" {
                u.avenge += 1;
                if u.avenge >= 5 {
                    u.avenge = 0;
                    self.g.0 += m;
                    self.g.1 += m
                }
            }
        }
        let n = self.sum("Timewarped Duskmaw");
        for u in self.units.iter_mut().filter(|u| u.dragon) {
            u.a += 6 * n;
            u.h += 4 * n
        }
        if own_death(c) {
            self.notice("Timewarped Sabercat", Cue::DeathrattleDies)
        }
    }
    /// A minion is about to join the board.
    pub(super) fn greet(&mut self, c: &mut Unit<'a>) {
        if !self.warped {
            return;
        }
        for u in &self.units {
            match u.name {
                "Timewarped Jungle King" if c.beast => {
                    let (a, h) = u.numbers(4, 4);
                    c.a += a;
                    c.h += h
                }
                "Timewarped Tamuzo" => {
                    c.a = c.a.saturating_mul(1 + u.mult());
                    c.h = c.h.saturating_mul(1 + u.mult())
                }
                _ => {}
            }
        }
    }
    /// A minion has joined the board.
    pub(super) fn joined(&mut self) {
        if !self.warped {
            return;
        }
        let n = self.sum("Timewarped Deadstomper");
        self.lift(4 * n, 0, |_| true);
        self.notice("Timewarped Karathress", Cue::Summons)
    }
    /// A Reborn minion is back.
    pub(super) fn returned(&mut self) {
        if self.warped {
            let n = self.sum("Timewarped Jelly Belly");
            self.lift(2 * n, 2 * n, |_| true)
        }
    }
    /// A minion was hit, for damage or on its Divine Shield.
    pub(super) fn struck(&mut self, i: usize, hurt: bool) {
        let blocked = std::mem::take(&mut self.units[i].blocked);
        if !self.warped {
            return;
        }
        if hurt && self.units[i].name == "Timewarped Deathswarmer" {
            self.haunt(self.units[i].mult())
        }
        if blocked > 0 {
            for u in &mut self.units {
                if u.name == "Timewarped Hardlight" && u.alive() {
                    u.a += blocked * u.mult()
                }
            }
        }
    }
    /// A friendly minion lost Divine Shield.
    pub(super) fn exposed(&mut self, i: usize) {
        if !self.warped {
            return;
        }
        self.g.0 += self.sum("Timewarped Gemsplitter");
        let n = self.sum("Timewarped Grease Bot");
        self.lift(3 * n, 3 * n, |_| true);
        for (k, u) in self.units.iter_mut().enumerate() {
            if k != i && u.name == "Timewarped Mecherel" && u.alive() {
                u.shield = true
            }
        }
    }
    /// One of our minions is the target of an attack.
    pub(super) fn brace(&mut self, j: usize) {
        if self.warped {
            let n = 8 * self.sum("Timewarped Arm");
            self.units[j].a += n;
            self.units[j].keep(n, 0)
        }
    }
    /// This minion killed others, on its own attack or while defending.
    pub(super) fn slew(&mut self, i: usize, kills: usize, attacking: bool) {
        let u = &mut self.units[i];
        let n = match u.name {
            "Timewarped Murcules" => kills,
            "Timewarped Pagle" if attacking && kills > 0 && u.stored == 0 => {
                u.stored = 1;
                1
            }
            _ => 0,
        };
        for _ in 0..n {
            self.note(self.units[i], Cue::Kills)
        }
    }
    /// A Rally of the attacker in slot `i`.
    pub(super) fn cheer(&mut self, name: &str, m: i32, i: usize, rng: &mut StdRng) {
        match name {
            "Timewarped Guard" => {
                let me = self.units[i].serial;
                for k in self.some(m as usize, me, rng, |u| !u.shield) {
                    self.units[k].shield = true;
                    self.units[k].gifted = true
                }
            }
            "Timewarped Collector" => {
                if (self.units.iter().enumerate()).any(|(k, u)| k != i && u.gold) {
                    self.units[i].shield = true
                }
            }
            "Timewarped Sea Glass" => {
                let u = &mut self.units[i];
                if u.stored < 2 {
                    u.stored += 1;
                    u.a = u.a.saturating_mul(1 + m);
                    u.h = u.h.saturating_mul(1 + m)
                }
            }
            _ => {}
        }
    }
    /// The best multiple by which Dragons keep what they gain.
    pub(super) fn poetry(&self) -> u8 {
        self.strongest("Timewarped Poet") as u8
    }
    /// The Tavern Tier behind this board.
    fn tavern(&self) -> i32 {
        let known = self.units.iter().map(|u| u.tier).max().unwrap_or(1);
        if self.tier > 0 { self.tier } else { known }
    }
}
/// The Dragon bit, for boards that only carry type masks.
pub(super) fn dragon(u: &Unit) -> bool {
    u.dragon || u.tribes & DRAGON != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    const TITUS: &str = "Titus Rivendare";

    fn body(name: &str, a: i32, h: i32, types: &[&str]) -> Card {
        Card {
            name: name.into(),
            card_type: "MINION".into(),
            attack: a,
            health: h,
            tier: 1,
            tribes: types.iter().map(|t| t.to_string()).collect(),
            ..Default::default()
        }
    }
    fn warp(name: &str, a: i32, h: i32, types: &[&str]) -> Card {
        body(&format!("Timewarped {name}"), a, h, types)
    }
    fn golden(mut c: Card) -> Card {
        c.golden = true;
        c
    }
    fn rng() -> StdRng {
        StdRng::seed_from_u64(5)
    }
    /// Stats after the start of a fight.
    fn opened(board: &[Card], change: impl Fn(&mut Side)) -> Vec<(i32, i32)> {
        let cat = Catalog::default();
        let mut s = Side::new(board, &cat, (1, 1));
        change(&mut s);
        s.start(&mut rng());
        s.units.iter().map(|u| (u.a, u.h)).collect()
    }
    fn stats(s: &Side) -> Vec<(i32, i32)> {
        s.units.iter().map(|u| (u.a, u.h)).collect()
    }
    /// Kills the minions in these slots at the same time.
    fn kill(s: &mut Side, slots: &[usize]) {
        for k in slots {
            s.units[*k].h = 0
        }
        s.resolve_fallen(&mut rng())
    }

    #[test]
    fn openings_change_the_right_minions() {
        let plain = || body("Body", 2, 3, &["BEAST"]);
        let at = |c: Card| opened(&[plain(), c, plain()], |s| s.tier = 4);
        assert_eq!(
            at(warp("Dragonling", 3, 3, &["DRAGON"])),
            [(6, 7), (7, 7), (6, 7)]
        );
        let mut drake = golden(warp("Promo-Drake", 6, 6, &["DRAGON"]));
        assert_eq!(at(drake.clone()), [(12, 13), (16, 16), (12, 13)]);
        drake.script_stats = Some((20, 20));
        assert_eq!(at(drake), [(22, 23), (26, 26), (22, 23)]);
        assert_eq!(at(warp("Immortal", 8, 8, &[]))[1], (12, 14));
        assert_eq!(at(warp("Ultralisk", 8, 8, &[]))[1], (16, 16));
        assert_eq!(at(golden(warp("Ultralisk", 8, 8, &[])))[1], (24, 24));
        // Both neighbors are Beasts, so only one of them counts.
        assert_eq!(at(warp("Mythrax", 8, 9, &["ALL"]))[1], (10, 12));
        assert_eq!(at(warp("Chameleon", 6, 15, &["BEAST"]))[1], (2, 3));
        let eye = opened(&[warp("Eye of Go'rath", 1, 1, &[])], |s| {
            s.deity = Some(Deity {
                attack: 5,
                health: 7,
                ..Default::default()
            })
        });
        assert_eq!(eye, [(6, 8)]);
    }
    #[test]
    fn a_murloc_pair_reads_the_hand() {
        let mut m = warp("Mrrrglr", 8, 8, &["MURLOC"]);
        m.shredder_hand = Some(vec![body("A", 3, 1, &[]), body("B", 2, 2, &[])]);
        let board = [
            body("M", 1, 1, &["MURLOC"]),
            m,
            body("X", 1, 1, &["PIRATE"]),
        ];
        assert_eq!(opened(&board, |_| {}), [(6, 4), (8, 8), (1, 1)]);
        assert!(unsupported(&board).next().is_none());
        let unknown = [warp("Mrrrglr", 8, 8, &["MURLOC"])];
        assert_eq!(unsupported(&unknown).count(), 1);
    }
    #[test]
    fn hag_brings_a_neighbor_back_whole() {
        let cat = Catalog::default();
        let board = [
            body("Left", 4, 4, &["UNDEAD"]),
            warp("Hag", 6, 8, &["UNDEAD"]),
            body("Right", 9, 30, &["UNDEAD"]),
        ];
        let mut s = Side::new(&board, &cat, (1, 1));
        s.start(&mut rng());
        assert!(!s.units[0].reborn && s.units[2].reborn);
        s.units[2].lost = 30;
        kill(&mut s, &[2]);
        assert_eq!(stats(&s), [(4, 4), (6, 8), (9, 30)]);
        assert!(!s.units[2].reborn);
    }
    #[test]
    fn copied_deathrattles_and_rallies_work_from_their_new_owner() {
        let cat = Catalog::default();
        let mut refiner = body("Sanguine Refiner", 3, 9, &[]);
        refiner.after_opening = true;
        let mut board = [
            warp("Whirl-O-Tron", 7, 5, &["MECHANICAL"]),
            body("Harmless Bonehead", 1, 1, &["UNDEAD"]),
            body("Prickly Piper", 1, 1, &["QUILBOAR"]),
            body("Manasaber", 1, 1, &["BEAST"]),
        ];
        for captured in [false, true] {
            board[0].after_opening = captured;
            let mut s = Side::new(&board, &cat, (1, 1));
            s.start(&mut rng());
            kill(&mut s, &[0]);
            // Two Skeletons and one Attack for Blood Gems, but no Cublings.
            assert_eq!((s.units.len(), s.g), (5, (2, 1)));
        }
        let board = [warp("Stoneshell", 4, 8, &[]), refiner];
        let mut s = Side::new(&board, &cat, (1, 1));
        s.units[1].rally = true;
        s.start(&mut rng());
        let enemy = [body("Wall", 1, 90, &[])];
        let mut other = Side::new(&enemy, &cat, (1, 1));
        s.attack(&mut other, &mut rng());
        assert_eq!(s.g, (2, 2));
    }
    #[test]
    fn deathrattles_summon_and_strengthen() {
        let cat = Catalog::default();
        let undead = || body("U", 1, 50, &["UNDEAD"]);
        let board: Vec<Card> = [warp("Caretaker", 5, 5, &["UNDEAD"])]
            .into_iter()
            .chain((0..5).map(|_| undead()))
            .collect();
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[0]);
        // Two of five fit, the other three give Attack.
        assert_eq!(stats(&s)[0], (4, 1));
        assert_eq!((s.units.len(), s.undead, s.units[6].a), (7, 3, 4));

        let board = [warp("Icky Imp", 12, 9, &["DEMON"]), body("X", 1, 1, &[])];
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[0]);
        assert_eq!(stats(&s), [(12, 9), (12, 9), (1, 1)]);

        let board = [warp("Trickster", 8, 9, &["DEMON"]), body("X", 1, 1, &[])];
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[0]);
        assert_eq!(stats(&s), [(9, 10)]);

        let board = [
            warp("Goldrinn", 12, 12, &["BEAST"]),
            body("X", 1, 1, &["BEAST"]),
        ];
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[0]);
        assert_eq!((stats(&s), s.beasts), (vec![(5, 5)], 4));
    }
    #[test]
    fn handed_over_deathrattles_travel_on() {
        let cat = Catalog::default();
        let board = [
            warp("Leapfrogger", 3, 3, &["BEAST"]),
            body("X", 1, 1, &["BEAST"]),
        ];
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[0]);
        assert_eq!((stats(&s), s.units[0].frogs), (vec![(2, 2)], [1, 0]));
        let board = [
            golden(warp("Nightmare", 16, 10, &["UNDEAD"])),
            body("X", 1, 1, &["UNDEAD"]),
        ];
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[0]);
        kill(&mut s, &[0]);
        assert_eq!(stats(&s), [(16, 10)]);
        assert!(s.units[0].gold);
    }
    #[test]
    fn warghoul_sets_off_its_neighbors() {
        let cat = Catalog::default();
        let bones = || body("Harmless Bonehead", 7, 7, &["UNDEAD"]);
        let board = [bones(), warp("Warghoul", 9, 3, &["UNDEAD"]), bones()];
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[1]);
        assert_eq!(s.units.len(), 4);
        let board = [bones(), golden(board[1].clone()), bones()];
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[1]);
        assert_eq!(s.units.len(), 6);
        assert_eq!((s.units[0].a, s.units[5].a, s.units[3].a), (7, 1, 7));
    }
    #[test]
    fn deios_repeats_what_titus_would() {
        let cat = Catalog::default();
        for (helper, attack) in [
            (body(TITUS, 1, 9, &[]), 3),
            (warp("Deios", 1, 9, &[]), 3),
            (golden(warp("Deios", 1, 9, &[])), 4),
        ] {
            let board = [
                body("Prickly Piper", 1, 1, &[]),
                helper,
                warp("Saurolisk", 5, 4, &["BEAST"]),
            ];
            let mut s = Side::new(&board, &cat, (1, 1));
            kill(&mut s, &[0]);
            assert_eq!(s.g.0, attack);
            // It hears every single trigger.
            assert_eq!(s.units[1].a, 5 + 5 * (attack - 1));
        }
    }
    #[test]
    fn lost_shields_are_heard() {
        let cat = Catalog::default();
        let mut victim = body("X", 1, 20, &[]);
        victim.divine_shield = true;
        let board = [
            victim,
            warp("Gemsplitter", 5, 10, &[]),
            warp("Grease Bot", 6, 12, &[]),
            warp("Mecherel", 12, 5, &[]),
            warp("Hardlight", 7, 7, &[]),
        ];
        let mut s = Side::new(&board, &cat, (1, 1));
        s.track(0, &cat, &board);
        s.effect_damage(&[0], 6, &mut rng());
        assert_eq!(s.g, (2, 1));
        assert_eq!(stats(&s), [(4, 23), (8, 13), (9, 15), (15, 8), (16, 10)]);
        assert!(s.units[3].shield);
        // Hardlight's Attack is gone after the fight.
        let kept: Vec<i32> = s.spoils().unwrap().1.kept.iter().map(|k| k.a).collect();
        assert_eq!(kept, [3; 5]);
    }
    #[test]
    fn deaths_and_returns_are_heard() {
        let cat = Catalog::default();
        let mut victim = body("X", 1, 1, &["BEAST"]);
        victim.reborn = true;
        let board = [
            victim,
            warp("Hyena", 3, 4, &["BEAST"]),
            warp("Duskmaw", 6, 14, &["DRAGON"]),
            warp("Jelly Belly", 5, 6, &["UNDEAD"]),
            warp("Deadstomper", 6, 12, &["UNDEAD", "BEAST"]),
        ];
        let mut s = Side::new(&board, &cat, (1, 1));
        kill(&mut s, &[0]);
        // Everyone gets +4 Attack for the summon and +2/+2 for the return.
        assert_eq!(stats(&s), [(7, 3), (12, 10), (18, 20), (11, 8), (12, 14)]);
    }
    #[test]
    fn attacks_reward_the_attacked_and_the_killer() {
        let cat = Catalog::default();
        let board = [
            warp("Murcules", 9, 50, &["MURLOC"]),
            warp("Pagle", 9, 50, &["PIRATE"]),
        ];
        let enemy = [warp("Arm", 8, 1, &[]), body("Y", 1, 1, &[])];
        let mut us = Side::new(&board, &cat, (1, 1));
        let mut them = Side::new(&enemy, &cat, (1, 1));
        us.track(0, &cat, &board);
        us.exchange(1, &mut them, 1, &mut rng());
        // The Arm raised the defender before it struck back.
        assert_eq!(us.units[1].h, 41);
        them.exchange(0, &mut us, 0, &mut rng());
        let (_, spoils) = us.spoils().unwrap();
        let killers: Vec<&str> = (spoils.moments.iter())
            .filter(|m| m.cue == Cue::Kills)
            .map(|m| m.name.as_str())
            .collect();
        assert_eq!(killers, ["Timewarped Pagle", "Timewarped Murcules"]);
    }
    #[test]
    fn rallies_with_limits_and_gifts() {
        let cat = Catalog::default();
        let board = [
            warp("Sea Glass", 10, 200, &["ELEMENTAL"]),
            warp("Guard", 5, 200, &["MECHANICAL"]),
        ];
        let enemy = [body("Wall", 0, 9000, &[])];
        let mut us = Side::new(&board, &cat, (1, 1));
        us.track(0, &cat, &board);
        let mut them = Side::new(&enemy, &cat, (1, 1));
        for _ in 0..6 {
            us.attack(&mut them, &mut rng())
        }
        assert_eq!(us.units[0].a, 40);
        assert!(us.units[0].shield && !us.units[1].shield);
        assert!(us.spoils().unwrap().1.kept[0].shield);
    }
    #[test]
    fn poets_dragons_keep_their_gains() {
        let cat = Catalog::default();
        let board = [
            golden(warp("Poet", 12, 14, &["DRAGON"])),
            body("X", 1, 9, &["PIRATE"]),
            body("D", 1, 9, &["DRAGON"]),
        ];
        let mut s = Side::new(&board, &cat, (1, 1));
        s.track(0, &cat, &board);
        for u in &mut s.units {
            u.a += 3
        }
        let kept: Vec<i32> = s.spoils().unwrap().1.kept.iter().map(|k| k.a).collect();
        assert_eq!(kept, [6, 0, 6]);
    }
    #[test]
    fn unknown_fight_text_is_not_followed() {
        let card = |name: &str, text: &str| Def {
            name: name.into(),
            card_type: "MINION".into(),
            text: text.into(),
            ..Default::default()
        };
        let odd = "<b>Deathrattle:</b> Rewrite\nhistory.";
        assert!(!follows(&card("Timewarped Nobody", odd)));
        assert!(!follows(&card(
            "Timewarped Nobody",
            "Whenever this\nkills a minion, sing."
        )));
        assert!(follows(&card(
            "Timewarped Nobody",
            "Get a <b>Taunt</b> minion."
        )));
        assert!(follows(&card("Timewarped Goldrinn", odd)));
        let mut spell = card("Timewarped Conch", odd);
        spell.card_type = "BATTLEGROUND_SPELL".into();
        assert!(follows(&spell));
    }
}
