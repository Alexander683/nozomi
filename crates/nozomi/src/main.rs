//! `nozomi check <file.nz>` — parse a file and report every parse error as
//! `file:line:column: error: message`, exiting 1 if there were errors.
//!
//! `nozomi check --canonical <file.nz>` — also report every region the
//! formatter rewrites as `file:line:column: error[non-canonical]: …`,
//! naming the pass that rewrote it ("## Canonical Form" in
//! `toolchain.md`: CI runs this, so committed code still has one
//! spelling). Parse errors are reported too — the formatter formats
//! broken code, and CI wants both.
//!
//! `nozomi fmt <file.nz>` — format a file in place ("## `nozomi fmt`" in
//! `toolchain.md`: no options, and the formatter formats broken code too).
//!
//! `nozomi run <file.nz> [args…]` — run a program with the interpreter
//! (`nozomi_compiler::eval`); the arguments after the file go to `main`
//! (D317). `nozomi ast <file.nz>` prints the AST, `nozomi tokens <file.nz>`
//! the compiler's laid-out tokens.
//!
//! A diagnostic is a declared data structure with an owner ("## Diagnostics"
//! in `toolchain.md`), but no type errors exist yet, so M0 only prints what
//! the parser reports.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("run" | "ast" | "tokens")) {
        return compiler_command(&args);
    }
    // `--canonical` is a flag on `check`; strip it before matching.
    let canonical = args.iter().any(|arg| arg == "--canonical");
    let args: Vec<String> = args
        .into_iter()
        .filter(|arg| arg != "--canonical")
        .collect();
    // `nozomi check <file.nz>` or `nozomi fmt <file.nz>`; a bare `<file.nz>`
    // also works for check for now.
    let (subcommand, path): (&str, &str) = match args.as_slice() {
        [cmd, path] if cmd == "check" || cmd == "fmt" => (cmd, path),
        [path] => ("check", path),
        _ => {
            eprintln!("usage: nozomi check [--canonical] <file.nz> | nozomi fmt <file.nz> | nozomi run <file.nz> [args…]");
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
        "check" => check(path, &source, canonical),
        _ => fmt(path, &source),
    }
}

/// Parse `source` and print one diagnostic line per parse error. With
/// `canonical`, also print one `error[non-canonical]` line per region the
/// formatter rewrites, naming the pass that rewrote it. The parser has no
/// symbolic codes and the formatter's edits are whitespace ranges, so one
/// `non-canonical` code naming the pass is the simplest report
/// ("## Canonical Form" in `toolchain.md`).
fn check(path: &str, source: &str, canonical: bool) -> ExitCode {
    let parsed = nozomi_syntax::parse(source);
    let mut errors = parsed.errors.clone();
    // Report errors in source order, whatever order the recovery found them.
    errors.sort_by_key(|err| err.range.start);
    for err in &errors {
        let (line, column) = line_and_column(source, err.range.start);
        println!("{path}:{line}:{column}: error: {}", err.message);
    }
    let mut regions = 0;
    if canonical {
        let (_, changes) = nozomi_syntax::format::format_report(source);
        for change in &changes {
            let (line, column) = line_and_column(source, change.start);
            println!(
                "{path}:{line}:{column}: error[non-canonical]: `{}` rewrote this region",
                change.pass
            );
            regions += 1;
        }
    }
    if errors.is_empty() && regions == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Format `source` canonically and write it back in place. The formatter
/// has no options and formats broken code too ("## `nozomi fmt`"), so this
/// exits 0 whatever the parse said.
fn fmt(path: &str, source: &str) -> ExitCode {
    let formatted = nozomi_syntax::format::format(source);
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
/// `run`, `ast` and `tokens`: the compiler's own front end.
fn compiler_command(args: &[String]) -> ExitCode {
    let Some(path) = args.get(1) else {
        eprintln!("usage: nozomi {} <file.nz>", args[0]);
        return ExitCode::FAILURE;
    };
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("{path}: {err}");
            return ExitCode::FAILURE;
        }
    };
    if args[0] == "tokens" {
        println!("{}", nozomi_compiler::parse::debug_tokens(&source));
        return ExitCode::SUCCESS;
    }
    let (file, errors) = nozomi_compiler::parse::parse_file(&source);
    if !errors.is_empty() {
        let mut errors = errors;
        errors.sort_by_key(|e| e.span.start);
        for e in &errors {
            print_diagnostic(path, &source, e.span.clone(), &e.message);
        }
        return ExitCode::FAILURE;
    }
    if args[0] == "ast" {
        println!("{}", nozomi_compiler::print::file(&file));
        return ExitCode::SUCCESS;
    }
    let program_args: Vec<String> = args[2..].to_vec();
    // Deep recursion in the program is deep recursion in the interpreter:
    // run it on a thread with a large stack.
    let path = path.clone();
    let handle = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || {
            let (result, _) = nozomi_compiler::eval::run(&file, program_args, nozomi_compiler::eval::Output::Stdout);
            match result {
                Ok(code) => code,
                Err(e) => {
                    print_diagnostic(&path, &source, e.span, &e.msg);
                    1
                }
            }
        })
        .expect("cannot start the interpreter thread");
    match handle.join() {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code.clamp(1, 255) as u8),
        Err(_) => ExitCode::FAILURE,
    }
}

/// `error: message`, then the line with the span underlined.
fn print_diagnostic(path: &str, source: &str, span: std::ops::Range<usize>, message: &str) {
    let (line, column) = line_and_column(source, span.start);
    let text = source.lines().nth(line - 1).unwrap_or("");
    let width = source[span.start.min(source.len())..span.end.min(source.len())]
        .lines()
        .next()
        .map(|s| s.chars().count())
        .unwrap_or(1)
        .max(1);
    let gutter = line.to_string().len();
    eprintln!("error: {message}");
    eprintln!("{:gutter$}--> {path}:{line}:{column}", "");
    eprintln!("{:gutter$} |", "");
    eprintln!("{line} | {text}");
    eprintln!("{:gutter$} | {}{}", "", " ".repeat(column - 1), "^".repeat(width));
}
