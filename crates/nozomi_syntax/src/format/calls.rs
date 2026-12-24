//! Calls and their arguments: `f(x)` is `f x`, and what the language does by
//! itself (`.iter()`, a borrow, needless parentheses) goes.

use super::*;

/// Pass 0: spacing inside calls (D169, D210).
///
/// Two tree shapes carry the call spellings:
/// - a **touching** argument list, `f(x)` / `m(x)`: an `Arg` node whose
///   first token child is a `(` that touches the token before it. The
///   parser opens that `Arg` inside the callee's `Path` for a free
///   function and inside a `Member` for a method, so the parent's kind
///   tells the two apart. A method keeps its parentheses; a free function
///   gets the juxtaposed spelling (`log("hi")` → `log "hi"`, commas
///   become spaces, `f()` → `f ()`).
/// - a **spaced** argument `(x)`: a `Parens` node inside a `Path` inside
///   an `Arg` (the argument's own parentheses, as in `serve (x)`). When
///   the content is a single atom (a `Path` — name, path, field access or
///   method call — or a literal token), the parentheses are removed if the
///   callee is a free function, or joined to the callee if it ends in a
///   `Member` (a method name followed by a space and `(` is an error).
///   Anything else keeps its parentheses: `(-1)`, `(w + 1)`, a nested
///   juxtaposed call such as `(Time::now ())`, or an empty `()` (D298).
///
/// A parenthesised *callee* (`(self.on_click) event`,
/// `(env::get "HOST").expect(…)`) is never touched: its `Parens` is not
/// inside an `Arg`.
pub(super) fn call_spacing(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    // Parent of every node, for the shape checks above.
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if parent != u32::MAX {
            parent_of[id as usize] = parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
        match node.kind {
            NodeKind::Arg => {
                // A touching argument list? The first token child is `(`
                // and nothing but whitespace/newline precedes it.
                let Some(&open) = children.iter().find(|&&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token
                        && text(&child.range) == "("
                }) else {
                    continue;
                };
                let open = tree.node(open);
                if open.range.start == 0 {
                    continue;
                }
                let before = &tree.source[..open.range.start];
                let touching = before
                    .chars()
                    .next_back()
                    .is_some_and(|c| c != ' ' && c != '\t' && c != '\n');
                if !touching {
                    continue;
                }
                // A method keeps its parentheses (D298); a free function
                // is rewritten. The parser opens the touching `Arg` inside
                // the callee `Path` or the `Member`.
                let parent = parent_of[id as usize];
                if parent == u32::MAX || tree.node(parent).kind != NodeKind::Path {
                    continue;
                }
                let close = children.iter().rev().find(|&&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token && text(&child.range) == ")"
                });
                let Some(close) = close else { continue }; // unbalanced soup
                let close = tree.node(*close);
                // Empty contents (only trivia and the brackets)?
                let empty = children.iter().all(|&c| {
                    let child = tree.node(c);
                    matches!(child.kind, NodeKind::Trivia(_))
                        || (child.kind == NodeKind::Token
                            && (text(&child.range) == "(" || text(&child.range) == ")"))
                });
                if empty {
                    // `now()` → `now ()` (D298: a zero-argument call keeps
                    // `()`), but only when the callee ends in a name: a
                    // turbofish call keeps its touching `()`, as in
                    // `query::<(&mut Transform, &Velocity)>()`.
                    let ends_in_name = tree.source[..open.range.start]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_');
                    if ends_in_name {
                        edits.push((open.range.start, close.range.end, " ()"));
                    }
                } else {
                    // `log("hi")` → `log "hi"`; top-level commas become
                    // spaces (juxtaposed arguments, D169): a comma with a
                    // space or a line break beside it just goes away, a
                    // touching one becomes the separating space.
                    edits.push((open.range.start, open.range.end, " "));
                    for &c in &children {
                        let child = tree.node(c);
                        if child.kind == NodeKind::Token && text(&child.range) == "," {
                            let space_before = child.range.start > 0
                                && source[..child.range.start]
                                    .chars()
                                    .next_back()
                                    .is_some_and(|c| c == ' ' || c == '\t' || c == '\n');
                            let space_after = source[child.range.end..]
                                .chars()
                                .next()
                                .is_some_and(|c| c == ' ' || c == '\t' || c == '\n');
                            let replacement = if space_before || space_after { "" } else { " " };
                            edits.push((child.range.start, child.range.end, replacement));
                        }
                    }
                    edits.push((close.range.start, close.range.end, ""));
                }
            }
            NodeKind::Parens => {
                // A spaced argument's parentheses: `Parens` inside a `Path`
                // inside an `Arg`.
                let parent = parent_of[id as usize];
                if parent == u32::MAX || tree.node(parent).kind != NodeKind::Path {
                    continue;
                }
                let grandparent = parent_of[parent as usize];
                if grandparent == u32::MAX || tree.node(grandparent).kind != NodeKind::Arg {
                    continue;
                }
                // The `(` and `)` tokens and the content between them.
                let children = tree.child_ids(id).to_vec();
                let open = children.iter().position(|&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token && text(&child.range) == "("
                });
                let close = children.iter().rposition(|&c| {
                    let child = tree.node(c);
                    child.kind == NodeKind::Token && text(&child.range) == ")"
                });
                let (Some(open), Some(close)) = (open, close) else { continue };
                let open_node = tree.node(children[open]);
                let close_node = tree.node(children[close]);
                let content: Vec<u32> = children[open + 1..close]
                    .iter()
                    .copied()
                    .filter(|&c| {
                        let child = tree.node(c);
                        !matches!(child.kind, NodeKind::Trivia(_))
                    })
                    .collect();
                // A single atom: a path or a literal. A `Path` counts only
                // when it starts with a name token and carries no struct
                // literal — a `Path` wrapping a `Closure`, an `IfStmt`, a
                // `MatchExpr` or a `StructLit` is not an atom (`(fun tasks
                // -> …)` and `(Db { handle })` keep their parentheses).
                // Anything else (Prefix, BinOp, a nested juxtaposed call)
                // keeps them too.
                let atom = content.len() == 1 && {
                    let child = tree.node(content[0]);
                    if child.kind == NodeKind::Path {
                        let mut first = None;
                        let mut has_struct_lit = false;
                        for &c in tree.child_ids(content[0]) {
                            let kind = tree.node(c).kind;
                            if matches!(kind, NodeKind::Trivia(_)) {
                                continue;
                            }
                            if first.is_none() {
                                first = Some(kind);
                            }
                            if kind == NodeKind::StructLit {
                                has_struct_lit = true;
                            }
                        }
                        first == Some(NodeKind::Token) && !has_struct_lit
                    } else if child.kind == NodeKind::Token {
                        let t = text(&child.range);
                        t.starts_with('"')
                            || t.starts_with('\'')
                            || t.starts_with(|c: char| c.is_ascii_digit())
                            || t.starts_with("b\"")
                            || t == "true"
                            || t == "false"
                    } else {
                        false
                    }
                };
                if !atom {
                    continue; // empty `()` (D298) or a non-atom argument
                }
                // The callee: the last `Path` sibling before the `Arg`.
                let arg_parent = parent_of[grandparent as usize];
                let arg_children = tree.child_ids(arg_parent).to_vec();
                let arg_index = arg_children
                    .iter()
                    .position(|&c| c == grandparent)
                    .unwrap_or(arg_children.len());
                let callee_id = arg_children[..arg_index]
                    .iter()
                    .rev()
                    .copied()
                    .find(|&c| tree.node(c).kind == NodeKind::Path);
                let Some(callee_id) = callee_id else { continue };
                let callee = tree.node(callee_id);
                // Does the callee contain a method (a `Member`)? Then the
                // parentheses join to it; otherwise they come off.
                let mut member = false;
                let mut stack: Vec<u32> = vec![callee_id];
                while let Some(cid) = stack.pop() {
                    if tree.node(cid).kind == NodeKind::Member {
                        member = true;
                        break;
                    }
                    stack.extend(tree.child_ids(cid).iter().copied());
                }
                if member {
                    // Join: remove the gap between the callee and `(`.
                    let gap = &tree.source[callee.range.end..open_node.range.start];
                    if gap.chars().all(|c| c == ' ' || c == '\t') {
                        edits.push((callee.range.end, open_node.range.start, ""));
                    }
                } else {
                    // Remove the parentheses: `serve (pool.share())` →
                    // `serve pool.share()`.
                    edits.push((open_node.range.start, open_node.range.end, ""));
                    edits.push((close_node.range.start, close_node.range.end, ""));
                }
            }
            _ => {}
        }
    }

    apply_edits(source, edits)
}

