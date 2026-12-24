//! Short text codes for sharing a pair of boards. Codes come from other people,
//! so decoding bounds every size and rebuilds card facts from the local catalog.
use crate::{
    combat,
    log::{Seen, Wave},
    model::*,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::{Read, Write};

const PREFIX: &str = "BOB1-";
const MAX_CODE: usize = 24_000;
const MAX_JSON: u64 = 256_000;
const MAX_STAT: i32 = 1_000_000;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn pack(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}
fn unpack(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut n, mut bits) = (0u32, 0);
    for b in text.bytes() {
        let v = ALPHABET.iter().position(|x| *x == b)? as u32;
        n = (n << 6 | v) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    Some(out)
}

/// Drop everything the catalog already knows or that still has its default.
pub fn slim(c: &Card) -> Value {
    let mut c = c.clone();
    c.entity_id = 0;
    c.zone_position = 0;
    c.name.clear();
    c.card_type.clear();
    c.tribes.clear();
    c.tier = 0;
    c.targets.clear();
    c.shredder_hand = None;
    let base = serde_json::to_value(Card::default()).unwrap_or_default();
    let Ok(Value::Object(all)) = serde_json::to_value(&c) else {
        return Value::Null;
    };
    Value::Object(
        all.into_iter()
            .filter(|(k, v)| base[k] != *v)
            .collect::<Map<_, _>>(),
    )
}
/// Restore a card from untrusted data. Unknown card IDs are refused.
pub fn restore(v: Value, slot: usize, cat: &Catalog) -> Result<Card> {
    let mut c: Card = serde_json::from_value(v)?;
    let d = cat.cards.get(&c.card_id).context("Unknown card")?;
    c.name.clear();
    c.card_type.clear();
    c.tribes.clear();
    c.tier = 0;
    c.shredder_hand = None;
    c.targets.clear();
    d.enrich(&mut c);
    c.entity_id = slot as i32 + 1;
    c.zone_position = slot as i32 + 1;
    c.attack = c.attack.clamp(0, MAX_STAT);
    c.health = c.health.clamp(0, MAX_STAT);
    c.cost = c.cost.clamp(0, 100);
    Ok(c)
}
/// A fresh copy of a catalog minion with its printed stats and keywords.
pub fn fresh(d: &Def, golden: bool) -> Card {
    // Golden catalog entries already list doubled stats.
    let k = if golden && d.normal_db.is_none() {
        2
    } else {
        1
    };
    let mut c = Card {
        card_id: d.card_id.clone(),
        attack: d.attack * k,
        health: d.health * k,
        golden,
        taunt: d.has("TAUNT"),
        divine_shield: d.has("DIVINE_SHIELD"),
        reborn: d.has("REBORN"),
        windfury: d.has("WINDFURY"),
        venomous: d.has("VENOMOUS"),
        poisonous: d.has("POISONOUS"),
        deathrattle: d.has("DEATHRATTLE"),
        ..Default::default()
    };
    d.enrich(&mut c);
    // A new copy has not improved yet, so its printed value is the real one.
    match c.name.as_str() {
        "Hammer Hero"
        | "Fire-forged Evoker"
        | "Land Upheaver"
        | "U'cha the Mighty"
        | "Tainted Tormentor"
        | "Timewarped Promo-Drake"
        | "Timewarped Phalanx"
        | "Timewarped Jungle King"
        | "Timewarped Sergeant"
        | "Timewarped Converter" => c.script_stats = printed(&d.text).map(|(a, h)| (a * k, h * k)),
        "Auto Assembler" | "Ancestral Automaton" => c.automaton_count = Some(0),
        "Prototype Builder" => {
            c.automaton_count = Some(0);
            c.combat.builder_ready = Some(true);
        }
        _ => {}
    }
    c
}
/// The golden entry for a normal minion, when the catalog has one.
pub fn golden<'a>(d: &Def, cat: &'a Catalog) -> Option<&'a Def> {
    cat.cards.get(cat.by_db.get(&d.golden_db?)?)
}
/// The first "+2/+2", "2/2", "+3 Attack" or "+3 Health" in a card's text.
fn printed(text: &str) -> Option<(i32, i32)> {
    static VALUE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\+?(\d{1,3})(?:/\+?(\d{1,3})| (Attack|Health))").unwrap()
    });
    let m = VALUE.captures(text)?;
    let n = m[1].parse().ok()?;
    Some(match (m.get(2), m.get(3)) {
        (Some(h), _) => (n, h.as_str().parse().ok()?),
        (_, Some(w)) if w.as_str() == "Health" => (0, n),
        _ => (n, 0),
    })
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Side {
    b: Vec<Value>,
    #[serde(skip_serializing_if = "is_base")]
    g: Gems,
    t: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    d: Option<Deity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    w: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    p: Option<FightPower>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    s: Vec<String>,
}
fn is_base(g: &Gems) -> bool {
    *g == Gems::default() || *g == (1, 1)
}
impl Side {
    fn new(s: &Seen) -> Self {
        Self {
            b: s.board.iter().map(slim).collect(),
            g: s.gems,
            t: s.tier,
            d: s.deity,
            w: s.whelp,
            p: s.power,
            s: s.secrets.clone(),
        }
    }
    fn seen(self, name: &str, cat: &Catalog) -> Result<Seen> {
        ensure!(
            (1..=7).contains(&self.b.len()),
            "Each board needs 1 to 7 minions"
        );
        ensure!(
            self.s.len() <= 5 && self.s.iter().all(|s| s.len() <= 60),
            "Too many secrets"
        );
        let board = self
            .b
            .into_iter()
            .enumerate()
            .map(|(i, v)| restore(v, i, cat))
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            board.iter().all(|c| c.minion() && c.health > 0),
            "Only living minions can fight"
        );
        let gem = |n: i32| n.clamp(1, 100_000);
        Ok(Seen {
            hero: name.into(),
            turn: 1,
            tier: self.t.clamp(0, 7),
            gems: (gem(self.g.0), gem(self.g.1)),
            deity: self.d,
            whelp: self.w.map(|n| n.clamp(0, MAX_STAT)),
            power: self.p.map(|p| match p {
                FightPower::Tentacle(n) => FightPower::Tentacle(n.clamp(0, MAX_STAT)),
                p => p,
            }),
            secrets: self.s,
            board,
            ..Default::default()
        })
    }
}
pub fn encode(w: &Wave) -> Result<String> {
    let json = serde_json::to_vec(&[Side::new(&w.left), Side::new(&w.right)])?;
    let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
    z.write_all(&json)?;
    Ok(format!("{PREFIX}{}", pack(&z.finish()?)))
}
pub fn decode(code: &str, cat: &Catalog) -> Result<Wave> {
    let code = code.trim();
    ensure!(code.len() <= MAX_CODE, "This code is too long");
    let body = code
        .strip_prefix(PREFIX)
        .context("Not a MechaBob board code")?;
    let bytes = unpack(body).context("This code contains unexpected characters")?;
    let mut json = vec![];
    flate2::read::DeflateDecoder::new(&bytes[..])
        .take(MAX_JSON)
        .read_to_end(&mut json)
        .context("This code is incomplete")?;
    let [a, b]: [Side; 2] = serde_json::from_slice(&json).context("This code is incomplete")?;
    Ok(Wave {
        ours: true,
        left: a.seen("You", cat)?,
        right: b.seen("Enemy", cat)?,
    })
}
/// Number the slots after an edit so positions match what is on screen.
pub fn renumber(board: &mut [Card]) {
    for (i, c) in board.iter_mut().enumerate() {
        c.zone_position = i as i32 + 1;
        c.entity_id = i as i32 + 1;
    }
}
pub fn simulate(w: &Wave, cat: &Catalog) -> Result<[i32; 3]> {
    ensure!(
        !w.left.board.is_empty() && !w.right.board.is_empty(),
        "Add at least one minion to each board"
    );
    if let Some(reason) = combat::wave_issue(w) {
        anyhow::bail!("Unavailable · {reason}");
    }
    combat::captured_odds(w, cat, 2000).context("These boards cannot be simulated")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_copies_use_the_printed_improvement() {
        let def = |name: &str, text: &str| Def {
            card_id: "X".into(),
            name: name.into(),
            card_type: "MINION".into(),
            text: text.into(),
            ..Default::default()
        };
        let hammer = def("Hammer Hero", "Give your minions +1/+1. Improve this.");
        assert_eq!(fresh(&hammer, false).script_stats, Some((1, 1)));
        assert_eq!(fresh(&hammer, true).script_stats, Some((2, 2)));
        let ucha = def("U'cha the Mighty", "Summon a 2/2 Monkey.");
        assert_eq!(fresh(&ucha, false).script_stats, Some((2, 2)));
        let tainted = def("Tainted Tormentor", "Give it +3 Attack.");
        assert_eq!(fresh(&tainted, false).script_stats, Some((3, 0)));
        assert_eq!(fresh(&def("Other", "+9/+9"), false).script_stats, None);
    }
    fn catalog() -> Catalog {
        let mut cat = Catalog::default();
        for (id, kind) in [
            ("A", "MINION"),
            ("B", "MINION"),
            ("S", "BATTLEGROUND_SPELL"),
        ] {
            cat.cards.insert(
                id.into(),
                Def {
                    card_id: id.into(),
                    name: format!("Card {id}"),
                    card_type: kind.into(),
                    tier: 2,
                    attack: 3,
                    health: 4,
                    mechanics: vec!["TAUNT".into()],
                    ..Default::default()
                },
            );
        }
        cat
    }
    fn wave(cat: &Catalog) -> Wave {
        let mut strong = fresh(&cat.cards["A"], true);
        strong.attack = 50;
        strong.health = 60;
        Wave {
            ours: true,
            left: Seen {
                board: vec![strong],
                gems: (3, 2),
                ..Default::default()
            },
            right: Seen {
                board: vec![fresh(&cat.cards["B"], false); 2],
                gems: (1, 1),
                ..Default::default()
            },
        }
    }
    #[test]
    fn bytes_survive_every_length() {
        for n in 0..70u8 {
            let bytes = (0..n).map(|b| b.wrapping_mul(37)).collect::<Vec<_>>();
            assert_eq!(unpack(&pack(&bytes)).unwrap(), bytes);
        }
    }
    #[test]
    fn codes_round_trip_and_simulate() {
        let cat = catalog();
        let code = encode(&wave(&cat)).unwrap();
        assert!(code.len() < 250, "{} characters", code.len());
        let w = decode(&format!("  {code}\n"), &cat).unwrap();
        let c = &w.left.board[0];
        assert_eq!(
            (c.attack, c.health, c.golden, c.taunt),
            (50, 60, true, true)
        );
        assert_eq!((c.name.as_str(), c.tier), ("Card A", 2));
        assert_eq!(w.left.gems, (3, 2));
        let mut sent = wave(&cat);
        sent.right.power = Some(FightPower::Tentacle(i32::MAX));
        let back = decode(&encode(&sent).unwrap(), &cat).unwrap();
        assert_eq!(back.right.power, Some(FightPower::Tentacle(MAX_STAT)));
        assert_eq!(back.left.power, None);
        assert_eq!(simulate(&w, &cat).unwrap(), [100, 0, 0]);
    }
    #[test]
    fn hostile_codes_are_refused() {
        let cat = catalog();
        for bad in ["", "BOB1-", "BOB1-!!!!", "BOB1-AAAA", "hello"] {
            assert!(decode(bad, &cat).is_err());
        }
        assert!(decode(&format!("BOB1-{}", "A".repeat(MAX_CODE)), &cat).is_err());
        let mut w = wave(&cat);
        w.right.board = vec![fresh(&cat.cards["B"], false); 8];
        assert!(decode(&encode(&w).unwrap(), &cat).is_err());
        let mut w = wave(&cat);
        w.right.board = vec![fresh(&cat.cards["S"], false)];
        assert!(decode(&encode(&w).unwrap(), &cat).is_err());
        let mut w = wave(&cat);
        w.left.board[0].card_id = "missing".into();
        assert!(decode(&encode(&w).unwrap(), &cat).is_err());
        let mut w = wave(&cat);
        w.left.board[0].attack = i32::MAX;
        assert_eq!(
            decode(&encode(&w).unwrap(), &cat).unwrap().left.board[0].attack,
            MAX_STAT
        );
        // A tiny code must not expand without limit.
        let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
        z.write_all(&vec![b' '; 4_000_000]).unwrap();
        assert!(decode(&format!("{PREFIX}{}", pack(&z.finish().unwrap())), &cat).is_err());
    }
}
