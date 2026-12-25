use std::collections::BTreeMap;

fn main() {
    let mut state: u64 = 42;
    let mut keys = Vec::new();
    for _ in 0..200000 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        keys.push(format!("user-{}", state >> 24));
    }
    let mut map: BTreeMap<String, u32> = BTreeMap::new();
    for key in &keys {
        map.insert(key.clone(), 1);
    }
    let mut sum = 0;
    for _ in 0..3 {
        for key in &keys {
            sum += map.get(key).unwrap_or(&0);
        }
    }
    println!("{sum} {}", map.len());
}
