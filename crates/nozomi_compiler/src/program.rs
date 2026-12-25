//! Which program a module's file belongs to.

use crate::ast::Stmt;
use crate::link::snake;
use std::path::{Path, PathBuf};

/// The main file of the program that `file` is a module of: the one whose
/// `mod` lines lead to it. `None` for a main file, and for a file on its own.
pub fn main_file(file: &Path) -> Option<PathBuf> {
    find(file, &mut Vec::new())
}

/// The files in a folder, and in those inside it, that have tests.
pub fn files_with_tests(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut inside: Vec<PathBuf> =
        std::fs::read_dir(folder).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())).collect();
    inside.sort();
    for path in inside {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            let is_other = name.starts_with('.') || ["target", "node_modules"].contains(&&*name);
            if !is_other && !path.is_symlink() {
                found.extend(files_with_tests(&path));
            }
        } else if name.ends_with(".nz") || name.ends_with(".nzi") {
            let has_tests = |text: String| text.contains("#[test]") || crate::link::has_examples(&text);
            if std::fs::read_to_string(&path).is_ok_and(has_tests) {
                found.push(path.with_extension("nz"));
            }
        }
    }
    found.dedup();
    found
}

fn find(file: &Path, seen: &mut Vec<PathBuf>) -> Option<PathBuf> {
    if seen.iter().any(|s| s == file) {
        return None;
    }
    seen.push(file.to_path_buf());
    let folder = file.parent()?;
    // `order/pricing.nz` is a module of `order.nz`.
    let folder = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
    let name = folder.canonicalize().ok()?.file_name()?.to_owned();
    let around = if folder.file_name().is_some() { folder.with_file_name(name) } else { folder.join("..").join(name) };
    let parent = around.with_extension("nz");
    if has_mod(&parent, file) {
        return find(&parent, seen);
    }
    // The files of a program's own modules are next to its main file.
    let mut mains: Vec<PathBuf> =
        std::fs::read_dir(folder).ok()?.filter_map(|e| Some(e.ok()?.file_name().into())).collect();
    mains.sort();
    let mains = mains.into_iter().map(|name: PathBuf| file.with_file_name(name));
    mains.filter(|m| m != file && has_mod(m, file)).find(|m| find(m, seen).is_none())
}

/// Does this file have the `mod` line for `module`?
fn has_mod(file: &Path, module: &Path) -> bool {
    if file.extension().is_none_or(|e| e != "nz") {
        return false;
    }
    let Ok(text) = std::fs::read_to_string(file) else { return false };
    let is_it =
        |s: &Stmt| matches!(s, Stmt::Mod { name, .. } if module.file_stem().is_some_and(|m| *m == *snake(name)));
    text.contains("mod ") && nozomi_syntax::parser::parse_file(&text).0.items.iter().any(is_it)
}

pub fn same_file(a: &str, b: &str) -> bool {
    let place = |path: &str| Path::new(path).canonicalize().ok();
    a == b || place(a).is_some_and(|a| place(b) == Some(a))
}
