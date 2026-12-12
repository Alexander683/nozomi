//! The formatter. M0 requires every doc example to "format to itself"
//! (`roadmap.md`, M0 row).
//!
//! What the formatter owns, per "## `azra fmt`" in `toolchain.md`:
//! indentation width (always two spaces per level, D198/D204), where long
//! lines break (80 columns, D298), blank lines, and spacing inside a line —
//! while leaving alone the spacing the grammar gives meaning to: a `(` or
//! `[` that touches the expression before it is a call or index, and after
//! a space it starts a new argument (D169); a binary operator has a space
//! on both sides or on neither (D210). Nesting is grammar, so the formatter
//! never changes indentation depth (D204) — it changes the *width* of each
//! level to two spaces, which is all D198 gives the formatter. The
//! canonical-form rewrites (`.iter()` removal, `*%`, `? .V`, pipes, …) are
//! spacing- and spelling-level work that comes with the constructs they
//! touch.
//!
//! Session 2 owns **indentation**: every line that starts a statement or a
//! block (a layout boundary — a NEWLINE, INDENT or DEDENT precedes its
//! first token) is re-emitted with `depth × 2` spaces of indentation, where
//! `depth` is the number of blocks layout has open at that line. Continuation
//! lines — chain lines (`.method`), deeper lines that continue a header or
//! call above, and lines inside brackets that attach — keep their indent;
//! "where long lines break" is a later session. Comment-only and empty lines
//! keep their indent too (they never affect layout, so their width is free).
//!
//! Session 3 owns **spacing around operators** (D210): every binary operator
//! and assignment operator (`BinOp` and `AssignStmt` nodes in the tree) gets
//! exactly one space on both sides, so `a+b`, `a -b` and `a  *  b` become
//! `a + b`, `a - b` and `a * b`. The tree names the operator's role, so a
//! prefix operator (`-x`, `!flag`, `&mut place`) is never touched. A gap
//! that crosses a line (the operator ends the line) and a gap that holds a
//! comment keep their bytes; so does the alignment before a trailing comment.
//!
//! DESIGN-Q: D210 allows "a space on both sides or on neither" for a binary
//! operator; the formatter normalises the touching spelling to one space on
//! both sides, because every fixture writes both sides. The owner may prefer
//! to keep an author's touching spelling instead.
//!
//! The formatter works on the layout pass, so it formats broken code too;
//! an inconsistent indent that layout rejects keeps the depth it dedents
//! onto.

use crate::layout::{layout, EventKind};
use crate::lexer::lex;
use crate::tree::NodeKind;

