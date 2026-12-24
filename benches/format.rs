fn main() {
    let mut length = 0;
    let mut sum = 0;
    for i in 0..2_000_000u32 {
        let row = format!("{},{},{:.2}", i, i * 7 % 1000, i as f64 / 8.0);
        length += row.len();
        sum += i.to_string().parse::<u64>().unwrap_or(0);
    }
    println!("{length} {sum}");
}
