fn main() {
    let size = 5_000_000usize;
    let mut count = 0;
    for _ in 0..8 {
        let mut prime = vec![true; size];
        count = 0;
        for n in 2..size {
            if prime[n] {
                count += 1;
                let mut multiple = n * n;
                while multiple < size {
                    prime[multiple] = false;
                    multiple += n;
                }
            }
        }
    }
    println!("{count}");
}
