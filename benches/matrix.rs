fn matrix(size: usize, seed: f64) -> Vec<Vec<f64>> {
    let mut rows = Vec::new();
    for i in 0..size {
        let mut row = Vec::new();
        for j in 0..size {
            row.push(seed * (i as f64 - j as f64) / size as f64);
        }
        rows.push(row);
    }
    rows
}

fn multiply(a: &Vec<Vec<f64>>, b: &Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let mut out = Vec::new();
    for row in a {
        let mut sums = vec![0.0; b.len()];
        for (k, x) in row.iter().enumerate() {
            let other = &b[k];
            for j in 0..other.len() {
                sums[j] += x * other[j];
            }
        }
        out.push(sums);
    }
    out
}

fn main() {
    let size = 500;
    let a = matrix(size, 1.5);
    let mut b = matrix(size, 0.5);
    for _ in 0..4 {
        b = multiply(&a, &b);
    }
    println!("{:.6} {:.6}", b[1][1], b[size / 2][size / 3]);
}