/// A read-only borrow is not written at the call
/// (D256): `report order carrier`, `Response::json .Ok user`,
/// `apply_discount &mut order 10` — `&mut` is always written, and a written
/// `&` on a read-only argument is non-canonical. Every `Prefix` whose
/// operator token is `&`, whose next non-trivia token is not `mut`, and which
/// sits inside an argument (`Arg` node — the argument of a call, at any depth:
/// a juxtaposed argument, a parenthesised call's argument, or an expression
/// inside one) loses the `&` and the same-line whitespace-only gap between it
/// and the operand, so `f(&x)` becomes `f x`, never `f  x`. A comment or a
/// line break in the gap keeps its bytes (the rewrite would eat them). The
/// formatter cannot see types, but D256 makes the rule syntactic: a written
/// `&` at the call is a read-only borrow by definition — the mutable one is
/// written `&mut` — so every `&` inside an argument goes. A `&` that is not
/// inside an argument keeps its spelling: a binding's value (`let y = &x`),
/// a `&self` receiver (a `Receiver` node, not a `Prefix`), a `for`
/// collection, a `match` scrutinee outside an argument, and what a variant
/// stores (`Some &x`).
pub(super) fn call_borrow_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();

    // Walk with an "inside an argument" flag: the flag turns on at an `Arg`
    // node and stays on for its whole subtree, so a `&` Prefix anywhere
    // inside a call's argument is found, however deep the expression nests.
    let mut stack: Vec<(u32, bool)> = vec![(tree.root, false)];
    while let Some((id, in_arg)) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        // `Some &x` stores the borrow, so there it means something: only a
        // function's argument is borrowed by itself.
        let mut stores = false;
        for &c in &children {
            match tree.node(c).kind {
                NodeKind::Arg => stack.push((c, !stores)),
                NodeKind::Trivia(_) => {}
                _ => {
                    let head = text(&tree.node(c).range);
                    let name = head.rsplit(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
                    stores = name.starts_with(char::is_uppercase);
                    stack.push((c, in_arg));
                }
            }
        }
        if !in_arg || tree.node(id).kind != NodeKind::Prefix {
            continue;
        }
        // The operator token must be `&`.
        let Some(op) = children.iter().copied().find(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "&"
        }) else {
            continue;
        };
        // The operand is the next non-trivia child; `mut` after the `&` is
        // the mutable borrow, which is always written (D256).
        let Some(operand) = children
            .iter()
            .copied()
            .skip_while(|&c| c != op)
            .skip(1)
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
        else {
            continue;
        };
        if text(&tree.node(operand).range) == "mut" {
            continue;
        }
        // Drop the `&` and, when the gap between it and the operand is
        // whitespace-only (one line, no comment), the gap too. A comment or
        // a line break in the gap keeps its bytes. Note: the whitespace
        // between `&` and the operand is a Trivia child *inside* the
        // operand's node, so the operand's range starts at the whitespace —
        // the effective start is the operand's first non-trivia child's
        // start (`& order` must become `order`, never leave ` order`).
        let op_range = tree.node(op).range.clone();
        let operand_start = tree
            .child_ids(operand)
            .iter()
            .copied()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .map(|c| tree.node(c).range.start)
            .unwrap_or(tree.node(operand).range.start);
        let mut end = op_range.end;
        if source[op_range.end..operand_start]
            .chars()
            .all(|c| c == ' ' || c == '\t')
        {
            end = operand_start;
        }
        edits.push((op_range.start, end, ""));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: `Box::new` around a recursive enum's payload is removed
