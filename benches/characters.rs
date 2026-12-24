fn main() {
    let text = "Ada wrote the first program. Žofia read it, über-carefully. ".repeat(10_000);
    let mut vowels = 0;
    let mut out = String::new();
    for _ in 0..30 {
        out = String::new();
        for c in text.chars() {
            if c == 'a' || c == 'e' || c == 'i' || c == 'o' || c == 'u' {
                vowels += 1;
                out.push('*');
            } else {
                out.push(c);
            }
        }
    }
    println!("{vowels} {}", out.len());
}
