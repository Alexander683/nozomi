#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
    z: f64,
    time: f64,
}

enum Formula {
    X,
    Y,
    Z,
    Time,
    Number(f64),
    Add { left: Box<Formula>, right: Box<Formula> },
    Multiply { left: Box<Formula>, right: Box<Formula> },
}

fn value(formula: &Formula, at: &Point) -> f64 {
    match formula {
        Formula::X => at.x,
        Formula::Y => at.y,
        Formula::Z => at.z,
        Formula::Time => at.time,
        Formula::Number(n) => *n,
        Formula::Add { left, right } => value(left, at) + value(right, at),
        Formula::Multiply { left, right } => value(left, at) * value(right, at),
    }
}

fn make(depth: u32, seed: u32) -> Formula {
    if depth == 0 {
        return match seed % 5 {
            0 => Formula::X,
            1 => Formula::Y,
            2 => Formula::Z,
            3 => Formula::Time,
            _ => Formula::Number(0.5),
        };
    }
    let left = Box::new(make(depth - 1, seed * 3 + 1));
    let right = Box::new(make(depth - 1, seed * 5 + 2));
    if seed % 2 == 0 { Formula::Add { left, right } } else { Formula::Multiply { left, right } }
}

fn main() {
    let formula = make(8, 1);
    let size = 200000;
    let mut total = 0.0;
    for n in 0..size {
        let x = n as f64 / size as f64;
        total += value(&formula, &Point { x, y: 1.0 - x, z: x * x, time: 0.5 });
    }
    println!("{total:.6}");
}
