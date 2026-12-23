//! Card table shared by every simulated game.
use super::{
    power,
    script::{self, *},
};
use crate::model::{Catalog, Def};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Minion,
    TavernSpell,
    Spell,
    Power,
}
#[derive(Clone, Debug)]
pub struct CardDef {
    pub key: String,
    pub name: String,
    pub kind: Kind,
    pub tier: i32,
    pub cost: i32,
    pub a: i32,
    pub h: i32,
    pub tribes: u16,
    pub kw: u16,
    pub golden: bool,
    /// The golden version of a normal card, or the normal version of a golden one.
    pub twin: Option<Id>,
    pub pool: bool,
    /// Sold in the Timewarped Tavern.
    pub warp: bool,
    /// A Timewarped card shows up if any of these types is in the lobby.
    pub needs: u16,
    pub script: Script,
}
impl CardDef {
    pub fn minion(&self) -> bool {
        self.kind == Kind::Minion
    }
    /// Base stats of the first buff, which is what "extra stats" effects raise.
    pub fn spell_stats(&self) -> Option<(i32, i32)> {
        self.script
            .on
            .iter()
            .flat_map(|x| &x.1)
            .find_map(|e| match e {
                Effect::Buff { a, h, .. } if (*a, *h) != (0, 0) => Some((*a, *h)),
                Effect::Tavern { a, h, .. }
                | Effect::TavernSameType(a, h)
                | Effect::ShareType(a, h)
                | Effect::Growth(_, a, h)
                | Effect::EachType(a, h)
                | Effect::Aura(_, a, h) => Some((*a, *h)),
                _ => None,
            })
            .or(self.script.printed)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hero {
    pub key: String,
    pub name: String,
    pub armor: i32,
    pub power: Id,
    /// Types the power needs in the lobby.
    pub tribes: u16,
}
#[derive(Default)]
pub struct Rules {
    pub cards: Vec<CardDef>,
    /// Heroes whose power the engine understands.
    pub heroes: Vec<Hero>,
    /// Timewarped cards that the engine and the fight simulator both follow.
    pub warps: Vec<Id>,
    ids: HashMap<String, Id>,
    names: HashMap<String, Id>,
}
fn wanted(d: &Def) -> bool {
    d.is_pool_minion
        || d.is_pool_spell
        || ["BG", "TB_Bacon", "EBG"]
            .iter()
            .any(|p| d.card_id.starts_with(p))
}
fn kind(d: &Def) -> Option<Kind> {
    Some(match d.card_type.as_str() {
        "MINION" => Kind::Minion,
        "BATTLEGROUND_SPELL" => Kind::TavernSpell,
        "SPELL" => Kind::Spell,
        "HERO_POWER" => Kind::Power,
        _ => return None,
    })
}
/// Minion types that a text names, also through their Blood Gems.
fn named_types(text: &str) -> u16 {
    TRIBES.iter().enumerate().fold(0, |m, (n, t)| {
        let mut words = text.split(|c: char| !c.is_alphabetic());
        let named = words.any(|w| w.trim_end_matches('s') == t.1);
        let gems = t.0 == "QUILBOAR" && text.contains("Blood Gem");
        m | u16::from(named || gems) << n
    })
}
impl Rules {
    pub fn new(cat: &Catalog) -> Self {
        let sorted: BTreeMap<&str, &Def> = cat
            .cards
            .values()
            .filter(|d| wanted(d) && kind(d).is_some())
            .map(|d| (d.card_id.as_str(), d))
            .collect();
        let defs: Vec<&Def> = sorted.into_values().collect();
        let ids: HashMap<String, Id> = defs
            .iter()
            .enumerate()
            .map(|(n, d)| (d.card_id.clone(), n as Id))
            .collect();
        // Several cards share a name. Prefer the ones offered in the Tavern.
        let rank = |d: &Def| {
            (
                d.normal_db.is_some(),
                !(d.is_pool_minion || d.is_pool_spell),
                !matches!(
                    d.card_type.as_str(),
                    "BATTLEGROUND_SPELL" | "SPELL" | "MINION"
                ),
                d.card_id.len(),
                d.card_id.clone(),
            )
        };
        let mut by_name: HashMap<&str, usize> = HashMap::new();
        let mut tokens: HashMap<String, usize> = HashMap::new();
        for (n, d) in defs.iter().enumerate() {
            let slot = by_name.entry(&d.name).or_insert(n);
            if rank(d) < rank(defs[*slot]) {
                *slot = n
            }
            if d.card_type == "MINION" && d.tier <= 1 && !d.is_pool_minion {
                // "#1/1 Tentacle" finds "Aberrant Tentacle" by stats and last word.
                let mut words = vec![d.name.split_whitespace().last().unwrap_or_default()];
                words.extend(
                    TRIBES
                        .iter()
                        .filter(|t| d.tribes.iter().any(|x| x == t.0))
                        .map(|t| t.1),
                );
                for word in words {
                    let key = format!("#{}/{} {word}", d.attack, d.health);
                    let slot = tokens.entry(key).or_insert(n);
                    if rank(d) < rank(defs[*slot]) {
                        *slot = n
                    }
                }
            }
        }
        let find = |name: &str| -> Option<Id> {
            if let Some(key) = name.strip_prefix('@') {
                return ids.get(key).copied();
            }
            if name.starts_with('#') {
                return tokens.get(name).map(|n| *n as Id);
            }
            if let Some(power) = name.strip_prefix('!') {
                return defs
                    .iter()
                    .position(|d| d.card_type == "HERO_POWER" && d.name.to_lowercase() == power)
                    .map(|n| n as Id);
            }
            by_name.get(name).map(|n| *n as Id)
        };
        let cards = defs
            .iter()
            .map(|d| {
                let kind = kind(d).unwrap();
                // The card data names the token a card makes, such as Alleycat's Tabbycat.
                let related = d.related_db.and_then(|n| cat.by_db.get(&n));
                let find = |name: &str| {
                    if name.starts_with('#')
                        && let Some(r) = related.and_then(|k| cat.cards.get(k))
                        && name.starts_with(&format!("#{}/{} ", r.attack, r.health))
                    {
                        return ids.get(&r.card_id).copied();
                    }
                    find(name)
                };
                let mut s = if kind == Kind::Power {
                    power::compile(&d.text, &find)
                } else {
                    script::compile(&d.text, kind != Kind::Minion, &find)
                };
                let mut kw = s.keywords;
                for (m, bit) in [
                    ("TAUNT", TAUNT),
                    ("DIVINE_SHIELD", SHIELD),
                    ("REBORN", REBORN),
                    ("WINDFURY", WINDFURY),
                    ("VENOMOUS", VENOMOUS),
                    ("STEALTH", STEALTH),
                    ("MAGNETIC", MAGNETIC),
                    ("DEATHRATTLE", DEATHRATTLE),
                    ("BATTLECRY", BATTLECRY),
                ] {
                    if d.has(m) {
                        kw |= bit
                    }
                }
                s.keywords = kw;
                let twin = d
                    .golden_db
                    .or(d.normal_db)
                    .and_then(|n| cat.by_db.get(&n))
                    .and_then(|k| ids.get(k))
                    .copied();
                let tribes = d.tribes.iter().fold(0, |m, t| m | tribe_bit(t));
                CardDef {
                    key: d.card_id.clone(),
                    name: d.name.clone(),
                    kind,
                    tier: d.tier,
                    cost: d.cost,
                    a: d.attack,
                    h: d.health,
                    tribes,
                    kw,
                    golden: d.normal_db.is_some() || s.passive.always_golden,
                    twin,
                    pool: d.is_pool_minion || d.is_pool_spell,
                    warp: d.is_warp,
                    needs: tribes | named_types(&d.text),
                    script: s,
                }
            })
            .collect();
        let names = by_name
            .iter()
            .map(|(k, n)| ((*k).to_owned(), *n as Id))
            .collect();
        let cards: Vec<CardDef> = cards;
        let mut heroes: Vec<Hero> = cat
            .cards
            .values()
            .filter(|d| d.is_hero && d.card_type == "HERO")
            .filter_map(|d| {
                let power = cat.cards.get(cat.by_db.get(&d.hero_power_dbf_id?)?)?;
                let id = *ids.get(&power.card_id)?;
                let s = &cards[id as usize].script;
                (s.gaps.is_empty() && s.fight_gaps.is_empty()).then(|| Hero {
                    key: d.card_id.clone(),
                    name: d.name.clone(),
                    armor: d.armor,
                    power: id,
                    tribes: named_types(&power.text),
                })
            })
            .collect();
        heroes.sort_by(|a, b| a.key.cmp(&b.key));
        let whole = |s: &Script| s.gaps.is_empty() && s.fight_gaps.is_empty();
        let warps = (cards.iter().enumerate())
            .filter(|(_, c)| c.warp && !c.golden && whole(&c.script))
            .filter(|(_, c)| crate::combat::follows(&cat.cards[&c.key]))
            .filter(|(_, c)| {
                // A second Hero Power has to be understood as well.
                c.script.on.iter().flat_map(|x| &x.1).all(|e| match e {
                    Effect::SecondPower(id) => whole(&cards[*id as usize].script),
                    _ => true,
                })
            })
            .map(|(n, _)| n as Id)
            .collect();
        Self {
            cards,
            heroes,
            warps,
            ids,
            names,
        }
    }
    pub fn named(&self, name: &str) -> Option<Id> {
        self.names.get(name).copied()
    }
    pub fn id(&self, key: &str) -> Option<Id> {
        self.ids.get(key).copied()
    }
    pub fn get(&self, id: Id) -> &CardDef {
        &self.cards[id as usize]
    }
    pub fn len(&self) -> usize {
        self.cards.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
    /// Cards in the current pool that match a filter and tier range.
    pub fn pool(&self, minions: bool) -> impl Iterator<Item = (Id, &CardDef)> {
        self.cards
            .iter()
            .enumerate()
            .filter(move |(_, c)| c.pool && !c.golden_copy() && (c.kind == Kind::Minion) == minions)
            .map(|(n, c)| (n as Id, c))
    }
}
impl CardDef {
    /// Aureate Laureate is golden but is still the normal card.
    fn golden_copy(&self) -> bool {
        self.golden && !self.script.passive.always_golden
    }
}
