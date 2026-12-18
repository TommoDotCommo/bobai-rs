//! Identify whole catalog names in descriptions without matching parts of words.
use crate::model::Catalog;
use std::collections::HashMap;
#[derive(Default)]
pub struct Names(HashMap<String, Vec<(String, String)>>);
fn words(t: &str) -> impl Iterator<Item = (usize, &str)> {
    t.match_indices(|c: char| c.is_alphanumeric())
        .filter(move |(i, _)| !t[..*i].ends_with(char::is_alphanumeric))
        .map(move |(i, _)| {
            (
                i,
                t[i..]
                    .split(|c: char| !c.is_alphanumeric())
                    .next()
                    .unwrap_or(""),
            )
        })
}
impl Names {
    pub fn new(cat: &Catalog) -> Self {
        let mut defs = cat
            .cards
            .values()
            .filter(|d| d.name.len() >= 3 && !d.card_id.is_empty())
            .collect::<Vec<_>>();
        defs.sort_by_key(|d| {
            (
                std::cmp::Reverse(d.name.len()),
                !(d.is_pool_minion || d.is_pool_spell),
                d.card_id.ends_with("_G"),
                d.card_type != "HERO",
                &d.card_id,
            )
        });
        let mut index = Self::default();
        for d in defs {
            if let Some((0, word)) = words(&d.name).next() {
                let list = index.0.entry(word.to_string()).or_default();
                if !list.iter().any(|(n, _)| n == &d.name) {
                    list.push((d.name.clone(), d.card_id.clone()));
                }
            }
        }
        index
    }
    pub fn find<'a>(&'a self, t: &str) -> Vec<(std::ops::Range<usize>, &'a str)> {
        let mut matches = vec![];
        let mut end = 0;
        for (i, word) in words(t) {
            if i < end {
                continue;
            }
            if let Some(list) = self.0.get(word)
                && let Some((name, id)) = list.iter().find(|(name, _)| {
                    t[i..]
                        .strip_prefix(name)
                        .is_some_and(|r| !r.starts_with(char::is_alphanumeric))
                })
            {
                end = i + name.len();
                matches.push((i..end, id.as_str()));
            }
        }
        matches
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_whole_names_and_preferred_version() {
        let mut cat = Catalog::default();
        for (id, name) in [
            ("A", "Rat"),
            ("B", "Rat Pack"),
            ("B_G", "Rat Pack"),
            ("C", "Annoy-o-Module"),
        ] {
            cat.cards.insert(
                id.into(),
                crate::model::Def {
                    card_id: id.into(),
                    name: name.into(),
                    is_pool_minion: id == "B",
                    ..Default::default()
                },
            );
        }
        let names = Names::new(&cat);
        let t = "★ Rat Pack → Annoy-o-Module · Rats, Rat, Rat Pack";
        let m = names.find(t);
        assert_eq!(
            m.iter()
                .map(|(r, id)| (&t[r.clone()], *id))
                .collect::<Vec<_>>(),
            [
                ("Rat Pack", "B"),
                ("Annoy-o-Module", "C"),
                ("Rat", "A"),
                ("Rat Pack", "B")
            ]
        );
    }
}