/// (D278). A recursive enum writes its allocation once, in the
/// declaration: a payload declared `Box<Expr>` is built as
/// `.Add left right` with no `Box::new` (D77's amendment). The guard is
/// file-local, like `variant_path_removal`'s: the file must declare a
/// recursive enum — an `EnumItem` whose `EnumVariant` carries the tokens
/// `Box`, `<`, the enum's own name, `>` in a row (D182 payloads are flat
/// tokens inside the `EnumVariant`, no `Type` node) — and then every
/// `Box::new` call in the file loses its `Box::new`, because the
/// formatter cannot see which values are payloads (the D256 precedent:
/// the rule is syntactic). A comment or a line break in the gap between
/// `new` and the argument keeps the author's spelling (the rewrite would
/// eat it). // DESIGN-Q: once the file declares a recursive enum, does a
/// `Box::new` around a value that is *not* a payload (a std `Box` for
/// another type) keep its spelling? The formatter cannot see types, so
/// this pass removes every `Box::new` in the file; the D256 precedent (a
/// syntactic guard) is the basis.
/// The pass runs after `call_spacing` (so a touching
/// `Box::new(x)` is already the juxtaposed `Box::new x`) and after
/// `call_borrow_removal` (so `Box::new &x` is already `Box::new x`),
/// and before `atom_paren_removal`, so `Box::new (5)` becomes `(5)` and
/// then `5` (D210: parens around an atom go).
pub(super) fn box_new_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];

    // Pass 1: does the file declare a recursive enum? An enum's name is
    // the token after the `enum` keyword; a variant is recursive when its
    // payload tokens hold `Box`, `<`, that name, `>` in a row.
    let mut recursive = false;
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::EnumItem {
            continue;
        }
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        let Some(&name_id) = tokens.get(1) else {
            continue;
        };
        let name = text(&tree.node(name_id).range).to_string();
        let mut vstack: Vec<u32> = vec![id];
        while let Some(vid) = vstack.pop() {
            let vchildren = tree.child_ids(vid).to_vec();
            vstack.extend(vchildren.iter().copied());
            if tree.node(vid).kind != NodeKind::EnumVariant {
                continue;
            }
            let vtokens: Vec<String> = vchildren
                .iter()
                .copied()
                .filter(|&c| tree.node(c).kind == NodeKind::Token)
                .map(|c| text(&tree.node(c).range).to_string())
                .collect();
            for window in vtokens.windows(4) {
                if window[0] == "Box"
                    && window[1] == "<"
                    && window[2] == name
                    && window[3] == ">"
                {
                    recursive = true;
                }
            }
        }
    }
    if !recursive {
        return source.to_string();
    }

    // Pass 2: every `Box::new` Path whose next non-trivia sibling is an
    // `Arg` loses the `Box::new` (and the whitespace-only gap before the
    // argument). The argument's effective start is its first non-trivia
    // child (the `Arg` range starts at its leading
    // trivia).
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if parent != u32::MAX {
            parent_of[id as usize] = parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::Path {
            continue;
        }
        // Exactly the three tokens `Box`, `::`, `new` and no other
        // non-trivia child: a generics list or a member chain keeps the
        // author's spelling (the same guard as `variant_path_removal`).
        let sig: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if sig.len() != 3
            || !sig.iter().all(|&c| tree.node(c).kind == NodeKind::Token)
            || text(&tree.node(sig[0]).range) != "Box"
            || text(&tree.node(sig[1]).range) != "::"
            || text(&tree.node(sig[2]).range) != "new"
        {
            continue;
        }
        // The argument is the next non-trivia sibling of the Path.
        let parent = parent_of[id as usize];
        if parent == u32::MAX {
            continue;
        }
        let siblings = tree.child_ids(parent).to_vec();
        let Some(pos) = siblings.iter().position(|&c| c == id) else {
            continue;
        };
        let Some(arg) = siblings[pos + 1..]
            .iter()
            .copied()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .filter(|&c| tree.node(c).kind == NodeKind::Arg)
        else {
            continue;
        };
        let Some(content) = tree
            .child_ids(arg)
            .iter()
            .copied()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
        else {
            continue;
        };
        let content_start = tree.node(content).range.start;
        // The gap between `new` and the argument is whitespace on one
        // line; a comment or a line break keeps the author's spelling.
        let gap = &source[tree.node(sig[2]).range.end..content_start];
        if !gap.chars().all(|c| c == ' ' || c == '\t') {
            continue;
        }
        edits.push((tree.node(id).range.start, content_start, ""));
    }

    apply_edits(source, dedupe_by_range(edits))
}

