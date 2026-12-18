//! Optional legacy snapshot adapter. The desktop UI does not need a server.
use crate::{model::*, planner};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    time::{Duration, Instant},
};

pub fn recommend(raw: &Value, cat: &Catalog) -> Result<Value> {
    ensure!(
        raw["schemaVersion"] == 1 && raw["capturedAt"].is_string(),
        "Missing v1 timestamp or schema"
    );
    for key in ["turn", "gold", "health", "armor", "tavernTier"] {
        ensure!(raw[key].is_i64(), "Missing {key}")
    }
    for key in ["board", "shop", "hand"] {
        ensure!(raw[key].is_array(), "Missing {key}")
    }
    let mut clean = raw.clone();
    for key in ["board", "shop", "hand", "opponentBoard"] {
        if let Some(cards) = clean.get_mut(key).and_then(Value::as_array_mut) {
            for c in cards {
                for k in ["name", "cardType"] {
                    if c[k].is_null() {
                        c[k] = json!("")
                    }
                }
            }
        }
    }
    let mut s: State = serde_json::from_value(clean)?;
    ensure!(
        matches!(s.phase.as_str(), "recruit" | "unknown" | "combat")
            && s.valid()
            && s.turn >= 0
            && s.turn < 10000
            && (0..=7).contains(&s.tavern_tier)
            && (0..100000).contains(&s.gold)
            && (0..100000).contains(&s.armor)
            && (-100000..100000).contains(&s.health)
            && s.choices.is_empty(),
        "Invalid game state"
    );
    let mut ids = HashSet::new();
    for c in s.hand.iter_mut().chain(&mut s.board).chain(&mut s.shop) {
        ensure!(
            c.entity_id > 0
                && ids.insert(c.entity_id)
                && !c.card_id.is_empty()
                && (0..=7).contains(&c.tier)
                && (0..100000).contains(&c.cost)
                && (0..10000000).contains(&c.health)
                && (0..10000000).contains(&c.attack),
            "Invalid card or duplicate ID"
        );
        if let Some(d) = cat.cards.get(&c.card_id) {
            d.enrich(c)
        }
    }
    let start = Instant::now();
    let mut actions = if s.mode == "duos" {
        vec![]
    } else {
        planner::plan(&s, cat, None)
    };
    if actions.is_empty() || actions[0].kind == "ACTIVATE" {
        actions = vec![planner::Action {
            kind: "WAIT",
            text: "Wait for a supported Solo shop".into(),
            ..Default::default()
        }]
    }
    let steps:Vec<_>=actions.iter().map(|a|{
 let t=s.get(a.target_entity_id);let e=s.get(a.effect_target_entity_id);
 json!({"type":if a.kind=="POWER"{"HERO_POWER"}else{a.kind},"cost":a.cost.max(0),
 "targetEntityId":t.map(|c|c.entity_id),"targetZonePosition":t.map(|c|c.zone_position),"targetCardId":t.map(|c|&c.card_id),
 "effectTargetEntityId":e.map(|c|c.entity_id),"effectTargetZonePosition":e.map(|c|c.zone_position),"effectTargetCardId":e.map(|c|&c.card_id)})
 }).collect();
    Ok(
        json!({"schemaVersion":1,"engineVersion":env!("CARGO_PKG_VERSION"),"action":steps[0],"plan":steps,
 "confidence":if actions[0].kind=="WAIT"{0.0}else{0.5},
 "reason":actions.iter().map(|a|a.text.as_str()).collect::<Vec<_>>().join(" → "),"catalogCards":cat.cards.len(),
 "searchDiagnostics":{"elapsedMs":start.elapsed().as_secs_f64()*1000.,"depthReached":steps.len()}}),
    )
}
fn request(stream: &TcpStream, cat: &Catalog) -> Result<(u16, Value)> {
    let mut input = BufReader::new(stream.take(1_020_000));
    let mut line = String::new();
    input.read_line(&mut line)?;
    let mut length = None;
    loop {
        let mut h = String::new();
        ensure!(input.read_line(&mut h)? > 0, "Incomplete headers");
        if h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':')
            && k.eq_ignore_ascii_case("Content-Length")
        {
            length = Some(v.trim().parse::<usize>()?)
        }
    }
    if line.starts_with("GET /health ") {
        return Ok((
            200,
            json!({"status":"ok","schemaVersion":1,"engineVersion":env!("CARGO_PKG_VERSION"),"catalogCards":cat.cards.len(),
 "poolMinions":cat.cards.values().filter(|d|d.is_pool_minion).count(),"poolSpells":cat.cards.values().filter(|d|d.is_pool_spell).count(),
 "supportedPoolSpells":cat.cards.values().filter(|d|d.is_pool_spell&&cat.effects.contains_key(&d.card_id)).count(),
 "combatSimulator":{"mode":"internal"}}),
        ));
    }
    if !line.starts_with("POST /v1/recommend ") {
        return Ok((404, json!({"error":"not_found"})));
    }
    let n = length.context("Content-Length required")?;
    ensure!((1..=1_000_000).contains(&n), "Invalid length");
    let mut body = vec![0; n];
    input.read_exact(&mut body)?;
    Ok((200, recommend(&serde_json::from_slice(&body)?, cat)?))
}
pub fn serve(cat: &Catalog) -> Result<()> {
    let server = TcpListener::bind(("127.0.0.1", 8123))?;
    println!("Listening on http://127.0.0.1:8123");
    for mut stream in server.incoming().flatten() {
        let timeout = Some(Duration::from_secs(3));
        stream.set_read_timeout(timeout)?;
        stream.set_write_timeout(timeout)?;
        let (status, value) = request(&stream, cat)
            .unwrap_or_else(|e| (400, json!({"error":"invalid_state","detail":e.to_string()})));
        let body = value.to_string();
        let reason = match status {
            200 => "OK",
            404 => "Not Found",
            _ => "Bad Request",
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    }
    Ok(())
}
pub fn audit(path: &Path, cat: &Catalog, verbose: bool) -> Result<Value> {
    let (mut n, mut errors, mut changed, mut observations, mut matches) = (0, 0, 0, 0, 0);
    let text = fs::read_to_string(path)?;
    let mut visit = |item: Result<Value, serde_json::Error>| {
        let Ok(v) = item else {
            errors += 1;
            return;
        };
        if matches!(txt(&v["eventType"]), "feedback" | "observation") {
            observations += 1;
            return;
        }
        let state = if v["state"].is_object() {
            &v["state"]
        } else {
            &v
        };
        match recommend(state, cat) {
            Ok(out) => {
                n += 1;
                let old = &v["recommendation"]["action"];
                if old.is_object() {
                    if old["type"] != out["action"]["type"]
                        || old["targetEntityId"] != out["action"]["targetEntityId"]
                    {
                        changed += 1
                    } else {
                        matches += 1
                    }
                }
                if verbose {
                    println!(
                        "{}",
                        json!({"turn":state["turn"],"recommendation":out,"recordedRecommendation":v["recommendation"]})
                    )
                }
            }
            Err(_) => errors += 1,
        }
    };
    if let Ok(doc) = serde_json::from_str(&text) {
        visit(Ok(doc))
    } else {
        for line in text.lines().filter(|s| !s.trim().is_empty()) {
            visit(serde_json::from_str(line))
        }
    }
    Ok(
        json!({"decisions":n,"changed":changed,"matched":matches,"otherEvents":observations,"errors":errors}),
    )
}
