//! `azra check <file.az>` — parse a file and report every parse error as
//! `file:line:column: error: message`, exiting 1 if there were errors.
//!
//! `azra fmt <file.az>` — format a file in place ("## `azra fmt`" in
//! `toolchain.md`: no options, and the formatter formats broken code too).
//!
//! A diagnostic is a declared data structure with an owner ("## Diagnostics"
//! in `toolchain.md`), but no type errors exist yet, so M0 only prints what
//! the parser reports.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `azra check <file.az>` or `azra fmt <file.az>`; a bare `<file.az>`
    // also works for check for now.
    let (subcommand, path): (&str, &str) = match args.as_slice() {
        [cmd, path] if cmd == "check" || cmd == "fmt" => (cmd, path),
        [path] => ("check", path),
        _ => {
            eprintln!("usage: azra check <file.az> | azra fmt <file.az>");
            return ExitCode::FAILURE;
        }
    };
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("{path}: {err}");
            return ExitCode::FAILURE;
        }
    };
    match subcommand {
        "check" => check(path, &source),
        _ => fmt(path, &source),
    }
}

/// Parse `source` and print one diagnostic line per parse error.
fn check(path: &str, source: &str) -> ExitCode {
    let parsed = azra_syntax::parse(source);
    let mut errors = parsed.errors.clone();
    // Report errors in source order, whatever order the recovery found them.
    errors.sort_by_key(|err| err.range.start);
    for err in &errors {
        let (line, column) = line_and_column(source, err.range.start);
        println!("{path}:{line}:{column}: error: {}", err.message);
    }
    if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Format `source` canonically and write it back in place. The formatter
/// has no options and formats broken code too ("## `azra fmt`"), so this
/// exits 0 whatever the parse said.
fn fmt(path: &str, source: &str) -> ExitCode {
    let formatted = azra_syntax::format::format(source);
    match std::fs::write(path, &formatted) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{path}: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Turn a byte offset into a 1-based line and 1-based column (by characters,
/// not bytes).
fn line_and_column(source: &str, offset: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for (i, ch) in source.char_indices() {
        if i >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}