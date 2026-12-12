//! The layout pass (D204): physical lines become a token stream with
//! NEWLINE, INDENT and DEDENT events.
//!
//! The rules, from the grammar review:
//!
//! * A line that ends with `=`, `->`, `then`, `else`, `with` or `in` opens a
//!   block when the next line is deeper.
//! * A `for`, `while`, `par for`, `impl`, `trait`, `struct` or `enum` line
//!   opens a block when the next line is deeper — unless it ends with a
//!   binary operator, in which case it continues (a loop header is one
//!   logical line, P2). `select` is an ident, not a keyword, but counts as
//!   such a header (its arms indent below it).
//! * A line ending with `function` opens a block: its `| …` arms sit one
//!   per line, indented (task 12, session 2).
//! * Any other deeper line continues the line above, so a long juxtaposed
//!   call can be broken across lines.
//! * A line starting with `(` or `.Variant` never attaches to the line above.
//! * A line at the same indentation starts a new statement — except a line
//!   starting with `.method`, which continues the chain above.
//! * Inside brackets, newlines never end a line.

use crate::lexer::{Keyword, Lexed, Punct, Token, TokenKind};

/// What a layout event is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// A real token; `Event::token` indexes into `Lexed::tokens`.
    Token,
    /// End of a logical line.
    Newline,
    /// A block opens at `Event::column`.
    Indent,
    /// A block closes at `Event::column`.
    Dedent,
}

/// One layout event.
#[derive(Debug, Clone, Copy)]
pub struct Event {
    pub kind: EventKind,
    /// Token index for `EventKind::Token`; `NO_TOKEN` otherwise.
    pub token: u32,
    /// The indentation column, for Newline, Indent and Dedent.
    pub column: u32,
}

/// No token index.
pub const NO_TOKEN: u32 = u32::MAX;

/// A layout error: indentation that matches no open block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutError {
    /// Byte range of the first token of the offending line.
    pub range: std::ops::Range<usize>,
    pub message: String,
}

/// The layouted token stream.
#[derive(Debug)]
pub struct Layouted {
    pub events: Vec<Event>,
    pub errors: Vec<LayoutError>,
}

/// Layout `lexed`.
pub fn layout(lexed: &Lexed) -> Layouted {
    Layout::new(lexed).run()
}

/// A run of tokens on one physical line.
#[derive(Debug, Clone, Copy)]
struct Line {
    /// Index of the first token in `Lexed::tokens`.
    first: u32,
    /// One past the index of the last token.
    end: u32,
    /// Indentation column of the first token.
    indent: u32,
}

impl Line {
    fn last(&self) -> u32 {
        self.end - 1
    }
}

struct Layout<'a> {
    lexed: &'a Lexed,
    events: Vec<Event>,
    errors: Vec<LayoutError>,
    /// Open block indentations; the first entry is always 0.
    stack: Vec<u32>,
    /// Bracket depth at the end of the line being processed.
    depth: u32,
    /// True when the line above is a header that ended with a binary
    /// operator and was continued by a deeper line. The next line starts
    /// the body, so it opens a block.
    header_pending: bool,
}

