//! `nozomi build`: Nozomi source to a native program, through Rust.

use crate::ast::{File, Span, Test};
use crate::check::{check_file_typed, CheckError, Typed};
use crate::core::{MethodFields, Program};
use crate::kept;
use crate::link::{link_for_build, Names, Sources};
use crate::program::same_file;
use crate::rust::{print, translate_error};
use crate::rust_crates::{Crates, Libraries};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The name of the generated crate.
pub(crate) const CRATE: &str = "nozomi_program";

pub enum BuildError {
    /// Errors in the program.
    Program(Vec<CheckError>, Sources),
    /// Something outside it: no `rustc`, an unwritable file.
    Tool(String),
    /// The errors of a module's program are all in other files.
    Elsewhere(String),
}

/// The Rust source for a program, without compiling it.
pub fn to_rust(path: &str, source: &str) -> Result<crate::rust::Output, BuildError> {
    translate(path, source).map(|t| print(&t.program, &t.sources, &HashSet::new()))
}

/// Every error in a program, without building it. For the file of a module,
/// the errors its program has in that file, or in its interface. A program
/// without errors can still have warnings.
pub fn check(path: &str, source: &str) -> Result<(Vec<CheckError>, Sources), BuildError> {
    checked(path, source).map(|t| (t.warnings, t.sources))
}

/// The text of a file, with the type of everything it leaves without one.
pub fn types(path: &str, source: &str) -> Result<String, BuildError> {
    types_and_fields(path, source).map(|found| found.0)
}

fn types_and_fields(path: &str, source: &str) -> Result<(String, MethodFields), BuildError> {
    let t = checked(path, source)?;
    let name = |at: &Span, name: &str| t.names.of(at, name);
    let open = crate::check::open_types::open_types(&t.file, &t.program.borrows, &[], name);
    Ok((crate::annotate::annotate(path, source, &t.sources, &open), t.program.own_fields))
}

/// A draft of the `.nzi` for the file of a module, with `_` for each type that
/// its code leaves open.
pub fn interface(path: &str, source: &str) -> Result<String, BuildError> {
    let is_open = |e: &CheckError| e.code == "annotation-needed";
    let (typed, fields) = match types_and_fields(path, source) {
        Err(BuildError::Program(errors, _)) if errors.iter().all(is_open) => types_with_holes(path, source)?,
        other => other?,
    };
    let listed = std::fs::read_to_string(Path::new(path).with_extension("nzi")).unwrap_or_default();
    Ok(crate::interface::draft(&typed, &listed, fields))
}

/// `types` for a file with functions that nothing says the types of.
fn types_with_holes(path: &str, source: &str) -> Result<(String, MethodFields), BuildError> {
    let (main, text) = program_of(path, source)?;
    let mut holes = Vec::new();
    // A function that calls one without types has an error without it.
    let (borrows, fields) = loop {
        let mut l = link_for_build(&main, &text, false, None);
        crate::interface::without(&mut l.file.items, &holes);
        let (mut errors, _, typed, _) = check_file_typed(&l.file);
        if errors.is_empty() {
            match crate::lower::lower_all(&l.file, typed, &l.crates) {
                Ok(mut program) => {
                    crate::ownership::find_lending(&mut program, &l.file.library);
                    errors = crate::ownership::check(&mut program, &l.file.library);
                    if errors.is_empty() {
                        break (program.borrows, program.own_fields);
                    }
                }
                Err(e) => errors = e,
            }
        }
        let places: Vec<usize> = errors.iter().map(|e| e.span.start).collect();
        let more = crate::interface::around(&l.file.items, &places);
        if more.is_empty() {
            break Default::default();
        }
        holes.extend(more);
    };
    let l = link_for_build(&main, &text, false, None);
    let open = crate::check::open_types::open_types(&l.file, &borrows, &holes, |at, name| l.names.of(at, name));
    Ok((crate::annotate::annotate(path, source, &l.sources, &open), fields))
}

/// The main file of the program that a file belongs to, and its text.
fn program_of(path: &str, source: &str) -> Result<(String, String), BuildError> {
    let Some(main) = crate::program::main_file(Path::new(path)) else { return Ok((path.into(), source.into())) };
    let text = std::fs::read_to_string(&main).map_err(|e| BuildError::Tool(format!("{}: {e}", main.display())))?;
    Ok((main.to_string_lossy().into_owned(), text))
}

