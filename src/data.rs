use crate::model::*;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
pub fn logs() -> PathBuf {
    env::var_os("BOBAI_LOGS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if cfg!(windows) {
                r"C:\Program Files (x86)\Hearthstone\Logs".into()
            } else {
                "/mnt/c/Program Files (x86)/Hearthstone/Logs".into()
            }
        })
}
pub fn cache() -> PathBuf {
    if let Some(p) = env::var_os("BOBAI_CACHE") {
        return p.into();
    }
    if let Some(p) = env::var_os("LOCALAPPDATA") {
        return PathBuf::from(p).join("BobAI/cache");
    }
    let local = PathBuf::from(env::var("HOME").unwrap_or_default()).join(".cache/bobai");
    if local.join("cards-rust.json").exists() || local.join("battlegrounds-cards.json").exists() {
        return local;
    }
    // Only borrow the cache of the Windows account that launched WSL.
    if let Ok(out) = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "echo %LOCALAPPDATA%"])
        .current_dir("/mnt/c")
        .output()
    {
        let raw = String::from_utf8_lossy(&out.stdout)
            .trim()
            .replace('\\', "/");
        if let Some(rel) = raw.strip_prefix("C:/") {
            let p = Path::new("/mnt/c").join(rel).join("BobAI/cache");
            if p.is_dir() {
                return p;
            }
        }
    }
    local
}
pub fn latest(p: &Path) -> Option<PathBuf> {
    if p.is_file() {
        return Some(p.into());
    }
    fs::read_dir(p)
        .ok()?
        .flatten()
        .map(|e| e.path().join("Power.log"))
        .chain([p.join("Power.log")])
        .filter(|f| f.is_file())
        .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())
}
fn recent(v: &Value) -> bool {
    let mut stamp = txt(v).to_string();
    if stamp.len() == 17 && stamp.ends_with('Z') {
        stamp.pop();
        stamp.push_str(":00Z");
    }
    OffsetDateTime::parse(&stamp, &Rfc3339)
        .is_ok_and(|d| (-86400..604800).contains(&(OffsetDateTime::now_utc() - d).whole_seconds()))
}
impl Catalog {
    pub fn load(root: &Path) -> Result<Self> {
        let raw: Value = serde_json::from_slice(
            &fs::read(root.join("cards-rust.json"))
                .or_else(|_| fs::read(root.join("battlegrounds-cards.json")))
                .context("Missing card data. Run mechabob refresh")?,
        )?;
        let mut c = Self::parse(raw)?;
        c.turns = crate::turn_stats::Feed::load(root);
        for file in ["community-rust.json", "community.json"] {
            if let Some(v) = fs::read(root.join(file))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            {
                c.community(&v["raw"]);
                if !c.heroes.is_empty() {
                    break;
                }
            }
        }
        Ok(c)
    }
    pub fn parse(mut raw: Value) -> Result<Self> {
        let mut c = Catalog {
            builds: serde_json::from_str(include_str!("../data/builds.json"))?,
            effects: serde_json::from_str(include_str!("../data/effects.json"))?,
            ..Default::default()
        };
        let rules: Value = serde_json::from_str(include_str!("../data/comp_roles.json"))?;
        let clean = regex::Regex::new(r"<[^>]*>|\[x\]")?;
        let entries = if raw.is_array() {
            raw
        } else {
            raw["cards"].take()
        };
        for mut v in serde_json::from_value::<Vec<Value>>(entries)? {
            if v["set"].is_string()
                && txt(&v["set"]) != "BATTLEGROUNDS"
                && num(&v["techLevel"]) == 0
            {
                continue;
            }
            if !v["races"].is_array() && v["race"].is_string() {
                v["races"] = json!([v["race"]])
            }
            let mut d: Def = serde_json::from_value(v)?;
            d.text = clean
                .replace_all(&d.text, "")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if d.is_pool_minion {
                for rule in list(&rules) {
                    if list(&rule["core"]["mechanics"]).any(|m| d.has(txt(m))) {
                        c.roles
                            .entry(d.card_id.clone())
                            .or_default()
                            .extend(list(&rule["wants_tribes"]).map(|v| txt(v).to_owned()))
                    }
                }
            }
            if let Some(id) = d.dbf_id {
                c.by_db.insert(id, d.card_id.clone());
            }
            c.cards.insert(d.card_id.clone(), d);
        }
        ensure!(!c.cards.is_empty(), "Empty catalog");
        Ok(c)
    }
    pub fn description(&self, c: &Card) -> Option<&Def> {
        let d = self.cards.get(&c.card_id)?;
        if c.card_type == "HERO" {
            return d
                .hero_power_dbf_id
                .and_then(|id| self.by_db.get(&id))
                .and_then(|id| self.cards.get(id))
                .or(Some(d));
        }
        Some(d)
    }
    pub fn hero_stats(&self, c: &Card, mode: &str) -> Option<(f64, i32)> {
        self.heroes
            .get(&(mode.into(), c.card_id.split("_SKIN_").next()?.into()))
            .copied()
    }
    /// Count each first-place board once, even if it runs multiple copies.
    pub fn companions(&self, s: &State) -> (usize, Vec<(&Def, usize, bool)>) {
        let same = |c: &Card, id: &str| {
            c.card_id == id
                || (c.golden
                    && !c.name.is_empty()
                    && self.cards.get(id).is_some_and(|d| d.name == c.name))
        };
        let owns = |id: &str| s.board.iter().chain(&s.hand).any(|c| same(c, id));
        let mut counts = std::collections::BTreeMap::new();
        let mut matches = 0;
        for board in &self.winners {
            if board
                .iter()
                .filter(|id| s.board.iter().any(|c| same(c, id)))
                .count()
                < 2
            {
                continue;
            }
            matches += 1;
            for id in board.iter().filter(|id| !owns(id)) {
                *counts.entry(id).or_insert(0usize) += 1;
            }
        }
        let mut pieces = counts
            .into_iter()
            .filter_map(|(id, n)| {
                let shop = s.shop.iter().any(|c| c.card_id == *id);
                Some((self.cards.get(id)?, n, shop))
            })
            .collect::<Vec<_>>();
        pieces.sort_by_key(|(_, n, shop)| std::cmp::Reverse((*shop, *n)));
        (matches, pieces)
    }
    fn community(&mut self, v: &Value) {
        for mode in ["solo", "duos"] {
            if !recent(&v[mode]["lastUpdateDate"]) {
                continue;
            }
            for item in list(&v[mode]["heroStats"]) {
                let avg = item["averagePosition"].as_f64().unwrap_or_default();
                let n = num(&item["dataPoints"]);
                if n >= 50 && avg >= 1. && avg <= if mode == "solo" { 8. } else { 4. } {
                    self.heroes
                        .insert((mode.into(), txt(&item["heroCardId"]).into()), (avg, n));
                }
            }
            for (turn, stats) in crate::pace::averages(&v[mode]["heroStats"]) {
                self.averages.insert((mode.into(), turn), stats);
            }
        }
        let stats = &v["stats"];
        // The pace of upgrades hardly changes, so an older feed will do.
        let tiers = crate::pace::tiers(&stats["curves"]["top4"]);
        if !tiers.is_empty() {
            self.tiers = tiers;
        }
        if !recent(&stats["meta"]["generated"]) {
            return;
        }
        self.sample_patch = txt(&stats["meta"]["patches"][0]).to_owned();
        if !self.sample_patch.is_empty() {
            self.winners = list(&stats["boards"])
                .filter_map(|b| {
                    let mut ids = list(&b["minions"])
                        .map(|m| txt(&m["id"]))
                        .filter(|id| self.cards.get(*id).is_some_and(|d| d.is_pool_minion))
                        .map(str::to_owned)
                        .collect::<Vec<_>>();
                    ids.sort();
                    ids.dedup();
                    (2..=7).contains(&ids.len()).then_some(ids)
                })
                .collect();
            self.finishes = list(&stats["cards"])
                .filter_map(|r| {
                    let n = num(&r["games"]);
                    let avg = r["avg"].as_f64()?;
                    (n >= 30 && (1.0..=8.0).contains(&avg))
                        .then(|| (txt(&r["id"]).to_owned(), (avg, n)))
                })
                .collect();
        }
        for row in list(&stats["comps"]) {
            if num(&row["games"]) >= 30 {
                self.tribes.push((
                    txt(&row["type"]).into(),
                    row["avg"].as_f64().unwrap_or_default(),
                    num(&row["games"]),
                ))
            }
        }
        for row in list(&stats["timewarped"]) {
            // Small samples are shrunk where they are used.
            if num(&row["taken"]) >= 10
                && let Some(avg) = row["avg"].as_f64().filter(|a| (1.0..=8.).contains(a))
            {
                self.warp_samples
                    .insert(txt(&row["id"]).into(), (avg, num(&row["taken"])));
            }
            if num(&row["taken"]) >= 30 {
                self.warps
                    .insert(txt(&row["id"]).into(), row["avg"].as_f64().unwrap_or(4.));
            }
        }
        self.load_guides(&v["guides"]);
    }

