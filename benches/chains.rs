fn main() {
    let (size, rounds) = (1000000i64, 30);
    let numbers: Vec<i64> = (0..size).collect();
    let mut sum = 0i64;
    for _ in 0..rounds {
        sum += numbers.iter().filter(|x| **x % 3 == 0).map(|x| x * 2).sum::<i64>();
        sum += numbers.iter().map(|x| x + 1).zip(&numbers).map(|(a, b)| a * 3 - b).filter(|x| *x > 5).sum::<i64>();
    }
    let names: Vec<String> = numbers.iter().take(100000).map(|n| format!("name {}", n % 1000)).collect();
    let mut letters = 0usize;
    for _ in 0..rounds {
        letters += names.iter().filter(|n| n.len() > 6).map(|n| n.len()).sum::<usize>();
        letters += names.iter().filter(|n| n.ends_with("7")).enumerate().map(|(i, n)| i % n.len()).sum::<usize>();
    }
    println!("{sum} {letters}");
}