fn checked(path: &str, source: &str) -> Result<Translated, BuildError> {
    let Some(main) = crate::program::main_file(Path::new(path)) else {
        return translate_with(path, source, crate::lower::lower_all, false, None);
    };
    let text = std::fs::read_to_string(&main).map_err(|e| BuildError::Tool(format!("{}: {e}", main.display())))?;
    let is_here = |file: &str| same_file(&Path::new(file).with_extension("nz").to_string_lossy(), path);
    let (mut errors, sources) = match translate_with(&main.to_string_lossy(), &text, crate::lower::lower_all, false, Some((path, source))) {
        Ok(mut t) => {
            t.warnings.retain(|w| is_here(t.sources.locate(&w.span).0));
            return Ok(t);
        }
        Err(BuildError::Program(errors, sources)) => (errors, sources),
        Err(e) => return Err(e),
    };
    errors.retain(|e| is_here(sources.locate(&e.span).0));
    if errors.is_empty() {
        // An error in another file can hide one in this file.
        return Err(BuildError::Elsewhere(format!(
            "`{path}` can't be checked while another file has errors: run `nozomi check {}`",
            main.display()
        )));
    }
    Err(BuildError::Program(errors, sources))
}

/// The same before the interpreter runs a program, which is allowed to use
/// what `nozomi build` can't compile yet. Can the interpreter run it?
pub fn check_to_run(path: &str, source: &str, with_examples: bool) -> Result<bool, BuildError> {
    match translate_with(path, source, crate::lower::lower_all, with_examples, None) {
        // It would change a copy.
        Ok(t) => Ok(!crate::ownership::keeps_mut_borrow(&t.program, &t.file.library)),
        Err(BuildError::Program(mut errors, sources)) => {
            errors.retain(|e| e.code != "unsupported");
            if errors.is_empty() {
                Ok(true)
            } else {
                Err(BuildError::Program(errors, sources))
            }
        }
        Err(e) => Err(e),
    }
}

struct Translated {
    program: Program,
    sources: Sources,
    crates: Libraries,
    file: File,
    names: Names,
    warnings: Vec<CheckError>,
}

fn translate(path: &str, source: &str) -> Result<Translated, BuildError> {
    translate_with(path, source, crate::lower::lower, false, None)
}

type Lower = for<'a> fn(&'a File, Typed<'a>, &'a Crates) -> Result<Program, Vec<CheckError>>;

fn translate_with(
    path: &str,
    source: &str,
    lower: Lower,
    with_examples: bool,
    edited: Option<(&str, &str)>,
) -> Result<Translated, BuildError> {
    let mut done = translate_program(path, source, lower, with_examples, edited);
    match &mut done {
        Ok(t) => t.warnings.iter_mut().for_each(CheckError::with_written_names),
        Err(BuildError::Program(errors, _)) => errors.iter_mut().for_each(CheckError::with_written_names),
        Err(_) => {}
    }
    done
}

fn translate_program(
    path: &str,
    source: &str,
    lower: Lower,
    with_examples: bool,
    edited: Option<(&str, &str)>,
) -> Result<Translated, BuildError> {
    let crate::link::Linked { file, sources, errors, names, crates, warnings } =
        link_for_build(path, source, with_examples, edited);
    if !errors.is_empty() {
        return Err(BuildError::Program(errors, sources));
    }
    let (errors, _, typed, mut found) = check_file_typed(&file);
    if !errors.is_empty() {
        return Err(BuildError::Program(errors, sources));
    }
    let mut program = match lower(&file, typed, &crates) {
        Ok(program) => program,
        Err(mut errors) => {
            for e in &mut errors {
                e.fix = e.fix.take().map(|f| f.keep_parens(|span| sources.text(span).to_string()));
                e.fix = e.fix.take().map(|f| f.name_fields(sources.whole()));
            }
            return Err(BuildError::Program(errors, sources));
        }
    };
    crate::ownership::find_lending(&mut program, &file.library);
    let mut errors = crate::ownership::check(&mut program, &file.library);
    if !errors.is_empty() {
        for e in &mut errors {
            let text = |span: &Span| sources.text(span).to_string();
            e.fix = e.fix.take().filter(|f| f.fits(text)).map(|f| f.name_fields(sources.whole()));
        }
        return Err(BuildError::Program(errors, sources));
    }
    crate::ranges::prove(&mut program);
    found.warnings.extend(warnings);
    found.warnings.append(&mut program.warnings);
    found.warnings.extend(crate::ownership::warnings(&program, &file.library));
    let warnings = crate::lint::settle(found, &file.library, &sources);
    Ok(Translated { program, sources, crates: crates.libraries, file, names, warnings })
}

