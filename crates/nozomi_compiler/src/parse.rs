//! Source text to the AST.
//!
//! The tokens come from `nozomi_syntax`'s lexer. The layout pass here is
//! the compiler's own: it turns physical lines into NEWLINE, INDENT and
//! DEDENT the way the syntax sketch's "The Layout Rule" says, including a
//! leading `.method` line after a closed block (D311, D335).

use crate::ast::*;
use nozomi_syntax::lexer::{self, Keyword, Punct, TokenKind};

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub span: Span,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum K {
    Ident,
    Lit,
    Lifetime,
    Kw(Keyword),
    P(Punct),
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone)]
struct Tok {
    kind: K,
    span: Span,
    /// The first token on its physical line.
    first_on_line: bool,
    /// No gap between this token and the previous one.
    touches: bool,
}

// ------------------------------------------------------------- layout

fn opens_block_at_end(kind: K, text: &str) -> bool {
    matches!(
        kind,
        K::P(Punct::Assign)
            | K::P(Punct::Arrow)
            | K::Kw(Keyword::Then)
            | K::Kw(Keyword::Else)
            | K::Kw(Keyword::With)
            | K::Kw(Keyword::In)
            | K::Kw(Keyword::Unsafe)
            | K::Kw(Keyword::Function)
    ) || (kind == K::Ident && text == "do")
}

fn is_header_start(kind: K, text: &str) -> bool {
    matches!(
        kind,
        K::Kw(Keyword::For)
            | K::Kw(Keyword::Par)
            | K::Kw(Keyword::While)
            | K::Kw(Keyword::Impl)
            | K::Kw(Keyword::Trait)
            | K::Kw(Keyword::Struct)
            | K::Kw(Keyword::Enum)
    ) || (kind == K::Ident && text == "select")
        || (kind == K::P(Punct::Hash))
}

fn is_binop_end(kind: K) -> bool {
    matches!(
        kind,
        K::P(
            Punct::Plus
                | Punct::Minus
                | Punct::Star
                | Punct::Slash
                | Punct::Percent
                | Punct::DoubleAmp
                | Punct::PipeArrow
                | Punct::EqEq
                | Punct::NotEq
                | Punct::LtEq
                | Punct::GtEq
                | Punct::Comma
        )
    ) || kind == K::P(Punct::Pipe)
}

fn token_kind(kind: TokenKind) -> K {
    match kind {
        TokenKind::Ident => K::Ident,
        TokenKind::Literal => K::Lit,
        TokenKind::Lifetime => K::Lifetime,
        TokenKind::Keyword(k) => K::Kw(k),
        TokenKind::Punct(p) => K::P(p),
    }
}

/// Lex and lay out `source`, starting byte offsets at `base`.
fn layout(source: &str, base: usize, errors: &mut Vec<ParseError>) -> Vec<Tok> {
    let lexed = lexer::lex(source);
    for e in &lexed.errors {
        errors.push(ParseError {
            span: e.range.start + base..e.range.end + base,
            message: e.message.clone(),
        });
    }
    let toks = &lexed.tokens;
    let mut out: Vec<Tok> = Vec::new();
    // Blocks: (indent column, bracket depth when opened).
    let mut blocks: Vec<(u32, usize)> = vec![(0, 0)];
    let mut brackets = 0usize;
    let mut line_head: Option<(K, String)> = None; // first token of the logical line
    let mut prev_last: Option<(K, String)> = None; // last token of the previous physical line
    let mut i = 0;
    let mut first_line = true;
    while i < toks.len() {
        // One physical line: tokens i..j.
        let line = toks[i].line;
        let mut j = i;
        while j < toks.len() && toks[j].line == line {
            j += 1;
        }
        let first = &toks[i];
        let col = lexed.line_indent(first);
        let fk = token_kind(first.kind);
        let ftext = first.text(source).to_string();
        if !first_line {
            let (top_col, top_depth) = *blocks.last().unwrap();
            let (pk, ptext) = prev_last.clone().unwrap();
            let head = line_head.clone().unwrap();
            let opener = (opens_block_at_end(pk, &ptext)
                || (is_header_start(head.0, &head.1) && !is_binop_end(pk) && pk != K::P(Punct::Assign)))
                && !(head.0 == K::P(Punct::Hash) && pk == K::P(Punct::RBracket) && false);
            let leading_method = fk == K::P(Punct::Dot)
                && j > i + 1
                && toks[i + 1].kind == TokenKind::Ident
                && toks[i + 1]
                    .text(source)
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_lowercase() || c == '_');
            let closing = matches!(fk, K::P(Punct::RParen | Punct::RBracket | Punct::RBrace));
            if brackets > top_depth && !(opener && col > top_col) {
                // Inside a bracket opened after the current block: closing
                // blocks opened inside it happens below; otherwise continue.
                if col < top_col {
                    unreachable_dedent(&mut out, &mut blocks, col, brackets, first.range.start + base);
                }
            } else if opener && col > top_col && head.0 != K::P(Punct::Hash) {
                blocks.push((col, brackets));
                out.push(virt(K::Indent, first.range.start + base));
                line_head = Some((fk, ftext.clone()));
            } else if head.0 == K::P(Punct::Hash) && opener && col > top_col {
                // `#[attr]` lines never open a block.
                out.push(virt(K::Newline, first.range.start + base));
                line_head = Some((fk, ftext.clone()));
            } else if col > top_col {
                // A deeper line continues the line above.
            } else {
                // Same or shallower: close blocks first.
                let mut closed = false;
                while blocks.len() > 1 && col < blocks.last().unwrap().0 && blocks.last().unwrap().1 >= brackets {
                    if !closed {
                        out.push(virt(K::Newline, first.range.start + base));
                    }
                    blocks.pop();
                    out.push(virt(K::Dedent, first.range.start + base));
                    closed = true;
                }
                let (top_col, top_depth) = *blocks.last().unwrap();
                if brackets > top_depth || closing {
                    // inside a bracket, or a closing bracket line: continues
                } else if col > top_col {
                    // between levels: continues the enclosing line
                } else if leading_method {
                    // `.method` at the block's level continues the chain (D311)
                } else {
                    out.push(virt(K::Newline, first.range.start + base));
                    line_head = Some((fk, ftext.clone()));
                }
            }
        } else {
            line_head = Some((fk, ftext.clone()));
        }
        first_line = false;
        for (n, t) in toks[i..j].iter().enumerate() {
            let k = token_kind(t.kind);
            match k {
                K::P(Punct::LParen | Punct::LBracket | Punct::LBrace) => brackets += 1,
                K::P(Punct::RParen | Punct::RBracket | Punct::RBrace) => {
                    // Close blocks opened inside this bracket.
                    while blocks.len() > 1 && blocks.last().unwrap().1 >= brackets {
                        out.push(virt(K::Newline, t.range.start + base));
                        blocks.pop();
                        out.push(virt(K::Dedent, t.range.start + base));
                    }
                    brackets = brackets.saturating_sub(1);
                }
                _ => {}
            }
            let prev_end = out
                .iter()
                .rev()
                .find(|p| !matches!(p.kind, K::Newline | K::Indent | K::Dedent))
                .map(|p| p.span.end);
            out.push(Tok {
                kind: k,
                span: t.range.start + base..t.range.end + base,
                first_on_line: n == 0,
                touches: prev_end == Some(t.range.start + base) && !t.multiline,
            });
        }
        let last = &toks[j - 1];
        prev_last = Some((token_kind(last.kind), last.text(source).to_string()));
        i = j;
    }
    let end = source.len() + base;
    out.push(virt(K::Newline, end));
    while blocks.len() > 1 {
        blocks.pop();
        out.push(virt(K::Dedent, end));
    }
    out.push(virt(K::Eof, end));
    out
}

fn unreachable_dedent(out: &mut Vec<Tok>, blocks: &mut Vec<(u32, usize)>, col: u32, brackets: usize, at: usize) {
    let mut closed = false;
    while blocks.len() > 1 && col < blocks.last().unwrap().0 && blocks.last().unwrap().1 >= brackets {
        if !closed {
            out.push(virt(K::Newline, at));
        }
        blocks.pop();
        out.push(virt(K::Dedent, at));
        closed = true;
    }
}

fn virt(kind: K, at: usize) -> Tok {
    Tok { kind, span: at..at, first_on_line: false, touches: false }
}

// ------------------------------------------------------------- parser

pub fn parse_file(source: &str) -> (File, Vec<ParseError>) {
    parse_part(source, 0)
}

/// Parse the part of `source` from `start` on. Spans are in the whole.
pub fn parse_part(source: &str, start: usize) -> (File, Vec<ParseError>) {
    let mut errors = Vec::new();
    let toks = layout(&source[start..], start, &mut errors);
    let mut p = Parser { src: source, toks, pos: 0, errors, base: 0, else_taken: false };
    let items = p.statements_until_end();
    (File { items, interfaces: Vec::new(), library: Vec::new() }, p.errors)
}

struct Parser<'s> {
    /// The whole file's text; spans index into it.
    src: &'s str,
    toks: Vec<Tok>,
    pos: usize,
    errors: Vec<ParseError>,
    #[allow(dead_code)]
    base: usize,
    /// The next `else` belongs to the `if` or `let` being parsed, not to a
    /// `try` inside it (D342).
    else_taken: bool,
}

type PResult<T> = Result<T, ()>;

fn is_upper(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_uppercase())
}

impl<'s> Parser<'s> {
    // ----- token helpers

