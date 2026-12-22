//! Ranking for the Control Centre's quick search.

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\'' | '’'))
        .flat_map(char::to_lowercase)
        .collect()
}
/// How well `text` answers `query`. Lower is better, `None` is no match.
/// Every word typed has to appear, in any order.
pub fn rank(query: &str, text: &str) -> Option<u32> {
    let (query, text) = (clean(query), clean(text));
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    if text == query {
        return Some(0);
    }
    if text.starts_with(query) {
        return Some(1);
    }
    let words = text
        .split(|c: char| !c.is_alphanumeric())
        .collect::<Vec<_>>();
    let mut score = 2;
    for part in query.split_whitespace() {
        if words.iter().any(|w| w.starts_with(part)) {
            continue;
        }
        if !text.contains(part) {
            return None;
        }
        score = 3;
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::rank;
    #[test]
    fn closer_names_rank_first() {
        assert_eq!(rank("brann", "Brann"), Some(0));
        assert_eq!(rank("brann", "Brann Bronzebeard"), Some(1));
        assert_eq!(rank("bronze", "Brann Bronzebeard"), Some(2));
        assert_eq!(rank("beard", "Brann Bronzebeard"), Some(3));
        assert_eq!(rank("murloc", "Brann Bronzebeard"), None);
    }
    #[test]
    fn words_match_in_any_order_and_ignore_apostrophes() {
        assert_eq!(rank("bronze bra", "Brann Bronzebeard"), Some(2));
        assert_eq!(rank("sneeds", "Sneed's New Shredder"), Some(1));
        assert_eq!(rank("bronze murloc", "Brann Bronzebeard"), None);
        assert_eq!(rank("  ", "Brann"), None);
    }
}
