use clifexp_platform::meta::Entry;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// Creates a `nucleo-matcher` configured for path and filename matching.
#[must_use]
pub fn new_matcher() -> Matcher {
    Matcher::new(Config::DEFAULT.match_paths())
}

/// Parses a filter query using smart-case fuzzy matching.
#[must_use]
pub fn parse_pattern(query: &str) -> Pattern {
    Pattern::parse(query, CaseMatching::Smart, Normalization::Smart)
}

/// Returns entry indices matching `query`, ordered by descending score then original index.
#[must_use]
pub fn filter_entries(entries: &[Entry], query: &str, matcher: &mut Matcher) -> Vec<usize> {
    let pattern = parse_pattern(query);
    let mut char_buf = Vec::new();
    let mut scored: Vec<(u32, usize)> = Vec::new();
    for (idx, entry) in entries.iter().enumerate() {
        let haystack = Utf32Str::new(&entry.name, &mut char_buf);
        if let Some(score) = pattern.score(haystack, matcher) {
            scored.push((score, idx));
        }
    }
    scored.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, idx)| idx).collect()
}

/// Computes sorted, deduplicated matched character indices for `name` against `pattern`.
#[must_use]
pub fn match_indices_with(
    name: &str,
    pattern: &Pattern,
    matcher: &mut Matcher,
    char_buf: &mut Vec<char>,
) -> Vec<u32> {
    let mut indices = Vec::new();
    let haystack = Utf32Str::new(name, char_buf);
    if pattern.indices(haystack, matcher, &mut indices).is_some() {
        indices.sort_unstable();
        indices.dedup();
    } else {
        indices.clear();
    }
    indices
}