    fn peek(&self) -> &Tok {
        &self.toks[self.pos]
    }
    fn peek_at(&self, n: usize) -> &Tok {
        let i = (self.pos + n).min(self.toks.len() - 1);
        &self.toks[i]
    }
    fn kind(&self) -> K {
        self.peek().kind
    }
    fn text_of(&self, t: &Tok) -> &'s str {
        &self.src[t.span.clone()]
    }
    fn text(&self) -> &'s str {
        self.text_of(self.peek())
    }
    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn at_p(&self, p: Punct) -> bool {
        self.kind() == K::P(p) && !(p == Punct::Pipe && self.text() == "||")
    }
    fn at_kw(&self, k: Keyword) -> bool {
        self.kind() == K::Kw(k)
    }
    fn at_ident_text(&self, s: &str) -> bool {
        self.kind() == K::Ident && self.text() == s
    }
    fn eat_p(&mut self, p: Punct) -> bool {
        if self.at_p(p) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn eat_kw(&mut self, k: Keyword) -> bool {
        if self.at_kw(k) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn error(&mut self, span: Span, msg: impl Into<String>) {
        self.errors.push(ParseError { span, message: msg.into() });
    }
    fn error_here(&mut self, msg: impl Into<String>) -> PResult<()> {
        let span = self.peek().span.clone();
        let found = match self.kind() {
            K::Newline => "the end of the line".to_string(),
            K::Indent => "an indented block".to_string(),
            K::Dedent => "the end of the block".to_string(),
            K::Eof => "the end of the file".to_string(),
            _ => format!("`{}`", self.text()),
        };
        self.error(span, format!("{}, found {found}", msg.into()));
        Err(())
    }
    fn expect_p(&mut self, p: Punct) -> PResult<Tok> {
        if self.at_p(p) {
            Ok(self.bump())
        } else {
            self.error_here(format!("expected `{}`", p.text()))?;
            unreachable!()
        }
    }
    fn expect_kw(&mut self, k: Keyword) -> PResult<Tok> {
        if self.at_kw(k) {
            Ok(self.bump())
        } else {
            self.error_here(format!("expected `{}`", k.text()))?;
            unreachable!()
        }
    }
    fn ident(&mut self) -> PResult<String> {
        if self.kind() == K::Ident || self.kind() == K::Kw(Keyword::Next) {
            Ok(self.bump_text())
        } else {
            self.error_here("expected a name")?;
            unreachable!()
        }
    }
    /// A name after `.`: any word, keywords included (`counts.with`).
    fn member_name(&mut self) -> PResult<String> {
        if matches!(self.kind(), K::Ident | K::Kw(_)) {
            Ok(self.bump_text())
        } else {
            self.error_here("expected a name after `.`")?;
            unreachable!()
        }
    }

    fn bump_text(&mut self) -> String {
        let t = self.bump();
        self.src[t.span].to_string()
    }
    fn span_from(&self, start: usize) -> Span {
        let end = self.toks[..self.pos]
            .iter()
            .rev()
            .find(|t| !matches!(t.kind, K::Newline | K::Indent | K::Dedent | K::Eof))
            .map(|t| t.span.end)
            .unwrap_or(start);
        start..end.max(start)
    }
    fn at_line_end(&self) -> bool {
        matches!(self.kind(), K::Newline | K::Dedent | K::Eof)
    }
    /// A NEWLINE followed by `tok`: the statement continues on the next
    /// line (`else` after a block, the next `| arm`, `and`).
    fn newline_then(&self, pred: impl Fn(K, &str) -> bool) -> bool {
        let mut n = 0;
        while self.peek_at(n).kind == K::Newline {
            n += 1;
        }
        let t = self.peek_at(n);
        pred(t.kind, self.text_of(t))
    }
    fn skip_newlines(&mut self) {
        while self.kind() == K::Newline {
            self.bump();
        }
    }
    /// Skip to the end of the logical line, over any nested blocks.
    fn skip_line(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.kind() {
                K::Eof => return,
                K::Indent => depth += 1,
                K::Dedent => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                    if depth == 0 {
                        self.bump();
                        if self.kind() == K::Newline {
                            return;
                        }
                        continue;
                    }
                }
                K::Newline if depth == 0 => return,
                _ => {}
            }
            self.bump();
        }
    }

    // ----- statements

    fn statements_until_end(&mut self) -> Vec<Stmt> {
        let mut out = Vec::new();
        loop {
            self.skip_newlines();
            match self.kind() {
                K::Eof => break,
                K::Dedent => {
                    // A stray dedent at the top level.
                    self.bump();
                    continue;
                }
                K::Indent => {
                    // A stray indented block: parse it as a block statement.
                    let start = self.peek().span.start;
                    self.bump();
                    let stmts = self.block_body();
                    out.push(Stmt::Expr(Expr { kind: ExprKind::Block(stmts), span: self.span_from(start) }));
                    continue;
                }
                _ => {}
            }
            self.statement_into(&mut out);
        }
        out
    }

    /// After an INDENT: statements until the matching DEDENT.
    fn block_body(&mut self) -> Vec<Stmt> {
        let mut out = Vec::new();
        loop {
            self.skip_newlines();
            match self.kind() {
                K::Eof => break,
                K::Dedent => {
                    self.bump();
                    break;
                }
                K::Indent => {
                    let start = self.peek().span.start;
                    self.bump();
                    let stmts = self.block_body();
                    out.push(Stmt::Expr(Expr { kind: ExprKind::Block(stmts), span: self.span_from(start) }));
                    continue;
                }
                _ => {}
            }
            self.statement_into(&mut out);
        }
        out
    }

    fn statement_into(&mut self, out: &mut Vec<Stmt>) {
        let before = self.pos;
        match self.statement() {
            Ok(stmt) => {
                out.push(stmt);
                if !self.at_line_end() {
                    let _ = self.error_here("expected the end of the line");
                    self.skip_line();
                }
            }
            Err(()) => self.skip_line(),
        }
        if self.pos == before {
            self.bump();
        }
    }

    fn statement(&mut self) -> PResult<Stmt> {
        let start = self.peek().span.start;
        match self.kind() {
            K::P(Punct::Hash) => {
                // `#[attr]` on its own line: kept as a declaration.
                self.skip_brackets_after_hash();
                Ok(Stmt::Decl { kind: "attribute", span: self.span_from(start) })
            }
            K::Kw(Keyword::Use) => {
                self.bump();
                let mut path = vec![self.ident()?];
                while self.eat_p(Punct::Dot) {
                    path.push(self.ident()?);
                }
                Ok(Stmt::Use { path, span: self.span_from(start) })
            }
            K::Ident if self.text() == "mod" && self.peek_at(1).kind == K::Ident && !self.peek_at(1).first_on_line => {
                self.bump();
                Ok(Stmt::Mod { name: self.ident()?, span: self.span_from(start) })
            }
            // `unsafe let`, `unsafe val` (D345).
            K::Kw(Keyword::Unsafe) if matches!(self.peek_at(1).kind, K::Kw(Keyword::Let) | K::Kw(Keyword::Val)) => {
                self.bump();
                let mut stmt = self.statement()?;
                match &mut stmt {
                    Stmt::Fns { fns, .. } => fns.iter_mut().for_each(|f| f.is_unsafe = true),
                    Stmt::Val(v) => v.is_unsafe = true,
                    _ => self.error_here("only a function can be `unsafe`: put `unsafe` before the expression")?,
                }
                Ok(stmt)
            }
            K::Kw(Keyword::Val) => Ok(self.val_or_skip(start, false)),
            K::Ident if matches!(self.text(), "package" | "default") && self.peek_at(1).kind == K::Kw(Keyword::Val) => {
                let default = self.text() == "default";
                self.bump();
                Ok(self.val_or_skip(start, default))
            }
            K::Kw(Keyword::Type) | K::Kw(Keyword::Distinct) => {
                self.skip_line();
                Ok(Stmt::Decl { kind: "type", span: self.span_from(start) })
            }
            K::Ident if self.text() == "select" && self.peek_at(1).kind == K::Indent => {
                // `select` arms (M9, concurrency): not run by the interpreter.
                self.skip_line();
                Ok(Stmt::Decl { kind: "select", span: self.span_from(start) })
            }
            K::Ident if self.text() == "extern" => {
                self.skip_line();
                Ok(Stmt::Decl { kind: "extern", span: self.span_from(start) })
            }
            K::Kw(Keyword::Struct) => self.struct_item(start, Vec::new()),
            K::Kw(Keyword::Enum) => self.enum_item(start),
            K::Kw(Keyword::Impl) => self.impl_item(start),
            K::Kw(Keyword::Trait) => self.trait_item(start),
            K::Kw(Keyword::Const) => self.const_item(start),
            K::Kw(Keyword::Let) => self.let_statement(),
            K::Kw(Keyword::For) | K::Kw(Keyword::Par) => self.for_statement(),
            K::Kw(Keyword::While) => {
                self.bump();
                let cond = self.expr()?;
                let body = self.block_expr()?;
                Ok(Stmt::While { cond, body: Box::new(body), span: self.span_from(start) })
            }
            K::Kw(Keyword::Return) | K::Kw(Keyword::Next) => self.jump(),
            K::Ident if matches!(self.text(), "break" | "fail") => self.jump(),
            _ => {
                let target = self.expr()?;
                let op = match self.kind() {
                    K::P(Punct::Assign) => Some(None),
                    K::P(Punct::PlusAssign) => Some(Some(BinOp::Add)),
                    K::P(Punct::MinusAssign) => Some(Some(BinOp::Sub)),
                    K::P(Punct::StarAssign) => Some(Some(BinOp::Mul)),
                    K::P(Punct::SlashAssign) => Some(Some(BinOp::Div)),
                    K::P(Punct::PercentAssign) => Some(Some(BinOp::Rem)),
                    _ => None,
                };
                if let Some(op) = op {
                    self.bump();
                    let value = self.expr_or_block()?;
                    return Ok(Stmt::Assign { target, op, value, span: self.span_from(start) });
                }
                Ok(Stmt::Expr(target))
            }
        }
    }

    fn skip_brackets_after_hash(&mut self) {
        self.bump(); // #
        if self.at_p(Punct::LBracket) {
            let mut depth = 0;
            loop {
                match self.kind() {
                    K::P(Punct::LBracket) => depth += 1,
                    K::P(Punct::RBracket) => {
                        depth -= 1;
                        if depth == 0 {
                            self.bump();
                            break;
                        }
                    }
                    K::Eof => break,
                    _ => {}
                }
                self.bump();
            }
        }
    }

    /// `return e`, `next`, `break`, `fail e`, each with an optional `if`.
    fn jump(&mut self) -> PResult<Stmt> {
        let start = self.peek().span.start;
        let word = self.bump_text();
        let value = if self.at_line_end() || self.at_kw(Keyword::If) {
            None
        } else {
            Some(self.expr()?)
        };
        let guard = if self.eat_kw(Keyword::If) { Some(self.expr()?) } else { None };
        let span = self.span_from(start);
        Ok(match word.as_str() {
            "return" => Stmt::Return { value, guard, span },
            "next" => Stmt::Next { guard, span },
            "break" => Stmt::Break { guard, span },
            _ => match value {
                Some(value) => Stmt::Fail { value, guard, span },
                None => {
                    self.error(span.clone(), "`fail` needs a value");
                    return Err(());
                }
            },
        })
    }

    fn for_statement(&mut self) -> PResult<Stmt> {
        let start = self.peek().span.start;
        let par = self.eat_kw(Keyword::Par);
        self.expect_kw(Keyword::For)?;
        let mutable = self.eat_kw(Keyword::Mut);
        let mut pat = self.pattern()?;
        if mutable {
            if let PatKind::Bind { mutable, .. } = &mut pat.kind {
                *mutable = true;
            }
        }
        self.expect_kw(Keyword::In)?;
        let iter = self.expr()?;
        let body = self.block_expr()?;
        Ok(Stmt::For { par, pat, iter, body: Box::new(body), span: self.span_from(start) })
    }

    /// An indented block after a header line.
    fn block_expr(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        if self.kind() == K::Indent {
            self.bump();
            let stmts = self.with_else_taken(false, |p| p.block_body());
            Ok(Expr { kind: ExprKind::Block(stmts), span: self.span_from(start) })
        } else {
            self.error_here("expected an indented block")?;
            unreachable!()
        }
    }

    fn with_else_taken<T>(&mut self, taken: bool, parse: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.else_taken, taken);
        let r = parse(self);
        self.else_taken = before;
        r
    }

    /// An indented block, or an expression on the same line.
    fn expr_or_block(&mut self) -> PResult<Expr> {
        if self.kind() == K::Indent {
            self.block_expr()
        } else {
            self.expr()
        }
    }

    /// Like `expr_or_block`, but a one-line body may be an assignment or a
    /// jump: `| .Failed n -> n += 1`, `if c then x.y = z`.
    fn body(&mut self) -> PResult<Expr> {
        if self.kind() == K::Indent {
            return self.block_expr();
        }
        let start = self.peek().span.start;
        let stmt = self.statement()?;
        Ok(match stmt {
            Stmt::Expr(e) => e,
            other => Expr { kind: ExprKind::Block(vec![other]), span: self.span_from(start) },
        })
    }

    // ----- items

    fn deriving(&mut self) -> PResult<Vec<String>> {
        let mut out = Vec::new();
        if self.at_ident_text("deriving") {
            self.bump();
            loop {
                let mut name = self.ident()?;
                while self.at_p(Punct::Dot) && self.peek().touches {
                    self.bump();
                    name.push('.');
                    name.push_str(&self.ident()?);
                }
                out.push(name);
                if !self.eat_p(Punct::Comma) {
                    break;
                }
            }
        }
        Ok(out)
    }

    fn generic_names(&mut self) -> PResult<Vec<String>> {
        let mut out = Vec::new();
        if self.at_p(Punct::Lt) {
            self.bump();
            let mut depth = 1;
            while depth > 0 {
                match self.kind() {
                    K::P(Punct::Lt) => depth += 1,
                    K::P(Punct::Gt) => depth -= 1,
                    K::P(Punct::ShiftRight) => depth -= 2,
                    K::Ident if depth == 1 => {
                        let t = self.text().to_string();
                        if is_upper(&t) {
                            out.push(t);
                        }
                    }
                    K::Eof | K::Newline => break,
                    _ => {}
                }
                self.bump();
            }
        }
        Ok(out)
    }

    /// `<T: Shape + Eq, U, const N: usize>`: names and bounds.
    fn generic_params(&mut self) -> PResult<Vec<Bound>> {
        let mut out = Vec::new();
        if !self.at_p(Punct::Lt) {
            return Ok(out);
        }
        self.bump();
        loop {
            match self.kind() {
                K::P(Punct::Gt) => {
                    self.bump();
                    break;
                }
                K::Eof | K::Newline | K::Indent => break,
                K::P(Punct::Comma) | K::Lifetime => {
                    self.bump();
                }
                K::Kw(Keyword::Const) => {
                    self.bump();
                    let param = self.ident()?;
                    if self.eat_p(Punct::Colon) {
                        self.ty_atom()?;
                    }
                    out.push(Bound { param, traits: Vec::new() });
                }
                K::Ident => {
                    let param = self.bump_text();
                    let mut traits = Vec::new();
                    if self.eat_p(Punct::Colon) {
                        // Each bound is a path, maybe with arguments
                        // (`Iterator<Item = u32>`): keep its last name.
                        let mut depth = 0;
                        let mut want = true;
                        loop {
                            match self.kind() {
                                K::P(Punct::Lt) => depth += 1,
                                K::P(Punct::Gt) if depth == 0 => break,
                                K::P(Punct::Gt) => depth -= 1,
                                K::P(Punct::Comma) if depth == 0 => break,
                                K::P(Punct::Plus) if depth == 0 => want = true,
                                K::Ident if depth == 0 => {
                                    if want {
                                        traits.push(self.text().to_string());
                                        want = false;
                                    } else if let Some(last) = traits.last_mut() {
                                        // `Std.Display`: the last segment.
                                        *last = self.text().to_string();
                                    }
                                }
                                K::Eof | K::Newline => break,
                                _ => {}
                            }
                            self.bump();
                        }
                    }
                    out.push(Bound { param, traits });
                }
                _ => {
                    self.bump();
                }
            }
        }
        Ok(out)
    }

    /// A `val` line, or, in a form not parsed yet, a skipped declaration.
    fn val_or_skip(&mut self, start: usize, default: bool) -> Stmt {
        let (pos, errors) = (self.pos, self.errors.len());
        match self.val_line(start, default) {
            Ok(v) if self.at_line_end() => Stmt::Val(v),
            _ => {
                self.pos = pos;
                self.errors.truncate(errors);
                self.skip_line();
                Stmt::Decl { kind: "val", span: self.span_from(start) }
            }
        }
    }

    fn val_line(&mut self, start: usize, default: bool) -> PResult<ValDef> {
        self.bump(); // val
        let name = self.member_name()?;
        let bounds = self.generic_params()?;
        self.expect_p(Punct::Colon)?;
        let mut receiver = None;
        if self.at_p(Punct::Amp) && self.peek_at(1).kind == K::Ident && self.text_of(self.peek_at(1)) == "self" {
            self.bump();
            self.bump();
            receiver = Some(Receiver::Ref);
        } else if self.at_p(Punct::Amp) && self.peek_at(1).kind == K::Kw(Keyword::Mut) && self.peek_at(2).kind == K::Ident && self.text_of(self.peek_at(2)) == "self" {
            self.bump();
            self.bump();
            self.bump();
            receiver = Some(Receiver::RefMut);
        } else if self.kind() == K::Ident && self.text() == "self" {
            self.bump();
            receiver = Some(Receiver::Value);
        }
        if receiver.is_some() {
            self.expect_p(Punct::Arrow)?;
        }
        let mut params = Vec::new();
        loop {
            let (label, ty, default_value) = if self.eat_p(Punct::Tilde) {
                let l = self.ident()?;
                self.expect_p(Punct::Colon)?;
                let t = self.ty_atom()?;
                let value = if self.eat_p(Punct::Assign) { Some(self.expr()?) } else { None };
                (Some(l), t, value)
            } else {
                (None, self.ty_atom()?, None)
            };
            if self.eat_p(Punct::Arrow) {
                params.push(ValParam { label, ty, default: default_value });
                continue;
            }
            if label.is_some() {
                return Err(());
            }
            return Ok(ValDef { is_unsafe: false, name, bounds, default, receiver, params, ret: ty, span: self.span_from(start) });
        }
    }

    fn struct_item(&mut self, start: usize, attributes: Vec<String>) -> PResult<Stmt> {
        self.bump(); // struct
        let name = self.ident()?;
        let generics = self.generic_names()?;
        let deriving = self.deriving()?;
        let mut fields = Vec::new();
        if self.kind() == K::Indent {
            self.bump();
            loop {
                self.skip_newlines();
                match self.kind() {
                    K::Dedent => {
                        self.bump();
                        break;
                    }
                    K::Eof => break,
                    _ => {}
                }
                let r: PResult<()> = (|| {
                    let fname = self.ident()?;
                    self.expect_p(Punct::Colon)?;
                    let ty = self.ty()?;
                    fields.push((fname, ty));
                    Ok(())
                })();
                if r.is_err() || !self.at_line_end() {
                    if r.is_ok() {
                        let _ = self.error_here("expected the end of the field");
                    }
                    self.skip_line();
                }
            }
        }
        Ok(Stmt::Struct(StructDef { name, generics, fields, deriving, attributes, span: self.span_from(start) }))
    }

    fn enum_item(&mut self, start: usize) -> PResult<Stmt> {
        self.bump(); // enum
        let name = self.ident()?;
        let generics = self.generic_names()?;
        let deriving = self.deriving()?;
        let mut variants = Vec::new();
        if self.kind() == K::Indent {
            self.bump();
            loop {
                self.skip_newlines();
                match self.kind() {
                    K::Dedent => {
                        self.bump();
                        break;
                    }
                    K::Eof => break,
                    _ => {}
                }
                let r: PResult<()> = (|| {
                    self.expect_p(Punct::Pipe)?;
                    let vname = self.ident()?;
                    let payload = if self.at_p(Punct::LBrace) {
                        VariantPayload::Record(self.record_field_types()?)
                    } else {
                        let mut tys = Vec::new();
                        while !self.at_line_end() && !self.at_ident_text("from") {
                            tys.push(self.ty_atom()?);
                        }
                        if tys.is_empty() { VariantPayload::None } else { VariantPayload::Tuple(tys) }
                    };
                    let from = if self.at_ident_text("from") {
                        self.bump();
                        true
                    } else {
                        false
                    };
                    variants.push(VariantDef { name: vname, payload, from });
                    Ok(())
                })();
                if r.is_err() || !self.at_line_end() {
                    if r.is_ok() {
                        let _ = self.error_here("expected the end of the variant");
                    }
                    self.skip_line();
                }
            }
        }
        Ok(Stmt::Enum(EnumDef { name, generics, variants, deriving, span: self.span_from(start) }))
    }

    fn record_field_types(&mut self) -> PResult<Vec<(String, Type)>> {
        self.expect_p(Punct::LBrace)?;
        let mut out = Vec::new();
        while !self.at_p(Punct::RBrace) {
            let name = self.ident()?;
            self.expect_p(Punct::Colon)?;
            let ty = self.ty()?;
            out.push((name, ty));
            if !self.eat_p(Punct::Comma) {
                break;
            }
        }
        self.expect_p(Punct::RBrace)?;
        Ok(out)
    }

    fn item_block(&mut self) -> Vec<Stmt> {
        if self.kind() == K::Indent {
            self.bump();
            self.block_body()
        } else {
            Vec::new()
        }
    }

    fn impl_item(&mut self, start: usize) -> PResult<Stmt> {
        self.bump(); // impl
        let bounds = self.generic_params()?;
        let first = self.ty()?;
        let (trait_name, ty) = if self.eat_kw(Keyword::For) {
            (Some(first), self.ty()?)
        } else {
            (None, first)
        };
        let items = self.item_block();
        Ok(Stmt::Impl(ImplDef { trait_name, ty, bounds, items, span: self.span_from(start) }))
    }

    fn trait_item(&mut self, start: usize) -> PResult<Stmt> {
        self.bump(); // trait
        let name = self.ident()?;
        self.generic_names()?;
        // `trait Shape: Debug` — bounds are for the checker.
        while !self.at_line_end() && self.kind() != K::Indent {
            self.bump();
        }
        let items = self.item_block();
        Ok(Stmt::Trait(TraitDef { name, items, span: self.span_from(start) }))
    }

    fn const_item(&mut self, start: usize) -> PResult<Stmt> {
        self.bump(); // const
        let name = self.ident()?;
        let ty = if self.eat_p(Punct::Colon) { Some(self.ty()?) } else { None };
        self.expect_p(Punct::Assign)?;
        let value = self.expr_or_block()?;
        Ok(Stmt::Const { name, ty, value, span: self.span_from(start) })
    }

    // ----- let

    fn let_statement(&mut self) -> PResult<Stmt> {
        let start = self.peek().span.start;
        self.bump(); // let
        self.eat_kw(Keyword::Async);
        let rec = self.eat_kw(Keyword::Rec);
        let is_fn = rec || self.function_ahead();
        let stmt = if is_fn {
            let mut fns = vec![self.fn_def(start)?];
            while self.newline_then(|k, _| k == K::Kw(Keyword::And)) {
                self.skip_newlines();
                let s = self.peek().span.start;
                self.bump(); // and
                fns.push(self.fn_def(s)?);
            }
            Stmt::Fns { rec, fns }
        } else {
            let pat = self.pattern()?;
            let ty = if self.eat_p(Punct::Colon) { Some(self.ty()?) } else { None };
            self.expect_p(Punct::Assign)?;
            // `let Ok x = try f y else fail …`: a pattern that can fail
            // claims the `else`.
            let taken = self.else_taken || can_fail(&pat);
            let value = self.with_else_taken(taken, |p| p.expr_or_block())?;
            let else_ = if !self.else_taken && self.eat_kw(Keyword::Else) { Some(self.expr_or_block()?) } else { None };
            Stmt::Let { pat, ty, value, else_, span: self.span_from(start) }
        };
        // `let … in` and its body: the binding's scope ends with the body.
        if self.at_kw(Keyword::In) {
            self.bump();
            if self.kind() != K::Indent && self.at_line_end() {
                return Ok(stmt);
            }
            let body = self.expr_or_block()?;
            let mut stmts = vec![stmt];
            match body.kind {
                ExprKind::Block(more) => stmts.extend(more),
                _ => stmts.push(Stmt::Expr(body)),
            }
            return Ok(Stmt::Expr(Expr { kind: ExprKind::Block(stmts), span: self.span_from(start) }));
        }
        Ok(stmt)
    }

    /// After `let`: does a function definition follow? A lower-case name
    /// followed by parameters (not `=` or `:`) is one.
    fn function_ahead(&self) -> bool {
        let t = self.peek();
        if t.kind != K::Ident && t.kind != K::Kw(Keyword::Next) {
            return false;
        }
        let name = self.text_of(t);
        if is_upper(name) || name == "_" {
            return false;
        }
        let next = self.peek_at(1);
        !matches!(next.kind, K::P(Punct::Assign) | K::P(Punct::Colon))
            && !(next.kind == K::P(Punct::Lt) && !next.touches)
    }

    fn fn_def(&mut self, start: usize) -> PResult<FnDef> {
        let name = self.ident()?;
        let bounds = if self.at_p(Punct::Lt) && self.peek().touches { self.generic_params()? } else { Vec::new() };
        let generics: Vec<String> = bounds.iter().map(|b| b.param.clone()).collect();
        let mut receiver = None;
        let mut unit_param = false;
        let mut params = Vec::new();
        loop {
            match self.kind() {
                K::P(Punct::Assign) | K::P(Punct::Colon) => break,
                K::P(Punct::Amp) => {
                    self.bump();
                    let mutable = self.eat_kw(Keyword::Mut);
                    if self.at_ident_text("self") {
                        self.bump();
                        receiver = Some(if mutable { Receiver::RefMut } else { Receiver::Ref });
                        // `&mut self { log }` field views (val lines only).
                    } else {
                        let pat = self.pattern_atom()?;
                        params.push(Param { pat, label: None, default: None, ty: None });
                    }
                }
                K::Ident if self.text() == "self" => {
                    self.bump();
                    receiver = Some(Receiver::Value);
                }
                // `~(top = 10)`, or `(~top = 10)` as D317 writes it.
                K::P(Punct::Tilde | Punct::LParen) if self.kind() == K::P(Punct::Tilde) || self.peek_at(1).kind == K::P(Punct::Tilde) => {
                    let grouped = self.eat_p(Punct::LParen);
                    self.bump();
                    if grouped || self.eat_p(Punct::LParen) {
                        let label = self.ident()?;
                        let ty = if self.eat_p(Punct::Colon) { Some(self.ty()?) } else { None };
                        let default = if self.eat_p(Punct::Assign) { Some(self.expr()?) } else { None };
                        self.expect_p(Punct::RParen)?;
                        let span = self.span_from(start);
                        params.push(Param {
                            pat: Pat { kind: PatKind::Bind { name: label.clone(), mutable: false }, span },
                            label: Some(label),
                            default,
                            ty,
                        });
                    } else {
                        let s = self.peek().span.clone();
                        let label = self.ident()?;
                        params.push(Param {
                            pat: Pat { kind: PatKind::Bind { name: label.clone(), mutable: false }, span: s },
                            label: Some(label),
                            default: None,
                            ty: None,
                        });
                    }
                }
                K::P(Punct::LParen) if self.peek_at(1).kind == K::P(Punct::RParen) => {
                    self.bump();
                    self.bump();
                    unit_param = true;
                }
                K::P(Punct::LParen) => {
                    // `(mut order)`, `(a, b)`, `(price: Money)`
                    let s = self.peek().span.start;
                    self.bump();
                    let pat = self.pattern()?;
                    if self.eat_p(Punct::Colon) {
                        let ty = self.ty()?;
                        self.expect_p(Punct::RParen)?;
                        params.push(Param { pat, label: None, default: None, ty: Some(ty) });
                    } else if self.at_p(Punct::Comma) {
                        let mut items = vec![pat];
                        while self.eat_p(Punct::Comma) {
                            if self.at_p(Punct::RParen) {
                                break;
                            }
                            items.push(self.pattern()?);
                        }
                        self.expect_p(Punct::RParen)?;
                        let span = self.span_from(s);
                        params.push(Param { pat: Pat { kind: PatKind::Tuple(items), span }, label: None, default: None, ty: None });
                    } else {
                        self.expect_p(Punct::RParen)?;
                        params.push(Param { pat, label: None, default: None, ty: None });
                    }
                }
                K::Ident | K::P(Punct::LBrace) | K::P(Punct::LBracket) | K::Kw(Keyword::Mut) => {
                    let pat = self.pattern_atom()?;
                    params.push(Param { pat, label: None, default: None, ty: None });
                }
                _ => {
                    self.error_here("expected a parameter or `=`")?;
                }
            }
        }
        let ret = if self.eat_p(Punct::Colon) { Some(self.ty()?) } else { None };
        self.expect_p(Punct::Assign)?;
        let body = if self.at_p(Punct::Dot) && self.peek_at(1).kind == K::P(Punct::Dot) {
            let s = self.peek().span.start;
            while self.at_p(Punct::Dot) {
                self.bump();
            }
            Expr { kind: ExprKind::Todo, span: self.span_from(s) }
        } else {
            self.expr_or_block()?
        };
        Ok(FnDef { is_unsafe: false, name, generics, receiver, unit_param, params, ret, body, span: self.span_from(start), bounds })
    }

    // ----- types

    fn ty(&mut self) -> PResult<Type> {
        let first = self.ty_atom()?;
        if self.at_p(Punct::Arrow) {
            let mut params = vec![first];
            while self.eat_p(Punct::Arrow) {
                params.push(self.ty_atom()?);
            }
            let ret = params.pop().unwrap();
            return Ok(Type::Fn { params, ret: Box::new(ret) });
        }
        Ok(first)
    }

    fn ty_atom(&mut self) -> PResult<Type> {
        let mut t = match self.kind() {
            K::P(Punct::Amp) => {
                self.bump();
                if self.kind() == K::Lifetime {
                    self.bump();
                }
                let mutable = self.eat_kw(Keyword::Mut);
                let inner = self.ty_atom()?;
                Type::Ref { mutable, inner: Box::new(inner) }
            }
            K::P(Punct::LParen) => {
                self.bump();
                let mut items = Vec::new();
                while !self.at_p(Punct::RParen) {
                    items.push(self.ty()?);
                    if !self.eat_p(Punct::Comma) {
                        break;
                    }
                }
                self.expect_p(Punct::RParen)?;
                if items.len() == 1 { items.pop().unwrap() } else { Type::Tuple(items) }
            }
            K::P(Punct::LBracket) => {
                self.bump();
                let elem = self.ty()?;
                if self.eat_p(Punct::Semicolon) {
                    let len = self.expr()?;
                    self.expect_p(Punct::RBracket)?;
                    Type::Array { elem: Box::new(elem), len: Some(Box::new(len)) }
                } else {
                    self.expect_p(Punct::RBracket)?;
                    Type::Slice(Box::new(elem))
                }
            }
            K::Lifetime => {
                self.bump();
                return self.ty_atom();
            }
            K::P(Punct::Star) => {
                // `*mut T`, `*const T`: raw pointers (C interop).
                self.bump();
                let mutable = self.eat_kw(Keyword::Mut);
                if self.at_kw(Keyword::Const) {
                    self.bump();
                }
                let inner = self.ty_atom()?;
                Type::Ptr { mutable, inner: Box::new(inner) }
            }
            K::Ident if self.text() == "_" => {
                self.bump();
                Type::Infer
            }
            K::Ident if self.text() == "dyn" => {
                self.bump();
                self.ty_atom()?
            }
            K::Ident => {
                let mut segments = vec![self.bump_text()];
                while self.at_p(Punct::Dot) && self.peek().touches && self.peek_at(1).kind == K::Ident {
                    self.bump();
                    segments.push(self.bump_text());
                }
                let mut args = Vec::new();
                if self.at_p(Punct::Lt) && self.peek().touches {
                    self.bump();
                    while !self.at_p(Punct::Gt) {
                        if self.kind() == K::Lifetime {
                            self.bump();
                        } else {
                            args.push(self.ty()?);
                        }
                        if !self.eat_p(Punct::Comma) {
                            break;
                        }
                    }
                    self.expect_p(Punct::Gt)?;
                }
                Type::Path { segments, args }
            }
            _ => {
                self.error_here("expected a type")?;
                unreachable!()
            }
        };
        while self.at_p(Punct::Question) && self.peek().touches {
            self.bump();
            t = Type::Option(Box::new(t));
        }
        Ok(t)
    }

    // ----- patterns

    fn pattern(&mut self) -> PResult<Pat> {
        let start = self.peek().span.start;
        let first = self.pattern_app()?;
        let mut pat = if self.at_p(Punct::Pipe) && !self.pipe_starts_arm() {
            let mut alts = vec![first];
            while self.at_p(Punct::Pipe) && !self.pipe_starts_arm() {
                self.bump();
                alts.push(self.pattern_app()?);
            }
            Pat { kind: PatKind::Or(alts), span: self.span_from(start) }
        } else {
            first
        };
        if self.at_ident_text("as") {
            self.bump();
            let name = self.ident()?;
            pat = Pat { kind: PatKind::As(Box::new(pat), name), span: self.span_from(start) };
        }
        Ok(pat)
    }

    /// A `|` at the start of a line opens the next arm, never an
    /// alternative.
    fn pipe_starts_arm(&self) -> bool {
        self.peek().first_on_line
    }

    fn pattern_app(&mut self) -> PResult<Pat> {
        let start = self.peek().span.start;
        // `.Variant args` or `Name args` / `Path.Variant args`
        let variant_name = if self.at_p(Punct::Dot) && self.peek_at(1).kind == K::Ident {
            self.bump();
            Some(self.bump_text())
        } else if self.kind() == K::Ident && is_upper(self.text()) {
            let mut name = self.bump_text();
            while self.at_p(Punct::Dot) && self.peek().touches && self.peek_at(1).kind == K::Ident {
                self.bump();
                name = self.bump_text(); // `Job.Queued`: the variant name decides
            }
            Some(name)
        } else {
            None
        };
        let Some(name) = variant_name else {
            return self.pattern_atom();
        };
        if self.at_p(Punct::LBrace) {
            let (fields, rest) = self.record_pattern_fields()?;
            return Ok(Pat {
                kind: PatKind::Variant { name, args: Vec::new(), record: Some((fields, rest)) },
                span: self.span_from(start),
            });
        }
        let mut args = Vec::new();
        while self.pattern_arg_starts() {
            args.push(self.pattern_atom()?);
        }
        Ok(Pat { kind: PatKind::Variant { name, args, record: None }, span: self.span_from(start) })
    }

    fn pattern_arg_starts(&self) -> bool {
        match self.kind() {
            K::Ident => !matches!(self.text(), "as" | "when"),
            K::Lit | K::P(Punct::LParen) | K::P(Punct::LBracket) | K::Kw(Keyword::Mut) => true,
            K::Kw(Keyword::True) | K::Kw(Keyword::False) => true,
            K::P(Punct::Dot) => self.peek_at(1).kind == K::Ident,
            K::P(Punct::Minus) => self.peek_at(1).kind == K::Lit,
            _ => false,
        }
    }

    fn record_pattern_fields(&mut self) -> PResult<(Vec<(String, Pat)>, bool)> {
        self.expect_p(Punct::LBrace)?;
        let mut fields = Vec::new();
        let mut rest = false;
        while !self.at_p(Punct::RBrace) {
            if self.at_p(Punct::Dot) {
                self.bump();
                self.expect_p(Punct::Dot)?;
                rest = true;
            } else {
                let s = self.peek().span.clone();
                let mutable = self.eat_kw(Keyword::Mut);
                let name = self.ident()?;
                let pat = if self.eat_p(Punct::Colon) {
                    self.pattern()?
                } else {
                    Pat { kind: PatKind::Bind { name: name.clone(), mutable }, span: s }
                };
                fields.push((name, pat));
            }
            if !self.eat_p(Punct::Comma) {
                break;
            }
        }
        self.expect_p(Punct::RBrace)?;
        Ok((fields, rest))
    }

    fn pattern_atom(&mut self) -> PResult<Pat> {
        let start = self.peek().span.start;
        let kind = match self.kind() {
            K::Ident if self.text() == "_" => {
                self.bump();
                PatKind::Wild
            }
            K::Ident if is_upper(self.text()) => {
                // A variant with no payload in argument position: `Some None`
                let name = self.bump_text();
                PatKind::Variant { name, args: Vec::new(), record: None }
            }
            K::Ident => PatKind::Bind { name: self.bump_text(), mutable: false },
            K::Kw(Keyword::Mut) => {
                self.bump();
                PatKind::Bind { name: self.ident()?, mutable: true }
            }
            K::P(Punct::Amp) => {
                self.bump();
                self.eat_kw(Keyword::Mut);
                return self.pattern_atom();
            }
            K::Lit | K::Kw(Keyword::True) | K::Kw(Keyword::False) => {
                let e = self.atom()?;
                PatKind::Lit(Box::new(e))
            }
            K::P(Punct::Minus) => {
                let e = self.unary()?;
                PatKind::Lit(Box::new(e))
            }
            K::P(Punct::Dot) if self.peek_at(1).kind == K::Ident => {
                self.bump();
                let name = self.bump_text();
                PatKind::Variant { name, args: Vec::new(), record: None }
            }
            K::P(Punct::LParen) => {
                self.bump();
                if self.eat_p(Punct::RParen) {
                    PatKind::Unit
                } else {
                    let first = self.pattern()?;
                    if self.at_p(Punct::Comma) {
                        let mut items = vec![first];
                        while self.eat_p(Punct::Comma) {
                            if self.at_p(Punct::RParen) {
                                break;
                            }
                            items.push(self.pattern()?);
                        }
                        self.expect_p(Punct::RParen)?;
                        PatKind::Tuple(items)
                    } else {
                        self.expect_p(Punct::RParen)?;
                        return Ok(first);
                    }
                }
            }
            K::P(Punct::LBracket) => {
                self.bump();
                let mut before = Vec::new();
                let mut after = Vec::new();
                let mut rest = None;
                while !self.at_p(Punct::RBracket) {
                    if self.at_p(Punct::Dot) && self.peek_at(1).kind == K::P(Punct::Dot) {
                        self.bump();
                        self.bump();
                        rest = Some(None);
                    } else if self.kind() == K::Ident && self.peek_at(1).kind == K::P(Punct::At) {
                        let name = self.bump_text();
                        self.bump(); // @
                        self.expect_p(Punct::Dot)?;
                        self.expect_p(Punct::Dot)?;
                        rest = Some(Some(name));
                    } else {
                        let p = self.pattern()?;
                        if rest.is_some() { after.push(p) } else { before.push(p) }
                    }
                    if !self.eat_p(Punct::Comma) {
                        break;
                    }
                }
                self.expect_p(Punct::RBracket)?;
                PatKind::Slice { before, rest, after }
            }
            K::P(Punct::LBrace) => {
                let (fields, rest) = self.record_pattern_fields()?;
                PatKind::Struct { name: String::new(), fields, rest }
            }
            _ => {
                self.error_here("expected a pattern")?;
                unreachable!()
            }
        };
        Ok(Pat { kind, span: self.span_from(start) })
    }

    // ----- expressions

    pub fn expr(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        let e = self.binary(0)?;
        // `a..b`, `a..=b`: exactly two dots (`...` is a body placeholder).
        if self.at_p(Punct::Dot) && self.peek_at(1).kind == K::P(Punct::Dot) && self.peek_at(1).touches && self.peek_at(2).kind != K::P(Punct::Dot) {
            self.bump();
            self.bump();
            let inclusive = self.at_p(Punct::Assign) && self.peek().touches;
            if inclusive {
                self.bump();
            }
            let end = self.binary(0)?;
            return Ok(Expr { kind: ExprKind::Range { start: Box::new(e), end: Box::new(end), inclusive }, span: self.span_from(start) });
        }
        Ok(e)
    }

    fn binop(&self) -> Option<(BinOp, u8)> {
        let op = match self.kind() {
            K::P(Punct::DoubleAmp) => (BinOp::And, 2),
            K::P(Punct::EqEq) => (BinOp::Eq, 3),
            K::P(Punct::NotEq) => (BinOp::Ne, 3),
            K::P(Punct::Lt) => (BinOp::Lt, 3),
            K::P(Punct::LtEq) => (BinOp::Le, 3),
            K::P(Punct::Gt) => (BinOp::Gt, 3),
            K::P(Punct::GtEq) => (BinOp::Ge, 3),
            K::P(Punct::Caret) => (BinOp::Xor, 4),
            K::P(Punct::PipeArrow) => (BinOp::Pipe, 5),
            K::P(Punct::ShiftLeft) => (BinOp::Shl, 6),
            K::P(Punct::ShiftRight) => (BinOp::Shr, 6),
            K::P(Punct::Plus) => (BinOp::Add, 7),
            K::P(Punct::Minus) => (BinOp::Sub, 7),
            K::P(Punct::PlusPercent) => (BinOp::WrapAdd, 7),
            K::P(Punct::MinusPercent) => (BinOp::WrapSub, 7),
            K::P(Punct::Star) => (BinOp::Mul, 8),
            K::P(Punct::Slash) => (BinOp::Div, 8),
            K::P(Punct::Percent) => (BinOp::Rem, 8),
            K::P(Punct::StarPercent) => (BinOp::WrapMul, 8),
            // `||` is two `|` tokens to this lexer when spaced oddly; the
            // lexer produces Pipe Pipe for `||`.
            K::P(Punct::Pipe) if self.text() == "||" => (BinOp::Or, 1),
            _ => return None,
        };
        Some(op)
    }

    fn binary(&mut self, min: u8) -> PResult<Expr> {
        let start = self.peek().span.start;
        let mut lhs = self.unary()?;
        loop {
            let Some((op, prec)) = self.binop() else { break };
            if prec < min {
                break;
            }
            self.bump();
            let rhs = self.binary(prec + 1)?;
            // `>>` between functions is composition (D329); the run time
            // decides, since both read the same.
            lhs = Expr { kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)), span: self.span_from(start) };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        let kind = match self.kind() {
            K::P(Punct::Minus) => {
                self.bump();
                let inner = self.call()?;
                // A negative literal stays a literal.
                match inner.kind {
                    ExprKind::Int(n) => ExprKind::Int(-n),
                    ExprKind::Float(f) => ExprKind::Float(-f),
                    _ => ExprKind::Unary(UnOp::Neg, Box::new(inner)),
                }
            }
            K::P(Punct::Bang) => {
                self.bump();
                ExprKind::Unary(UnOp::Not, Box::new(self.call()?))
            }
            K::P(Punct::Star) => {
                self.bump();
                ExprKind::Unary(UnOp::Deref, Box::new(self.call()?))
            }
            K::P(Punct::Amp) => {
                self.bump();
                let mutable = self.eat_kw(Keyword::Mut);
                // `&mut *pointer`
                let place = if self.at_p(Punct::Star) { self.unary()? } else { self.chain()? };
                ExprKind::Ref { mutable, expr: Box::new(place) }
            }
            K::Kw(Keyword::Move) => {
                self.bump();
                ExprKind::Move(Box::new(self.unary()?))
            }
            K::Kw(Keyword::Await) => {
                self.bump();
                ExprKind::Await(Box::new(self.call()?))
            }
            K::Kw(Keyword::Try) => return self.try_expr(),
            K::Kw(Keyword::Unsafe) => {
                self.bump();
                let inner = if self.kind() == K::Indent { self.block_expr()? } else { self.unary()? };
                ExprKind::Unsafe(Box::new(inner))
            }
            _ => return self.call(),
        };
        Ok(Expr { kind, span: self.span_from(start) })
    }

    /// Does the next token start a juxtaposed argument (D169)?
    fn starts_arg(&self) -> bool {
        let t = self.peek();
        if t.touches {
            return false;
        }
        match t.kind {
            K::Ident => !matches!(self.text(), "as" | "deriving" | "from" | "do"),
            K::Lit | K::P(Punct::LParen) | K::P(Punct::LBracket) | K::P(Punct::Amp) | K::P(Punct::Tilde) => true,
            K::P(Punct::LBrace) => true,
            K::P(Punct::Dot) => !t.first_on_line && self.peek_at(1).kind == K::Ident,
            K::Kw(Keyword::Fun) | K::Kw(Keyword::Function) | K::Kw(Keyword::Move) => true,
            K::Kw(Keyword::True) | K::Kw(Keyword::False) | K::Kw(Keyword::Unsafe) => true,
            _ => false,
        }
    }

    fn at_leading_method(&self) -> bool {
        let t = self.peek();
        t.kind == K::P(Punct::Dot)
            && t.first_on_line
            && matches!(self.peek_at(1).kind, K::Ident | K::Kw(_))
            && !is_upper(self.text_of(self.peek_at(1)))
    }

    /// A callee, its juxtaposed arguments and leading-dot lines.
    fn call(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        // `.name a b` where an expression is expected: a function of one
        // argument (D320, D322).
        let shorthand = self.at_p(Punct::Dot)
            && self.peek_at(1).kind == K::Ident
            && !is_upper(self.text_of(self.peek_at(1)));
        let mut e = if shorthand {
            self.bump();
            let s = self.peek().span.clone();
            let mut body = Expr { kind: ExprKind::Name(SHORTHAND.into()), span: s.clone() };
            body = Expr { kind: ExprKind::Field(Box::new(body), self.ident()?), span: self.span_from(start) };
            while self.at_p(Punct::Dot) && self.peek().touches && self.peek_at(1).kind == K::Ident {
                self.bump();
                body = Expr { kind: ExprKind::Field(Box::new(body), self.ident()?), span: self.span_from(start) };
            }
            let args = self.args()?;
            if !args.is_empty() {
                body = Expr { kind: ExprKind::Call(Box::new(body), args), span: self.span_from(start) };
            }
            let pat = Pat { kind: PatKind::Bind { name: SHORTHAND.into(), mutable: false }, span: s };
            Expr { kind: ExprKind::Closure { params: vec![pat], types: vec![None], unit: false, body: Box::new(body) }, span: self.span_from(start) }
        } else {
            let head = self.chain()?;
            let args = self.args()?;
            if args.is_empty() {
                head
            } else {
                Expr { kind: ExprKind::Call(Box::new(head), args), span: self.span_from(start) }
            }
        };
        e = self.question_marks(e, start)?;
        // Leading-dot lines continue the chain on the result (D311, D335).
        while self.at_leading_method() {
            self.bump(); // .
            let name = self.member_name()?;
            e = Expr { kind: ExprKind::Field(Box::new(e), name), span: self.span_from(start) };
            e = self.chain_suffixes(e, start)?;
            let args = self.args()?;
            if !args.is_empty() {
                e = Expr { kind: ExprKind::Call(Box::new(e), args), span: self.span_from(start) };
            }
            e = self.question_marks(e, start)?;
        }
        Ok(e)
    }

    fn args(&mut self) -> PResult<Vec<Arg>> {
        let mut args = Vec::new();
        while self.starts_arg() {
            if self.at_p(Punct::Tilde) {
                self.bump();
                let s = self.peek().span.clone();
                let label = self.ident()?;
                let value = if self.at_p(Punct::Colon) && self.peek().touches {
                    self.bump();
                    self.arg_atom()?
                } else {
                    Expr { kind: ExprKind::Name(label.clone()), span: s }
                };
                args.push(Arg { label: Some(label), value });
            } else {
                let value = self.arg_atom()?;
                let block_closure = matches!(value.kind, ExprKind::Closure { .. } | ExprKind::Function(_));
                args.push(Arg { label: None, value });
                if block_closure {
                    break;
                }
            }
        }
        Ok(args)
    }

    fn arg_atom(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        match self.kind() {
            K::P(Punct::Amp) => {
                self.bump();
                let mutable = self.eat_kw(Keyword::Mut);
                let inner = self.chain()?;
                Ok(Expr { kind: ExprKind::Ref { mutable, expr: Box::new(inner) }, span: self.span_from(start) })
            }
            K::Kw(Keyword::Move) => {
                self.bump();
                let inner = self.arg_atom()?;
                Ok(Expr { kind: ExprKind::Move(Box::new(inner)), span: self.span_from(start) })
            }
            K::Kw(Keyword::Unsafe) => {
                self.bump();
                let inner = self.arg_atom()?;
                Ok(Expr { kind: ExprKind::Unsafe(Box::new(inner)), span: self.span_from(start) })
            }
            K::P(Punct::Dot) if !is_upper(self.text_of(self.peek_at(1))) => {
                // `.is_paid`, `.address.city`: no arguments of its own.
                self.bump();
                let s = self.peek().span.clone();
                let mut body = Expr { kind: ExprKind::Name(SHORTHAND.into()), span: s.clone() };
                body = Expr { kind: ExprKind::Field(Box::new(body), self.ident()?), span: self.span_from(start) };
                while self.at_p(Punct::Dot) && self.peek().touches && self.peek_at(1).kind == K::Ident {
                    self.bump();
                    body = Expr { kind: ExprKind::Field(Box::new(body), self.ident()?), span: self.span_from(start) };
                }
                let pat = Pat { kind: PatKind::Bind { name: SHORTHAND.into(), mutable: false }, span: s };
                Ok(Expr { kind: ExprKind::Closure { params: vec![pat], types: vec![None], unit: false, body: Box::new(body) }, span: self.span_from(start) })
            }
            _ => self.chain(),
        }
    }

    /// `try call`, `try call else "context"`, `try call else .Variant payload`
    /// (D342). It takes the whole call to its right, as `await` does.
    fn try_expr(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        self.bump(); // try
        let e = self.unary()?;
        let mut label = None;
        if !self.else_taken && self.eat_kw(Keyword::Else) {
            label = self.try_label()?;
            if label.is_none() {
                self.error_here("after `try … else` comes the error, `.Variant` or a text; for a default value use `.unwrap_or`")?;
            }
        }
        Ok(Expr { kind: ExprKind::Try { expr: Box::new(e), label }, span: self.span_from(start) })
    }

    fn try_label(&mut self) -> PResult<Option<TryLabel>> {
        if self.kind() == K::Lit && self.text().starts_with('"') {
            return Ok(Some(TryLabel::Context(Box::new(self.atom()?))));
        }
        if self.at_p(Punct::Dot) && self.peek_at(1).kind == K::Ident && is_upper(self.text_of(self.peek_at(1))) && !self.peek().first_on_line {
            self.bump();
            let name = self.ident()?;
            let payload = if self.starts_arg() { Some(Box::new(self.arg_atom()?)) } else { None };
            return Ok(Some(TryLabel::Variant { name, payload }));
        }
        Ok(None)
    }

    /// Rust's `?` after a call: say what to write, and go on as if it was.
    fn question_marks(&mut self, mut e: Expr, start: usize) -> PResult<Expr> {
        while self.at_p(Punct::Question) {
            // `???` is a typed hole, not three `?`.
            if self.peek_at(1).kind == K::P(Punct::Question) && self.peek_at(1).touches {
                break;
            }
            let span = self.peek().span.clone();
            self.bump();
            let label = self.try_label()?;
            let write = if label.is_some() { "`try … else …`" } else { "`try` in front of it" };
            self.error(span, format!("Nozomi has no `?` after a call: write {write}"));
            e = Expr { kind: ExprKind::Try { expr: Box::new(e), label }, span: self.span_from(start) };
        }
        Ok(e)
    }

    /// An atom and its touching suffixes: `.field`, `[index]`, `<T>`.
    fn chain(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        let e = self.atom()?;
        self.chain_suffixes(e, start)
    }

    fn chain_suffixes(&mut self, mut e: Expr, start: usize) -> PResult<Expr> {
        loop {
            let t = self.peek();
            if !t.touches {
                break;
            }
            match t.kind {
                K::P(Punct::Dot) | K::P(Punct::ColonColon) => {
                    let next = self.peek_at(1).clone();
                    if next.kind == K::Ident || matches!(next.kind, K::Kw(_)) {
                        self.bump();
                        let name = self.bump_text();
                        if name == "await" {
                            e = Expr { kind: ExprKind::Await(Box::new(e)), span: self.span_from(start) };
                        } else {
                            e = Expr { kind: ExprKind::Field(Box::new(e), name), span: self.span_from(start) };
                        }
                    } else if next.kind == K::Lit && self.text_of(&next).chars().all(|c| c.is_ascii_digit()) {
                        // `pair.0`
                        self.bump();
                        let name = self.bump_text();
                        e = Expr { kind: ExprKind::Field(Box::new(e), name), span: self.span_from(start) };
                    } else if next.kind == K::Lit && self.text_of(&next).contains('.') {
                        // `t.0.1` lexes as `t` `.` `0.1`
                        self.bump();
                        let lit = self.bump_text();
                        for part in lit.split('.') {
                            e = Expr { kind: ExprKind::Field(Box::new(e), part.to_string()), span: self.span_from(start) };
                        }
                    } else {
                        break;
                    }
                }
                K::P(Punct::LBracket) => {
                    self.bump();
                    let idx = self.expr()?;
                    self.expect_p(Punct::RBracket)?;
                    e = Expr { kind: ExprKind::Index(Box::new(e), Box::new(idx)), span: self.span_from(start) };
                }
                K::P(Punct::Lt) => {
                    // `query<(&mut Transform, &Velocity)>`: type arguments.
                    self.bump();
                    while !self.at_p(Punct::Gt) && !self.at_line_end() {
                        self.ty()?;
                        if !self.eat_p(Punct::Comma) {
                            break;
                        }
                    }
                    self.expect_p(Punct::Gt)?;
                }
                K::P(Punct::LParen) => {
                    // `log("hi")`: non-canonical, groups as if spaced (D333).
                    let arg = self.atom()?;
                    e = Expr { kind: ExprKind::Call(Box::new(e), vec![Arg { label: None, value: arg }]), span: self.span_from(start) };
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn atom(&mut self) -> PResult<Expr> {
        let bracket = matches!(self.kind(), K::P(Punct::LParen | Punct::LBracket | Punct::LBrace));
        let taken = self.else_taken && !bracket;
        self.with_else_taken(taken, |p| p.atom_inner())
    }

    fn atom_inner(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        let kind = match self.kind() {
            K::Lit => {
                let t = self.bump();
                self.literal(t)?
            }
            K::Kw(Keyword::True) => {
                self.bump();
                ExprKind::Bool(true)
            }
            K::Kw(Keyword::False) => {
                self.bump();
                ExprKind::Bool(false)
            }
            K::Ident if self.peek_at(1).kind == K::Lit && self.peek_at(1).touches && self.text_of(self.peek_at(1)).starts_with('"') => {
                // A tagged string: `sql"…"` (D316).
                let tag = self.bump_text();
                let t = self.bump();
                let parts = self.string_parts(t.span.start + 1, t.span.end - 1, false)?;
                ExprKind::Tagged { tag, parts }
            }
            K::Ident if matches!(self.text(), "return" | "break" | "fail") => {
                let s = self.jump()?;
                ExprKind::Block(vec![s])
            }
            K::Kw(Keyword::Return) | K::Kw(Keyword::Next) => {
                let s = self.jump()?;
                ExprKind::Block(vec![s])
            }
            K::Ident => {
                let name = self.bump_text();
                if is_upper(&name) && self.at_p(Punct::LBrace) && !self.peek().touches {
                    let fields = self.struct_fields()?;
                    ExprKind::Struct { name: vec![name], fields }
                } else {
                    ExprKind::Name(name)
                }
            }
            K::P(Punct::Dot) if self.peek_at(1).kind == K::P(Punct::Dot) => {
                // `...` in a body.
                while self.at_p(Punct::Dot) {
                    self.bump();
                }
                ExprKind::Todo
            }
            K::P(Punct::Question) if self.peek_at(1).kind == K::P(Punct::Question) => {
                // `???`, a typed hole (D336).
                while self.at_p(Punct::Question) {
                    self.bump();
                }
                ExprKind::Todo
            }
            K::P(Punct::Dot) => {
                self.bump();
                let name = self.ident()?;
                if self.at_p(Punct::LBrace) && !self.peek().touches {
                    let fields = self.struct_fields()?;
                    ExprKind::Struct { name: vec![format!(".{name}")], fields }
                } else {
                    ExprKind::Variant(name)
                }
            }
            K::P(Punct::LParen) => return self.paren(),
            K::P(Punct::LBracket) => {
                self.bump();
                let mut items = Vec::new();
                while !self.at_p(Punct::RBracket) {
                    items.push(self.expr()?);
                    if !self.eat_p(Punct::Comma) {
                        break;
                    }
                }
                self.expect_p(Punct::RBracket)?;
                ExprKind::Array(items)
            }
            K::P(Punct::LBrace) => {
                // `{ order with status: … }`
                self.bump();
                let base = self.expr()?;
                self.expect_kw(Keyword::With)?;
                let mut fields = Vec::new();
                while !self.at_p(Punct::RBrace) {
                    let name = self.ident()?;
                    self.expect_p(Punct::Colon)?;
                    fields.push((name, self.expr()?));
                    if !self.eat_p(Punct::Comma) {
                        break;
                    }
                }
                self.expect_p(Punct::RBrace)?;
                ExprKind::RecordUpdate { base: Box::new(base), fields }
            }
            K::Kw(Keyword::Fun) => {
                self.bump();
                let mut params = Vec::new();
                let mut types = Vec::new();
                let mut unit = false;
                while !self.at_p(Punct::Arrow) {
                    if self.at_p(Punct::LParen) && self.peek_at(1).kind == K::P(Punct::RParen) {
                        self.bump();
                        self.bump();
                        unit = true;
                        continue;
                    }
                    if self.at_p(Punct::LParen) && self.typed_param_ahead() {
                        self.bump();
                        let pat = self.pattern()?;
                        self.expect_p(Punct::Colon)?;
                        types.push(Some(self.ty()?));
                        self.expect_p(Punct::RParen)?;
                        params.push(pat);
                        continue;
                    }
                    types.push(None);
                    params.push(self.pattern_atom()?);
                }
                self.expect_p(Punct::Arrow)?;
                let body = self.expr_or_block()?;
                ExprKind::Closure { params, types, unit, body: Box::new(body) }
            }
            K::Kw(Keyword::Function) => {
                self.bump();
                ExprKind::Function(self.arms()?)
            }
            K::Kw(Keyword::If) => return self.if_expr(),
            K::Kw(Keyword::Match) => {
                self.bump();
                let scrutinee = self.expr()?;
                self.expect_kw(Keyword::With)?;
                let arms = self.arms()?;
                ExprKind::Match { scrutinee: Box::new(scrutinee), arms }
            }
            K::Kw(Keyword::Await) => {
                self.bump();
                ExprKind::Await(Box::new(self.call()?))
            }
            K::Kw(Keyword::Unsafe) => {
                self.bump();
                let inner = if self.kind() == K::Indent { self.block_expr()? } else { self.call()? };
                ExprKind::Unsafe(Box::new(inner))
            }
            _ => {
                self.error_here("expected an expression")?;
                unreachable!()
            }
        };
        Ok(Expr { kind, span: self.span_from(start) })
    }

    /// `(name: Type)`: a parenthesised parameter with a type.
    fn typed_param_ahead(&self) -> bool {
        let mut n = 1;
        if self.peek_at(n).kind == K::Kw(Keyword::Mut) {
            n += 1;
        }
        self.peek_at(n).kind == K::Ident && self.peek_at(n + 1).kind == K::P(Punct::Colon)
    }

    fn struct_fields(&mut self) -> PResult<Vec<(String, Expr)>> {
        self.with_else_taken(false, |p| p.struct_fields_inner())
    }

    fn struct_fields_inner(&mut self) -> PResult<Vec<(String, Expr)>> {
        self.expect_p(Punct::LBrace)?;
        let mut fields = Vec::new();
        while !self.at_p(Punct::RBrace) {
            let s = self.peek().span.clone();
            let name = self.ident()?;
            let value = if self.eat_p(Punct::Colon) {
                self.expr()?
            } else {
                Expr { kind: ExprKind::Name(name.clone()), span: s }
            };
            fields.push((name, value));
            if !self.eat_p(Punct::Comma) {
                break;
            }
        }
        self.expect_p(Punct::RBrace)?;
        Ok(fields)
    }

    fn if_expr(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        self.bump(); // if
        if self.eat_kw(Keyword::Let) {
            let pat = self.pattern()?;
            self.expect_p(Punct::Assign)?;
            let value = self.expr()?;
            self.expect_kw(Keyword::Then)?;
            let then = self.with_else_taken(true, |p| p.body())?;
            let else_ = self.else_branch()?;
            return Ok(Expr {
                kind: ExprKind::IfLet { pat, value: Box::new(value), then: Box::new(then), else_ },
                span: self.span_from(start),
            });
        }
        let cond = self.expr()?;
        self.expect_kw(Keyword::Then)?;
        let then = self.with_else_taken(true, |p| p.body())?;
        let else_ = self.else_branch()?;
        Ok(Expr { kind: ExprKind::If { cond: Box::new(cond), then: Box::new(then), else_ }, span: self.span_from(start) })
    }

    fn else_branch(&mut self) -> PResult<Option<Box<Expr>>> {
        if self.newline_then(|k, _| k == K::Kw(Keyword::Else)) {
            self.skip_newlines();
        }
        if !self.eat_kw(Keyword::Else) {
            return Ok(None);
        }
        if self.at_kw(Keyword::If) {
            return Ok(Some(Box::new(self.if_expr()?)));
        }
        Ok(Some(Box::new(self.body()?)))
    }

    /// `| pat [when guard] -> body`, inline or one per line in a block.
    fn arms(&mut self) -> PResult<Vec<Arm>> {
        let mut arms = Vec::new();
        let block = self.kind() == K::Indent;
        if block {
            self.bump();
        }
        loop {
            if block {
                self.skip_newlines();
                if self.kind() == K::Dedent {
                    self.bump();
                    break;
                }
                if self.kind() == K::Eof {
                    break;
                }
            } else if self.newline_then(|k, _| k == K::P(Punct::Pipe)) && !arms.is_empty() {
                self.skip_newlines();
            }
            if !self.at_p(Punct::Pipe) {
                if block {
                    let _ = self.error_here("expected `|` and a match arm");
                    self.skip_line();
                    continue;
                }
                break;
            }
            self.bump(); // |
            let r: PResult<Arm> = (|| {
                let pat = self.pattern()?;
                let guard = if self.eat_kw(Keyword::When) { Some(self.expr()?) } else { None };
                self.expect_p(Punct::Arrow)?;
                let body = self.body()?;
                Ok(Arm { pat, guard, body })
            })();
            match r {
                Ok(arm) => arms.push(arm),
                Err(()) if block => self.skip_line(),
                Err(()) => return Err(()),
            }
        }
        Ok(arms)
    }

    /// `( … )`: unit, an operator as a function, a group or a tuple. A
    /// group holding `_` is a closure (D321).
    fn paren(&mut self) -> PResult<Expr> {
        let start = self.peek().span.start;
        self.bump(); // (
        if self.eat_p(Punct::RParen) {
            return Ok(Expr { kind: ExprKind::Unit, span: self.span_from(start) });
        }
        if let Some(op) = self.op_ref() {
            return Ok(Expr { kind: ExprKind::OpRef(op), span: self.span_from(start) });
        }
        let first = self.expr()?;
        let mut e = if self.at_p(Punct::Comma) {
            let mut items = vec![first];
            while self.eat_p(Punct::Comma) {
                if self.at_p(Punct::RParen) {
                    break;
                }
                items.push(self.expr()?);
            }
            self.expect_p(Punct::RParen)?;
            Expr { kind: ExprKind::Tuple(items), span: self.span_from(start) }
        } else {
            // A closure block inside parentheses ends at the `)` line.
            self.skip_newlines();
            self.expect_p(Punct::RParen)?;
            let mut inner = first;
            inner.span = self.span_from(start);
            inner
        };
        let mut holes = Vec::new();
        number_holes(&mut e, &mut holes);
        if !holes.is_empty() {
            let span = e.span.clone();
            let params: Vec<Pat> = holes
                .into_iter()
                .map(|name| Pat { kind: PatKind::Bind { name, mutable: false }, span: span.clone() })
                .collect();
            e = Expr { kind: ExprKind::Closure { types: vec![None; params.len()], params, unit: false, body: Box::new(e) }, span };
        }
        Ok(e)
    }

    fn op_ref(&mut self) -> Option<BinOp> {
        let op = match self.kind() {
            K::P(Punct::Plus) => BinOp::Add,
            K::P(Punct::Minus) => BinOp::Sub,
            K::P(Punct::Star) => BinOp::Mul,
            K::P(Punct::Slash) => BinOp::Div,
            K::P(Punct::Percent) => BinOp::Rem,
            K::P(Punct::EqEq) => BinOp::Eq,
            K::P(Punct::NotEq) => BinOp::Ne,
            K::P(Punct::Lt) => BinOp::Lt,
            K::P(Punct::LtEq) => BinOp::Le,
            K::P(Punct::Gt) => BinOp::Gt,
            K::P(Punct::GtEq) => BinOp::Ge,
            K::P(Punct::DoubleAmp) => BinOp::And,
            K::P(Punct::Caret) => BinOp::Xor,
            K::P(Punct::StarPercent) => BinOp::WrapMul,
            K::P(Punct::PlusPercent) => BinOp::WrapAdd,
            _ => return None,
        };
        if self.peek_at(1).kind != K::P(Punct::RParen) {
            return None;
        }
        self.bump();
        self.bump();
        Some(op)
    }

    // ----- literals

    fn literal(&mut self, t: Tok) -> PResult<ExprKind> {
        let text = &self.src[t.span.clone()];
        let first = text.as_bytes()[0];
        if first == b'"' {
            return Ok(ExprKind::Str(self.string_parts(t.span.start + 1, t.span.end - 1, true)?));
        }
        if text.starts_with("r\"") {
            return Ok(ExprKind::Str(vec![StrPart::Text(text[2..text.len() - 1].to_string())]));
        }
        if text.starts_with("b\"") {
            let parts = self.string_parts(t.span.start + 2, t.span.end - 1, true)?;
            let mut bytes = Vec::new();
            for p in parts {
                if let StrPart::Text(s) = p {
                    bytes.extend(s.bytes());
                }
            }
            return Ok(ExprKind::Bytes(bytes));
        }
        if first == b'\'' {
            let inner = &text[1..text.len() - 1];
            let s = unescape(inner).map_err(|m| self.error(t.span.clone(), m))?;
            let mut chars = s.chars();
            let c = chars.next().unwrap_or('\0');
            return Ok(ExprKind::Char(c));
        }
        // A number. Strip `_` separators and a type suffix (`0_u32`, D44).
        let mut digits = String::new();
        let bytes: Vec<char> = text.chars().collect();
        let mut i = 0;
        let (radix, skip) = if text.starts_with("0x") || text.starts_with("0X") {
            (16, 2)
        } else if text.starts_with("0b") && text.len() > 2 && text[2..].chars().all(|c| c == '0' || c == '1' || c == '_' || c.is_ascii_alphabetic()) {
            (2, 2)
        } else if text.starts_with("0o") {
            (8, 2)
        } else {
            (10, 0)
        };
        i += skip;
        let mut float = false;
        while i < bytes.len() {
            let c = bytes[i];
            if c == '_' {
                if i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphabetic() && (radix != 16 || !bytes[i + 1].is_ascii_hexdigit() || bytes[i + 1] == 'u' || bytes[i + 1] == 'i' || bytes[i + 1] == 'f') {
                    // suffix
                    if bytes[i + 1] == 'f' {
                        float = true;
                    }
                    break;
                }
                i += 1;
                continue;
            }
            if radix == 10 && (c == '.' || c == 'e' || c == 'E' || ((c == '-' || c == '+') && i > 0 && matches!(bytes[i - 1], 'e' | 'E'))) {
                float = true;
                digits.push(c);
                i += 1;
                continue;
            }
            if c.is_digit(radix) {
                digits.push(c);
                i += 1;
                continue;
            }
            break;
        }
        if float {
            match digits.parse::<f64>() {
                Ok(f) => Ok(ExprKind::Float(f)),
                Err(_) => {
                    self.error(t.span.clone(), format!("`{text}` is not a number"));
                    Err(())
                }
            }
        } else {
            match i128::from_str_radix(&digits, radix) {
                Ok(n) => Ok(ExprKind::Int(n)),
                Err(_) => {
                    self.error(t.span.clone(), format!("`{text}` is not a number"));
                    Err(())
                }
            }
        }
    }

    /// The text between a string's quotes, with `#{expr:spec}` holes.
    fn string_parts(&mut self, start: usize, end: usize, escapes: bool) -> PResult<Vec<StrPart>> {
        let s = &self.src[start..end];
        let bytes = s.as_bytes();
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' && escapes {
                let len = s[i + 1..].chars().next().map(|c| c.len_utf8()).unwrap_or(0);
                let mut esc_end = i + 1 + len;
                if s[i + 1..].starts_with("u{") {
                    esc_end = s[i..].find('}').map(|p| i + p + 1).unwrap_or(bytes.len());
                }
                match unescape(&s[i..esc_end]) {
                    Ok(u) => text.push_str(&u),
                    Err(m) => self.error(start + i..start + esc_end, m),
                }
                i = esc_end;
                continue;
            }
            if bytes[i] == b'#' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                // Find the matching `}`.
                let hole_start = i + 2;
                let mut depth = 1;
                let mut j = hole_start;
                let mut in_str = false;
                while j < bytes.len() {
                    match bytes[j] {
                        b'"' => in_str = !in_str,
                        b'{' if !in_str => depth += 1,
                        b'}' if !in_str => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                if j >= bytes.len() {
                    self.error(start + i..end, "unclosed `#{` in string");
                    return Err(());
                }
                let inner = &s[hole_start..j];
                let (expr_text, spec) = split_spec(inner);
                if !text.is_empty() {
                    parts.push(StrPart::Text(std::mem::take(&mut text)));
                }
                let expr = self.sub_expr(start + hole_start, start + hole_start + expr_text.len())?;
                parts.push(StrPart::Hole { expr, spec: spec.map(|s| s.to_string()) });
                i = j + 1;
                continue;
            }
            let c = s[i..].chars().next().unwrap();
            text.push(c);
            i += c.len_utf8();
        }
        if !text.is_empty() || parts.is_empty() {
            parts.push(StrPart::Text(text));
        }
        Ok(parts)
    }

    /// Parse the expression in `src[start..end]` (a string hole).
    fn sub_expr(&mut self, start: usize, end: usize) -> PResult<Expr> {
        let mut errors = Vec::new();
        let mut toks = layout(&self.src[start..end], start, &mut errors);
        // A hole is one line: drop the layout's line events before EOF.
        toks.retain(|t| !matches!(t.kind, K::Newline | K::Indent | K::Dedent));
        let mut p = Parser { src: self.src, toks, pos: 0, errors, base: start, else_taken: false };
        let e = p.expr();
        if e.is_ok() && p.kind() != K::Eof {
            let _ = p.error_here("expected the end of the hole");
        }
        self.errors.append(&mut p.errors);
        e
    }
}

/// The name a `.name` shorthand binds its argument to.
pub const SHORTHAND: &str = "_it";

/// Can this pattern fail to match, going by its spelling?
fn can_fail(p: &Pat) -> bool {
    match &p.kind {
        PatKind::Wild | PatKind::Bind { .. } | PatKind::Unit => false,
        PatKind::Tuple(ps) => ps.iter().any(can_fail),
        PatKind::Struct { fields, .. } => fields.iter().any(|f| can_fail(&f.1)),
        PatKind::As(p, _) => can_fail(p),
        _ => true,
    }
}

/// Replace each `_` in a group (not inside a nested closure or group) by a
/// numbered parameter name.
fn number_holes(e: &mut Expr, holes: &mut Vec<String>) {
    match &mut e.kind {
        ExprKind::Name(n) if n == "_" => {
            let name = format!("_{}", holes.len());
            holes.push(name.clone());
            *n = name;
        }
        ExprKind::Closure { .. } | ExprKind::Function(_) => {}
        ExprKind::Field(a, _) | ExprKind::Unary(_, a) | ExprKind::Move(a) | ExprKind::Unsafe(a) | ExprKind::Await(a) => number_holes(a, holes),
        ExprKind::Ref { expr, .. } => number_holes(expr, holes),
        ExprKind::Try { expr, .. } => number_holes(expr, holes),
        ExprKind::Call(f, args) => {
            number_holes(f, holes);
            for a in args {
                number_holes(&mut a.value, holes);
            }
        }
        ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) => {
            number_holes(a, holes);
            number_holes(b, holes);
        }
        ExprKind::Tuple(items) | ExprKind::Array(items) => {
            for i in items {
                number_holes(i, holes);
            }
        }
        _ => {}
    }
}

/// `n:>5` → (`n`, `>5`). A spec is the text after the last `:` when it
/// looks like one: alignment, width, precision, `?`.
fn split_spec(inner: &str) -> (&str, Option<&str>) {
    if let Some(pos) = inner.rfind(':') {
        let spec = &inner[pos + 1..];
        let looks = !spec.is_empty()
            && spec.chars().all(|c| c.is_ascii_digit() || matches!(c, '<' | '>' | '^' | '.' | '?' | 'x' | 'X' | 'b' | 'o' | 'e' | '+' | '#' | '0'));
        if looks && !inner[..pos].ends_with(':') {
            return (&inner[..pos], Some(spec));
        }
    }
    (inner, None)
}

fn unescape(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('#') => out.push('#'),
            Some('u') => {
                let rest: String = chars.by_ref().take_while(|&c| c != '}').collect();
                let hex = rest.trim_start_matches('{');
                let n = u32::from_str_radix(hex, 16).map_err(|_| format!("bad escape `\\u{rest}}}`"))?;
                out.push(char::from_u32(n).ok_or("bad unicode escape")?);
            }
            Some(other) => return Err(format!("unknown escape `\\{other}`")),
            None => return Err("a string ends in `\\`".into()),
        }
    }
    Ok(out)
}

