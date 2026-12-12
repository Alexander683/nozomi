//! The formatter. M0 requires every doc example to "format to itself"
//! (`roadmap.md`, M0 row); this skeleton returns its input unchanged, so
//! every fixture that is already canonical passes. Later sessions make the
//! formatter own one more construct.
//!
//! What the formatter owns, per "## `azra fmt`" in `toolchain.md`:
//! indentation width (always two spaces, D198/D204), where long lines
//! break (80 columns, D298), blank lines, and spacing inside a line —
//! while leaving alone the spacing the grammar gives meaning to: a `(` or
//! `[` that touches the expression before it is a call or index, and after
//! a space it starts a new argument (D169); a binary operator has a space
//! on both sides or on neither (D210). Nesting is grammar, so the
//! formatter never changes indentation depth (D204). The canonical-form
//! rewrites (`.iter()` removal, `*%`, `? .V`, pipes, …) are spacing- and
//! spelling-level work that comes with the constructs they touch.
//!
//! The formatter works on the lossless syntax tree, so it formats broken
//! code too; this skeleton works on the source text directly instead,
//! which is equivalent while it changes nothing.

/// Format `source` canonically. Skeleton: returns `source` unchanged, so
/// every construct is trivially canonical. Each later session replaces part
/// of this with real formatting.
pub fn format(source: &str) -> String {
    source.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every fixture must format to itself: they were copied straight out
    /// of the design docs, which the formatter must leave alone.
    #[test]
    fn fixtures_format_to_themselves() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir))
            .filter_map(|entry| {
                let path = entry.expect("bad dir entry").path();
                path.extension()
                    .is_some_and(|ext| ext == "az")
                    .then_some(path)
            })
            .collect();
        paths.sort();
        assert!(!paths.is_empty(), "no .az fixtures found in {}", dir);

        for path in &paths {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let source = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("cannot read {name}: {e}"));
            assert_eq!(
                format(&source),
                source,
                "{name}: does not format to itself"
            );
        }
    }
}