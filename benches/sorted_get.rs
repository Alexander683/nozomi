use std::collections::BTreeMap;
use std::ops::Bound::{Excluded, Unbounded};

fn main() {
    let (rounds, size) = (20, 100000);
    let mut state: u64 = 42;
    let mut keys = Vec::new();
    let mut map = BTreeMap::new();
    for i in 0..size {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        keys.push(state >> 20);
        map.insert(state >> 20, i);
    }
    let mut sum: u64 = 0;
    for _ in 0..rounds {
        for key in &keys {
            sum += map.get(key).unwrap_or(&0);
            if let Some((_, value)) = map.range((Excluded(key), Unbounded)).next() {
                sum += value;
            }
        }
    }
    println!("{sum}");
}
