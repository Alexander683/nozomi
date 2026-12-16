//! Doc fixtures: every `.nz` file in `tests/fixtures/` must parse with no
//! errors and reconstruct its source byte-for-byte. Task 7; task 8 adds one
//! fixture per section of `syntax-sketch.md`.

use nozomi_syntax::{parse, tree};

/// Parse every fixture file and check it is error-free and lossless.
/// The assertion names the failing file so a new fixture points straight at
/// the problem.
#[test]
fn doc_fixtures_parse_losslessly() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir))
        .filter_map(|entry| {
            let path = entry.expect("bad dir entry").path();
            path.extension()
                .is_some_and(|ext| ext == "nz")
                .then_some(path)
        })
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no .nz fixtures found in {}", dir);

    for path in &paths {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {name}: {e}"));
        let parsed = parse(&source);
        assert!(
            parsed.errors.is_empty(),
            "{name}: parse errors:\n{source}\n{:?}",
            parsed.errors
        );
        assert_eq!(
            parsed.tree.to_text(),
            source,
            "{name}: tree is not lossless"
        );
        let root = parsed.tree.root;
        assert!(
            matches!(parsed.tree.node(root).kind, tree::NodeKind::File),
            "{name}: root node is {:?}, expected File",
            parsed.tree.node(root).kind
        );
    }
}