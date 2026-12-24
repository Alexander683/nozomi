//! `nozomi build`: Nozomi source to a native program, through Rust.

use crate::check::{check_file_typed, CheckError};
use crate::link::{link_for_build, Sources};
use crate::rust::{print, translate_error};
use crate::rust_crates::Libraries;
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
    translate(path, source).map(|r| r.0)
}

fn translate(path: &str, source: &str) -> Result<(crate::rust::Output, Sources, Libraries), BuildError> {
    let crate::link::Linked { file, sources, errors, crates } = link_for_build(path, source);
    if !errors.is_empty() {
        return Err(BuildError::Program(errors, sources));
    }
    let (errors, _, typed) = check_file_typed(&file);
    if !errors.is_empty() {
        return Err(BuildError::Program(errors, sources));
    }
    match crate::lower::lower(&file, typed, &crates) {
        Ok(program) => Ok((print(&program, &sources), sources, crates.libraries)),
        Err(errors) => Err(BuildError::Program(errors, sources)),
    }
}

/// Compile a program to `out`. The generated Rust stays in `work` as
/// `main.rs`.
pub fn build(path: &str, source: &str, work: &Path, out: &Path, optimize: bool) -> Result<(), BuildError> {
    let (rust, sources, libraries) = translate(path, source)?;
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
    found.extend(libraries.native);
    let result = Command::new("rustc")
        // The generated code uses one unstable feature, `dropck_eyepatch`, for
        // the reason `rust.rs` gives. This allows it for this crate only.
        .env("RUSTC_BOOTSTRAP", CRATE)
        .args(["--edition=2024", "--error-format=json", "--crate-name", CRATE, "-Cpanic=abort", "-C", level])
        .args(found)
        .arg("-o")
        .arg(out)
        .arg(&main)
        .output()
        .map_err(|e| tool("cannot run `rustc`, which `nozomi build` needs (https://rustup.rs)", e))?;
    if result.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&result.stderr);
    let mut errors = Vec::new();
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
        let e = translate_error(&rust, code, message, &primary, &others);
        if !errors.iter().any(|o: &CheckError| o.span == e.span && o.code == e.code) {
            errors.push(e);
        }
    }
    if errors.is_empty() {
        return Err(BuildError::Tool(format!("`rustc` failed:\n{text}")));
    }
    errors.sort_by_key(|e| e.span.start);
    Err(BuildError::Program(errors, sources))
}
