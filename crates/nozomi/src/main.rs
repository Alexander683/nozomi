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
//! the compiler's laid-out tokens. `run` type-checks first and refuses a
//! program with type errors. A program that uses Rust crates is built and
//! run instead: the interpreter can't call Rust.
//!
//! `nozomi types <file.nz>` — type-check a file and print the errors
//! (`nozomi_compiler::check`). This becomes part of `check` once `check`
//! uses the compiler's parser; until then `check` reports syntax only.
//!
//! `nozomi build <file.nz> [-o <program>] [--debug]` — compile a program to a
//! native binary, next to the file unless `-o` names a place. It goes through
//! Rust, so it needs `rustc` (D341). `--rust` prints the Rust instead.
//!
//! `nozomi bench [name…] [--against <git revision>]` — time the programs in
//! `benches/` (`bench.rs`).
//!
//! A diagnostic is a declared data structure with an owner ("## Diagnostics"
//! in `toolchain.md`), but no type errors exist yet, so M0 only prints what
//! the parser reports.

mod bench;

use std::process::ExitCode;

const USAGE: &str = "\
usage:
nozomi run <file.nz> [args…]    run a program
nozomi build <file.nz>          make a program: -o <path> names it, --debug
                                checks memory, --rust prints the Rust code
nozomi check <file.nz>          look for syntax errors, and with --canonical
                                for what `nozomi fmt` would change