    fn load_guides(&mut self, guides: &Value) {
        fn series(patch: &str) -> Option<(u32, u32)> {
            let mut parts = patch.split('.');
            Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
        }
        let Some(current) = series(&self.sample_patch) else {
            return;
        };
        for row in list(guides) {
            if series(txt(&row["patchNumber"])) == Some(current) {
                let names: Vec<_> = list(&row["cards"])
                    .filter(|x| x["status"] == "CORE")
                    .filter_map(|x| self.cards.get(txt(&x["cardId"])))
                    .filter(|x| x.is_pool_minion)
                    .map(|x| x.name.clone())
                    .collect();
                if names.len() > 1 {
                    self.guides.insert(
                        txt(&row["compId"]).into(),
                        (txt(&row["powerLevel"]).into(), names),
                    );
                }
            }
        }
    }

    fn select_guides(&mut self, v: &mut Value, cached: impl FnOnce() -> Value) -> String {
        if !self.guides.is_empty() {
            return format!("Firestone · {} guides updated", self.guides.len());
        }
        let reason = if list(&v["guides"]).next().is_some() {
            "no matching patch"
        } else {
            "feed unavailable"
        };
        let prior = cached();
        self.load_guides(&prior);
        if self.guides.is_empty() {
            v["guides"] = json!([]);
            format!(
                "Firestone guides unavailable for {} · {reason}",
                self.sample_patch
            )
        } else {
            v["guides"] = prior;
            format!(
                "Firestone · {} cached guides for {} · {reason} in new feed",
                self.guides.len(),
                self.sample_patch
            )
        }
    }
}
pub(crate) fn download(url: &str) -> Result<Vec<u8>> {
    let mut buf = vec![];
    ureq::get(url)
        .timeout(Duration::from_secs(35))
        .call()?
        .into_reader()
        .take(128_000_000)
        .read_to_end(&mut buf)?;
    if buf.starts_with(&[31, 139]) {
        let mut out = vec![];
        flate2::read::GzDecoder::new(&buf[..])
            .take(128_000_000)
            .read_to_end(&mut out)?;
        return Ok(out);
    }
    Ok(buf)
}
pub fn refresh(root: &Path) -> Result<()> {
    fs::create_dir_all(root)?;
    let store = |file: &str, b: &[u8]| -> Result<()> {
        let path = root.join(file);
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, b)?;
        fs::rename(temp, path)?;
        Ok(())
    };
    let stats_status = match crate::turn_stats::refresh(root) {
        Ok(n) => format!("Firestone turn stats · {n} cards"),
        Err(e) => format!("Firestone turn stats unavailable · kept prior cache · {e}"),
    };
    let raw = download("https://api.hearthstonejson.com/v1/latest/enUS/cards.json")?;
    let mut cat = Catalog::parse(serde_json::from_slice(&raw)?)?;
    ensure!(cat.cards.len() > 500, "Incomplete catalog");

    let mut v = json!({});
    for (k, url) in [
        (
            "solo",
            "https://static.zerotoheroes.com/api/bgs/hero-stats/mmr-100/last-patch/overview-from-hourly.gz.json",
        ),
        (
            "duos",
            "https://static.zerotoheroes.com/api/bgs/duo/hero-stats/mmr-100/last-patch/overview-from-hourly.gz.json",
        ),
        ("stats", "https://www.battlebytes.net/data/stats.json"),
    ] {
        v[k] = serde_json::from_slice(
            &download(url).with_context(|| format!("Could not fetch {k} stats"))?,
        )
        .with_context(|| format!("Invalid {k} stats"))?;
    }
    // Guides are optional. A feed with build IDs alone cannot establish patch compatibility.
    v["guides"] = download("https://static.zerotoheroes.com/hearthstone/data/battlegrounds-strategies/bgs-comps-strategies.gz.json")
        .ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    cat.community(&v);
    ensure!(
        !cat.heroes.is_empty(),
        "Firestone hero stats stale or incomplete"
    );
    ensure!(
        !cat.sample_patch.is_empty(),
        "BattleBytes stats stale or missing patch"
    );
    let guide_status = cat.select_guides(&mut v, || {
        fs::read(root.join("community-rust.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .map(|mut old| old["raw"]["guides"].take())
            .unwrap_or_default()
    });
    let pool = |c: &Catalog| {
        c.cards
            .values()
            .filter(|d| d.is_pool_minion || d.is_pool_spell)
            .map(|d| (d.card_id.clone(), d.name.clone()))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let new = pool(&cat);
    ensure!(new.len() > 150, "Incomplete Battlegrounds pool");
    let previous = Catalog::load(root).ok();
    let old = previous.as_ref().map(pool).unwrap_or_default();
    let added = new
        .iter()
        .filter(|(k, _)| !old.contains_key(*k))
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>();
    let removed = old
        .iter()
        .filter(|(k, _)| !new.contains_key(*k))
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>();
    let mechanics = |cat: &Catalog| {
        cat.cards
            .values()
            .filter(|d| d.is_pool_minion || d.is_pool_spell)
            .flat_map(|d| d.mechanics.iter().cloned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let old_keys = previous.as_ref().map(mechanics).unwrap_or_default();
    let fresh = mechanics(&cat)
        .difference(&old_keys)
        .cloned()
        .collect::<Vec<_>>();
    let changes = new
        .keys()
        .filter(|k| {
            previous
                .as_ref()
                .and_then(|p| p.cards.get(*k))
                .is_some_and(|d| {
                    let next = &cat.cards[*k];
                    (d.tier, d.attack, d.health, d.cost, &d.text)
                        != (next.tier, next.attack, next.health, next.cost, &next.text)
                })
        })
        .count();
    let stale = cat
        .builds
        .iter()
        .filter(|b| b.engines.iter().any(|e| !new.values().any(|n| n == e)))
        .map(|b| b.name.as_str())
        .collect::<Vec<_>>();
    let mut checked = 0;
    if root.join("matches.sqlite3").exists() {
        for (_, game) in crate::history::History::open(root)?
            .recordings()?
            .iter()
            .take(5)
        {
            for step in game.steps.iter().step_by(8) {
                let s = &step.state;
                if let Some(a) = crate::planner::plan(s, &cat, None).first() {
                    ensure!(
                        a.target_entity_id == 0 || s.get(a.target_entity_id).is_some(),
                        "Replay check failed · unknown card"
                    );
                    ensure!(
                        a.cost <= s.gold || matches!(a.kind, "PICK" | "FREEZE"),
                        "Replay check failed · overspend"
                    );
                    checked += 1;
                }
            }
        }
    }
    let date = OffsetDateTime::now_utc().date();
    let report = format!(
        "{stats_status}\n{guide_status}\nChecked {date} UTC · {} pool cards · {changes} changed · {checked} replay checks\nAdded {} · Removed {} · New mechanic tags {} · Guides to review {}",
        new.len(),
        added.len(),
        removed.len(),
        fresh.len(),
        stale.len()
    );
    let diff = json!({"added":added,"removed":removed,"mechanics":fresh,"staleGuides":stale,"changed":changes,"date":date.to_string()});
    store(
        "community-rust.json",
        &serde_json::to_vec(&json!({"raw":v}))?,
    )?;
    store("cards-rust.json", &raw)?;
    store("pool-changes.json", &serde_json::to_vec_pretty(&diff)?)?;
    store("update-report.txt", report.as_bytes())
}
pub fn check_updates(root: &Path) {
    if root.join("updates-off").exists() {
        return;
    }
    let fresh = root
        .join("update-report.txt")
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|d| d.as_secs() < 86400);
    if !fresh {
        // A private or missing release page is not worth reporting.
        let _ = crate::setup::check_release(root);
    }
    if !fresh && let Err(err) = refresh(root) {
        let _ = fs::write(
            root.join("update-report.txt"),
            format!("Update failed · using cached files · {err}"),
        );
    }
}

#[cfg(test)]
mod winning_tests {
    use super::*;
    #[test]
    fn guides_fall_back_only_to_compatible_pool_and_patch() {
        let mut cat = Catalog::parse(json!(
            ["A", "B"].map(|id| json!({"id":id,"name":id,"isBattlegroundsPoolMinion":true}))
        ))
        .unwrap();
        let guides = |patch: &str| {
            json!([{"patchNumber":patch,"compId":"build",
            "cards":[{"status":"CORE","cardId":"A"},{"status":"CORE","cardId":"B"}]}])
        };
        cat.sample_patch = "37.2.2.260747".into();
        let mut v = json!({"guides":guides("251952")});
        cat.load_guides(&v["guides"]);
        assert!(cat.guides.is_empty());
        assert!(
            cat.select_guides(&mut v, || guides("37.2.0"))
                .contains("cached")
        );
        assert_eq!(v["guides"], guides("37.2.0"));
        assert!(cat.guides.contains_key("build"));
        assert!(cat.select_guides(&mut v, || panic!()).contains("updated"));

        cat.guides.clear();
        cat.sample_patch = "37.4.0".into();
        assert!(
            cat.select_guides(&mut v, || guides("37.2.0"))
                .contains("unavailable")
        );
        assert!(cat.guides.is_empty());
        assert_eq!(v["guides"], json!([]));
    }

    #[test]
    fn first_place_overlap_and_shop_priority() {
        let mut cat = Catalog::parse(json!(
            ["A", "B", "C", "D", "E"]
                .map(|id| json!({"id":id,"name":id,"isBattlegroundsPoolMinion":true}))
        ))
        .unwrap();
        let mut feed = json!({"stats":{
            "meta":{"patches":["37.2"],"generated":"2020-01-01T00:00:00Z"},
            "boards":[{"minions":[{"id":"A"},{"id":"A"},{"id":"B"},{"id":"C"},{"id":"C"},{"id":"D"},{"id":"E"}]}],
            "cards":[{"id":"C","avg":3.2,"games":30},{"id":"D","avg":2.9,"games":29}],
            "curves":{"top4":[{"t":6,"games":287,"tier":3.62}]}
        }});
        cat.community(&feed);
        assert!(cat.winners.is_empty());
        assert_eq!(cat.tiers[&6], 3.62);
        feed["stats"]["meta"]["generated"] =
            json!(OffsetDateTime::now_utc().format(&Rfc3339).unwrap());
        cat.community(&feed);
        assert_eq!(cat.finishes.len(), 1);
        let card = |id: &str| Card {
            card_id: id.into(),
            ..Default::default()
        };
        let mut s = State {
            board: vec![card("A"), card("A")],
            hand: vec![card("D")],
            shop: vec![card("E")],
            ..Default::default()
        };
        assert_eq!(cat.companions(&s).0, 0);
        s.board.push(Card {
            golden: true,
            name: "B".into(),
            ..card("B_G")
        });
        let (n, p) = cat.companions(&s);
        assert_eq!(n, 1);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].0.name, "E");
        assert_eq!(p[1].1, 1);
    }
}
