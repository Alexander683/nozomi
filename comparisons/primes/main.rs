//! Counts the primes below a limit, on every core.

use rayon::prelude::*;

fn is_prime(n: u64) -> bool {
    n >= 2 && (2..).take_while(|d| d * d <= n).all(|d| n % d != 0)
}

fn main() {
    let limit = 20_000_000;
    let found = (0..limit).into_par_iter().filter(|&n| is_prime(n)).count();
    println!("{found} primes below {limit}");
}