/// Pass 0: parentheses around an atom are removed (D210: "parentheses
/// around an atom" is `non-canonical`): `let n = (42)` becomes
/// `let n = 42`, `(a.b)` becomes `a.b` and `(pool.share())` becomes
/// `pool.share()`.
///
/// The atom shape is the one `call_spacing` already owns for a
/// parenthesised argument: a single non-trivia child that is a `Path`
/// starting with a name token and carrying no struct literal, or a
/// literal token. A juxtaposed call inside the parens (`(foo x)`,
/// `(Time::now ())`) has two children — the callee `Path` and its `Arg` —
/// so it keeps them, as does every non-atom (`(-1)`, `(w + 1)`), empty
/// `()` (D298) and `(+)`.
///
/// Callee position keeps the parens too (D210: `(self.on_click) event`
/// calls the closure in the field, and without the parens the dot would
/// bind `on_click` as a method call). The guard is syntactic: the
/// `Parens` sits inside a `Path` whose siblings include an `Arg` (the
/// juxtaposed argument). The two gaps around the atom must hold only
/// whitespace, so a comment inside the parens keeps them (the deletion
/// would eat the comment).
pub(super) fn atom_paren_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    // Parent of every node, for the callee-position guard.
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if parent != u32::MAX {
            parent_of[id as usize] = parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }

    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::Parens {
            continue;
        }
        let open = children.iter().position(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "("
        });
        let close = children.iter().rposition(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == ")"
        });
        let (Some(open), Some(close)) = (open, close) else {
            continue;
        };
        let open_node = tree.node(children[open]);
        let close_node = tree.node(children[close]);
        let content: Vec<u32> = children[open + 1..close]
            .iter()
            .copied()
            .filter(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .collect();
        if content.len() != 1 {
            continue;
        }
        let atom = content[0];
        let child = tree.node(atom);
        // The atom check: a `Path` starting with a name token and no
        // struct literal, or a literal token (the same predicate
        // `call_spacing` applies to a parenthesised argument).
        let is_atom = if child.kind == NodeKind::Path {
            let mut first = None;
            let mut has_struct_lit = false;
            for &c in tree.child_ids(atom) {
                let kind = tree.node(c).kind;
                if matches!(kind, NodeKind::Trivia(_)) {
                    continue;
                }
                if first.is_none() {
                    first = Some(kind);
                }
                if kind == NodeKind::StructLit {
                    has_struct_lit = true;
                }
            }
            first == Some(NodeKind::Token) && !has_struct_lit
        } else if child.kind == NodeKind::Token {
            let t = text(&child.range);
            t.starts_with('"')
                || t.starts_with('\'')
                || t.starts_with(|c: char| c.is_ascii_digit())
                || t.starts_with("b\"")
                || t == "true"
                || t == "false"
        } else {
            false
        };
        if !is_atom {
            continue;
        }
        // Callee position keeps the parens: a `Path` that holds the
        // `Parens` has a sibling `Arg` (D210's `(self.on_click) event` —
        // the parser wraps the parens in a `Path`, and the juxtaposed
        // argument is a sibling of that wrapper). The `Parens` itself may
        // also sit beside an `Arg` when its parent is not a `Path`.
        let parent = parent_of[id as usize];
        let has_arg_sibling = |node: u32| {
            let p = parent_of[node as usize];
            p != u32::MAX
                && tree
                    .child_ids(p)
                    .iter()
                    .any(|&c| c != node && tree.node(c).kind == NodeKind::Arg)
        };
        if (parent != u32::MAX && tree.node(parent).kind == NodeKind::Path
            && has_arg_sibling(parent))
            || has_arg_sibling(id)
        {
            continue;
        }
        // Whitespace-only gaps around the atom: a comment in either gap
        // keeps the parens (the deletion would eat the comment).
        let atom_node = tree.node(atom);
        let left = &tree.source[open_node.range.end..atom_node.range.start];
        let right = &tree.source[atom_node.range.end..close_node.range.start];
        let whitespace = |s: &str| s.chars().all(|c| c == ' ' || c == '\t' || c == '\n');
        if !whitespace(left) || !whitespace(right) {
            continue;
        }
        edits.push((open_node.range.start, atom_node.range.start, ""));
        edits.push((atom_node.range.end, close_node.range.end, ""));
    }

    apply_edits(source, edits)
}

