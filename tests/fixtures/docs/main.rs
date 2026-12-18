//! A Rust fixture for the code renderer (T053): comments, strings, generics, macros, attributes.

use std::collections::HashMap;

/// A documented struct.
#[derive(Debug, Clone, Default)]
pub struct Counter<'a> {
    counts: HashMap<&'a str, usize>,
}

impl<'a> Counter<'a> {
    pub fn add(&mut self, word: &'a str) -> usize {
        let n = self.counts.entry(word).or_insert(0);
        *n += 1;
        *n
    }
}

fn main() {
    let mut c = Counter::default();
    for w in "a b a c\tb a".split_whitespace() {
        c.add(w);
    }
    let raw = r#"raw "string" with quotes"#;
    println!("{c:?} {raw} {}", 0x2A_u8 as char);
}