/// What `rustc` says when something is still borrowed.
const BORROWED: [&str; 7] = ["E0499", "E0502", "E0505", "E0506", "E0515", "E0597", "E0716"];

/// A program that was compiled, and the Rust it became.
pub struct Built {
    pub tests: Vec<Test>,
    pub rust: crate::rust::Output,
    pub sources: Sources,
    /// Where the standard library is in `sources`.
    pub library: Vec<Span>,
    pub uses_crates: bool,
    pub warnings: Vec<CheckError>,
}

/// Compile a program to `out`. The generated Rust stays in `work` as
/// `main.rs`.
pub fn build(path: &str, source: &str, work: &Path, out: &Path, optimize: bool) -> Result<Built, BuildError> {
    build_translated(translate(path, source)?, work, out, optimize)
}

/// Build a program for `nozomi run`, unless an earlier run did. Gives the path
/// of the program, which is in `work` when it can't be kept.
pub fn build_to_run(path: &str, source: &str, work: &Path) -> Result<PathBuf, BuildError> {
    build_and_keep(translate(path, source)?, work)
}

/// The tests of a program, and a program that runs the one whose number it is
/// given.
pub fn build_tests(path: &str, source: &str, work: &Path) -> Result<(PathBuf, Vec<Test>, Sources), BuildError> {
    let mut t = translate_with(path, source, crate::lower::lower_tests, true, None)?;
    let (tests, sources) = (std::mem::take(&mut t.file.tests), t.sources.clone());
    Ok((build_and_keep(t, work)?, tests, sources))
}

/// The same as `build`, for a program that runs tests.
pub(crate) fn build_tests_in(path: &str, source: &str, work: &Path) -> Result<Built, BuildError> {
    let t = translate_with(path, source, crate::lower::lower_tests, true, None)?;
    build_translated(t, work, &work.join("program"), false)
}

fn build_and_keep(t: Translated, work: &Path) -> Result<PathBuf, BuildError> {
    let place = kept::place(&print(&t.program, &t.sources, &HashSet::new()).source, &t.crates);
    if kept::is_there(&place) {
        return Ok(place);
    }
    let program = work.join("program");
    build_translated(t, work, &program, false)?;
    Ok(kept::keep(program, place))
}

fn build_translated(t: Translated, work: &Path, out: &Path, optimize: bool) -> Result<Built, BuildError> {
    let Translated { program, sources, crates, file, warnings, .. } = t;
    let mut copied = HashSet::new();
    loop {
        let rust = print(&program, &sources, &copied);
        let (mut errors, borrowed) = compile(&rust, &crates, work, out, optimize)?;
        if errors.is_empty() {
            let uses_crates = !crates.crates.is_empty();
            return Ok(Built { tests: file.tests, rust, sources, library: file.library, uses_crates, warnings });
        }
        // Something that Rust lends is in the way: try again with a copy of it.
        let is_in_way = |s: &Span| borrowed.iter().any(|b| b.start < s.end && s.start < b.end);
        let in_way: Vec<_> = rust.lent.iter().filter(|(s, _)| is_in_way(s)).map(|l| l.1.clone()).collect();
        if in_way.is_empty() {
            errors.sort_by_key(|e| e.span.start);
            return Err(BuildError::Program(errors, sources));
        }
        copied.extend(in_way);
    }
}

