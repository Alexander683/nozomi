fn main() {
    let mut state = 42u64;
    let mut numbers = Vec::new();
    for _ in 0..1_000_000 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        numbers.push(state >> 20);
    }
    let mut names = Vec::new();
    for i in 0..200_000 {
        names.push(format!("name {}", numbers[i] % 1_000_000));
    }
    numbers.sort();
    names.sort();
    println!("{} {} {} {}", numbers[0], numbers[500_000], names[0], names[100_000]);
}