/// The laid-out token stream, one logical line per output line (for
/// debugging the layout rule: `nozomi tokens file.nz`).
pub fn debug_tokens(source: &str) -> String {
    let mut errors = Vec::new();
    let toks = layout(source, 0, &mut errors);
    let mut out = String::new();
    for t in &toks {
        match t.kind {
            K::Newline => out.push_str("⏎\n"),
            K::Indent => out.push_str("{INDENT} "),
            K::Dedent => out.push_str("{DEDENT} "),
            K::Eof => out.push_str("{EOF}"),
            _ => {
                out.push_str(&source[t.span.clone()]);
                out.push(if t.touches { '·' } else { ' ' });
            }
        }
    }
    out
}

/// Parse a type written in Nozomi syntax (`Vector<T> -> (T -> U) -> Vector<U>`).
pub fn parse_type(src: &str) -> Result<Type, Vec<ParseError>> {
    let mut errors = Vec::new();
    let mut toks = layout(src, 0, &mut errors);
    toks.retain(|t| !matches!(t.kind, K::Newline | K::Indent | K::Dedent));
    let mut p = Parser { src, toks, pos: 0, errors, base: 0, else_taken: false };
    let t = p.ty();
    if p.kind() != K::Eof {
        let _ = p.error_here("expected the end of the type");
    }
    match t {
        Ok(t) if p.errors.is_empty() => Ok(t),
        _ => Err(p.errors),
    }
}