/// Pass 0: `.iter()` removal (D264, D80/D275). Collections offer every
/// iterator method directly, so `.iter()` before them is
/// non-canonical — `orders.iter().map(f)` becomes `orders.map(f)` — and
/// `for … in` already borrows its place, so `.iter()` before a `for`
/// collection comes off too: `for x in xs.iter()` becomes `for x in xs`.
///
/// The method-call shape carries both cases: a `Member` node holds the
/// `.` and the name token, and a touching `()` opens an `Arg` inside that
/// `Member`. The pass removes the whole `.iter()` when
/// - the next token after the `()` is a `.` (the chain continues with an
///   iterator method, D264), or
/// - the `.iter()` call is the last element of a `Path` that is a direct
///   child of a `ForStmt` (the `for`'s collection, D80/D275).
///
/// A bare `xs.iter()` bound to a name or used as a value elsewhere stays
/// as the author wrote it: the docs only spell the two removals above
/// (D264: "writing `.iter()` before them is non-canonical"; D80/D275 list
/// `for`). `.iter_mut()` before `for` is its own rewrite below; `.into_iter()`
/// before `for` is still unowned (D275 implies `move place`, since a call
/// result is consumed and `move place` consumes — the docs' machine-rewrite
/// list only names `iter`/`iter_mut`, so it waits for its session).
pub(super) fn iter_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    // Parent of every node, for the `for`-collection shape check.
    let mut parent_of: Vec<u32> = vec![u32::MAX; tree.nodes.len()];
    let mut stack: Vec<(u32, u32)> = vec![(tree.root, u32::MAX)];
    while let Some((id, parent)) = stack.pop() {
        if parent != u32::MAX {
            parent_of[id as usize] = parent;
        }
        for &c in tree.child_ids(id) {
            stack.push((c, id));
        }
    }

    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::Member {
            continue;
        }
        let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
        // The member's tokens: `.` then the name `iter`.
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if tokens.len() < 2
            || text(&tree.node(tokens[0]).range) != "."
            || text(&tree.node(tokens[1]).range) != "iter"
        {
            continue;
        }
        // The empty `()` argument list inside the member.
        let Some(&arg) = children.iter().find(|&&c| tree.node(c).kind == NodeKind::Arg) else {
            continue;
        };
        let arg_children = tree.child_ids(arg).to_vec();
        let has_open = arg_children.iter().any(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "("
        });
        let only_parens = arg_children.iter().all(|&c| {
            let child = tree.node(c);
            matches!(child.kind, NodeKind::Trivia(_))
                || (child.kind == NodeKind::Token
                    && (text(&child.range) == "(" || text(&child.range) == ")"))
        });
        if !has_open || !only_parens {
            continue;
        }
        let close = arg_children.iter().rev().find(|&&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == ")"
        });
        let Some(close) = close else { continue }; // unbalanced soup
        let close = tree.node(*close);

        // Case 1: the chain continues with an iterator method — the next
        // token after the `()` is a `.` (chains may cross lines).
        let chain_continues = source[close.range.end..]
            .chars()
            .find(|c| !c.is_whitespace())
            == Some('.');

        // Case 2: the `.iter()` call is the whole `for` collection — the
        // member is the last non-trivia child of its `Path`, and that
        // `Path` is a direct child of a `ForStmt`.
        let mut for_collection = false;
        let parent = parent_of[id as usize];
        if parent != u32::MAX && tree.node(parent).kind == NodeKind::Path {
            let last = tree
                .child_ids(parent)
                .iter()
                .copied()
                .rev()
                .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
            for_collection = last == Some(id)
                && parent_of[parent as usize] != u32::MAX
                && tree.node(parent_of[parent as usize]).kind == NodeKind::ForStmt;
        }

        if chain_continues || for_collection {
            edits.push((tree.node(tokens[0]).range.start, close.range.end, ""));
        }
    }

    apply_edits(source, edits)
}

