use std::collections::BTreeMap;

fn main() {
    let (steps, size): (u64, u64) = (1000000, 10000);
    let mut state: u64 = 42;
    let mut queue: BTreeMap<u64, u64> = BTreeMap::new();
    let mut sum: u64 = 0;
    for i in 0..steps {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        queue.insert(i * 1000 + (state >> 40), i);
        if i >= size {
            if let Some((time, value)) = queue.pop_first() {
                sum = sum.wrapping_add(time + value);
                queue.insert(time + (state >> 41), value);
            }
            if let Some(value) = queue.remove(&(i * 1000)) {
                sum += value;
            }
            if let Some((time, value)) = queue.pop_first() {
                sum = sum.wrapping_add(time.wrapping_mul(value));
            }
        }
    }
    println!("{sum} {}", queue.len());
}
