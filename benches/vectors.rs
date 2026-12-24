fn main() {
    let (small, large) = (1_500_000usize, 20_000_000usize);
    let mut sum = 0;
    for i in 0..small {
        let mut items = Vec::new();
        for j in 0..i % 16 {
            items.push(i + j);
        }
        for item in &items {
            sum += item % 7;
        }
    }
    let mut items = Vec::new();
    for i in 0..large {
        items.push(i);
    }
    for item in &items {
        sum += item % 3;
    }
    println!("{sum} {}", items.len());
}
