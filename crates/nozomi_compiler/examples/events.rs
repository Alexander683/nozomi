//! Prints the compiler's laid-out tokens: `cargo run --example events -- f.nz`.
fn main() {
    let path = std::env::args().nth(1).expect("file");
    let src = std::fs::read_to_string(path).unwrap();
    println!("{}", nozomi_compiler::parse::debug_tokens(&src));
}
