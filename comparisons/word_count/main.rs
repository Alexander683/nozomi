//! Prints the ten most common words in a file.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::error::Error;
use std::{env, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args().nth(1).ok_or("usage: word_count <file>")?;
    let text = fs::read_to_string(path)?.to_lowercase();
    let mut counts: HashMap<&str, u32> = HashMap::new();
    for word in text.split_whitespace() {
        *counts.entry(word).or_default() += 1;
    }
    let mut pairs: Vec<_> = counts.into_iter().collect();
    pairs.sort_by_key(|&(word, n)| (Reverse(n), word));
    for (word, n) in pairs.iter().take(10) {
        println!("{n:>7}  {word}");
    }
    Ok(())
}