/// `.iter_mut()` before a `for` collection (D275).
///
/// `for x in xs` borrows the place, `for x in &mut xs` borrows it mutably,
/// so `.iter_mut()` before a `for` collection becomes `&mut place`:
/// `for item in items.iter_mut()` → `for item in &mut items`. The pass
/// removes the whole `.iter_mut()` (the `.` token, the name token and the
/// empty `()` argument list — the same shape `iter_removal` checks) and
/// inserts `&mut ` touching the place's first token, so `&mut cart.items`
/// keeps one touching spelling.
///
/// Only the `for`-collection spelling is canonical: the docs' machine list
/// says "`.iter_mut()` before `for` becomes `&mut place`" and gives no
/// chain case (unlike `.iter()`, D264), so `xs.iter_mut().map(f)` and a
/// bare `xs.iter_mut()` keep their spelling.
pub(super) fn iter_mut_removal(source: &str) -> String {
    member_call_removal(source, "iter_mut", "&mut ")
}

/// `.into_iter()` before a `for` collection (D275).
///
/// `move place` consumes the place, so `.into_iter()` before a `for`
/// collection becomes `move place`: `for item in orders.into_iter()` →
/// `for item in move orders`. Same shape and the same `for`-only
/// restriction as `iter_mut_removal` — the machine list gives `.into_iter()`
/// only the `for` case, so `orders.into_iter().map(f)` and a bare
/// `orders.into_iter()` keep their spelling.
pub(super) fn into_iter_removal(source: &str) -> String {
    member_call_removal(source, "into_iter", "move ")
}

