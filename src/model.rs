use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum HandRestriction {
    Locked,
    NoTarget,
    DiesOnPlay,
}
impl HandRestriction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Locked => "Locked",
            Self::NoTarget => "No valid target",
            Self::DiesOnPlay => "Dies if played this turn",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Card {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_restriction: Option<HandRestriction>,
    #[serde(skip_serializing_if = "CombatTags::empty")]
    pub combat: CombatTags,
    pub entity_id: i32,
    pub card_id: String,
    pub name: String,
    pub card_type: String,
    pub zone_position: i32,
    pub attack: i32,
    pub health: i32,
    pub cost: i32,
    pub tier: i32,
    pub tribes: Vec<String>,
    pub golden: bool,
    pub script_stats: Option<(i32, i32)>,
    pub after_opening: bool,
    pub automaton_count: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rituals: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undead_bonus: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shredder_hand: Option<Vec<Card>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battlecry: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resilient: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stealth: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub immune_while_attacking: Option<bool>,
    pub deathrattle: bool,
    pub taunt: bool,
    pub divine_shield: bool,
    pub reborn: bool,
    pub windfury: bool,
    pub venomous: bool,
    pub poisonous: bool,
    pub frozen: bool,
    pub passable: bool,
    pub pair: bool,
    pub ally_pair: bool,
    pub ally_triple: bool,
    pub active: bool,
    pub targets: Vec<i32>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CombatTags {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cruiser: Option<Cruiser>,
    pub extra_shields: u8,
    pub avenge_progress: u8,
    pub assemblers: [u8; 2],
    pub golem: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sacrifice: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wingmen: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beast_aura: Option<i32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub jaws_of_death: bool,
    #[serde(skip_serializing_if = "CombatTags::no_menace")]
    pub menace: [u8; 2],
    pub builder_ready: Option<bool>,
    /// Bru'kan's "Deathrattle: Summon a 1/1 Elemental", once per copy.
    #[serde(skip_serializing_if = "nothing")]
    pub earth: u8,
    /// Reborn brings it back with full Health and everything attached.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rebuilt: bool,
    /// The other half of a minion that Professor Putricide put together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub half: Option<i32>,
}
fn nothing(n: &u8) -> bool {
    *n == 0
}
/// A Hero Power that still has something to do once the fight is running.
///
/// Powers that act as the fight starts are not listed, because a captured board
/// already shows what they did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FightPower {
    /// Drek'Thar's copy of the highest-Attack minion waits for space.
    CopyAttack,
    /// Vanndar's copy of the highest-Health minion waits for space.
    CopyHealth,
    /// Ozumat's Tentacle waits for space. Zero when its size is unknown.
    Tentacle(i32),
    /// Tavish still has to fire a minion that the log does not name.
    Shot,
    /// Greybough: summoned minions get +1/+2 and Taunt.
    Sprout,
    /// Rokara: a minion that kills an enemy gains +1 Attack.
    Glory,
}
impl FightPower {
    pub fn explain(self) -> String {
        match self {
            Self::CopyAttack => "Copies the highest-Attack minion once there is space".into(),
            Self::CopyHealth => "Copies the highest-Health minion once there is space".into(),
            Self::Tentacle(n) if n > 0 => {
                format!("A {n}/{n} Tentacle with Taunt joins once there is space")
            }
            Self::Tentacle(_) => "A Tentacle of unknown size joins once there is space".into(),
            Self::Shot => "Fires a minion that the log does not name".into(),
            Self::Sprout => "Summoned minions get +1/+2 and Taunt".into(),
            Self::Glory => "Minions that kill an enemy gain +1 Attack for good".into(),
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Cruiser {
    pub shot: i32,
    pub rally: i32,
    pub death: i32,
    /// Its cannon fires twice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub twice: bool,
}
impl CombatTags {
    pub(crate) fn observe_beasts(&mut self, stats: [Option<i32>; 2]) {
        if let [Some(a), Some(h)] = stats
            && a == h
            && (0..=100000).contains(&a)
        {
            self.beast_aura = Some(a);
        }
    }
    fn no_menace(v: &[u8; 2]) -> bool {
        *v == [0, 0]
    }
    pub fn empty(&self) -> bool {
        *self == Self::default()
    }
}
impl Card {
    pub fn restriction(&self) -> Option<HandRestriction> {
        // Older recordings replaced the underlying card type with LOCKED.
        if self.card_type == "LOCKED" || self.card_id == "BG36_520t" {
            Some(HandRestriction::Locked)
        } else {
            self.hand_restriction
        }
    }
    pub fn safe_to_play(&self) -> bool {
        self.restriction().is_none()
    }
    pub fn unlocked_minion(&self) -> bool {
        // Summoning isn't playing. Tomb Turned only triggers on play.
        self.minion() && self.restriction() != Some(HandRestriction::Locked)
    }
    pub fn shredder(&self) -> bool {
        self.card_id.trim_end_matches("_G") == "BG21_HERO_030t"
            || self.name == "Sneed's New Shredder"
    }
    pub fn minion(&self) -> bool {
        self.card_type == "MINION"
    }
    pub fn is(&self, tribe: &str) -> bool {
        self.tribes.iter().any(|t| t == tribe || t == "ALL")
    }
    pub fn stats(&self) -> String {
        format!(
            "{}/{}{}{}{}{}{}{}",
            self.attack,
            self.health,
            if self.golden { " ★" } else { "" },
            if self.taunt { " T" } else { "" },
            if self.divine_shield { " S" } else { "" },
            if self.reborn { " R" } else { "" },
            if self.venomous || self.poisonous {
                " V"
            } else {
                ""
            },
            if self.windfury { " W" } else { "" }
        )
    }
}
pub type Gems = (i32, i32);
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deity {
    pub dbid: i32,
    pub remaining: i32,
    pub attack: i32,
    pub health: i32,
}
impl Deity {
    pub fn name(self) -> Option<&'static str> {
        match self.dbid {
            130610 => Some("C'Thun"),
            132510 => Some("N'Zoth"),
            132532 => Some("Y'Shaarj"),
            _ => None,
        }
    }
}
fn base() -> Gems {
    (1, 1)
}
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deity: Option<Deity>,
    pub phase: String,
    pub mode: String,
    pub turn: i32,
    pub gold: i32,
    pub health: i32,
    pub armor: i32,
    pub tavern_tier: i32,
    pub tavern_upgrade_cost: Option<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub available_tribes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub observed_tribes: Vec<String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub stat_growth: std::collections::BTreeMap<i32, i64>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub scouted_copies: std::collections::BTreeMap<String, i32>,
    pub free_refreshes: i32,
    pub refresh_cost: Option<i32>,
    pub hero: Option<String>,
    pub hero_card_id: Option<String>,
    pub hero_power: Option<Card>,
    pub hero_power_used: bool,
    pub last_tavern_spell: Option<String>,
    pub income_bonus: [i32; 2],
    pub board: Vec<Card>,
    pub hand: Vec<Card>,
    pub shop: Vec<Card>,
    pub opponent_board: Vec<Card>,
    pub choices: Vec<Card>,
    pub slots: usize,
    pub alternate: bool,
    pub next: i32,
    pub next_partner: i32,
    pub damage_cap: i32,
    pub partner: i32,
    #[serde(default = "base")]
    pub gems: Gems,
    #[serde(default = "base")]
    pub enemy_gems: Gems,
}
impl State {
    pub fn sync_shredder(&mut self) {
        for c in self.board.iter_mut().filter(|c| {
            c.shredder()
                || matches!(
                    c.name.as_str(),
                    "Choral Mrrrglr"
                        | "Costume Enthusiast"
                        | "Timewarped Mrrrglr"
                        | "Timewarped Bassgill"
                        | "Timewarped Scourfin"
                )
        }) {
            c.shredder_hand = Some(self.hand.iter().filter(|v| v.minion()).cloned().collect());
        }
    }
    pub fn hp(&self) -> i32 {
        self.health + self.armor
    }
    pub fn owned(&self) -> impl Iterator<Item = &Card> {
        self.board.iter().chain(&self.hand)
    }
    pub fn copies(&self, c: &Card) -> usize {
        if !c.unlocked_minion() || c.golden {
            return 0;
        }
        self.owned()
            .filter(|x| {
                x.entity_id != c.entity_id && x.unlocked_minion() && !x.golden && x.name == c.name
            })
            .count()
    }
    pub fn get(&self, id: i32) -> Option<&Card> {
        self.owned()
            .chain(&self.shop)
            .chain(&self.choices)
            .chain(&self.hero_power)
            .find(|x| x.entity_id == id)
    }
    pub fn valid(&self) -> bool {
        self.board.len() <= 7
            && self.shop.len() <= 7
            // Some cards arrive although the hand is full.
            && self.hand.len() <= 14
            && [&self.board, &self.shop, &self.hand].iter().all(|r| {
                r.iter()
                    .enumerate()
                    .all(|(n, c)| c.zone_position == n as i32 + 1)
            })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Def {
    #[serde(alias = "id")]
    pub card_id: String,
    #[serde(alias = "type")]
    pub card_type: String,
    pub name: String,
    #[serde(alias = "techLevel")]
    pub tier: i32,
    pub cost: i32,
    pub attack: i32,
    pub health: i32,
    #[serde(alias = "races")]
    pub tribes: Vec<String>,
    pub mechanics: Vec<String>,
    pub text: String,
    #[serde(alias = "dbfId")]
    pub dbf_id: Option<i32>,
    #[serde(alias = "heroPowerDbfId")]
    pub hero_power_dbf_id: Option<i32>,
    pub armor: i32,
    #[serde(alias = "battlegroundsHero")]
    pub is_hero: bool,
    #[serde(rename = "battlegroundsNormalDbfId")]
    pub normal_db: Option<i32>,
    #[serde(rename = "battlegroundsPremiumDbfId")]
    pub golden_db: Option<i32>,
    #[serde(rename = "battlegroundsRelatedCard")]
    pub related_db: Option<i32>,
    #[serde(alias = "isBattlegroundsPoolMinion")]
    pub is_pool_minion: bool,
    #[serde(alias = "isBattlegroundsPoolSpell")]
    pub is_pool_spell: bool,
    /// Sold in the Timewarped Tavern.
    #[serde(rename = "battlegroundsTimewarpCard", deserialize_with = "flag")]
    pub is_warp: bool,
}
/// The card data writes some flags as numbers.
fn flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(v.as_i64().is_some_and(|n| n != 0)))
}
impl Def {
    pub fn has(&self, m: &str) -> bool {
        self.mechanics.iter().any(|x| x == m)
    }
    pub fn enrich(&self, c: &mut Card) {
        c.battlecry = Some(self.has("BATTLECRY") || self.text.contains("Battlecry"));
        if c.name.is_empty() {
            c.name = self.name.clone()
        }
        if c.card_type.is_empty() {
            c.card_type = self.card_type.clone()
        }
        if c.tribes.is_empty() {
            c.tribes = self.tribes.clone()
        }
        if c.tier == 0 {
            c.tier = self.tier
        }
    }
}
#[derive(Debug, Deserialize)]
pub struct Build {
    pub name: String,
    pub tribe: String,
    pub engines: Vec<String>,
    pub support: Vec<String>,
    pub tactic: String,
    pub guide: String,
}
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct Effect {
    pub kind: String,
    pub amount: i32,
    pub attack: i32,
    pub health: i32,
    pub taunt: bool,
    pub choice: Option<String>,
    pub code: Option<String>,
    pub keyword: Option<String>,
    pub target: bool,
}
#[derive(Default)]
pub struct Catalog {
    pub turns: crate::turn_stats::Feed,
    pub winners: Vec<Vec<String>>,
    pub finishes: HashMap<String, (f64, i32)>,
    pub sample_patch: String,
    pub cards: HashMap<String, Def>,
    pub by_db: HashMap<i32, String>,
    pub builds: Vec<Build>,
    pub effects: HashMap<String, Vec<Effect>>,
    pub heroes: HashMap<(String, String), (f64, i32)>,
    /// Attack plus Health of an average board as it goes into its fight, by mode and turn.
    pub averages: HashMap<(String, i32), i32>,
    /// Average Tavern Tier of the players who reach the top 4, by turn.
    pub tiers: std::collections::BTreeMap<i32, f64>,
    pub tribes: Vec<(String, f64, i32)>,
    pub guides: HashMap<String, (String, Vec<String>)>,
    pub warps: HashMap<String, f64>,
    pub warp_samples: HashMap<String, (f64, i32)>,
    pub roles: HashMap<String, Vec<String>>,
}
pub fn num(v: &Value) -> i32 {
    v.as_i64().unwrap_or(0) as i32
}
pub fn txt(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
pub fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