nozomi types <file.nz>          look for type errors
nozomi fmt <file.nz>            format the file
nozomi bench [name…]            time the benchmarks: --against <commit>
                                compares with an older version";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // What follows the file of `nozomi run` is for the program.
    let own = if args.first().is_some_and(|a| a == "run") { 2 } else { args.len() };
    if args.iter().take(own).any(|a| a == "--help" || a == "-h") || args.first().is_some_and(|a| a == "help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if matches!(args.first().map(String::as_str), Some("run" | "ast" | "tokens" | "types")) {
        return compiler_command(&args);
    }
    if args.first().is_some_and(|a| a == "build") {
        return build_command(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "bench") {
        return bench::command(&args[1..]);
    }
    // `--canonical` is a flag on `check`; strip it before matching.
    let canonical = args.iter().any(|arg| arg == "--canonical");
    let args: Vec<String> = args.into_iter().filter(|arg| arg != "--canonical").collect();
    // `nozomi check <file.nz>` or `nozomi fmt <file.nz>`; a bare `<file.nz>`
    // also works for check for now.
    let (subcommand, path): (&str, &str) = match args.as_slice() {
        [cmd, path] if cmd == "check" || cmd == "fmt" => (cmd, path),
        [path] => ("check", path),
        _ => {
            eprintln!("{USAGE}");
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
            println!("{path}:{line}:{column}: error[non-canonical]: `{}` rewrote this region", change.pass);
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
    let parses = |text: &str| nozomi_syntax::parser::parse_file(text).1.is_empty();
    if parses(source) && !parses(&formatted) {
        eprintln!("{path}: not formatted: the result wouldn't parse, which is a bug in `nozomi fmt`");
        return ExitCode::FAILURE;
    }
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
        println!("{}", nozomi_syntax::parser::debug_tokens(&source));
        return ExitCode::SUCCESS;
    }
    if args[0] == "ast" {
        let (file, errors) = nozomi_syntax::parser::parse_file(&source);
        for e in &errors {
            print_diagnostic(path, &source, e.range.clone(), &e.message);
        }
        println!("{}", nozomi_compiler::print::file(&file));
        return if errors.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let nozomi_compiler::link::Linked { file, sources, errors, crates } = nozomi_compiler::link::link(path, &source);
    if !errors.is_empty() {
        for e in &errors {
            print_check_error(&sources, e);
        }
        return ExitCode::FAILURE;
    }
    let (type_errors, facts) = nozomi_compiler::check::check_file_facts(&file);
    for e in &type_errors {
        print_check_error(&sources, e);
    }
    if args[0] == "types" || !type_errors.is_empty() {
        if !type_errors.is_empty() {
            let n = type_errors.len();
            eprintln!("{n} error{}", if n == 1 { "" } else { "s" });
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    if crates.is_used() || nozomi_compiler::must_build::must_build(&file) {
        return run_built(path, &source, &args[2..]);
    }
    let program_args: Vec<String> = args[2..].to_vec();
    // Deep recursion in the program is deep recursion in the interpreter:
    // run it on a thread with a large stack.
    let handle = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || {
            let (result, _) =
                nozomi_compiler::eval::run_checked(&file, program_args, nozomi_compiler::eval::Output::Stdout, facts);
            match result {
                Ok(code) => code,
                Err(e) => {
                    let (path, source, span) = sources.locate(&e.span);
                    print_diagnostic(path, source, span, &e.msg);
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

/// `run` for a program that the interpreter can't run, or that uses Rust.
fn run_built(path: &str, source: &str, args: &[String]) -> ExitCode {
    let work = std::env::temp_dir().join(format!("nozomi-run-{}", std::process::id()));
    let program = work.join("program");
    let code = match nozomi_compiler::build::build(path, source, &work, &program, false) {
        Ok(()) => match std::process::Command::new(&program).args(args).status() {
            Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
            Err(e) => {
                eprintln!("cannot run the program: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => build_failed(e),
    };
    let _ = std::fs::remove_dir_all(&work);
    code
}

fn build_command(args: &[String]) -> ExitCode {
    use nozomi_compiler::build::{build, to_rust};
    let (mut path, mut out, mut debug, mut rust) = (None, None, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => out = it.next().map(std::path::PathBuf::from),
            "--debug" => debug = true,
            "--rust" => rust = true,
            _ => path = Some(a),
        }
    }
    let Some(path) = path else {
        eprintln!("usage: nozomi build <file.nz> [-o <program>] [--debug] [--rust]");
        return ExitCode::FAILURE;
    };
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("{path}: {err}");
            return ExitCode::FAILURE;
        }
    };
    let result = if rust {
        to_rust(path, &source).map(|o| print!("{}", o.source))
    } else {
        let out = out.unwrap_or_else(|| std::path::Path::new(path).with_extension(""));
        if out == std::path::Path::new(path) {
            eprintln!("the program would overwrite {path}: name it with `-o`");
            return ExitCode::FAILURE;
        }
        let work = std::env::temp_dir().join(format!("nozomi-build-{}", std::process::id()));
        let result = build(path, &source, &work, &out, !debug);
        let _ = std::fs::remove_dir_all(&work);
        result
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => build_failed(e),
    }
}

fn build_failed(e: nozomi_compiler::build::BuildError) -> ExitCode {
    use nozomi_compiler::build::BuildError;
    match e {
        BuildError::Tool(m) => eprintln!("error: {m}"),
        BuildError::Program(errors, sources) => {
            for e in &errors {
                print_check_error(&sources, e);
            }
            let n = errors.len();
            eprintln!("{n} error{}", if n == 1 { "" } else { "s" });
        }
    }
    ExitCode::FAILURE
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

/// A type error as `toolchain.md` shows them: `error[code]`, the line with
/// its label, notes that point at other lines, a help line, and the
/// `nozomi explain` pointer.
fn print_check_error(sources: &nozomi_compiler::link::Sources, e: &nozomi_compiler::check::CheckError) {
    let (path, source, span) = sources.locate(&e.span);
    let mut e = nozomi_compiler::check::CheckError { span, ..e.clone() };
    // A note about another file can't be drawn under this one's lines.
    let mut elsewhere = Vec::new();
    e.notes.retain_mut(|(s, note)| {
        let (other, _, at) = sources.locate(s);
        if other != path {
            elsewhere.push(format!("{}: {note}", sources.place(s)));
            return false;
        }
        *s = at;
        true
    });
    let (line, column) = line_and_column(source, e.span.start);
    let mut lines: Vec<usize> = vec![line];
    for (s, _) in &e.notes {
        lines.push(line_and_column(source, s.start).0);
    }
    let gutter = lines.iter().max().unwrap().to_string().len();
    eprintln!("error[{}]: {}", e.code, e.message);
    eprintln!("{:gutter$}--> {path}:{line}:{column}", "");
    eprintln!("{:gutter$} |", "");
    let mut marks: Vec<(std::ops::Range<usize>, char, String)> =
        e.notes.iter().map(|(s, m)| (s.clone(), '-', m.clone())).collect();
    marks.push((e.span.clone(), '^', e.label.clone().unwrap_or_default()));
    marks.sort_by_key(|m| m.0.start);
    let mut last_line = 0;
    for (span, ch, label) in &marks {
        let (l, c) = line_and_column(source, span.start);
        if last_line != 0 && l > last_line + 1 {
            eprintln!("...");
        }
        if l != last_line {
            eprintln!("{l:>gutter$} | {}", source.lines().nth(l - 1).unwrap_or(""));
        }
        last_line = l;
        let width = source[span.start.min(source.len())..span.end.min(source.len())]
            .lines()
            .next()
            .map(|s| s.chars().count())
            .unwrap_or(1)
            .max(1);
        let label = if label.is_empty() { String::new() } else { format!(" {label}") };
        eprintln!("{:gutter$} | {}{}{label}", "", " ".repeat(c - 1), ch.to_string().repeat(width));
    }
    eprintln!("{:gutter$} |", "");
    for n in &elsewhere {
        eprintln!("{:gutter$} = note: {n}", "");
    }
    if let Some(h) = &e.help {
        eprintln!("{:gutter$} = help: {h}", "");
    }
    eprintln!("{:gutter$} = run `nozomi explain {}` to learn more", "", e.code);
}
