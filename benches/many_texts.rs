fn main() {
    let mut words: Vec<String> = Vec::new();
    for i in 0..2_000_000 {
        words.push(format!("word {}", i % 1000));
    }
    let total: usize = words.iter().map(|w| w.len()).sum();
    println!("{total}");
}