impl<'a> Layout<'a> {
    fn new(lexed: &'a Lexed) -> Layout<'a> {
        Layout {
            lexed,
            events: Vec::new(),
            errors: Vec::new(),
            stack: vec![0],
            depth: 0,
            header_pending: false,
        }
    }

    fn run(mut self) -> Layouted {
        let lines = self.group_lines();
        for (index, line) in lines.iter().enumerate() {
            if index == 0 {
                self.open_first(line);
            } else {
                self.boundary(&lines[index - 1], line);
            }
            self.emit_tokens(line);
            self.depth = self.bracket_depth(line);
        }
        // Close every open block at end of file. The DEDENTs are the last
        // events; a file that ends inside a block gets no trailing NEWLINE.
        let mut had_blocks = false;
        while self.stack.len() > 1 {
            had_blocks = true;
            let column = self.stack.pop().unwrap();
            self.push_event(EventKind::Dedent, NO_TOKEN, column);
        }
        if !had_blocks
            && self
                .events
                .last()
                .is_some_and(|e| e.kind != EventKind::Newline)
        {
            let column = lines.last().map(|l| l.indent).unwrap_or(0);
            self.push_event(EventKind::Newline, NO_TOKEN, column);
        }
        Layouted {
            events: self.events,
            errors: self.errors,
        }
    }

    /// Group tokens into physical lines. Comment-only lines have no tokens
    /// and drop out; a multi-line token keeps the lines it spans together.
    fn group_lines(&self) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        for (index, token) in self.lexed.tokens.iter().enumerate() {
            let index = index as u32;
            match lines.last_mut() {
                Some(line) if token.line == self.lexed.tokens[line.first as usize].line => {
                    line.end = index + 1;
                }
                _ => lines.push(Line {
                    first: index,
                    end: index + 1,
                    indent: self.lexed.line_indent(token),
                }),
            }
        }
        lines
    }

    fn open_first(&mut self, line: &Line) {
        if line.indent > 0 {
            self.stack.push(line.indent);
            self.push_event(EventKind::Indent, NO_TOKEN, line.indent);
        }
    }

    /// Decide what happens between two consecutive lines, then emit events.
    fn boundary(&mut self, prev: &Line, line: &Line) {
        let prev_tokens = &self.lexed.tokens[prev.first as usize..prev.end as usize];
        let prev_last = &self.lexed.tokens[prev.last() as usize];

        // Inside brackets, or after a multi-line token: the line continues.
        // Two exceptions (D204):
        // - a line that opens a block (`=`, `->`, `then`, `else`, `with`,
        //   `in`, or a loop/item header) still opens one when the next line
        //   is deeper — that is how an indented closure body (`await
        //   task::scope (fun tasks ->`) and a loop body inside a call's
        //   parens stay blocks;
        // - a line that dedents and closes every open bracket ends the
        //   logical line, so NEWLINE and DEDENTs fire as usual (the `)`
        //   of `db.transaction(fun tx -> …\n)?`).
        if self.depth > 0 || prev_last.multiline {
            if !prev_last.multiline && line.indent > prev.indent
                && self.opens_block(prev_tokens)
            {
                self.reindent(prev, line, true);
            } else if line.indent < prev.indent && self.closes_brackets(line) {
                // A closer line that dedents ends the logical line: emit
                // NEWLINE and the DEDENTs. When no block is open (the
                // brackets suppressed every INDENT), the `)` simply belongs
                // to the logical line above and no event fires; its NEWLINE
                // comes at the end, from the next boundary or end of file.
                if self.stack.len() > 1 && line.indent < *self.stack.last().unwrap() {
                    self.reindent(prev, line, false);
                }
            } else if line.indent == prev.indent && !self.starts_chain(line) {
                // A line at the same depth starts a new statement (the
                // layout rule), even inside brackets: without this, the
                // `move fun …` after `let mut crab = Crab { … }` in the
                // Ponko example became a juxtaposed argument of the let.
                self.push_event(EventKind::Newline, NO_TOKEN, prev.indent);
            }
            return;
        }

        if self.header_pending {
            // The header ended with a binary operator and its deeper line
            // continued it; this line starts the body, so it opens a block.
            self.header_pending = false;
            self.reindent(prev, line, true);
            return;
        }
        if line.indent > prev.indent {
            // A deeper line opens a block, stands alone, or continues.
            if self.opens_block(prev_tokens) {
                self.reindent(prev, line, true);
            } else if self.is_header(&prev_tokens[0]) && ends_with_binop(prev_tokens) {
                // A header that ends with a binary operator: this deeper
                // line continues the header; the line after it starts the
                // body (D204: the loop header is one logical line).
                self.header_pending = true;
            } else if self.starts_standalone(line) {
                // A new statement, never a block and never an attachment.
                self.push_event(EventKind::Newline, NO_TOKEN, prev.indent);
            }
            // Otherwise it continues the line above: no event at all.
        } else if line.indent == prev.indent {
            if self.starts_chain(line) {
                // `.method` at the start of a line continues the chain above.
                return;
            }
            self.push_event(EventKind::Newline, NO_TOKEN, prev.indent);
        } else {
            self.reindent(prev, line, false);
        }
    }

