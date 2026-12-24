//! Firestone top 10% MMR, last patch. Observational placement evidence only.
use crate::model::*;
use anyhow::{Result, ensure};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const FILE: &str = "firestone-turns.json";
const URL: &str = "https://static.zerotoheroes.com/api/bgs/card-stats/mmr-10/last-patch/overview-from-hourly.gz.json";
#[derive(Default)]
pub struct Feed {
    pub date: String,
    pub cards: HashMap<String, BTreeMap<i32, Sample>>,
    expires: i64,
}
#[derive(Clone, Copy)]
pub struct Sample {
    pub played: i64,
    pub other: i64,
    pub avg: f64,
    pub comparison: Option<f64>,
}
impl Sample {
    fn parse(v: &Value) -> Option<Self> {
        let s = Self {
            played: v["totalPlayed"].as_i64()?,
            other: v["totalOther"].as_i64().unwrap_or_default(),
            avg: v["averagePlacement"].as_f64()?,
            comparison: v["averagePlacementOther"].as_f64().filter(|x| {
                (1.0..=8.).contains(x) && v["totalOther"].as_i64().unwrap_or_default() >= 50
            }),
        };
        (s.played >= 50 && (1.0..=8.).contains(&s.avg)).then_some(s)
    }
    fn gap(self) -> Option<f64> {
        Some(self.comparison? - self.avg)
    }
    fn weight(self) -> f64 {
        let Some(gap) = self.gap() else { return 0. };
        let n = self.played.min(self.other) as f64;
        (gap * 2. * n / (n + 300.)).clamp(-0.75, 0.75)
    }
    /// MechaBob grade based on the sample-adjusted placement gap, before board context.
    pub fn grade(self) -> Option<char> {
        self.comparison?;
        let adjusted = self.weight() / 2.;
        Some(if adjusted >= 0.20 {
            'S'
        } else if adjusted >= 0.10 {
            'A'
        } else if adjusted >= 0. {
            'B'
        } else if adjusted >= -0.10 {
            'C'
        } else {
            'D'
        })
    }
    pub fn graded_label(self) -> String {
        match self.grade() {
            Some(g) => format!("{g} · {}", self.label()),
            None => self.label(),
        }
    }
    pub fn label(self) -> String {
        let Some(gap) = self.gap() else {
            return format!(
                "{:.2} avg · {} plays · limited comparison",
                self.avg, self.played
            );
        };
        format!(
            "{:+.2} places · {} plays vs {} others",
            gap, self.played, self.other
        )
    }
}
impl Feed {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let v: Value = serde_json::from_slice(bytes)?;
        ensure!(
            v["timePeriod"] == "last-patch",
            "Unexpected Firestone period"
        );
        let date = txt(&v["lastUpdateDate"]);
        let updated = OffsetDateTime::parse(date, &Rfc3339)?;
        ensure!(
            (-3600..604800).contains(&(OffsetDateTime::now_utc() - updated).whole_seconds()),
            "Stale Firestone turn data"
        );
        let mut result = Self {
            date: date.to_owned(),
            expires: updated.unix_timestamp() + 604800,
            ..Default::default()
        };
        for card in list(&v["cardStats"]) {
            let id = txt(&card["cardId"]);
            if id.is_empty() {
                continue;
            }
            for t in list(&card["turnStats"]) {
                let Some(turn) = t["turn"].as_i64().filter(|t| (1..=10).contains(t)) else {
                    continue;
                };
                if let Some(sample) = Sample::parse(t) {
                    result
                        .cards
                        .entry(id.into())
                        .or_default()
                        .insert(turn as i32, sample);
                }
            }
        }
        ensure!(!result.cards.is_empty(), "No usable Firestone turn samples");
        Ok(result)
    }
    pub fn load(root: &Path) -> Self {
        fs::read(root.join(FILE))
            .ok()
            .and_then(|b| Self::parse(&b).ok())
            .unwrap_or_default()
    }
    pub fn fresh(&self) -> bool {
        self.expires > OffsetDateTime::now_utc().unix_timestamp()
    }
    pub fn shop(&self, s: &State, c: &Card) -> Option<Sample> {
        if s.mode != "solo" || s.partner > 0 || !c.minion() || c.golden {
            return None;
        }
        let sample = self.cards.get(&c.card_id)?.get(&s.turn)?;
        self.fresh().then_some(*sample)
    }
    pub fn purchase(&self, s: &State, c: &Card) -> Option<(Sample, f64)> {
        let sample = self.shop(s, c)?;
        // Avoid discounting immediate survival and pair/triple lines.
        let weight = if s.hp() <= 15 || s.copies(c) > 0 || c.pair {
            0.
        } else {
            sample.weight()
        };
        Some((sample, weight))
    }
}
pub fn refresh(root: &Path) -> Result<usize> {
    let bytes = crate::data::download(URL)?;
    let feed = Feed::parse(&bytes)?;
    ensure!(feed.cards.len() >= 50, "Incomplete Firestone turn feed");
    fs::create_dir_all(root)?;
    let path = root.join(FILE);
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)?;
    Ok(feed.cards.len())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    pub(crate) fn feed() -> Feed {
        let v = json!({"timePeriod":"last-patch","lastUpdateDate":OffsetDateTime::now_utc().format(&Rfc3339).unwrap(),
        "cardStats":[{"cardId":"A","turnStats":[
            {"turn":1,"totalPlayed":500,"averagePlacement":3.,"totalOther":500,"averagePlacementOther":5.},
            {"turn":2,"totalPlayed":49,"averagePlacement":3.,"totalOther":500,"averagePlacementOther":5.},
            {"turn":3,"totalPlayed":500,"averagePlacement":3.,"totalOther":49,"averagePlacementOther":5.},
            {"turn":4,"totalPlayed":500,"averagePlacement":5.,"totalOther":500,"averagePlacementOther":3.},
            {"turn":5,"totalPlayed":500,"averagePlacement":9.},
            {"turn":11,"totalPlayed":500,"averagePlacement":3.}
        ]}]});
        Feed::parse(&serde_json::to_vec(&v).unwrap()).unwrap()
    }
    pub(crate) fn state() -> State {
        let c = Card {
            card_id: "A".into(),
            name: "A".into(),
            entity_id: 1,
            zone_position: 2,
            card_type: "MINION".into(),
            attack: 3,
            health: 3,
            cost: 3,
            ..Default::default()
        };
        let b = Card {
            card_id: "B".into(),
            name: "B".into(),
            entity_id: 2,
            zone_position: 1,
            ..c.clone()
        };
        State {
            mode: "solo".into(),
            phase: "recruit".into(),
            turn: 1,
            health: 30,
            gold: 3,
            tavern_tier: 1,
            shop: vec![b, c],
            ..Default::default()
        }
    }
    #[test]
    fn grade_uses_sample_weight_and_requires_comparison() {
        let f = feed();
        let t = &f.cards["A"];
        assert_eq!(t[&1].grade(), Some('S'));
        assert_eq!(t[&3].grade(), None);
        assert_eq!(t[&4].grade(), Some('D'));
        for (comparison, expected) in [(3.25, 'A'), (3.0, 'B'), (2.9, 'C')] {
            assert_eq!(
                Sample {
                    comparison: Some(comparison),
                    ..t[&1]
                }
                .grade(),
                Some(expected)
            );
        }
        assert_eq!(
            Sample {
                played: 50,
                comparison: Some(3.25),
                ..t[&1]
            }
            .grade(),
            Some('B')
        );
    }
    #[test]
    fn exact_turn_and_sample_limits() {
        let f = feed();
        let t = &f.cards["A"];
        assert_eq!(t.len(), 3);
        assert_eq!(t[&1].weight(), 0.75);
        assert_eq!(t[&4].weight(), -0.75);
        assert_eq!(t[&3].weight(), 0.);
        assert!(t[&3].label().contains("limited"));
    }
    #[test]
    fn restrict_to_healthy_solo_and_fresh_data() {
        let mut f = feed();
        let mut s = state();
        let c = s.shop[1].clone();
        s.mode = "duos".into();
        assert!(f.shop(&s, &c).is_none());
        s.mode = "solo".into();
        s.health = 15;
        assert_eq!(f.purchase(&s, &c).unwrap().1, 0.);
        s.health = 30;
        s.board.push(Card {
            entity_id: 3,
            ..c.clone()
        });
        assert_eq!(f.purchase(&s, &c).unwrap().1, 0.);
        f.expires = 0;
        assert!(f.shop(&s, &c).is_none());
        assert!(
            Feed::parse(br#"{"timePeriod":"last-patch","lastUpdateDate":"2020-01-01T00:00:00Z"}"#)
                .is_err()
        );
    }
    #[test]
    fn planner_breaks_equal_shop_tie_in_both_directions() {
        let cat = Catalog {
            turns: feed(),
            ..Default::default()
        };
        let mut s = state();
        let buy = |s: &State| {
            crate::planner::plan(s, &cat, None)
                .into_iter()
                .next()
                .unwrap()
        };
        assert_eq!(buy(&s).target_entity_id, 1);
        assert!(buy(&s).detail.contains("Firestone"));
        s.turn = 4;
        assert_eq!(buy(&s).target_entity_id, 2);
    }
}
