use std::collections::BinaryHeap;

fn main() {
    let mut state: u64 = 42;
    let mut total = 0;
    for _ in 0..10 {
        let mut heap = BinaryHeap::new();
        for _ in 0..50000 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            heap.push(format!("order number {}", state >> 40));
        }
        let mut place = 0;
        while let Some(text) = heap.pop() {
            place += 1;
            total += text.len() * place;
        }
    }
    println!("{total}");
}
