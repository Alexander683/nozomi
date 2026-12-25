fn largest(xs: &[i64]) -> i64 {
    if xs.len() == 1 {
        return xs[0];
    }
    let half = xs.len() / 2;
    let (left, right) = xs.split_at(half);
    let (mut sum, mut before, mut after) = (0, i64::MIN, i64::MIN);
    for x in left.iter().rev() {
        sum += x;
        before = before.max(sum);
    }
    sum = 0;
    for x in right {
        sum += x;
        after = after.max(sum);
    }
    largest(left).max(largest(right)).max(before + after)
}

fn main() {
    let mut state: u64 = 42;
    let mut xs: Vec<i64> = Vec::new();
    for _ in 0..2000000 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        xs.push((state >> 40) as i64 % 2001 - 1000);
    }
    println!("{}", largest(&xs));
}