/// The shared walk for the two `for`-collection member removals (D275): a
/// `Member` named `method` whose only argument is an empty `()` and which is
/// the last non-trivia child of a `Path` that is a direct child of a
/// `ForStmt` gets the `.method()` removed and `insert` put touching the
/// place's first token.
pub(super) fn member_call_removal(source: &str, method: &str, insert: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;

    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        let node = tree.node(id);
        if node.kind != NodeKind::Member {
            continue;
        }
        let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
        let tokens: Vec<u32> = children
            .iter()
            .copied()
            .filter(|&c| tree.node(c).kind == NodeKind::Token)
            .collect();
        if tokens.len() < 2
            || text(&tree.node(tokens[0]).range) != "."
            || text(&tree.node(tokens[1]).range) != method
        {
            continue;
        }
        let Some(&arg) = children.iter().find(|&&c| tree.node(c).kind == NodeKind::Arg) else {
            continue;
        };
        let arg_children = tree.child_ids(arg).to_vec();
        let has_open = arg_children.iter().any(|&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == "("
        });
        let only_parens = arg_children.iter().all(|&c| {
            let child = tree.node(c);
            matches!(child.kind, NodeKind::Trivia(_))
                || (child.kind == NodeKind::Token
                    && (text(&child.range) == "(" || text(&child.range) == ")"))
        });
        if !has_open || !only_parens {
            continue;
        }
        let close = arg_children.iter().rev().find(|&&c| {
            let child = tree.node(c);
            child.kind == NodeKind::Token && text(&child.range) == ")"
        });
        let Some(close) = close else { continue }; // unbalanced soup
        let close = tree.node(*close);

        // The member is the last non-trivia child of a `Path` that is a
        // direct child of a `ForStmt` (the `for`'s collection, D275).
        let parent = parent_of_node(tree, id);
        if parent == u32::MAX || tree.node(parent).kind != NodeKind::Path {
            continue;
        }
        let path_children = tree.child_ids(parent).to_vec();
        let last = path_children
            .iter()
            .copied()
            .rev()
            .find(|&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)));
        let grandparent = parent_of_node(tree, parent);
        let is_for_collection = last == Some(id)
            && grandparent != u32::MAX
            && tree.node(grandparent).kind == NodeKind::ForStmt;
        if !is_for_collection {
            continue;
        }

        // The place's first token: the insert point for `insert`.
        let Some(&place) = path_children.iter().find(|&&c| tree.node(c).kind == NodeKind::Token)
        else {
            continue; // no real tokens (soup)
        };
        let place_start = tree.node(place).range.start;

        edits.push((place_start, place_start, insert));
        edits.push((tree.node(tokens[0]).range.start, close.range.end, ""));
    }

    apply_edits(source, edits)
}

