use mechabob::{model::*, planner};
use serde_json::Value;
#[test]
fn imported_scenarios() {
    let mut count = 0;
    for f in std::fs::read_dir("tests/scenarios").unwrap() {
        let raw: Value =
            serde_json::from_slice(&std::fs::read(f.unwrap().path()).unwrap()).unwrap();
        let cat = Catalog::parse(raw["catalog"].clone()).unwrap();
        let mut s: State = serde_json::from_value(raw["state"].clone()).unwrap();
        for c in s.hand.iter_mut().chain(&mut s.board).chain(&mut s.shop) {
            if let Some(d) = cat.cards.get(&c.card_id) {
                d.enrich(c)
            }
        }
        let p = planner::plan(&s, &cat, None);
        println!(
            "{} {:?}",
            raw["name"],
            p.iter().map(|a| &a.text).collect::<Vec<_>>()
        );
        let e = &raw["expected"];
        assert_eq!(p[0].kind, txt(&e["firstAction"]));
        if let Some(id) = e["targetEntityId"].as_i64() {
            assert_eq!(p[0].target_entity_id, id as i32)
        }
        if let Some(id) = e["effectTargetEntityId"].as_i64() {
            assert!(p.iter().any(|a| a.effect_target_entity_id == id as i32))
        }
        let kinds = p.iter().map(|a| a.kind).collect::<Vec<_>>();
        for item in list(&e["planContains"]) {
            assert!(kinds.contains(&txt(item)))
        }
        if e["planEquals"].is_array() {
            assert_eq!(kinds, list(&e["planEquals"]).map(txt).collect::<Vec<_>>())
        }
        count += 1;
    }
    assert_eq!(count, 7)
}
