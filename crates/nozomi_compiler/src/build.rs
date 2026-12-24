//! `nozomi build`: Nozomi source to a native program, through Rust.

use crate::ast::{File, Span};
use crate::check::{check_file_typed, CheckError, Typed};
use crate::core::Program;
use crate::link::{link_for_build, Sources};
use crate::rust::{print, translate_error};
use crate::rust_crates::{Crates, Libraries};
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

/// The name of the generated crate.
const CRATE: &str = "nozomi_program";

pub enum BuildError {
    /// Errors in the program.
    Program(Vec<CheckError>, Sources),
    /// Something outside it: no `rustc`, an unwritable file.
    Tool(String),
}

/// The Rust source for a program, without compiling it.
pub fn to_rust(path: &str, source: &str) -> Result<crate::rust::Output, BuildError> {
    translate(path, source).map(|t| print(&t.program, &t.sources, &HashSet::new()))
}

/// Every error in a program, without building it. For the file of a module,
/// the errors its program has in that file, or in its interface.
pub fn check(path: &str, source: &str) -> Result<(), BuildError> {
    let Some(main) = crate::program::main_file(Path::new(path)) else {
        return translate_with(path, source, crate::lower::lower_all).map(|_| ());
    };
    let text = std::fs::read_to_string(&main).map_err(|e| BuildError::Tool(format!("{}: {e}", main.display())))?;
    let Err(e) = translate_with(&main.to_string_lossy(), &text, crate::lower::lower_all) else { return Ok(()) };
    let BuildError::Program(mut errors, sources) = e else { return Err(e) };
    let place = |path: &str| Path::new(path).canonicalize().ok().map(|p| p.with_extension("nz"));
    errors.retain(|e| place(sources.locate(&e.span).0) == place(path));
    if errors.is_empty() {
        // An error in another file can hide one in this file.
        return Err(BuildError::Tool(format!(
            "`{path}` can't be checked while another file has errors: run `nozomi check {}`",
            main.display()
        )));
    }
    Err(BuildError::Program(errors, sources))
}

/// The same before the interpreter runs a program, which is allowed to use
/// what `nozomi build` can't compile yet. Can the interpreter run it?
pub fn check_to_run(path: &str, source: &str) -> Result<bool, BuildError> {
    match translate_with(path, source, crate::lower::lower_all) {
        // It would change a copy.
        Ok(t) => Ok(!crate::ownership::keeps_mut_borrow(&t.program, &t.library)),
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
    /// Where the text of the standard library is.
    library: Vec<Span>,
}

fn translate(path: &str, source: &str) -> Result<Translated, BuildError> {
    translate_with(path, source, crate::lower::lower)
}

fn translate_with(
    path: &str,
    source: &str,
    lower: for<'a> fn(&'a File, Typed<'a>, &'a Crates) -> Result<Program, Vec<CheckError>>,
) -> Result<Translated, BuildError> {
    let crate::link::Linked { file, sources, errors, crates } = link_for_build(path, source);
    if !errors.is_empty() {
        return Err(BuildError::Program(errors, sources));
    }
    let (errors, _, typed) = check_file_typed(&file);
    if !errors.is_empty() {
        return Err(BuildError::Program(errors, sources));
    }
    let program = match lower(&file, typed, &crates) {
        Ok(program) => program,
        Err(errors) => return Err(BuildError::Program(errors, sources)),
    };
    let mut errors = crate::ownership::check(&program, &file.library);
    if !errors.is_empty() {
        for e in &mut errors {
            e.fix = e.fix.take().filter(|f| f.fits(|span| sources.text(span).to_string()));
        }
        return Err(BuildError::Program(errors, sources));
    }
    let library = file.library.clone();
    Ok(Translated { program, sources, crates: crates.libraries, library })
}

/// What `rustc` says when something is still borrowed.
const BORROWED: [&str; 7] = ["E0499", "E0502", "E0505", "E0506", "E0515", "E0597", "E0716"];

/// Compile a program to `out`. The generated Rust stays in `work` as
/// `main.rs`.
pub fn build(path: &str, source: &str, work: &Path, out: &Path, optimize: bool) -> Result<(), BuildError> {
    let Translated { program, sources, crates, .. } = translate(path, source)?;
    let mut copied = HashSet::new();
    loop {
        let rust = print(&program, &sources, &copied);
        let (mut errors, borrowed) = compile(&rust, &crates, work, out, optimize)?;
        if errors.is_empty() {
            return Ok(());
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
    if errors.is_empty() {
        return Err(BuildError::Tool(format!("`rustc` failed:\n{text}")));
    }
    Ok((errors, borrowed))
}