/// `match &x` becomes `match x` (D275/D78). A place
/// after `match` is borrowed, so the shared borrow `&` is redundant; `&mut`
/// (the mutable borrow) and `move` (the consume) are the canonical spellings
/// and stay. When the first non-trivia child after the `match` token of a
/// `MatchExpr` is a `Prefix` whose operator token is `&` not followed by
/// `mut`, the `&` token and the same-line gap between it and the operand are
/// removed (`match &x` becomes `match x`, never `match  x`). A nested
/// `&&x` loses its outer `&` in this pass and its inner one in the next
/// format round, so the result is idempotent. The rewrite is a token-range
/// edit, so it works on broken code too.
pub(super) fn match_borrow_removal(source: &str) -> String {
    let parse = crate::parse(source);
    let tree = &parse.tree;
    let text = |r: &std::ops::Range<usize>| &tree.source[r.clone()];
    let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
    let mut stack: Vec<u32> = vec![tree.root];
    while let Some(id) = stack.pop() {
        let children = tree.child_ids(id).to_vec();
        stack.extend(children.iter().copied());
        if tree.node(id).kind != NodeKind::MatchExpr {
            continue;
        }
        // The scrutinee: the first non-trivia child after the `match` token.
        let mut seen_match = false;
        let mut scrutinee = None;
        for &c in &children {
            let child = tree.node(c);
            if child.kind == NodeKind::Token {
                if text(&child.range) == "match" {
                    seen_match = true;
                } else if seen_match {
                    break;
                }
            } else if seen_match && !matches!(child.kind, NodeKind::Trivia(_)) {
                scrutinee = Some(c);
                break;
            }
        }
        let Some(scrutinee) = scrutinee else { continue };
        if tree.node(scrutinee).kind != NodeKind::Prefix {
            continue; // no `&` at all (`match x`, `match move x`, …)
        }
        let pre_children = tree.child_ids(scrutinee).to_vec();
        let Some(amp_idx) = pre_children
            .iter()
            .position(|&c| {
                let child = tree.node(c);
                child.kind == NodeKind::Token && text(&child.range) == "&"
            })
        else {
            continue; // a `*`, `-` or `!` prefix, not a borrow
        };
        // `&mut place` borrows the place mutably (D275): the `mut` stays.
        let mut_kept = pre_children
            .iter()
            .skip(amp_idx + 1)
            .find_map(|&c| {
                let child = tree.node(c);
                if matches!(child.kind, NodeKind::Trivia(_)) {
                    None
                } else if child.kind == NodeKind::Token && text(&child.range) == "mut" {
                    Some(true)
                } else {
                    Some(false)
                }
            })
            .unwrap_or(false);
        if mut_kept {
            continue;
        }
        // Remove the `&` and the same-line gap between it and the operand,
        // keeping the gap between `match` and `&` (which becomes the one
        // space before the operand).
        let operand = pre_children
            .iter()
            .skip(amp_idx + 1)
            .find(|&&c| !matches!(tree.node(c).kind, NodeKind::Trivia(_)))
            .copied();
        let amp = pre_children[amp_idx];
        let mut end = tree.node(amp).range.end;
        if let Some(operand) = operand {
            let gap = &tree.source[tree.node(amp).range.end..tree.node(operand).range.start];
            if gap.chars().all(|c| c == ' ' || c == '\t') {
                end = tree.node(operand).range.start;
            }
        }
        edits.push((tree.node(amp).range.start, end, ""));
    }
    apply_edits(source, dedupe_by_range(edits))
}