/// Run `rustc`. Its errors come back as Nozomi's, with the parts of the Rust
/// source where something is borrowed for too long.
fn compile(
    rust: &crate::rust::Output,
    libraries: &Libraries,
    work: &Path,
    out: &Path,
    optimize: bool,
) -> Result<(Vec<CheckError>, Vec<Span>), BuildError> {
    let main = work.join("main.rs");
    let tool = |what: &str, e: std::io::Error| BuildError::Tool(format!("{what}: {e}"));
    std::fs::create_dir_all(work).map_err(|e| tool("cannot make the build folder", e))?;
    std::fs::write(&main, &rust.source).map_err(|e| tool("cannot write the generated Rust", e))?;
    let level = if optimize { "opt-level=3" } else { "opt-level=0" };
    let mut found = Vec::new();
    for (name, file) in &libraries.crates {
        found.extend(["--extern".to_string(), format!("{name}={}", file.display())]);
    }
    found.extend(libraries.folders.iter().map(|f| format!("-Ldependency={}", f.display())));
    found.extend(libraries.native.iter().cloned());
    let result = Command::new("rustc")
        // The generated code uses two unstable features: `dropck_eyepatch`,
        // for the reason `rust.rs` gives, and `portable_simd` for types such
        // as `f32x8`. This allows them for this crate only.
        .env("RUSTC_BOOTSTRAP", CRATE)
        .args(["--edition=2024", "--error-format=json", "--crate-name", CRATE, "-Cpanic=abort", "-C", level])
        .args(found)
        .arg("-o")
        .arg(out)
        .arg(&main)
        .output()
        .map_err(|e| tool("cannot run `rustc`, which `nozomi build` needs (https://rustup.rs)", e))?;
    if result.status.success() {
        return Ok((vec![], vec![]));
    }
    let text = String::from_utf8_lossy(&result.stderr);
    let (mut errors, mut borrowed) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let Some(d) = crate::json::parse(line) else { continue };
        if d.get("level").and_then(|l| l.str()) != Some("error") {
            continue;
        }
        let spans = d.get("spans").map(|s| s.items()).unwrap_or_default();
        let range = |s: &crate::json::Json| {
            Some(s.get("byte_start")?.number()? as usize..s.get("byte_end")?.number()? as usize)
        };
        let Some(primary) = spans.iter().find(|s| s.get("is_primary").is_some_and(|p| p.is_true())).and_then(range)
        else {
            continue;
        };
        let others: Vec<_> =
            spans.iter().filter_map(|s| Some((range(s)?, s.get("label")?.str()?.to_string()))).collect();
        let code = d.get("code").and_then(|c| c.get("code")).and_then(|c| c.str()).unwrap_or("");
        let message = d.get("message").and_then(|m| m.str()).unwrap_or("");
        if BORROWED.contains(&code) {
            // From where the borrow starts to where it is needed.
            let all = || others.iter().map(|o| &o.0).chain([&primary]);
            borrowed.extend(all().map(|s| s.start).min().zip(all().map(|s| s.end).max()).map(|(a, b)| a..b));
        }
        let e = translate_error(rust, code, message, &primary, &others);
        if !errors.iter().any(|o: &CheckError| o.span == e.span && o.code == e.code) {
            errors.push(e);
        }
    }
    if errors.is_empty() || errors.iter().any(|e| matches!(e.code, "backend" | "rust-crate")) {
        let version = Command::new("rustc").arg("--version").output().map(|o| o.stdout).unwrap_or_default();
        if let Some(problem) = unfit(&String::from_utf8_lossy(&version)) {
            let refused: Vec<_> = errors.iter().map(|e| format!("\n  {}", e.message)).collect();
            return Err(BuildError::Tool(problem + &refused.concat()));
        }
    }
    if errors.is_empty() {
        return Err(BuildError::Tool(format!("`rustc` failed:\n{text}")));
    }
    Ok((errors, borrowed))
}

/// The versions of `rustc` that the tests passed with, all of them 1.x.
/// Unstable features may change in others.
const TESTED: std::ops::RangeInclusive<u32> = 99..=102;

/// Why a build may fail with this `rustc`, when the program is fine.
fn unfit(version: &str) -> Option<String> {
    let number = version.strip_prefix("rustc ")?.split([' ', '-']).next()?;
    let minor: u32 = number.split('.').nth(1)?.parse().ok()?;
    let (oldest, newest) = (TESTED.start(), TESTED.end());
    if minor < *oldest {
        Some(format!("`rustc` {number} is too old: Nozomi needs 1.{oldest} or newer (`rustup update`)"))
    } else if minor > *newest {
        Some(format!(
            "this may be because `rustc` {number} is newer than Nozomi knows: try 1.{newest} (`rustup default 1.{newest}`)"
        ))
    } else {
        None
    }
}

#[test]
fn says_when_rustc_does_not_fit() {
    assert!(unfit("rustc 1.94.0-nightly (8d670b93d 2025-12-31)").unwrap().contains("1.94.0 is too old"));
    assert!(unfit("rustc 1.110.0 (aaaaaaaaa 2028-01-01)").unwrap().contains("1.110.0 is newer"));
    assert_eq!(unfit("rustc 1.100.1 (20ddd0171 2026-11-25)"), None);
    assert_eq!(unfit(""), None);
}
