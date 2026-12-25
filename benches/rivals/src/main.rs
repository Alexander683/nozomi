//! The programs in `benches/`, written with the best libraries of Rust and
//! C++. `rivals` lists what there is, and `rivals map_get hashbrown` runs one.

mod maps;
mod tasks;
mod texts;
mod vectors;

type Race = (&'static str, &'static str, fn());

/// The random numbers that the Nozomi programs use.
pub struct Random(pub u64);
impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0
    }
}

fn main() {
    let all: Vec<Race> = [maps::races(), tasks::races(), texts::races(), vectors::races()].concat();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [bench, library] => match all.iter().find(|r| r.0 == bench && r.1 == library) {
            Some(race) => race.2(),
            None => std::process::exit(1),
        },
        _ => all.iter().for_each(|r| println!("{} {}", r.0, r.1)),
    }
}
