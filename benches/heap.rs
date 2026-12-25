use std::collections::BinaryHeap;

fn main() {
    let mut state: u64 = 42;
    let mut total: u64 = 0;
    for _ in 0..10 {
        let mut heap = BinaryHeap::new();
        for _ in 0..200000 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            heap.push(state >> 20);
        }
        let mut place: u64 = 0;
        while let Some(n) = heap.pop() {
            place += 1;
            total = total.wrapping_add(n.wrapping_mul(place));
        }
    }
    println!("{total}");
}
