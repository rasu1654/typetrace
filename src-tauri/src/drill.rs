//! Picks the words for a practice drill from the user's own weak spots:
//! their slowest letter pairs and the dictionary words they correct most.

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Drill {
    /// The words to type, in order.
    pub words: Vec<String>,
    /// The slow letter pairs this drill targets.
    pub pairs: Vec<String>,
    /// The often-corrected words this drill includes.
    pub focus: Vec<String>,
}

const LENGTH: usize = 30;

/// `common` are everyday words that fill the drill; `all` is every recognised
/// word, used only when no everyday word has a slow pair.
/// `slow_pairs` and `typo_words` come worst first. `seed` varies the pick.
pub fn build(common: &[&str], all: &[&str], slow_pairs: &[String], typo_words: &[String], seed: u64) -> Drill {
    let mut state = seed | 1;
    let mut next = move |below: usize| -> usize {
        // Small pseudo-random step (xorshift); quality does not matter here.
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below.max(1) as u64) as usize
    };
    let fits = |w: &&str| (3..=8).contains(&w.len());
    let mut pool: Vec<&str> = common.iter().copied().filter(fits).collect();
    pool.sort();
    pool.dedup();

    let mut words: Vec<String> = Vec::new();
    let mut pairs = Vec::new();
    for pair in slow_pairs.iter().take(6) {
        let has = |w: &&str| w.contains(pair.as_str());
        let mut with: Vec<&str> = pool.iter().copied().filter(has).collect();
        if with.is_empty() {
            with = all.iter().copied().filter(fits).filter(has).collect();
            with.sort();
        }
        if with.is_empty() {
            continue;
        }
        pairs.push(pair.clone());
        for _ in 0..3 {
            words.push(with[next(with.len())].to_string());
        }
    }
    let focus: Vec<String> = typo_words.iter().filter(|w| w.len() >= 3).take(5).cloned().collect();
    for w in &focus {
        words.push(w.clone());
        words.push(w.clone());
    }
    while words.len() < LENGTH && !pool.is_empty() {
        words.push(pool[next(pool.len())].to_string());
    }
    // Shuffle, then cut to length.
    for i in (1..words.len()).rev() {
        words.swap(i, next(i + 1));
    }
    words.truncate(LENGTH);
    Drill { words, pairs, focus }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drill_targets_slow_pairs_and_corrected_words() {
        let dict = [
            "quick", "quiet", "queen", "plan", "place", "apple", "because", "the", "and", "stone", "river", "to",
        ];
        let all = ["bogy", "bogus", "plankton"];
        let pairs = ["qu".into(), "zx".into(), "pl".into(), "og".into()];
        let d = build(&dict, &all, &pairs, &["because".into(), "to".into()], 42);
        assert_eq!(d.words.len(), 30);
        assert_eq!(d.pairs, vec!["qu", "pl", "og"]); // no word has "zx"; "og" only in the full list
        assert!(d.words.iter().all(|w| w != "plankton"), "everyday words come first");
        assert_eq!(d.focus, vec!["because"]); // "to" is too short to practise
        assert!(d.words.iter().filter(|w| w.contains("qu")).count() >= 3);
        assert!(d.words.iter().filter(|w| *w == "because").count() >= 2);
        assert!(d
            .words
            .iter()
            .all(|w| dict.contains(&w.as_str()) || all.contains(&w.as_str())));
    }

    #[test]
    fn drill_without_history_still_gives_words() {
        let d = build(&["stone", "river", "plan"], &[], &[], &[], 1);
        assert_eq!(d.words.len(), 30);
        assert!(d.pairs.is_empty() && d.focus.is_empty());
    }
}