    /// Emit NEWLINE, then DEDENTs down to the line's indentation, then INDENT
    /// if the line opens a new block. A line that does not open a block must
    /// dedent onto an open block's indentation; anything else is an error.
    ///
    /// Every logical line ends with NEWLINE, then any DEDENTs (Python's
    /// tokenizer rule, decided by the owner — see task 7b in `TODO.md`),
    /// also when only an inner block closes.
    fn reindent(&mut self, prev: &Line, line: &Line, opens: bool) {
        let mut closed: Vec<u32> = Vec::new();
        while self.stack.len() > 1 && line.indent < *self.stack.last().unwrap() {
            closed.push(self.stack.pop().unwrap());
        }
        self.push_event(EventKind::Newline, NO_TOKEN, prev.indent);
        for column in closed {
            self.push_event(EventKind::Dedent, NO_TOKEN, column);
        }
        let top = *self.stack.last().unwrap();
        if line.indent > top {
            if opens {
                self.stack.push(line.indent);
                self.push_event(EventKind::Indent, NO_TOKEN, line.indent);
            } else {
                let token = &self.lexed.tokens[line.first as usize];
                self.errors.push(LayoutError {
                    range: token.range.clone(),
                    message: format!(
                        "inconsistent indentation: {} does not match any open block",
                        line.indent
                    ),
                });
            }
        }
    }

    fn emit_tokens(&mut self, line: &Line) {
        for index in line.first..line.end {
            self.push_event(EventKind::Token, index, line.indent);
        }
    }

