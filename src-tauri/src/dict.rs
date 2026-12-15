//! The words typetrace recognises. The built-in list is read straight from
//! the program file and searched in place, so it takes no working memory.

use std::collections::HashSet;

/// About 79,000 lower-case words, sorted, one per line. See resources/NOTICE.txt.
const WORDS: &str = include_str!("../resources/words.txt");
/// A short list of everyday words, used to fill practice drills.
const COMMON: &str = include_str!("../resources/common.txt");

pub struct Dict {
    /// Words from the user's own `wordlists/*.txt` files.
    extra: HashSet<String>,
}

fn line(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\r").unwrap_or(bytes)
}

/// Binary search over the sorted lines of `list`.
fn sorted_has(list: &str, word: &str) -> bool {
    let b = list.as_bytes();
    let (mut lo, mut hi) = (0, b.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let start = b[..mid].iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
        let end = start + b[start..].iter().position(|c| *c == b'\n').unwrap_or(b.len() - start);
        match line(&b[start..end]).cmp(word.as_bytes()) {
            std::cmp::Ordering::Equal => return true,
            std::cmp::Ordering::Less => lo = end + 1,
            std::cmp::Ordering::Greater => hi = start,
        }
    }
    false
}

impl Dict {
    pub fn new(extra: impl IntoIterator<Item = String>) -> Dict {
        Dict {
            extra: extra
                .into_iter()
                .map(|w| w.trim().to_lowercase())
                .filter(|w| !w.is_empty())
                .collect(),
        }
    }

    pub fn contains(&self, word: &str) -> bool {
        sorted_has(WORDS, word) || self.extra.contains(word)
    }

    /// Everyday words, for practice drills.
    pub fn common() -> impl Iterator<Item = &'static str> {
        COMMON.split_whitespace()
    }

    /// Every recognised word.
    pub fn all(&self) -> impl Iterator<Item = &str> {
        WORDS
            .lines()
            .map(str::trim_end)
            .chain(self.extra.iter().map(String::as_str))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_list_is_sorted_and_searchable() {
        let words: Vec<&str> = WORDS.lines().map(str::trim_end).collect();
        assert!(words.len() > 50_000);
        assert!(
            words.windows(2).all(|w| w[0].as_bytes() < w[1].as_bytes()),
            "words.txt must stay sorted"
        );
        assert!(words
            .iter()
            .all(|w| (2..=20).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase())));
        let d = Dict::new(["Namaste ".to_string()]);
        for w in [
            words[0],
            words[words.len() - 1],
            "the",
            "colour",
            "color",
            "running",
            "github",
            "namaste",
        ] {
            assert!(d.contains(w), "{w}");
        }
        for w in ["teh", "zxqvbnk", "", "a b", "The"] {
            assert!(!d.contains(w), "{w}");
        }
        assert!(
            Dict::common().all(|w| d.contains(w)),
            "every drill word is a recognised word"
        );
    }

    #[test]
    fn search_copes_with_windows_line_endings() {
        assert!(sorted_has("apple\r\nbanana\r\ncherry\r\n", "banana"));
        assert!(sorted_has("apple\nbanana\ncherry", "cherry"));
        assert!(!sorted_has("apple\nbanana\ncherry", "berry"));
        assert!(!sorted_has("", "apple"));
    }
}
