use std::collections::BTreeMap;

fn main() {
    let size: u64 = 100000;
    let mut state: u64 = 42;
    let mut map: BTreeMap<u64, u64> = BTreeMap::new();
    for i in 0..size {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        map.insert(state >> 20, i);
    }
    let mut sum: u64 = 0;
    for _ in 0..100 {
        for (key, value) in &map {
            sum = sum.wrapping_add(key | value);
        }
    }
    let step = (1 << 44) / size;
    for i in 0..size {
        let start = i * step;
        for (key, _) in map.range(start..start + 20 * step) {
            sum = sum.wrapping_add(*key);
        }
    }
    println!("{sum}");
}