/// Format `source` canonically.
///
/// Owns indentation (two spaces per block level, D198/D204) and the spacing
/// around operators (one space on both sides, D210). Everything else —
/// continuation-line breaks, blank lines, other spacing inside a line — is
/// left as the author wrote it until a later session.
pub fn format(source: &str) -> String {
    let source = operator_spacing(source);
    let lexed = lex(&source);
    let layouted = layout(&lexed);

    // Pass 1: walk the layout events. INDENT/DEDENT move the block depth;
    // a NEWLINE or an INDENT means a boundary, so the next line starts a
    // statement or block. Record, per physical line: whether it is a
    // boundary line and the block depth at its tokens.
    let mut line_info = vec![(false, 0u32); lexed.lines.len()];
    let mut depth = 0u32;
    let mut pending_boundary = false;
    let mut prev_line: Option<u32> = None;
    for event in &layouted.events {
        match event.kind {
            // INDENT opens a block; it also marks a boundary: mid-stream an
            // INDENT always follows the NEWLINE of the header line, but the
            // first line of a file gets an INDENT with no NEWLINE before it
            // (layout's `open_first`), and that line is a boundary too.
            EventKind::Indent => {
                depth += 1;
                pending_boundary = true;
            }
            EventKind::Dedent => depth = depth.saturating_sub(1),
            EventKind::Newline => pending_boundary = true,
            EventKind::Token => {
                let line = lexed.tokens[event.token as usize].line;
                if prev_line != Some(line) {
                    // The first token of a new physical line. A multi-line
                    // token's later lines carry no tokens and stay as they
                    // are (they are part of the token's text).
                    let index = (line - 1) as usize;
                    if index < line_info.len() {
                        line_info[index] = (pending_boundary, depth);
                    }
                    pending_boundary = false;
                }
                prev_line = Some(line);
            }
        }
    }

    // Pass 2: rewrite the leading indentation of every boundary line to
    // two spaces per open block. Continuation, comment and empty lines keep
    // their bytes. `source` here is the spacing-fixed text from pass 0; the
    // line indices from the events match it because pass 0 only rewrites
    // whitespace within a line.
    let mut out = String::with_capacity(source.len() + 16);
    for (index, line) in source.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if index < line_info.len() && line_info[index].0 && !line.trim().is_empty() {
            let level = line_info[index].1;
            out.push_str(&" ".repeat((level * 2) as usize));
            out.push_str(line.trim_start());
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Pass 0: spacing around operators. Every `BinOp` and `AssignStmt` node's
/// first *token* child is its operator token (the parser opens the node just
/// before taking the operator; whitespace trivia that preceded the operator
/// lands inside the node, ahead of it), so the tree names the operator's role
/// without the formatter re-deriving precedence: a `BinOp` operator always
/// gets one space on both sides (D210), a `Prefix` operator keeps what the
/// author wrote.
///
/// A gap is rewritten only when both neighbouring tokens sit on the same line
/// and the gap holds nothing but spaces and tabs — so an operator at the end
/// of a line (its operand starts the next line) keeps the line break, and the
/// run of spaces before a trailing comment keeps its alignment.
fn operator_spacing(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let lexed = lex(source);

    // Gaps to collapse to one space: (start, end) byte ranges, disjoint.
    let mut gaps: Vec<(usize, usize)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::BinOp && node.kind != NodeKind::AssignStmt {
            continue;
        }
        // The operator is the first token child; trivia before it (the gap
        // the formatter is about to fix) is not a token and is skipped.
        let Some(&op_child) = children.iter().find(|&&c| {
            tree.node(c).kind == NodeKind::Token
        }) else {
            continue; // a recovered fragment without a real operator
        };
        let op_range = tree.node(op_child).range.clone();
        let Some(index) = lexed
            .tokens
            .iter()
            .position(|token| token.range.start == op_range.start)
        else {
            continue;
        };
        let op = &lexed.tokens[index];
        if index > 0 {
            let prev = &lexed.tokens[index - 1];
            if prev.line == op.line {
                let gap = &source[prev.range.end..op.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    gaps.push((prev.range.end, op.range.start));
                }
            }
        }
        if index + 1 < lexed.tokens.len() {
            let next = &lexed.tokens[index + 1];
            if next.line == op.line {
                let gap = &source[op.range.end..next.range.start];
                if gap.chars().all(|c| c == ' ' || c == '\t') {
                    gaps.push((op.range.end, next.range.start));
                }
            }
        }
    }

    if gaps.is_empty() {
        return source.to_string();
    }
    // Apply the gaps left to right; a gap that starts before the previous
    // replacement ended would overlap, which cannot happen (each operator
    // owns both of its gaps), but skip it anyway so the pass never panics.
    gaps.sort_unstable();
    let mut out = String::with_capacity(source.len() + 16);
    let mut cursor = 0;
    for (start, end) in gaps {
        if start < cursor {
            continue;
        }
        out.push_str(&source[cursor..start]);
        out.push(' ');
        cursor = end;
    }
    out.push_str(&source[cursor..]);
    out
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

    /// Bad indentation width (four spaces per level) becomes two spaces per
    /// level (D198); the nesting is unchanged (D204), so the structure the
    /// layout pass computes decides the width.
    #[test]
    fn four_space_indents_become_two_spaces_per_level() {
        let bad = "\
struct Point
    x: i32
    y: i32

let origin =
    Point { x: 0, y: 0 }

if origin.x == 0 then
    true
else
    false
";
        let canonical = "\
struct Point
  x: i32
  y: i32

let origin =
  Point { x: 0, y: 0 }

if origin.x == 0 then
  true
else
  false
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// Tabs in indentation are errors (D204); the formatter fixes them by
    /// emitting two spaces per level. The depth is what layout computes from
    /// the tab columns, so a consistently tab-indented file re-indents
    /// correctly.
    #[test]
    fn tabs_become_two_spaces_per_level() {
        let bad = "\
let rec sum n =
\tif n == 0 then
\t\t0
\telse
\t\tn
";
        let canonical = "\
let rec sum n =
  if n == 0 then
    0
  else
    n
";
        assert_eq!(format(bad), canonical);
    }

    /// Continuation lines keep their indent: where a call or a chain breaks
    /// is layout the formatter does not own yet, and a nested block inside
    /// brackets is re-indented only when it is a boundary line.
    #[test]
    fn continuation_lines_keep_their_indent() {
        let source = "\
let total = orders
      .filter(f)
      .sum()
while a &&
        b
  c
";
        // `.filter`/`.sum` attach as chain lines and `b` continues the
        // `while` header; only `c` is a boundary line (the body block), and
        // it is already at its depth × 2.
        assert_eq!(format(source), source);
    }

    /// A binary operator gets one space on both sides (D210), and an
    /// assignment operator too: touching and mis-spelled operators are
    /// rewritten, and the run of spaces before a trailing comment keeps its
    /// alignment (the comment is not part of the operator's spacing).
    #[test]
    fn operators_get_one_space_on_both_sides() {
        let bad = "\
let sum = a+b
let diff = a -b
let wrong = a  *  b
let bumped = count  +=1
let piped = xs|>map f
let kept = a   +   b    // trailing comment
";
        let canonical = "\
let sum = a + b
let diff = a - b
let wrong = a * b
let bumped = count += 1
let piped = xs |> map f
let kept = a + b    // trailing comment
";
        assert_eq!(format(bad), canonical);
        // Formatting is stable: canonical code formats to itself.
        assert_eq!(format(canonical), canonical);
    }

    /// Prefix operators (`-x`, `!flag`, `&mut place`) are not binary
    /// operators, so the formatter leaves their spacing alone; the tree's
    /// `Prefix` nodes never reach the operator-spacing pass.
    #[test]
    fn prefix_operators_keep_their_spacing() {
        let source = "\
let y = -x
let z = !flag
shift (-1)
let w = &mut cart.items
";
        assert_eq!(format(source), source);
    }

    /// An operator that ends a line keeps its line break: the operand starts
    /// the next line, and the formatter does not own where lines break yet.
    #[test]
    fn operators_at_end_of_line_keep_the_break() {
        let source = "\
let total = sum xs
      + length ys
";
        assert_eq!(format(source), source);
    }

    /// The first line of a file is a boundary even when no NEWLINE precedes
    /// it: layout's `open_first` emits only an INDENT for an indented first
    /// line, and the formatter re-indents that line like any other boundary
    /// (D198).
    #[test]
    fn indented_first_line_is_reindented() {
        // No `\`-newline here: the first line's indent is the point.
        let bad = "    let x = 1\n    if x then\n      true\n";
        let canonical = "  let x = 1\n  if x then\n    true\n";
        assert_eq!(format(bad), canonical);
        assert_eq!(format(canonical), canonical);
    }
}