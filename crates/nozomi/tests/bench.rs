//! `nozomi bench`, in a folder of its own with one small benchmark.

use std::path::PathBuf;
use std::process::{Command, Output};

fn project(tag: &str, nozomi: &str, rust: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nozomi-bench-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(folder.join("benches")).expect("make the folder");
    std::fs::write(folder.join("benches/small.nz"), nozomi).expect("write the Nozomi");
    std::fs::write(folder.join("benches/small.rs"), rust).expect("write the Rust");
    folder
}

fn bench(folder: &PathBuf, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nozomi"));
    command.arg("bench").args(args).current_dir(folder).output().expect("failed to run nozomi")
}

fn row(out: &Output) -> String {
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.lines().find(|l| l.starts_with("small")).unwrap_or_else(|| panic!("no row in {text}")).to_string()
}

#[test]
fn bench_compares_with_the_last_run() {
    let folder = project("last", "let main () = print \"42\"\n", "fn main() { println!(\"42\") }\n");
    let first = bench(&folder, &[]);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    assert!(row(&first).contains(" - "), "nothing to compare with: {}", row(&first));
    assert!(row(&bench(&folder, &["small"])).contains("same program"));

    std::fs::write(folder.join("benches/small.nz"), "let main () = print (\"42\".repeat 1)\n").unwrap();
    let changed = bench(&folder, &[]);
    assert!(changed.status.success());
    assert!(!row(&changed).contains("same program"), "{}", row(&changed));
}

#[test]
fn bench_fails_when_the_programs_disagree() {
    let folder = project("disagree", "let main () = print \"42\"\n", "fn main() { println!(\"41\") }\n");
    let out = bench(&folder, &[]);
    assert!(!out.status.success());
    assert!(row(&out).contains("prints something else"), "{}", row(&out));
}

#[test]
fn bench_names_the_benchmarks_there_are() {
    let folder = project("names", "let main () = print \"42\"\n", "fn main() { println!(\"42\") }\n");
    let out = bench(&folder, &["big"]);
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stderr), "error: there is no `benches/big.nz`; there are: small\n");
}
