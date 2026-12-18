//! Card inspection only. Never infer a golden effect by doubling a stat or number.
use crate::model::{Catalog, Def};

#[derive(Clone, Copy)]
pub struct Preview<'a> {
    pub card: &'a Def,
    pub label: &'static str,
}
impl Preview<'_> {
    pub fn stats(&self) -> String {
        let d = self.card;
        let mut fields = vec![];
        if d.tier > 0 {
            fields.push(format!("Tier {}", d.tier));
        }
        if d.card_type == "MINION" {
            fields.push(format!("{} ATK / {} HP", d.attack, d.health));
        } else if d.is_pool_spell {
            fields.push(format!("{} gold", d.cost));
        }
        if !d.tribes.is_empty() {
            fields.push(d.tribes.join(" / "));
        }
        fields.join(" · ")
    }
}
impl Catalog {
    fn definition(&self, db: Option<i32>) -> Option<&Def> {
        self.cards.get(self.by_db.get(&db?)?)
    }
    pub fn previews(&self, id: &str) -> Vec<Preview<'_>> {
        let Some(current) = self.cards.get(id) else {
            return vec![];
        };
        let normal = self.definition(current.normal_db).unwrap_or(current);
        let mut cards = vec![Preview {
            card: normal,
            label: if normal.normal_db.is_some() {
                "Golden"
            } else if normal.golden_db.is_some() {
                "Normal"
            } else {
                "Card"
            },
        }];
        if let Some(gold) = self
            .definition(normal.golden_db)
            .or_else(|| (normal.card_id != current.card_id).then_some(current))
        {
            add(&mut cards, gold, "Golden");
        }
        // Breadth first keeps both versions together, then their spells and summons.
        let mut i = 0;
        while i < cards.len() {
            let d = cards[i].card;
            i += 1;
            if let Some(power) = self.definition(d.hero_power_dbf_id) {
                add(&mut cards, power, "Hero power");
            }
            if let Some(related) = self.definition(d.related_db) {
                add(&mut cards, related, related_label(related));
            }
            if d.text.contains("Choose One") {
                for suffix in ["t", "t2"] {
                    if let Some(option) = self.cards.get(&format!("{}{suffix}", d.card_id))
                        && option.card_type == "SPELL"
                    {
                        add(
                            &mut cards,
                            option,
                            if d.normal_db.is_some() {
                                "Golden option"
                            } else {
                                "Option"
                            },
                        );
                    }
                }
            }
            for &linked in supplemental(d) {
                if let Some(other) = self.cards.get(linked) {
                    let label = if d.text.contains("random") {
                        "Possible result"
                    } else {
                        related_label(other)
                    };
                    add(&mut cards, other, label);
                }
            }
            // Several older golden summoners omit the premium token link.
            // A stat match distinguishes a stronger token from more normal copies.
            if d.normal_db.is_some()
                && d.related_db.is_none()
                && let Some(base) = self.definition(d.normal_db)
                && let Some(token) = self.definition(base.related_db)
                && let Some(upgraded) = self.definition(token.golden_db)
                && upgraded.card_type == "MINION"
                && d.text
                    .split_whitespace()
                    .any(|part| part == format!("{}/{}", upgraded.attack, upgraded.health))
            {
                add(&mut cards, upgraded, "Golden summon");
            }
        }
        cards
    }
}
fn add<'a>(cards: &mut Vec<Preview<'a>>, d: &'a Def, label: &'static str) {
    if !cards.iter().any(|p| p.card.card_id == d.card_id) && d.card_type != "ENCHANTMENT" {
        cards.push(Preview { card: d, label });
    }
}
fn related_label(d: &Def) -> &'static str {
    match d.card_type.as_str() {
        "MINION" if d.normal_db.is_some() => "Golden minion",
        "MINION" => "Related minion",
        "SPELL" | "BATTLEGROUND_SPELL" => "Related spell",
        _ => "Related card",
    }
}
fn supplemental(d: &Def) -> &'static [&'static str] {
    match d.card_id.as_str() {
        "BG37_330" => &["BG37_330t"],
        "BG37_330_G" => &["BG37_330_Gt"],
        "BG37_900" | "BG37_110" | "BG37_110_G" => &["BG_ICC_026t"],
        "BG37_051" | "BG37_051_G" => &["BGFYM_002t"],
        "BG34_630" | "BG34_630_G" | "BG34_631" => &["BG34_630t"],
        "BG34_631_G" => &["BG34_630_Gt"],
        "BG37_894" | "BG37_016" | "BG37_016_G" => &["BG37_890", "BG37_891", "BG37_892", "BG37_893"],
        _ if d.text.contains("random Chromadrake") => &[
            "BG34_634t",
            "BG34_635t",
            "BG34_636t",
            "BG34_637t",
            "BG34_638t",
        ],
        _ if d.text.contains("random Bounty") || d.text.contains("random Bounties") => {
            &["BG33_811", "BG33_812", "BG33_813", "BG33_814", "BG33_815"]
        }
        "BG33_888" | "BG33_888_G" => &["BG20_GEM_DivineShield"],
        "BG35_432" | "BG35_432_G" => &["BG20_GEM_Taunt"],
        "BG35_433" | "BG35_433_G" => &["BG20_GEM_Reborn"],
        _ if d.text.contains("Blood Gem") && !d.card_id.starts_with("BG20_GEM") => &["BG20_GEM"],
        _ => &[],
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn both_directions_and_nested_spell_are_deduplicated() {
        let c = Catalog::parse(json!([
          {"id":"A","dbfId":1,"battlegroundsPremiumDbfId":2,"battlegroundsRelatedCard":3},
          {"id":"LegacyGold","dbfId":2,"battlegroundsNormalDbfId":1,"battlegroundsRelatedCard":3},
          {"id":"B","dbfId":3,"type":"BATTLEGROUND_SPELL","battlegroundsRelatedCard":4},
          {"id":"T","dbfId":4,"type":"MINION","battlegroundsRelatedCard":1}
        ]))
        .unwrap();
        for id in ["A", "LegacyGold"] {
            let cards = c.previews(id);
            assert_eq!(
                cards
                    .iter()
                    .map(|p| p.card.card_id.as_str())
                    .collect::<Vec<_>>(),
                ["A", "LegacyGold", "B", "T"]
            );
            assert_eq!(cards[1].label, "Golden");
            assert_eq!(cards[2].label, "Related spell");
        }
        assert!(c.previews("missing").is_empty());
    }
    #[test]
    fn more_copies_are_not_golden_tokens() {
        for (text, n) in [("Summon two 1/1 Cats", 3), ("Summon a 2/2 Cat", 4)] {
            let c = Catalog::parse(json!([
              {"id":"A","dbfId":1,"battlegroundsPremiumDbfId":2,"battlegroundsRelatedCard":3},
              {"id":"G","dbfId":2,"battlegroundsNormalDbfId":1,"text":text},
              {"id":"cat","dbfId":3,"type":"MINION","battlegroundsPremiumDbfId":4},
              {"id":"cat2","dbfId":4,"type":"MINION","attack":2,"health":2}
            ]))
            .unwrap();
            assert_eq!(c.previews("A").len(), n);
        }
    }
    #[test]
    fn choose_one_and_defined_random_pools() {
        let c = Catalog::parse(json!([
            {"id":"X","text":"Choose One - A or B."},
            {"id":"Xt","type":"SPELL"},{"id":"Xt2","type":"SPELL"},
            {"id":"Y","text":"Get a random Bounty."},{"id":"BG33_811","type":"SPELL"},
            {"id":"Z","text":"Get a random Beast."}
        ]))
        .unwrap();
        assert_eq!(c.previews("X").len(), 3);
        assert_eq!(c.previews("Y")[1].label, "Possible result");
        assert_eq!(c.previews("Z").len(), 1);
    }
    #[test]
    fn hero_power_and_absent_links() {
        let c=Catalog::parse(json!([{"id":"h","heroPowerDbfId":25},{"id":"power","dbfId":25,"battlegroundsRelatedCard":999}])).unwrap();
        let cards = c.previews("h");
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[1].label, "Hero power");
    }
}
