use std::collections::BTreeMap;

fn main() {
    let (rounds, size) = (20, 100000);
    let mut state: u64 = 42;
    let mut total = 0;
    for _ in 0..rounds {
        let mut map: BTreeMap<u64, u64> = BTreeMap::new();
        for i in 0..size {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            map.insert(state >> 20, i);
        }
        total += map.len();
    }
    println!("{total}");
}