    /// Bracket depth after a line's tokens.
    fn bracket_depth(&self, line: &Line) -> u32 {
        let mut depth = self.depth;
        for index in line.first..line.end {
            match self.lexed.tokens[index as usize].kind {
                TokenKind::Punct(Punct::LParen)
                | TokenKind::Punct(Punct::LBracket)
                | TokenKind::Punct(Punct::LBrace) => depth += 1,
                TokenKind::Punct(Punct::RParen)
                | TokenKind::Punct(Punct::RBracket)
                | TokenKind::Punct(Punct::RBrace) => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        depth
    }

    /// Does this line close every bracket the previous line left open?
    fn closes_brackets(&self, line: &Line) -> bool {
        self.bracket_depth(line) == 0
    }

    fn push_event(&mut self, kind: EventKind, token: u32, column: u32) {
        self.events.push(Event { kind, token, column });
    }
}

impl<'a> Layout<'a> {
    /// Does the previous line open a block? A line ending with `=`, `->`,
    /// `then`, `else`, `with` or `in`, or a header line that does not end
    /// with a binary operator.
    fn opens_block(&self, tokens: &[Token]) -> bool {
        let prev_last = tokens.last().unwrap();
        match prev_last.kind {
            TokenKind::Punct(Punct::Assign) | TokenKind::Punct(Punct::Arrow) => true,
            // `function` takes indented `| …` arms like `fun … ->` takes an
            // indented body, so it opens a block too.
            TokenKind::Keyword(Keyword::Function) => true,
            TokenKind::Keyword(
                Keyword::Then | Keyword::Else | Keyword::With | Keyword::In,
            ) => true,
            _ => self.is_header(&tokens[0]) && !ends_with_binop(tokens),
        }
    }

    /// Does the line start a header: `for`, `while`, `par for`, `impl`,
    /// `trait`, `struct`, `enum` or `select`? `select` is an ident, not a
    /// keyword, but its arms are indented below it like a loop's body, so
    /// it is a header for layout (and for the formatter's indentation).
    fn is_header(&self, prev_first: &Token) -> bool {
        matches!(
            prev_first.kind,
            TokenKind::Keyword(
                Keyword::For
                    | Keyword::While
                    | Keyword::Par
                    | Keyword::Impl
                    | Keyword::Trait
                    | Keyword::Struct
                    | Keyword::Enum
            )
        ) || (prev_first.kind == TokenKind::Ident
            && prev_first.text(&self.lexed.source) == "select")
    }

    /// A line starting with `(` or `.Variant` never attaches to the line above.
    fn starts_standalone(&self, line: &Line) -> bool {
        let first = &self.lexed.tokens[line.first as usize];
        if first.kind == TokenKind::Punct(Punct::LParen) {
            return true;
        }
        if first.kind == TokenKind::Punct(Punct::Dot) {
            return self.next_on_line(line).is_some_and(|t| {
                t.kind == TokenKind::Ident
                    && t.range.start == first.range.end
                    && self.lexed.source.as_bytes()[t.range.start].is_ascii_uppercase()
            });
        }
        false
    }

    /// The token after a line's first token, if any.
    fn next_on_line(&self, line: &Line) -> Option<&crate::lexer::Token> {
        self.lexed.tokens.get(line.first as usize + 1)
    }

    /// A line starting with `.method` continues the chain above, even at the
    /// same indentation.
    fn starts_chain(&self, line: &Line) -> bool {
        let first = &self.lexed.tokens[line.first as usize];
        if first.kind != TokenKind::Punct(Punct::Dot) {
            return false;
        }
        self.next_on_line(line).is_some_and(|t| {
            t.kind == TokenKind::Ident
                && t.range.start == first.range.end
                && self.lexed.source.as_bytes()[t.range.start].is_ascii_lowercase()
        })
    }
}

/// Does the line end with a binary operator? Such a line continues when the
/// next line is deeper, which is how a loop header stays one logical line.
/// A trailing `<` or `>` that opens or closes generics in the same line is
/// not a binary operator: `struct Parser<'src>` ends its generics, so the
/// indented lines below it open a block (Ownership and Borrowing fixture).
fn ends_with_binop(tokens: &[Token]) -> bool {
    let last = tokens.last().unwrap();
    if matches!(last.kind, TokenKind::Punct(Punct::Lt) | TokenKind::Punct(Punct::Gt)) {
        // Balanced angles in one line are generics, not comparisons.
        let mut angle = 0i32;
        for token in tokens {
            match token.kind {
                TokenKind::Punct(Punct::Lt) => angle += 1,
                TokenKind::Punct(Punct::Gt) => angle -= 1,
                _ => {}
            }
        }
        if angle == 0 {
            return false;
        }
    }
    matches!(
        last.kind,
        TokenKind::Punct(
            Punct::Plus
                | Punct::Minus
                | Punct::Star
                | Punct::Slash
                | Punct::Percent
                | Punct::StarPercent
                | Punct::PlusPercent
                | Punct::MinusPercent
                | Punct::Caret
                | Punct::ShiftLeft
                | Punct::ShiftRight
                | Punct::PipeArrow
                | Punct::EqEq
                | Punct::NotEq
                | Punct::Lt
                | Punct::LtEq
                | Punct::Gt
                | Punct::GtEq
                | Punct::DoubleAmp
                | Punct::Pipe
                | Punct::Comma
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    fn layout_of(source: &str) -> (Vec<Event>, Vec<LayoutError>) {
        let lexed = lex(source);
        let layouted = layout(&lexed);
        (layouted.events, layouted.errors)
    }

    fn shapes(events: &[Event]) -> Vec<&'static str> {
        events
            .iter()
            .map(|e| match e.kind {
                EventKind::Token => "T",
                EventKind::Newline => "NL",
                EventKind::Indent => "IND",
                EventKind::Dedent => "DED",
            })
            .collect()
    }

    #[test]
    fn flat_file() {
        let (events, errors) = layout_of("a\nb\n");
        assert!(errors.is_empty());
        // One NEWLINE per logical line, including the last.
        assert_eq!(shapes(&events), vec!["T", "NL", "T", "NL"]);
    }

    #[test]
    fn deeper_line_continues_the_call() {
        // `add_tax price` / `0.25` is one call, not a block.
        let (events, _) = layout_of("let x = add_tax price\n  0.25\n");
        assert_eq!(shapes(&events), vec!["T", "T", "T", "T", "T", "T", "NL"]);
    }

    #[test]
    fn trailing_opener_opens_a_block() {
        let (events, _) = layout_of("let f x =\n  x + 1\n");
        assert_eq!(
            shapes(&events),
            vec!["T", "T", "T", "T", "NL", "IND", "T", "T", "T", "DED"]
        );
    }

    #[test]
    fn loop_header_takes_the_deeper_line_as_body() {
        let (events, _) = layout_of("for order in pending\n  ship order\n");
        assert_eq!(
            shapes(&events),
            vec!["T", "T", "T", "T", "NL", "IND", "T", "T", "DED"]
        );
    }

    #[test]
    fn header_continues_only_after_a_trailing_operator() {
        // `for x in a +` / `b` is one header; the next deeper line is the body.
        let (events, _) = layout_of("for x in a +\n  b\n  body()\n");
        assert_eq!(
            shapes(&events),
            vec!["T", "T", "T", "T", "T", "T", "NL", "IND", "T", "T", "T", "DED"]
        );
    }

    #[test]
    fn brackets_swallow_newlines() {
        let (events, _) = layout_of("f(a,\n  b)\ng\n");
        assert_eq!(shapes(&events), vec!["T", "T", "T", "T", "T", "T", "NL", "T", "NL"]);
    }

    #[test]
    fn parens_never_attach() {
        let (events, _) = layout_of("let x = f a\n  (g b)\n");
        assert_eq!(shapes(&events), vec!["T", "T", "T", "T", "T", "NL", "T", "T", "T", "T", "NL"]);
    }

    #[test]
    fn chain_lines_continue_at_the_same_indent() {
        let (events, _) = layout_of("let x = orders\n  .filter(f)\n  .map(g)\n");
        // `let x = orders` (4) + `.filter(f)` (5) + `.map(g)` (5) = 14 tokens,
        // one logical line (D204: `.method` lines continue the chain).
        let mut expected = vec!["T"; 14];
        expected.push("NL");
        assert_eq!(shapes(&events), expected);
    }

    #[test]
    fn else_lines_up_with_if() {
        let (events, _) = layout_of("if x then\n  a\nelse\n  b\n");
        assert_eq!(
            shapes(&events),
            vec!["T", "T", "T", "NL", "IND", "T", "NL", "DED", "T", "NL", "IND", "T", "DED"]
        );
    }

    #[test]
    fn inconsistent_indent_is_an_error() {
        let (_, errors) = layout_of("if x then\n  a\n b\n");
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn blocks_close_at_eof() {
        let (events, _) = layout_of("let f x =\n  x\n");
        assert_eq!(events.last().unwrap().kind, EventKind::Dedent);
    }

    #[test]
    fn nested_blocks() {
        let (events, _) = layout_of("let f x =\n  let y =\n    x\n  y\n");
        // Task 7b in TODO.md: every logical line ends with NEWLINE, then any
        // DEDENTs (Python's rule), also when only an inner block closes.
        assert_eq!(
            shapes(&events),
            vec![
                "T", "T", "T", "T", "NL", "IND", "T", "T", "T", "NL", "IND", "T", "NL",
                "DED", "T", "DED",
            ]
        );
    }

    #[test]
    fn comment_only_lines_do_not_affect_layout() {
        let (events, _) = layout_of("a\n// hi\nb\n");
        assert_eq!(shapes(&events), vec!["T", "NL", "T", "NL"]);
    }

    #[test]
    fn match_arms_open_a_block() {
        let (events, _) = layout_of("match x with\n  | A -> 1\n  | B -> 2\n");
        // `match x with` (3), then each arm is 4 tokens (`|`, `A`, `->`, `1`).
        assert_eq!(
            shapes(&events),
            vec!["T", "T", "T", "NL", "IND", "T", "T", "T", "T", "NL", "T", "T", "T", "T", "DED"]
        );
    }
}
