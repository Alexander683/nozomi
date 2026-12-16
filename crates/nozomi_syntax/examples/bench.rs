//! Speed bench for the front end (task 13; M0's target is 5 million lines
//! per second per core). Reads every `.nz` fixture, concatenates them into
//! one source and repeats it until the source is at least 1 million lines,
//! then runs the pipeline and prints lines/sec per stage. Run with:
//!
//! ```sh
//! timeout 120 cargo run --release --example bench
//! ```
//!
//! Concatenating the fixtures into one big source is intentional: the parse
//! runs on a realistic multi-file-sized chunk of code, and one pass measures
//! the whole pipeline (lex + layout + parse + tree) rather than per-file
//! startup noise. The stages are timed separately so a later session can see
//! which stage is the slowest; the sum is the full `parse` cost.

use std::time::Instant;

const TARGET_LINES: usize = 1_000_000;

fn main() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {dir}: {e}"))
        .filter_map(|entry| {
            let path = entry.expect("bad dir entry").path();
            path.extension().is_some_and(|ext| ext == "nz").then_some(path)
        })
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no .nz fixtures found in {dir}");

    // One pass over all fixtures. Each file is newline-separated, and a
    // file without a trailing newline gets one, so passes tile cleanly.
    let mut one_pass = String::new();
    for path in &paths {
        let source = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        one_pass.push_str(&source);
        if !source.ends_with('\n') {
            one_pass.push('\n');
        }
    }
    let pass_lines = one_pass.lines().count();

    let repeats = TARGET_LINES.div_ceil(pass_lines);
    let mut source = String::with_capacity(one_pass.len() * repeats);
    for _ in 0..repeats {
        source.push_str(&one_pass);
    }
    let lines = source.lines().count();

    // Stage timings (the same order `parse` runs them).
    let start = Instant::now();
    let lexed = nozomi_syntax::lexer::lex(&source);
    let t_lex = start.elapsed();
    let layouted = nozomi_syntax::layout::layout(&lexed);
    let t_layout = start.elapsed() - t_lex;
    let mut builder = nozomi_syntax::tree::Builder::new(&source, &lexed);
    let t_builder = start.elapsed() - t_lex - t_layout;
    nozomi_syntax::parser::Parser::new(&lexed, &layouted, &mut builder).run();
    let t_parse = start.elapsed() - t_lex - t_layout - t_builder;
    let parsed = builder.finish();
    let total = start.elapsed();

    let rate = |secs: std::time::Duration| lines as f64 / secs.as_secs_f64();
    println!(
        "{} fixtures, {}x each -> {} lines",
        paths.len(),
        repeats,
        lines
    );
    println!("  lex:    {t_lex:?}  {:.0} lines/sec", rate(t_lex));
    println!("  layout: {t_layout:?}  {:.0} lines/sec", rate(t_layout));
    println!("  builder open: {t_builder:?}");
    println!("  parse:  {t_parse:?}  {:.0} lines/sec", rate(t_parse));
    println!(
        "  total:  {total:?}  {:.0} lines/sec  (errors: {}, tree nodes: {})",
        rate(total),
        parsed.errors.len(),
        parsed.tree.nodes.len(),
    );
}