//! `nozomi build`: Nozomi source to a native program, through Rust.

use crate::check::{check_file_typed, CheckError};
use crate::rust::{print, translate_error};
use std::path::Path;
use std::process::Command;

pub enum BuildError {
    /// Errors in the program.
    Program(Vec<CheckError>),
    /// Something outside it: no `rustc`, an unwritable file.
    Tool(String),
}

/// The Rust source for a program, without compiling it.
pub fn to_rust(path: &str, source: &str) -> Result<crate::rust::Output, BuildError> {
    let (file, errors) = crate::parse::parse_file(source);
    if !errors.is_empty() {
        let errors = errors.into_iter().map(|e| CheckError { code: "syntax", message: e.message, span: e.span, label: None, notes: vec![], help: None });
        return Err(BuildError::Program(errors.collect()));
    }
    let (errors, _, typed) = check_file_typed(&file);
    if !errors.is_empty() {
        return Err(BuildError::Program(errors));
    }
    let program = crate::lower::lower(&file, typed).map_err(BuildError::Program)?;
    Ok(print(&program, path, source))
}

/// Compile a program to `out`. The generated Rust stays in `work` as
/// `main.rs`.
pub fn build(path: &str, source: &str, work: &Path, out: &Path, optimize: bool) -> Result<(), BuildError> {
    let rust = to_rust(path, source)?;
    let main = work.join("main.rs");
    let tool = |what: &str, e: std::io::Error| BuildError::Tool(format!("{what}: {e}"));
    std::fs::create_dir_all(work).map_err(|e| tool("cannot make the build folder", e))?;
    std::fs::write(&main, &rust.source).map_err(|e| tool("cannot write the generated Rust", e))?;
    let level = if optimize { "opt-level=3" } else { "opt-level=0" };
    let result = Command::new("rustc")
        .args(["--edition=2024", "--error-format=json", "--crate-name=nozomi_program", "-Cpanic=abort", "-C", level, "-o"])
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
        let range = |s: &crate::json::Json| Some(s.get("byte_start")?.number()? as usize..s.get("byte_end")?.number()? as usize);
        let Some(primary) = spans.iter().find(|s| s.get("is_primary").is_some_and(|p| p.is_true())).and_then(range) else { continue };
        let others: Vec<_> = spans.iter().filter_map(|s| Some((range(s)?, s.get("label")?.str()?.to_string()))).collect();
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
    Err(BuildError::Program(errors))
}
