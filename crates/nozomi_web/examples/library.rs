//! Prints the library as JSON: `cargo run -q -p nozomi_web --example library`.

fn main() {
    println!("{}", nozomi_web::library());
}
