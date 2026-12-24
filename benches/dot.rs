/// Sums sixteen lanes apart, which `rustc` turns into SIMD.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sum = [0.0; 16];
    for (a, b) in a.chunks_exact(16).zip(b.chunks_exact(16)) {
        for i in 0..16 {
            sum[i] += a[i] * b[i];
        }
    }
    sum.iter().sum()
}

fn main() {
    let (rounds, size) = (20000u32, 16000u32);
    let mut a: Vec<f32> = (0..size).map(|i| (i * 7 % 10) as f32).collect();
    let b: Vec<f32> = (0..size).map(|i| (i % 3) as f32).collect();
    let mut sum = 0.0;
    for round in 0..rounds {
        a[0] = (round % 2) as f32;
        sum += dot(&a, &b) % 1024.0;
    }
    println!("{sum:.1}");
}
