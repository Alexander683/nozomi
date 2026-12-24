//! The parser: layout events into a lossless syntax tree.
//!
//! The parser walks the layout events of [`crate::layout`] and builds nodes
//! in [`crate::tree::Builder`]. Two properties hold throughout:
//!
//! * **Nothing is dropped.** Every token event is emitted as a leaf exactly
//!   once, so `Tree::to_text` reconstructs the source. A construct the parser
//!   cannot place is wrapped in `NodeKind::Error` rather than skipped.
//! * **Nothing stops the parse.** Failures are recorded as [`ParseError`] and
//!   the parse carries on from the next token.
//!
//! The rules cited below are the ones from `docs/research/review-syntax-inference.md`:
//! spacing of calls and members (D169), the precedence table (D147, D149,
//! D170, D175), pipe semantics (D138, D150, D177, D293), and the layout
//! authority of the layout pass (D204).

use crate::layout::{Event, EventKind, Layouted};
use crate::lexer::{Keyword, Lexed, Punct, Token, TokenKind};
use crate::tree::{Builder, NodeKind};

/// Parses a layouted token stream into the builder's tree.
pub struct Parser<'a, 'b> {
    lexed: &'a Lexed,
    layouted: &'b Layouted,
    builder: &'b mut Builder<'a>,
    /// Index of the next event to look at.
    pos: usize,
    /// Depth of open `[`, `(` and `{`, for error recovery and arm patterns.
    depth: u32,
    /// Index of the token most recently emitted, for the spacing rules (D169).
    prev_token: Option<u32>,
    /// Nesting of `|` arms. Inside an arm body a `|` starts the next arm
    /// instead of being the `||` operator (D141).
    arm_depth: u32,
    /// Set while an `enum` body is parsed: a `|` line is a variant there.
    enum_body: bool,
    /// Nesting inside a juxtaposed argument, `await` or `unsafe`. A trailing
    /// `.await` belongs to the whole call, so the nested call that
    /// parses an argument or the awaited expression leaves it for the outer
    /// call (D170).
    await_guard: u32,
    /// The next `else` belongs to the `if` or `let` being parsed, not to a
    /// `try` inside it (D342).
    else_taken: bool,
}

/// Operator precedence (D147, D149), the same table as the compiler's. A
/// larger number binds tighter.
mod prec {
    pub const OR: u8 = 1;
    pub const AND: u8 = 2;
    /// `==`, `<` and the like, which don't chain (D175).
    pub const COMPARE: u8 = 3;
    pub const CARET: u8 = 4;
    pub const PIPE: u8 = 5;
    pub const SHIFT: u8 = 6;
    pub const ADD: u8 = 7;
    pub const MUL: u8 = 8;
}

impl<'a, 'b> Parser<'a, 'b> {
    pub fn new(lexed: &'a Lexed, layouted: &'b Layouted, builder: &'b mut Builder<'a>) -> Self {
        let parser = Parser {
            lexed,
            layouted,
            builder,
            pos: 0,
            depth: 0,
            prev_token: None,
            arm_depth: 0,
            enum_body: false,
            await_guard: 0,
            else_taken: false,
        };
        // Lexing and layout errors are part of the parse; the tree keeps the
        // tokens they point at.
        for error in &lexed.errors {
            parser.builder.error(error.range.clone(), error.message.clone());
        }
        for error in &layouted.errors {
            parser.builder.error(error.range.clone(), error.message.clone());
        }
        parser
    }

    /// Parse the whole stream.
    pub fn run(&mut self) {
        self.builder.open(NodeKind::File);
        self.statements();
        // Anything the loops left over is kept rather than dropped. Layout
        // noise carries no tokens (a NEWLINE, or an INDENT/DEDENT pair that
        // closes a block the loops abandoned mid-expression), so pass over
        // it and keep every token that remains; a flat token is always
        // lossless.
        while let Some(event) = self.peek() {
            if event.kind == EventKind::Token {
                self.take();
            } else {
                self.bump();
            }
        }
        self.builder.close();
    }

    // ---------------------------------------------------------------- events

    fn peek(&self) -> Option<Event> {
        self.layouted.events.get(self.pos).copied()
    }

    fn bump(&mut self) {
        self.pos += 1;
    }

    /// The token kind of the next event, if it is a token.
    fn next_kind(&self) -> Option<TokenKind> {
        match self.peek() {
            Some(event) if event.kind == EventKind::Token => {
                Some(self.lexed.tokens[event.token as usize].kind)
            }
            _ => None,
        }
    }

    fn next_punct(&self) -> Option<Punct> {
        match self.next_kind() {
            Some(TokenKind::Punct(punct)) => Some(punct),
            _ => None,
        }
    }

    fn next_kw(&self) -> Option<Keyword> {
        match self.next_kind() {
            Some(TokenKind::Keyword(keyword)) => Some(keyword),
            _ => None,
        }
    }

    fn at_token(&self) -> bool {
        matches!(self.peek(), Some(event) if event.kind == EventKind::Token)
    }

    fn at_punct(&self, punct: Punct) -> bool {
        self.next_punct() == Some(punct)
    }

    /// The punctuation of the token *after* the next one.
    fn at_next_punct(&self, punct: Punct) -> bool {
        match self.layouted.events.get(self.pos + 1) {
            Some(event) if event.kind == EventKind::Token => {
                matches!(
                    self.lexed.tokens[event.token as usize].kind,
                    TokenKind::Punct(found) if found == punct
                )
            }
            _ => false,
        }
    }

    fn at_kw(&self, keyword: Keyword) -> bool {
        self.next_kw() == Some(keyword)
    }

    fn at_ident(&self) -> bool {
        matches!(self.next_kind(), Some(TokenKind::Ident))
    }

    fn at_literal(&self) -> bool {
        matches!(self.next_kind(), Some(TokenKind::Literal))
    }

    fn at_lifetime(&self) -> bool {
        matches!(self.next_kind(), Some(TokenKind::Lifetime))
    }

    /// The text of the next token. No allocation: it borrows the source
    /// (task 13 — `declaration` asks for it on every Ident statement).
    fn next_text(&self) -> &'a str {
        match self.peek() {
            Some(event) if event.kind == EventKind::Token => {
                self.lexed.tokens[event.token as usize].text(self.lexed.source.as_str())
            }
            _ => "",
        }
    }

    /// Emit the next token as a leaf and move past it.
    fn take(&mut self) -> bool {
        match self.peek() {
            Some(event) if event.kind == EventKind::Token => {
                self.track_bracket(event.token);
                self.builder.token(event.token);
                self.prev_token = Some(event.token);
                self.bump();
                true
            }
            _ => false,
        }
    }

    fn take_punct(&mut self, punct: Punct) -> bool {
        if self.at_punct(punct) {
            self.take()
        } else {
            false
        }
    }

    fn take_kw(&mut self, keyword: Keyword) -> bool {
        if self.at_kw(keyword) {
            self.take()
        } else {
            false
        }
    }

    /// Required token: an error when it is missing.
    fn expect_punct(&mut self, punct: Punct) -> bool {
        if self.take_punct(punct) {
            true
        } else {
            self.error_here(format!("expected `{}`", punct.text()));
            false
        }
    }

    fn track_bracket(&mut self, token: u32) {
        match self.lexed.tokens[token as usize].kind {
            TokenKind::Punct(Punct::LParen)
            | TokenKind::Punct(Punct::LBracket)
            | TokenKind::Punct(Punct::LBrace) => self.depth += 1,
            TokenKind::Punct(Punct::RParen)
            | TokenKind::Punct(Punct::RBracket)
            | TokenKind::Punct(Punct::RBrace) => self.depth = self.depth.saturating_sub(1),
            _ => {}
        }
    }

    fn range_here(&self) -> std::ops::Range<usize> {
        match self.peek() {
            Some(event) if event.kind == EventKind::Token => {
                self.lexed.tokens[event.token as usize].range.clone()
            }
            Some(_) => 0..0,
            None => self.lexed.source.len()..self.lexed.source.len(),
        }
    }

    fn error_here(&mut self, message: impl Into<String>) {
        let range = self.range_here();
        self.builder.error(range, message);
    }

    fn open(&mut self, kind: NodeKind) {
        self.builder.open(kind);
    }

    fn close(&mut self) {
        self.builder.close();
    }

    // ---------------------------------------------------------------- blocks

    /// A run of statements, ending at a DEDENT or the end of the stream.
    ///
    /// Newlines carry no tokens, so they are simply passed over; the layout
    /// pass has already decided where the statements end (D204). Under the
    /// NEWLINE-before-DEDENT rule (task 7b in `TODO.md`), a block always
    /// ends with NEWLINEs followed by one DEDENT, which this loop consumes;
    /// the header that opened the block does not eat it.
    fn statements(&mut self) {
        loop {
            match self.peek() {
                None => break,
                Some(event) if event.kind == EventKind::Newline => self.bump(),
                Some(event) if event.kind == EventKind::Dedent => {
                    self.bump();
                    break;
                }
                Some(event) if event.kind == EventKind::Indent => {
                    // A stray indentation opens a block nobody asked for.
                    self.bump();
                    self.open(NodeKind::Block);
                    self.statements();
                    self.close();
                }
                Some(_) => self.declaration(),
            }
        }
    }

    /// The indented body under a header, when one follows.
    ///
    /// Returns false when no block is there, leaving the parser on the line
    /// that follows the header. The header line ends with exactly one
    /// NEWLINE; the block starts at an INDENT (task 7b in `TODO.md`).
    fn block(&mut self) -> bool {
        // Pass over the newline that ends the header line.
        while matches!(self.peek(), Some(event) if event.kind == EventKind::Newline) {
            self.bump();
        }
        if !matches!(self.peek(), Some(event) if event.kind == EventKind::Indent) {
            return false;
        }
        self.bump();
        self.open(NodeKind::Block);
        // A `match` in an arm has arms of its own.
        let arms = std::mem::take(&mut self.arm_depth);
        self.with_else_taken(false, |p| p.statements());
        self.arm_depth = arms;
        self.close();
        true
    }

    /// An indented block, or a single expression on the header's own line.
    fn block_or_body(&mut self) {
        let mut scan = self.pos;
        let mut indented = false;
        while let Some(event) = self.layouted.events.get(scan) {
            match event.kind {
                EventKind::Newline => scan += 1,
                EventKind::Indent => {
                    indented = true;
                    break;
                }
                _ => break,
            }
        }
        if indented {
            self.pos = scan;
            self.block();
        } else {
            self.expression(0);
        }
    }

    // ------------------------------------------------------- declarations

    /// One declaration or statement: an item, a definition, or a statement.
    fn declaration(&mut self) {
        let before = self.pos;
        if self.at_punct(Punct::Hash) {
            self.attribute();
        } else if self.at_punct(Punct::Pipe) && self.enum_body {
            self.enum_variant();
        } else if self.at_punct(Punct::Pipe) && !self.in_arm() {
            self.arm();
        } else {
            match self.next_kind() {
                Some(TokenKind::Keyword(Keyword::Next)) if self.field_ahead() => self.field(),
                Some(TokenKind::Keyword(Keyword::Use)) => self.use_item(),
                Some(TokenKind::Keyword(Keyword::Struct)) => self.struct_item(),
                Some(TokenKind::Keyword(Keyword::Enum)) => self.enum_item(),
                Some(TokenKind::Keyword(Keyword::Trait)) => self.trait_item(),
                Some(TokenKind::Keyword(Keyword::Impl)) => self.impl_item(),
                Some(TokenKind::Keyword(Keyword::Const)) => self.const_item(),
                Some(TokenKind::Keyword(Keyword::Type)) => self.type_alias(),
                Some(TokenKind::Keyword(Keyword::Distinct)) => self.type_alias(),
                // `unsafe let`, `unsafe val` (D345).
                Some(TokenKind::Keyword(Keyword::Unsafe)) if self.unsafe_item_ahead() => {
                    self.take();
                }
                Some(TokenKind::Keyword(Keyword::Val)) => self.val_line(),
                Some(TokenKind::Keyword(Keyword::Let)) => self.let_statement(),
                Some(TokenKind::Keyword(Keyword::For)) | Some(TokenKind::Keyword(Keyword::Par)) => {
                    self.for_statement()
                }
                Some(TokenKind::Keyword(Keyword::While)) => self.while_statement(),
                Some(TokenKind::Keyword(Keyword::If)) => self.if_statement(),
                Some(TokenKind::Keyword(Keyword::Match)) => self.match_expression(),
                Some(TokenKind::Keyword(Keyword::Return)) | Some(TokenKind::Keyword(Keyword::Next)) => {
                    self.jump()
                }
                // `package val …`, `default val …` (D179): val_line takes the modifier.
                Some(TokenKind::Ident)
                    if matches!(self.next_text(), "package" | "default")
                        && matches!(
                            self.layouted.events.get(self.pos + 1).map(|e| e.kind),
                            Some(EventKind::Token)
                        )
                        && matches!(
                            self.lexed.tokens[self.layouted.events[self.pos + 1].token as usize]
                                .kind,
                            TokenKind::Keyword(Keyword::Val)
                        ) =>
                {
                    self.val_line();
                }
                Some(TokenKind::Ident) if self.next_text() == "extern" => self.extern_item(),
                Some(TokenKind::Ident) if self.next_text() == "select" => self.select_statement(),
                // `id: u64` — a field line in a struct.
                Some(TokenKind::Ident) if self.field_ahead() => self.field(),
                _ => self.statement(),
            }
        }
        // Progress: a declaration that consumed nothing keeps its token.
        if self.pos == before && self.at_token() {
            self.open(NodeKind::Error);
            self.take();
            self.close();
        }
    }

    /// `#[attr(args)]`.
    fn attribute(&mut self) {
        self.open(NodeKind::Attribute);
        self.take(); // `#`
        self.take_punct(Punct::LBracket);
        while self.at_token() && !self.at_punct(Punct::RBracket) {
            self.take();
        }
        self.take_punct(Punct::RBracket);
        self.close();
    }

    /// `use path`.
    fn use_item(&mut self) {
        self.open(NodeKind::UseItem);
        self.take(); // `use`
        self.path();
        self.close();
    }

    /// `extern import "zlib.h" as zlib`.
    fn extern_item(&mut self) {
        self.open(NodeKind::ExternItem);
        while self.at_token() {
            self.take();
        }
        self.close();
    }

    /// A dotted path: `crate::order::Order`.
    fn path(&mut self) {
        self.open(NodeKind::Path);
        while self.at_token() {
            if self.at_punct(Punct::ColonColon) {
                self.take();
                continue;
            }
            if self.at_ident() || self.at_lifetime() {
                self.take();
                continue;
            }
            // A generic list after the last segment.
            if self.at_punct(Punct::Lt) && self.depth == 0 {
                self.generics();
                continue;
            }
            break;
        }
        self.close();
    }

    /// `name` with an optional generic list, as in `Vector<T>` or
    /// `largest<T: Shape>`.
    fn name_and_generics(&mut self) {
        // DESIGN-Q: which keywords may name definitions? `next` is one,
        // because an iterator's method is named `next`.
        if self.at_ident() || self.at_kw(Keyword::Next) {
            self.take();
            // A path of segments: `sqlite::sqlite3` (the same shape `atom`
            // builds for expressions).
            while self.at_punct(Punct::ColonColon) {
                self.take();
                if self.at_ident() || self.at_kw(Keyword::Next) {
                    self.take();
                }
            }
        }
        if self.at_punct(Punct::Lt) {
            self.generics();
        }
    }

    /// A generic list `<…>`. The lexer splits `>>` into two `>` so nested
    /// lists close correctly.
    fn generics(&mut self) {
        self.open(NodeKind::Generics);
        self.take(); // `<`
        let mut level = 1u32;
        while self.at_token() {
            match self.next_punct() {
                Some(Punct::Lt) => {
                    level += 1;
                    self.take();
                }
                Some(Punct::Gt) => {
                    level -= 1;
                    self.take();
                    if level == 0 {
                        break;
                    }
                }
                Some(Punct::Comma) => {
                    self.take();
                }
                _ => {
                    self.take();
                }
            }
        }
        self.close();
    }

    /// `struct Name [generics]` and its field block.
    fn struct_item(&mut self) {
        self.open(NodeKind::StructItem);
        self.take(); // `struct`
        self.name_and_generics();
        self.deriving();
        self.block();
        self.close();
    }

    /// `enum Name` and its variant lines.
    fn enum_item(&mut self) {
        self.open(NodeKind::EnumItem);
        self.take(); // `enum`
        self.name_and_generics();
        self.deriving();
        // A `|` line under an `enum` names a variant, not a match arm.
        self.enum_body = true;
        self.block();
        self.enum_body = false;
        self.close();
    }

    /// `deriving Copy, Json.Encode` after a type's name (D314, D330).
    fn deriving(&mut self) {
        if self.at_ident() && self.next_text() == "deriving" {
            while self.at_token() {
                self.take();
            }
        }
    }

    /// Is an identifier followed by `:`? Then the line is a field. A field
    /// may be called `next`.
    fn field_ahead(&self) -> bool {
        if !self.at_ident() && !self.at_kw(Keyword::Next) {
            return false;
        }
        self.at_next_punct(Punct::Colon)
    }

    /// `id: u64` in a struct, or `name: value` in a struct literal.
    fn field(&mut self) {
        self.open(NodeKind::Field);
        if self.at_ident() || self.at_kw(Keyword::Next) {
            self.take();
        }
        if self.take_punct(Punct::Colon) {
            let before = self.pos;
            self.type_chain();
            if self.pos == before {
                // Not a type: `status: .Pending`.
                self.expression(0);
            }
        }
        self.close();
    }

    /// `| Pending`, `| Shipped Time` (D182: positional variants).
    fn enum_variant(&mut self) {
        self.open(NodeKind::EnumVariant);
        self.take(); // `|`
        while self.at_token() && !self.at_punct(Punct::Pipe) {
            self.take();
        }
        self.close();
    }

    /// `trait Name` and its `val` lines.
    fn trait_item(&mut self) {
        self.open(NodeKind::TraitItem);
        self.take(); // `trait`
        self.name_and_generics();
        self.block();
        self.close();
    }

    /// `impl Name` or `impl Trait for Name`, and its body.
    fn impl_item(&mut self) {
        self.open(NodeKind::ImplItem);
        self.take(); // `impl`
        self.name_and_generics();
        while self.at_token() && !self.at_punct(Punct::Lt) {
            self.take();
        }
        if self.at_punct(Punct::Lt) {
            self.generics();
        }
        self.take_kw(Keyword::For);
        self.name_and_generics();
        self.block();
        self.close();
    }

    /// `const NAME: Type = expr`.
    fn const_item(&mut self) {
        self.open(NodeKind::ConstItem);
        self.take(); // `const`
        if self.at_ident() {
            self.take();
        }
        if self.take_punct(Punct::Colon) {
            self.type_expression();
        }
        if self.take_punct(Punct::Assign) {
            self.expression(0);
        }
        self.close();
    }

    /// `type Name = …` or `distinct Name = …`.
    fn type_alias(&mut self) {
        self.open(NodeKind::TypeAlias);
        self.take(); // `type` or `distinct`
        if self.at_ident() {
            self.take();
        }
        if self.at_punct(Punct::Lt) {
            self.generics();
        }
        if self.take_punct(Punct::Assign) {
            self.type_expression();
        }
        self.close();
    }

    fn block_or_call(&mut self) {
        if self.layouted.events.get(self.pos).is_some_and(|e| e.kind == EventKind::Indent) {
            self.block_or_body();
        } else if matches!(self.next_punct(), Some(Punct::Amp | Punct::Star)) {
            self.unary();
        } else {
            self.call();
        }
    }

    fn unsafe_item_ahead(&self) -> bool {
        self.layouted.events.get(self.pos + 1).is_some_and(|e| {
            e.kind == EventKind::Token && matches!(self.lexed.tokens[e.token as usize].kind, TokenKind::Keyword(Keyword::Let | Keyword::Val))
        })
    }

    /// `val name : types`, with `package` / `default` modifiers.
    fn val_line(&mut self) {
        self.open(NodeKind::ValLine);
        // `package val …`, `default val …`
        while self.at_ident() && matches!(self.next_text(), "package" | "default") {
            self.take();
        }
        self.take(); // `val`
        self.name_and_generics();
        if self.take_punct(Punct::Colon) {
            self.type_chain();
        }
        self.close();
    }

    /// A type expression: `&T`, `[T]`, `(A, B)`, `T?`, `dyn T`.
    fn type_expression(&mut self) {
        self.open(NodeKind::Type);
        self.type_inner();
        self.close();
    }

    fn type_inner(&mut self) {
        match self.next_punct() {
            Some(Punct::Amp) => {
                self.open(NodeKind::TypeRef);
                self.take(); // `&`
                self.take_kw(Keyword::Mut);
                if self.at_lifetime() {
                    self.take();
                }
                self.type_inner();
                self.close();
            }
            Some(Punct::Star) => {
                // `*mut T` / `*const T`: raw pointer types (D276: `*` remains
                // for raw pointers).
                self.open(NodeKind::TypePtr);
                self.take(); // `*`
                self.take_kw(Keyword::Mut);
                self.take_kw(Keyword::Const);
                if self.at_lifetime() {
                    self.take();
                }
                self.type_inner();
                self.close();
            }
            Some(Punct::LBracket) => {
                self.open(NodeKind::TypeArray);
                self.take(); // `[`
                self.type_chain();
                if self.take_punct(Punct::Semicolon) {
                    self.expression(0);
                }
                self.take_punct(Punct::RBracket);
                self.close();
            }
            Some(Punct::LParen) => {
                self.open(NodeKind::TypeTuple);
                self.take(); // `(`
                while self.at_token() && !self.at_punct(Punct::RParen) {
                    if self.at_punct(Punct::Comma) {
                        self.take();
                        continue;
                    }
                    let before = self.pos;
                    self.type_inner();
                    if self.pos == before {
                        // A type that consumes nothing would loop forever;
                        // leave the token to the caller's recovery.
                        break;
                    }
                }
                self.take_punct(Punct::RParen);
                self.close();
            }
            Some(Punct::Tilde) => {
                // `~dry_run:bool = false` in a `val` line.
                self.open(NodeKind::LabeledParam);
                self.take(); // `~`
                if self.take_punct(Punct::LParen) {
                    while self.at_token() && !self.at_punct(Punct::RParen) {
                        self.take();
                    }
                    self.take_punct(Punct::RParen);
                } else {
                    if self.at_ident() {
                        self.take();
                    }
                    if self.take_punct(Punct::Colon) {
                        self.type_inner();
                    }
                    if self.take_punct(Punct::Assign) {
                        self.expression(0);
                    }
                }
                self.close();
            }
            _ => {
                if self.at_kw(Keyword::Async) || self.at_kw(Keyword::Move) {
                    self.take();
                }
                if self.at_ident()
                    && matches!(self.next_text(), "dyn" | "impl" | "distinct" | "function")
                {
                    self.take();
                }
                // `distinct`, `function` and `impl` are keywords, not idents.
                if self.at_kw(Keyword::Distinct) || self.at_kw(Keyword::Function) {
                    self.take();
                }
                // With nothing else to consume, a type is just its name.
                self.name_and_generics();
                // D85/D213: a field view `{ log }` after a `self` receiver,
                // e.g. `val note : &mut self { log } -> &str -> ()`.
                let before_self = self
                    .previous_token()
                    .map(|token| {
                        token.kind == TokenKind::Ident
                            && token.text(self.lexed.source.as_str()) == "self"
                    })
                    .unwrap_or(false);
                if before_self && self.take_punct(Punct::LBrace) {
                    self.open(NodeKind::FieldView);
                    while self.at_token() && !self.at_punct(Punct::RBrace) {
                        self.take();
                    }
                    self.take_punct(Punct::RBrace);
                    self.close();
                }
                if self.at_lifetime() {
                    self.take();
                }
                if self.at_punct(Punct::Question) {
                    self.open(NodeKind::TypeOptional);
                    self.take(); // `?`
                    self.close();
                }
            }
        }
        // `A -> B -> R` and `~label:T -> Rest`: the arrow chains to the right.
        while self.at_punct(Punct::Arrow) {
            self.open(NodeKind::TypeArrow);
            self.take(); // `->`
            self.type_inner();
            self.close();
        }
    }

    /// A type chain, stopped by the delimiters that end it.
    fn type_chain(&mut self) {
        while self.at_token() {
            match self.next_punct() {
                Some(Punct::Comma) | Some(Punct::RParen) | Some(Punct::RBracket)
                | Some(Punct::RBrace) | Some(Punct::Assign) | Some(Punct::Semicolon) => break,
                _ => {}
            }
            let before = self.pos;
            self.type_inner();
            if self.pos == before {
                // A type that consumes nothing would loop forever; leave the
                // token to the caller's error recovery.
                break;
            }
        }
    }

    // --------------------------------------------------- definitions/lets

    /// `let …`: a definition when it has parameters, a binding otherwise.
    fn let_statement(&mut self) {
        // A definition: `let [rec] [async] name params… = body`.
        // A binding: `let [mut] pattern [: type] = body`.
        // Start past the `let`: the scan looks at the name that follows.
        let mut scan = self.pos + 1;
        let mut definition = false;
        while let Some(event) = self.layouted.events.get(scan) {
            match event.kind {
                EventKind::Token => {
                    let token = &self.lexed.tokens[event.token as usize];
                    match token.kind {
                        TokenKind::Punct(Punct::Assign) => break,
                        TokenKind::Keyword(Keyword::Rec) | TokenKind::Keyword(Keyword::Async) => {
                            definition = true;
                            scan += 1;
                        }
                        // `let Ok n = …` matches; it doesn't define `Ok`.
                        TokenKind::Ident
                            if matches!(token.text(self.lexed.source.as_str()), "Some" | "None" | "Ok" | "Err") =>
                        {
                            break;
                        }
                        TokenKind::Ident | TokenKind::Lifetime
                        | TokenKind::Keyword(Keyword::Next) => {
                            // The name, then either parameters or `=` / `:`.
                            scan += 1;
                            match self.layouted.events.get(scan) {
                                Some(next) if next.kind == EventKind::Token => {
                                    let next_token = &self.lexed.tokens[next.token as usize];
                                    definition = !matches!(
                                        next_token.kind,
                                        TokenKind::Punct(Punct::Assign)
                                            | TokenKind::Punct(Punct::Colon)
                                    );
                                }
                                _ => definition = true,
                            }
                            break;
                        }
                        _ => {
                            // A pattern-led binding: `.Variant`, `(a, b)`, `[…]`.
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
        let _ = scan;
        if definition {
            self.definition();
        } else {
            self.binding();
        }
    }

    /// `let [rec] [async] name [generics] params [: type] = body`, plus the
    /// `and name … = …` bindings that follow (D193).
    fn definition(&mut self) {
        self.open(NodeKind::Def);
        self.take(); // `let`
        self.take_kw(Keyword::Rec);
        self.take_kw(Keyword::Async);
        self.open(NodeKind::DefName);
        self.name_and_generics();
        self.close();
        // Parameters: receivers, labels, parenthesised groups, plain names.
        while self.at_token() {
            match self.next_punct() {
                Some(Punct::Assign) | Some(Punct::Colon) => break,
                Some(Punct::Amp) => self.receiver(),
                Some(Punct::Tilde) => self.labeled_param(),
                Some(Punct::LParen) => self.paren_group(),
                Some(Punct::Lt) => self.generics(),
                _ => {
                    if self.at_ident() || self.at_lifetime() || self.at_literal() {
                        self.open(NodeKind::Param);
                        self.take();
                        self.close();
                    } else {
                        break;
                    }
                }
            }
        }
        if self.take_punct(Punct::Colon) {
            self.open(NodeKind::TypeAnnot);
            self.type_chain();
            self.close();
        }
        if self.take_punct(Punct::Assign) {
            self.open(NodeKind::DefBody);
            self.block_or_body();
            self.close();
        }
        // `let rec find p = … in`, the same shape `binding` takes.
        if self.take_kw(Keyword::In) {
            self.open(NodeKind::InBody);
            self.block_or_body();
            self.close();
        }
        // `and is_odd n = …` continues the same definition: the tail is a
        // Binding *inside* this Def (`let [rec] [async] binding {and binding}`).
        while matches!(self.peek(), Some(event) if event.kind == EventKind::Newline) {
            self.bump();
        }
        if self.at_kw(Keyword::And) {
            self.definition_tail();
        }
        self.close();
    }

    /// One `and …` binding of a definition.
    fn definition_tail(&mut self) {
        self.open(NodeKind::Binding);
        self.take(); // `and`
        self.open(NodeKind::DefName);
        self.name_and_generics();
        self.close();
        while self.at_token() {
            match self.next_punct() {
                Some(Punct::Assign) | Some(Punct::Colon) => break,
                Some(Punct::Amp) => self.receiver(),
                Some(Punct::Tilde) => self.labeled_param(),
                Some(Punct::LParen) => self.paren_group(),
                _ => {
                    if self.at_ident() || self.at_lifetime() {
                        self.open(NodeKind::Param);
                        self.take();
                        self.close();
                    } else {
                        break;
                    }
                }
            }
        }
        if self.take_punct(Punct::Colon) {
            self.open(NodeKind::TypeAnnot);
            self.type_chain();
            self.close();
        }
        if self.take_punct(Punct::Assign) {
            self.open(NodeKind::DefBody);
            self.block_or_body();
            self.close();
        }
        self.close();
        while matches!(self.peek(), Some(event) if event.kind == EventKind::Newline) {
            self.bump();
        }
        if self.at_kw(Keyword::And) {
            self.definition_tail();
        }
    }

    /// `&self`, `&mut self`, `self`.
    fn receiver(&mut self) {
        self.open(NodeKind::Receiver);
        self.take(); // `&`
        self.take_kw(Keyword::Mut);
        if self.at_ident() {
            self.take();
        }
        self.close();
    }

    /// `~port`, `~port:u16`, `~(workers = 4)`.
    fn labeled_param(&mut self) {
        self.open(NodeKind::LabeledParam);
        self.take(); // `~`
        if self.take_punct(Punct::LParen) {
            while self.at_token() && !self.at_punct(Punct::RParen) {
                self.take();
            }
            self.take_punct(Punct::RParen);
        } else {
            if self.at_ident() {
                self.take();
            }
            // A default follows a `:` type, in the `val` line (D216); the
            // `.nz` writes a plain `~name`, and the `=` after it is the
            // definition's own `=`.
            if self.take_punct(Punct::Colon) {
                self.type_inner();
                if self.take_punct(Punct::Assign) {
                    self.expression(0);
                }
            }
        }
        self.close();
    }

    /// `(a, b)`, `(price: Money)`, `(mut order)`, `()`.
    fn paren_group(&mut self) {
        self.open(NodeKind::Params);
        self.take(); // opener
        let mut level = 1u32;
        while self.at_token() {
            match self.next_punct() {
                Some(Punct::LParen) | Some(Punct::LBracket) | Some(Punct::LBrace) => {
                    level += 1;
                    self.take();
                }
                // Any closer of a nested bracket decrements, so a `]` or
                // `}` inside the group does not swallow the rest of the
                // line (the `]` of `&[Item]` in `(items: &[Item]) : Money`
                // used to leave the group open); the first closer that
                // brings the level back to 0 closes the group — it matches
                // the opener in well-formed code (the group closes on the
                // bracket matching its opener, D186).
                Some(Punct::RParen) | Some(Punct::RBracket) | Some(Punct::RBrace) => {
                    self.take();
                    level -= 1;
                    if level == 0 {
                        break;
                    }
                }
                _ => {
                    self.take();
                }
            }
        }
        self.close();
    }

    /// Does the pattern from event `start` to here hold a variant or a
    /// literal, so that it can fail to match?
    fn can_fail(&self, start: usize) -> bool {
        let kind = |i: usize| {
            let e = self.layouted.events.get(i).filter(|e| e.kind == EventKind::Token)?;
            Some(&self.lexed.tokens[e.token as usize])
        };
        (start..self.pos).any(|i| {
            let Some(token) = kind(i) else { return false };
            match token.kind {
                TokenKind::Literal | TokenKind::Punct(Punct::LBracket | Punct::Pipe) => true,
                // `.Variant`, and not the `..` of a record pattern.
                TokenKind::Punct(Punct::Dot) => kind(i + 1).is_some_and(|t| t.kind == TokenKind::Ident),
                TokenKind::Ident => matches!(token.text(self.lexed.source.as_str()), "Some" | "None" | "Ok" | "Err"),
                _ => false,
            }
        })
    }

    /// `let [mut] pattern [: type] = body [in body] [else jump]`.
    fn binding(&mut self) {
        self.open(NodeKind::LetStmt);
        self.take(); // `let`
        self.take_kw(Keyword::Mut);
        let start = self.pos;
        self.open(NodeKind::Pattern);
        self.pattern();
        self.close();
        // A pattern that can fail claims the `else` (D342).
        let taken = self.else_taken || self.can_fail(start);
        if self.take_punct(Punct::Colon) {
            self.open(NodeKind::TypeAnnot);
            self.type_chain();
            self.close();
        }
        if self.take_punct(Punct::Assign) {
            // D204: a line ending in `=` opens a block when the next line
            // is deeper, so the body may be an indented block here too.
            self.with_else_taken(taken, |p| p.block_or_body());
        }
        if self.take_kw(Keyword::In) {
            self.open(NodeKind::InBody);
            self.block_or_body();
            self.close();
        }
        if self.take_kw(Keyword::Else) {
            self.jump();
        }
        self.close();
    }

    // -------------------------------------------------------- statements

    /// `A | B as name`. A `|` that starts a line opens the next arm.
    fn pattern(&mut self) {
        self.pattern_variant();
        while self.at_punct(Punct::Pipe) && !self.first_on_line() {
            self.open(NodeKind::OrPattern);
            self.take();
            self.pattern_variant();
            self.close();
        }
        if self.at_ident() && self.next_text() == "as" {
            self.open(NodeKind::AsPattern);
            self.take();
            if self.at_ident() {
                self.take();
            }
            self.close();
        }
    }

    /// `.Variant a b`, `Order.Shipped at`, `.Rect { width, .. }`, or one atom.
    fn pattern_variant(&mut self) {
        let named = self.at_ident() && self.next_text().starts_with(char::is_uppercase);
        if !named && !self.at_punct(Punct::Dot) {
            return self.pattern_atom();
        }
        if named {
            self.take();
        }
        while self.at_punct(Punct::Dot) || self.at_punct(Punct::ColonColon) {
            // `Some .None`: a dot after a space is the next pattern.
            if named && !self.touches_prev() {
                break;
            }
            self.take();
            if self.at_ident() {
                self.take();
            }
            if !named {
                break;
            }
        }
        if self.at_punct(Punct::LBrace) {
            return self.pattern_atom();
        }
        while self.at_literal()
            || self.at_kw(Keyword::True)
            || self.at_kw(Keyword::False)
            || self.at_kw(Keyword::Mut)
            || (self.at_ident() && self.next_text() != "as")
            || matches!(self.next_punct(), Some(Punct::LParen | Punct::LBracket | Punct::Dot | Punct::Minus))
        {
            let before = self.pos;
            self.pattern_atom();
            if self.pos == before {
                break;
            }
        }
    }

    /// A name, a literal, `.Variant` without a payload, or a group.
    fn pattern_atom(&mut self) {
        match self.next_punct() {
            Some(Punct::LParen) => self.pattern_group(NodeKind::TuplePattern, Punct::RParen),
            Some(Punct::LBracket) => self.pattern_group(NodeKind::RecordPattern, Punct::RBracket),
            Some(Punct::LBrace) => self.pattern_group(NodeKind::RecordPattern, Punct::RBrace),
            Some(Punct::Dot) => {
                self.take();
                if self.at_ident() {
                    self.take();
                }
            }
            Some(Punct::Amp) => {
                self.take();
                self.take_kw(Keyword::Mut);
                self.pattern_atom();
            }
            Some(Punct::Minus) => {
                // `-1`, and not the `<-` of a `select` arm.
                self.take();
                if self.at_literal() {
                    self.take();
                }
            }
            _ => {
                self.take_kw(Keyword::Mut);
                if self.at_ident()
                    || self.at_kw(Keyword::Next)
                    || self.at_literal()
                    || self.at_lifetime()
                    || self.at_kw(Keyword::True)
                    || self.at_kw(Keyword::False)
                {
                    self.take();
                }
            }
        }
    }

    /// `(a, b)`, `[first, .., last]`, `{ id, status: .Paid, .. }`.
    fn pattern_group(&mut self, kind: NodeKind, close: Punct) {
        self.open(kind);
        self.take();
        while self.at_token() && !self.at_punct(close) {
            // `rest @ ..` and `status: .Paid` have their own punctuation.
            if matches!(self.next_punct(), Some(Punct::Comma | Punct::Colon | Punct::At))
                || (self.at_punct(Punct::Dot) && self.at_next_punct(Punct::Dot))
            {
                if self.take_punct(Punct::Dot) {
                    self.take();
                } else {
                    self.take();
                }
                continue;
            }
            let before = self.pos;
            self.pattern();
            if self.pos == before {
                break;
            }
        }
        self.take_punct(close);
        self.close();
    }

    /// `for [par] [move] pattern in expr` and its body.
    fn for_statement(&mut self) {
        self.open(NodeKind::ForStmt);
        self.take_kw(Keyword::Par);
        self.take(); // `for`
        self.open(NodeKind::Pattern);
        self.pattern();
        self.close();
        self.take_kw(Keyword::In);
        if self.at_kw(Keyword::Move) {
            self.take();
        }
        self.expression(0);
        self.block();
        self.close();
    }

    /// `while expr` and its body.
    fn while_statement(&mut self) {
        self.open(NodeKind::WhileStmt);
        self.take(); // `while`
        self.expression(0);
        self.block();
        self.close();
    }

    /// `if expr then … [else …]`, `if let pattern = expr then …`.
    fn if_statement(&mut self) {
        self.open(NodeKind::IfStmt);
        self.take(); // `if`
        if self.take_kw(Keyword::Let) {
            self.open(NodeKind::Pattern);
            self.pattern();
            self.close();
            if self.take_punct(Punct::Assign) {
                self.expression(0);
            }
        } else {
            self.expression(0);
        }
        self.take_kw(Keyword::Then);
        // Either branch is an indented block or one expression on the line
        // (D200: `if c then a else b` needs no closing word).
        self.with_else_taken(true, |p| p.block_or_body());
        if self.newline_then_else() {
            self.bump();
        }
        if self.take_kw(Keyword::Else) {
            self.block_or_body();
        }
        self.close();
    }

    /// An `else` on its own line, under its `if`.
    fn newline_then_else(&self) -> bool {
        let next = |n: usize| self.layouted.events.get(self.pos + n);
        next(0).is_some_and(|e| e.kind == EventKind::Newline)
            && next(1).is_some_and(|e| {
                e.kind == EventKind::Token && self.lexed.tokens[e.token as usize].kind == TokenKind::Keyword(Keyword::Else)
            })
    }

    /// `select` with its arms.
    fn select_statement(&mut self) {
        self.open(NodeKind::SelectStmt);
        self.take(); // `select`
        self.block();
        self.close();
    }

    /// `match expr with` and its arms.
    fn match_expression(&mut self) {
        self.open(NodeKind::MatchExpr);
        self.take(); // `match`
        self.expression(0);
        self.take_kw(Keyword::With);
        self.block();
        self.close();
    }

    /// One `|` arm: a pattern, an optional `when` guard, an optional `select`
    /// channel, and a body (D141, D291).
    fn arm(&mut self) {
        self.open(NodeKind::Arm);
        self.take(); // `|`
        self.open(NodeKind::Pattern);
        self.pattern();
        self.close();
        if self.take_kw(Keyword::When) {
            self.open(NodeKind::Guard);
            self.expression(0);
            self.close();
        }
        // `| job <- jobs.recv() -> …`: a select arm waits for a channel.
        if self.channel_ahead() {
            self.take(); // `<`
            self.take(); // `-`
            self.expression(0);
        }
        self.expect_punct(Punct::Arrow);
        // The body stops at the `|` that opens the next arm (D141).
        self.arm_depth += 1;
        self.block_or_body();
        self.arm_depth -= 1;
        self.close();
    }

    /// Is `<-` next? A `select` arm's channel source; `<` and `-` are two
    /// tokens, so the next one has to be checked.
    fn channel_ahead(&self) -> bool {
        self.at_punct(Punct::Lt) && self.at_next_punct(Punct::Minus)
    }

    /// `return`, `break`, `next`, optionally guarded by `if`.
    fn jump(&mut self) {
        self.open(NodeKind::Jump);
        self.take(); // `return`, `next`, `break`
        if !self.at_token() || matches!(self.next_kind(), Some(TokenKind::Punct(Punct::RBracket)))
        {
            self.close();
            return;
        }
        self.expression(0);
        if self.take_kw(Keyword::If) {
            self.open(NodeKind::Guard);
            self.expression(0);
            self.close();
        }
        self.close();
    }

    /// An expression statement, or an assignment to a place.
    fn statement(&mut self) {
        let start = self.pos;
        self.expression(0);
        if self.assign_op().is_some() {
            self.open(NodeKind::AssignStmt);
            self.take(); // the operator
            self.expression(0);
            self.close();
        } else if self.pos == start {
            self.error_here("expected a statement");
        }
    }

    fn assign_op(&self) -> Option<Punct> {
        match self.next_punct() {
            Some(Punct::Assign)
            | Some(Punct::PlusAssign)
            | Some(Punct::MinusAssign)
            | Some(Punct::StarAssign)
            | Some(Punct::SlashAssign)
            | Some(Punct::PercentAssign) => self.next_punct(),
            _ => None,
        }
    }

    // ------------------------------------------------------- expressions

    /// An expression at `min` precedence or tighter.
    fn expression(&mut self, min: u8) {
        // A fresh expression context (the contents of a group, a block, a
        // closure body): a trailing `.await` here belongs to this expression's
        // call, not to an enclosing juxtaposed argument (D170). Restored on
        // the way out, so the enclosing call still claims its own.
        let guard = self.await_guard;
        self.await_guard = 0;
        self.unary();
        loop {
            let Some(prec) = self.binop_prec() else { break };
            if prec < min {
                break;
            }
            self.open(NodeKind::BinOp);
            if prec == prec::COMPARE {
                // Comparisons do not chain (D175): `a < b < c` is two errors
                // worth of tokens, and the parser keeps them all.
                self.take();
                self.expression(prec + 1);
                if self.binop_prec().is_some_and(|p| p == prec::COMPARE) {
                    self.error_here("a comparison does not chain");
                }
            } else {
                self.take();
                self.expression(prec + 1);
            }
            self.close();
        }
        self.await_guard = guard;
    }

    fn binop_prec(&self) -> Option<u8> {
        match self.next_punct() {
            Some(Punct::Star)
            | Some(Punct::Slash)
            | Some(Punct::Percent)
            | Some(Punct::StarPercent) => Some(prec::MUL),
            Some(Punct::Plus)
            | Some(Punct::Minus)
            | Some(Punct::PlusPercent)
            | Some(Punct::MinusPercent) => Some(prec::ADD),
            Some(Punct::ShiftLeft) | Some(Punct::ShiftRight) => Some(prec::SHIFT),
            Some(Punct::Caret) => Some(prec::CARET),
            Some(Punct::PipeArrow) => Some(prec::PIPE),
            Some(Punct::EqEq)
            | Some(Punct::NotEq)
            | Some(Punct::Lt)
            | Some(Punct::LtEq)
            | Some(Punct::Gt)
            | Some(Punct::GtEq) => Some(prec::COMPARE),
            Some(Punct::DoubleAmp) => Some(prec::AND),
            // The lexer reads `||` and `|` as one kind; a single `|` opens
            // an arm.
            Some(Punct::Pipe) if self.next_text() == "||" => Some(prec::OR),
            _ => None,
        }
    }

    /// Prefix operators and then a call.
    fn unary(&mut self) {
        match self.next_punct() {
            Some(Punct::Minus) | Some(Punct::Bang) | Some(Punct::Star) => {
                self.open(NodeKind::Prefix);
                self.take();
                self.call();
                self.close();
            }
            Some(Punct::Amp) => {
                // `&` and `&mut` bind to an atom (D147, level 1).
                self.open(NodeKind::Prefix);
                self.take();
                self.take_kw(Keyword::Mut);
                if self.at_punct(Punct::Star) {
                    self.unary(); // `&mut *pointer`
                } else {
                    self.postfix();
                }
                self.close();
            }
            Some(Punct::LBrace) if self.record_update_ahead() => {
                self.record_update();
            }
            _ => self.call(),
        }
    }

    /// `{ order with status: … }`.
    fn record_update(&mut self) {
        self.open(NodeKind::RecordUpdate);
        self.take(); // `{`
        while self.at_token() && !self.at_punct(Punct::RBrace) {
            self.take();
        }
        self.take_punct(Punct::RBrace);
        self.close();
    }

    /// Does a `{` start `{ expr with … }`? Yes when a `with` appears before
    /// the brace that closes this group.
    fn record_update_ahead(&self) -> bool {
        let mut scan = self.pos + 1;
        let mut level = 1u32;
        while let Some(event) = self.layouted.events.get(scan) {
            if event.kind != EventKind::Token {
                return false;
            }
            let token = &self.lexed.tokens[event.token as usize];
            match token.kind {
                TokenKind::Punct(Punct::RBrace) if level == 1 => {
                    return false;
                }
                TokenKind::Punct(Punct::LBrace)
                | TokenKind::Punct(Punct::LParen)
                | TokenKind::Punct(Punct::LBracket) => level += 1,
                TokenKind::Punct(Punct::RBrace)
                | TokenKind::Punct(Punct::RParen)
                | TokenKind::Punct(Punct::RBracket) => level = level.saturating_sub(1),
                TokenKind::Keyword(Keyword::With) => return true,
                _ => {}
            }
            scan += 1;
        }
        false
    }

    /// A callee with its arguments and suffixes.
    fn call(&mut self) {
        self.postfix();
        // Juxtaposed arguments (D169): a spaced atom continues the call.
        loop {
            if !self.starts_argument() {
                break;
            }
            self.open(NodeKind::Arg);
            if self.at_punct(Punct::Tilde) {
                self.take(); // `~name:` labels the argument
                if self.at_ident() {
                    self.take();
                }
                self.take_punct(Punct::Colon);
            }
            let before = self.pos;
            self.await_guard += 1;
            self.unary();
            self.await_guard -= 1;
            self.close();
            if self.pos == before {
                // The argument consumed nothing; stop instead of looping.
                break;
            }
        }
        // `.await` binds to the whole call (D170), even when it touches the
        // last argument.
        if self.await_guard == 0 && self.at_punct(Punct::Dot) {
            let next = &self.lexed.tokens[self.peek().unwrap().token as usize];
            if matches!(next.kind, TokenKind::Ident)
                && next.text(self.lexed.source.as_str()) == "await"
            {
                self.open(NodeKind::Await);
                self.take();
                self.close();
            }
        }
    }

    /// The error after `try … else`: a text, or a variant and its payload.
    fn try_label(&mut self) {
        if self.at_literal() && self.next_text().starts_with('"') {
            self.take();
        } else if self.at_punct(Punct::Dot) {
            self.open(NodeKind::Variant);
            self.take(); // `.`
            if self.at_ident() {
                self.take(); // the variant name
            }
            self.close();
            if self.starts_argument() {
                self.postfix();
            }
        } else {
            self.error_here("after `try … else` comes the error: `.Variant` or a text");
        }
    }

    fn with_else_taken(&mut self, taken: bool, parse: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.else_taken, taken);
        parse(self);
        self.else_taken = before;
    }

    /// Does the next token start a juxtaposed argument? An argument is an
    /// atom, and it never touches the token before it.
    fn starts_argument(&self) -> bool {
        let event = match self.peek() {
            Some(event) => event,
            None => return false,
        };
        if event.kind != EventKind::Token {
            return false;
        }
        let token = &self.lexed.tokens[event.token as usize];
        // Touching `(` is a call's argument list; touching `[` indexes.
        // With no previous token nothing touches, so the kind check alone
        // decides; returning `true` unconditionally here looped forever on
        // input whose first token is no atom at all (e.g. `=`).
        if let Some(prev) = self.previous_token() {
            if token.touches(prev) {
                return false;
            }
        }
        match token.kind {
            TokenKind::Ident
            | TokenKind::Literal
            | TokenKind::Punct(Punct::LParen)
            | TokenKind::Punct(Punct::LBracket)
            | TokenKind::Punct(Punct::Amp)
            | TokenKind::Punct(Punct::Tilde)
            | TokenKind::Punct(Punct::Dot)
            | TokenKind::Keyword(Keyword::Fun)
            | TokenKind::Keyword(Keyword::Function)
            | TokenKind::Keyword(Keyword::Move)
            | TokenKind::Keyword(Keyword::Unsafe)
            | TokenKind::Keyword(Keyword::Await)
            | TokenKind::Keyword(Keyword::True)
            | TokenKind::Keyword(Keyword::False) => true,
            _ => false,
        }
    }

    fn previous_token(&self) -> Option<&Token> {
        self.prev_token.map(|index| &self.lexed.tokens[index as usize])
    }

    /// Members, method calls, indexes, `.Variant`, paths and literals.
    fn postfix(&mut self) {
        self.open(NodeKind::Path);
        self.atom();
        loop {
            match self.next_punct() {
                Some(Punct::Dot) => {
                    // `f .name`: a new argument (D320).
                    if !self.touches_prev() && !self.first_on_line() {
                        break;
                    }
                    self.open(NodeKind::Member);
                    self.take(); // `.`
                    if self.at_ident() || (self.at_token() && self.touches_prev() && matches!(self.next_kind(), Some(TokenKind::Keyword(_) | TokenKind::Literal))) {
                        self.take();
                    }
                    if self.generics_ahead() {
                        self.generics();
                    }
                    if self.at_punct(Punct::LParen) && self.touches_prev() {
                        self.open(NodeKind::Arg);
                        self.paren_args();
                        self.close();
                    }
                    self.close();
                }
                Some(Punct::LBracket) if self.touches_prev() => {
                    self.open(NodeKind::Index);
                    self.take(); // `[`
                    // The key is a real expression (D91/D267: `xs[i]`,
                    // `totals[order.customer]`), so it gets its own nodes.
                    self.expression(0);
                    // Anything left before `]` (commas, soup) stays flat.
                    while self.at_token() && !self.at_punct(Punct::RBracket) {
                        self.take();
                    }
                    self.take_punct(Punct::RBracket);
                    self.close();
                }
                Some(Punct::LParen) if self.touches_prev() => {
                    // A touching `(` is the argument list of the call before
                    // it, even after a free function's name — that spelling is
                    // non-canonical, the formatter writes `log "hi"` (D51).
                    self.open(NodeKind::Arg);
                    self.paren_args();
                    self.close();
                }
                Some(Punct::ColonColon) => {
                    self.take();
                    // A turbofish `::<T>` is a generic list here (D14, D64),
                    // not a comparison operator.
                    if self.at_punct(Punct::Lt) {
                        self.generics();
                    }
                }
                _ => break,
            }
        }
        self.close();
    }

    /// `query<(&mut Transform, &Velocity)>`: a touching `<` that closes
    /// before anything a type can't hold.
    fn generics_ahead(&self) -> bool {
        if !self.at_punct(Punct::Lt) || !self.touches_prev() {
            return false;
        }
        let mut level = 0;
        for event in &self.layouted.events[self.pos..] {
            if event.kind != EventKind::Token {
                return false;
            }
            match self.lexed.tokens[event.token as usize].kind {
                TokenKind::Punct(Punct::Lt) => level += 1,
                TokenKind::Punct(Punct::Gt) => {
                    level -= 1;
                    if level == 0 {
                        return true;
                    }
                }
                TokenKind::Ident
                | TokenKind::Lifetime
                | TokenKind::Keyword(Keyword::Mut)
                | TokenKind::Punct(
                    Punct::Comma | Punct::Amp | Punct::Dot | Punct::Question | Punct::Arrow | Punct::LParen | Punct::RParen
                    | Punct::LBracket | Punct::RBracket,
                ) => {}
                _ => return false,
            }
        }
        false
    }

    /// One atom: a literal, a name, a parenthesised group, an array, a
    /// struct literal, a closure, `unsafe`, `await`, `dyn`.
    fn atom(&mut self) {
        let bracket = matches!(self.next_punct(), Some(Punct::LParen | Punct::LBracket | Punct::LBrace));
        let taken = self.else_taken && !bracket;
        self.with_else_taken(taken, |p| p.atom_inner());
    }

    fn atom_inner(&mut self) {
        match self.next_kind() {
            Some(TokenKind::Literal) | Some(TokenKind::Lifetime) => {
                self.take();
            }
            // `true` and `false` are atoms (D147); without this arm `atom`
            // consumed nothing while `starts_argument` claimed them, and the
            // argument loop recursed forever on `then true`.
            Some(TokenKind::Keyword(Keyword::True)) | Some(TokenKind::Keyword(Keyword::False)) => {
                self.take();
            }
            // `if` and `match` are values (D49, D174), so they can sit on the
            // right of `=`.
            Some(TokenKind::Keyword(Keyword::If)) => self.if_statement(),
            Some(TokenKind::Keyword(Keyword::Match)) => self.match_expression(),
            Some(TokenKind::Punct(Punct::LParen)) => {
                if self.operator_ref_ahead() {
                    self.open(NodeKind::OperatorRef);
                    while self.at_token() && !self.at_punct(Punct::RParen) {
                        self.take();
                    }
                    self.take_punct(Punct::RParen);
                    self.close();
                } else if self.tuple_ahead() {
                    self.open(NodeKind::Tuple);
                    self.take(); // `(`
                    while self.at_token() && !self.at_punct(Punct::RParen) {
                        if self.at_punct(Punct::Comma) {
                            self.take();
                            continue;
                        }
                        let before = self.pos;
                        self.expression(0);
                        if self.pos == before {
                            // An element that consumes nothing would loop
                            // forever; leave the token to the recovery.
                            break;
                        }
                    }
                    self.take_punct(Punct::RParen);
                    self.close();
                } else {
                    self.open(NodeKind::Parens);
                    self.take(); // `(`
                    if !self.at_punct(Punct::RParen) {
                        self.expression(0);
                        while self.at_punct(Punct::Comma) {
                            self.take();
                            if self.at_punct(Punct::RParen) {
                                break;
                            }
                            self.expression(0);
                        }
                    }
                    self.take_punct(Punct::RParen);
                    self.close();
                }
            }
            Some(TokenKind::Punct(Punct::LBracket)) => {
                self.open(NodeKind::Array);
                self.take(); // `[`
                while self.at_token() && !self.at_punct(Punct::RBracket) {
                    if self.at_punct(Punct::Comma) {
                        self.take();
                        continue;
                    }
                    let before = self.pos;
                    self.expression(0);
                    if self.pos == before {
                        // An element that consumes nothing would loop
                        // forever; leave the token to the recovery.
                        break;
                    }
                }
                self.take_punct(Punct::RBracket);
                self.close();
            }
            Some(TokenKind::Punct(Punct::LBrace)) => {
                // `{ … }` as a block body, or `{ ..base, field }`.
                self.open(NodeKind::StructLit);
                self.take(); // `{`
                while self.at_token() && !self.at_punct(Punct::RBrace) {
                    if self.at_punct(Punct::Comma) {
                        self.take();
                        continue;
                    }
                    let before = self.pos;
                    self.expression(0);
                    if self.pos == before {
                        // A field that consumes nothing would loop forever
                        // (e.g. `{ :: }`); leave the token to the recovery.
                        break;
                    }
                }
                self.take_punct(Punct::RBrace);
                self.close();
            }
            Some(TokenKind::Punct(Punct::Dot)) => {
                self.open(NodeKind::Variant);
                self.take(); // `.`
                // `...` is a body placeholder in the design docs (the
                // Definitions section of `syntax-sketch.md`); three touching
                // dots are one node, not an empty Variant plus stray Members.
                // DESIGN-Q: does `...` deserve its own Punct/NodeKind?
                if self.at_punct(Punct::Dot) && self.at_next_punct(Punct::Dot) {
                    self.take();
                    self.take();
                } else if self.at_ident() {
                    self.take();
                }
                self.close();
                // `.Rect { x: 0.0 }`: a struct literal after a variant name
                // (the name branch below does this for `Ok Config { port }`).
                if self.at_punct(Punct::LBrace) && !self.touches_prev() {
                    self.struct_literal();
                }
            }
            Some(TokenKind::Keyword(Keyword::Unsafe)) => {
                self.open(NodeKind::Unsafe);
                self.take();
                // The awaited/unsafe expression is one argument's worth of
                // call: its trailing `.await` belongs to the whole call (D170).
                self.await_guard += 1;
                self.block_or_call();
                self.await_guard -= 1;
                self.close();
            }
            Some(TokenKind::Keyword(Keyword::Await)) => {
                self.open(NodeKind::Await);
                self.take();
                self.await_guard += 1;
                self.call();
                self.await_guard -= 1;
                self.close();
            }
            Some(TokenKind::Keyword(Keyword::Try)) => {
                // `try call`, `try call else "context"` and
                // `try call else .Variant payload` (D342).
                self.open(NodeKind::Try);
                self.take();
                self.unary();
                if !self.else_taken && self.take_kw(Keyword::Else) {
                    self.try_label();
                }
                self.close();
            }
            Some(TokenKind::Keyword(Keyword::Fun)) | Some(TokenKind::Keyword(Keyword::Function)) => {
                self.closure();
            }
            Some(TokenKind::Keyword(Keyword::Move)) => {
                // `move fun …`, or `move order`.
                let next = self.layouted.events.get(self.pos + 1).filter(|e| e.kind == EventKind::Token);
                let closure = next.is_some_and(|e| {
                    matches!(self.lexed.tokens[e.token as usize].kind, TokenKind::Keyword(Keyword::Fun | Keyword::Function))
                });
                self.open(if closure { NodeKind::Closure } else { NodeKind::Prefix });
                self.take();
                if closure {
                    self.closure();
                } else {
                    self.postfix();
                }
                self.close();
            }
            Some(TokenKind::Keyword(Keyword::Async))
                if matches!(
                    self.layouted.events.get(self.pos + 1).map(|e| e.kind),
                    Some(EventKind::Token)
                ) && matches!(
                    &self.lexed.tokens[
                        self.layouted.events[self.pos + 1].token as usize
                    ].kind,
                    TokenKind::Keyword(Keyword::Fun) | TokenKind::Keyword(Keyword::Function)
                ) =>
            {
                // `async fun …` (D221)
                self.open(NodeKind::Closure);
                self.take();
                self.closure();
                self.close();
            }
            // `???`: a typed hole (D336).
            Some(TokenKind::Punct(Punct::Question)) => {
                self.take();
                while self.at_punct(Punct::Question) && self.touches_prev() {
                    self.take();
                }
            }
            Some(TokenKind::Ident) if self.next_text() == "dyn" => {
                self.open(NodeKind::Type);
                self.take();
                if self.at_punct(Punct::Amp) {
                    self.open(NodeKind::Prefix); // `dyn &circle`
                    self.take();
                    self.postfix();
                    self.close();
                } else {
                    self.name_and_generics();
                }
                self.close();
            }
            _ => {
                // A name, a path, or a struct literal. `a < b` compares.
                if self.at_ident() || self.at_kw(Keyword::Next) {
                    self.take();
                }
                if self.generics_ahead() {
                    self.generics();
                }
                // `a::b::c` is one path, so the segments stay in this node.
                // A turbofish `::<T>` (D14, D64) is a generic list.
                while self.at_punct(Punct::ColonColon) {
                    self.take();
                    if self.at_punct(Punct::Lt) {
                        self.generics();
                    } else if self.at_ident() || self.at_lifetime() {
                        self.take();
                    }
                }
                if self.at_punct(Punct::LBrace) && !self.touches_prev() {
                    self.struct_literal();
                }
            }
        }
    }

    /// `Name { field: value, .. }`.
    fn struct_literal(&mut self) {
        self.open(NodeKind::StructLit);
        self.take(); // `{`
        while self.at_token() && !self.at_punct(Punct::RBrace) {
            if self.at_punct(Punct::Comma) {
                self.take();
                continue;
            }
            let before = self.pos;
            if self.field_ahead() {
                self.open(NodeKind::Field);
                self.take();
                self.take(); // `:`
                self.expression(0);
                self.close();
            } else {
                self.expression(0);
            }
            if self.pos == before {
                // A field that consumes nothing would loop forever; leave the
                // token to the recovery.
                break;
            }
        }
        self.take_punct(Punct::RBrace);
        self.close();
    }

    /// Does the next `(` open a tuple? Yes when a comma sits at its own depth.
    fn tuple_ahead(&self) -> bool {
        let mut scan = self.pos + 1;
        let mut level = 1u32;
        while let Some(event) = self.layouted.events.get(scan) {
            if event.kind != EventKind::Token {
                return false;
            }
            match self.lexed.tokens[event.token as usize].kind {
                TokenKind::Punct(Punct::RParen) if level == 1 => return false,
                TokenKind::Punct(Punct::RParen)
                | TokenKind::Punct(Punct::RBracket)
                | TokenKind::Punct(Punct::RBrace) => level = level.saturating_sub(1),
                TokenKind::Punct(Punct::LParen)
                | TokenKind::Punct(Punct::LBracket)
                | TokenKind::Punct(Punct::LBrace) => level += 1,
                TokenKind::Punct(Punct::Comma) if level == 1 => return true,
                _ => {}
            }
            scan += 1;
        }
        false
    }

    /// `(+)`, `(-)`, `(*)`, `(==)` — an operator as a value (D177/D185:
    /// the built-in operators can be passed as functions). Every operator
    /// `binop_prec` accepts counts, so `(|>)`, `(<)` and `(&&)` are too.
    fn operator_ref_ahead(&self) -> bool {
        match self.layouted.events.get(self.pos + 1) {
            Some(event) if event.kind == EventKind::Token => {
                matches!(
                    self.lexed.tokens[event.token as usize].kind,
                    TokenKind::Punct(Punct::Plus)
                        | TokenKind::Punct(Punct::Minus)
                        | TokenKind::Punct(Punct::Star)
                        | TokenKind::Punct(Punct::Slash)
                        | TokenKind::Punct(Punct::Percent)
                        | TokenKind::Punct(Punct::StarPercent)
                        | TokenKind::Punct(Punct::PlusPercent)
                        | TokenKind::Punct(Punct::MinusPercent)
                        | TokenKind::Punct(Punct::ShiftLeft)
                        | TokenKind::Punct(Punct::ShiftRight)
                        | TokenKind::Punct(Punct::Caret)
                        | TokenKind::Punct(Punct::PipeArrow)
                        | TokenKind::Punct(Punct::EqEq)
                        | TokenKind::Punct(Punct::NotEq)
                        | TokenKind::Punct(Punct::Lt)
                        | TokenKind::Punct(Punct::LtEq)
                        | TokenKind::Punct(Punct::Gt)
                        | TokenKind::Punct(Punct::GtEq)
                        | TokenKind::Punct(Punct::DoubleAmp)
                        | TokenKind::Punct(Punct::Pipe)
                ) && matches!(
                    self.layouted.events.get(self.pos + 2),
                    Some(event) if event.kind == EventKind::Token
                        && matches!(
                            self.lexed.tokens[event.token as usize].kind,
                            TokenKind::Punct(Punct::RParen)
                        )
                )
            }
            _ => false,
        }
    }

    /// `fun params -> body`, `function` with arms.
    fn closure(&mut self) {
        if self.at_kw(Keyword::Function) {
            self.open(NodeKind::Closure);
            self.take(); // `function`
            // Arms sit one per line; inside brackets the layout puts a
            // NEWLINE between same-depth lines, and `function` opens a
            // block (INDENT) before the first arm, so pass over both.
            // The block's DEDENT (from a dedenting `)` line) closes the
            // arm list here; without it the outer statements() would eat
            // the DEDENT and break, losing the rest of the file.
            loop {
                while matches!(
                    self.peek(),
                    Some(event) if matches!(event.kind, EventKind::Newline | EventKind::Indent)
                ) {
                    self.bump();
                }
                if matches!(self.peek(), Some(event) if event.kind == EventKind::Dedent) {
                    self.bump();
                    break;
                }
                if !self.at_punct(Punct::Pipe) {
                    break;
                }
                self.arm();
            }
            self.close();
            return;
        }
        self.open(NodeKind::Closure);
        self.take(); // `fun`
        // Parameters: `x`, `a b`, `(a, b)`, `{ x, .. }`, `()`.
        while self.at_token() && !self.at_punct(Punct::Arrow) {
            match self.next_punct() {
                Some(Punct::LParen) | Some(Punct::LBracket) | Some(Punct::LBrace) => {
                    self.paren_group();
                }
                _ => {
                    if self.at_ident() || self.at_lifetime() {
                        self.open(NodeKind::Param);
                        self.take();
                        self.close();
                    } else {
                        self.take();
                    }
                }
            }
        }
        self.expect_punct(Punct::Arrow);
        self.block_or_body();
        self.close();
    }

    /// Is the next token the first one on its physical line?
    fn first_on_line(&self) -> bool {
        let Some(event) = self.peek().filter(|e| e.kind == EventKind::Token) else { return true };
        let line = self.lexed.tokens[event.token as usize].line;
        self.previous_token().is_none_or(|prev| prev.line != line)
    }

    /// Does the token before the cursor touch it?
    fn touches_prev(&self) -> bool {
        let event = match self.peek() {
            Some(event) => event,
            None => return false,
        };
        if event.kind != EventKind::Token {
            return false;
        }
        let token = &self.lexed.tokens[event.token as usize];
        match self.previous_token() {
            Some(prev) => token.touches(prev),
            None => false,
        }
    }

    /// Is the parser inside an arm body? Used to keep `|` arms apart from
    /// `|` alternatives and pipes.
    fn in_arm(&self) -> bool {
        self.arm_depth > 0
    }

    /// Arguments of a parenthesised call: `a, b`.
    fn paren_args(&mut self) {
        self.with_else_taken(false, |p| p.paren_args_inner());
    }

    fn paren_args_inner(&mut self) {
        self.take(); // `(`
        while self.at_token() && !self.at_punct(Punct::RParen) {
            if self.at_punct(Punct::Comma) {
                self.take();
                continue;
            }
            self.open(NodeKind::Arg);
            if self.at_punct(Punct::Tilde) {
                self.take();
                if self.at_ident() {
                    self.take();
                }
                self.take_punct(Punct::Colon);
            }
            let before = self.pos;
            self.expression(0);
            self.close();
            if self.pos == before {
                // An argument that consumes nothing would loop forever.
                break;
            }
        }
        self.take_punct(Punct::RParen);
    }
}

#[cfg(test)]
mod tests {
    use crate::parse;
    use crate::tree::Tree;

    fn dump(tree: &Tree, id: u32, depth: usize) {
        let node = tree.node(id);
        eprintln!("{:indent$}{:?} {:?}", "", node.kind, node.range, indent = depth * 2);
        for child in tree.child_ids(id) {
            dump(tree, *child, depth + 1);
        }
    }

    /// Print the tree shapes of the constructs the tests cover. A debugging
    /// aid for the next session, and a lossless/no-error check of its own.
    #[test]
    fn dump_trees() {
        for source in [
            "let used: usize = slots.map(function\n  | Some page -> page.len()\n  | None -> 0\n).sum()\n",
            "let text = try fs::read (try args::get 1)\n",
            "let packed = (mode << 4) || low\n",
            "let f a = if a then 1 else 2\nval cost : &[u8] -> usize\nlet v: u32 -> u32 = f\n",
            "let label = if count == 1 then \"item\" else \"items\"\n",
            "let nested: Vector<Vector<u32>> = []\n",
            "let main () =\n  let text = try fs::read (try args::get 1)\n  for (word, n) in text.lower().words().tally().top(10)\n    print \"#{n}  #{word}\"\n  Ok ()\n",
            "let path = try args::get 1 else \"usage: wc FILE\"\n",
            "// src/order.nzi\n/// An order and everything in it.\nstruct Order\n\nenum Status\n  | Pending\n  | Shipped Time\n  | Cancelled String\n\nenum ShipError\n  | NoCarrier Region\n  | Label LabelError from\n\nimpl Order\n  /// Makes an empty order.\n  val new : u64 -> Self\n  /// Total price of every item in the order.\n  val total : &self -> Money\n  val describe : &self -> String\n  val is_empty : &self -> bool\n\nval ship_all : &mut Vector<Order> -> &Carrier -> ~dry_run:bool = false -> Result<u32, ShipError>\n\n// src/order.nz\nstruct Order\n  id: u64\n  items: Vector<Item>\n  status: Status\n\nimpl Order\n  let new id = Self { id, items: [], status: .Pending }\n\n  let total &self =\n    self.items.map(fun item -> item.price * Money::from item.qty).sum()\n\n  let describe &self =\n    match self.status with\n      | .Pending -> \"waiting\"\n      | .Shipped at -> \"shipped #{at.ago()}\"\n      | .Cancelled why -> \"cancelled: #{why}\"\n\n  let is_empty &self = self.items.is_empty()\n\nlet ship_all orders carrier ~dry_run =\n  let mut shipped = 0\n  for order in &mut orders\n    next if order.is_empty()\n    let label = try carrier.label_for(order)\n    log \"shipping #{order.id} via #{label.service}\"\n    if !dry_run then order.status = .Shipped (Time::now ())\n    shipped += 1\n  Ok shipped",
            "enum Status\n  | Pending\n  | Shipped Time\n  | Cancelled String\n\nstruct Item\n  name: String\n  price: Money\n  qty: u32\n\nstruct Order\n  id: u64\n  items: Vector<Item>\n  status: Status\n\ntype OrderId = distinct u64\n\nimpl Order\n  let new id = Self { id, items: [], status: .Pending }\n\n  let total &self =\n    self.items.map(fun item -> item.price * Money::from item.qty).sum()\n\n  let is_empty &self = self.items.is_empty()\n\nenum Hitbox\n  | Circle f32\n  | Rect { x: f32, y: f32, width: f32, height: f32 }\n\nenum Expr\n  | Num i64\n  | Add Box<Expr> Box<Expr>\n  | Mul Box<Expr> Box<Expr>\n\nlet rec eval expr =\n  match expr with\n    | .Num n -> n\n    | .Add a b -> eval a + eval b\n    | .Mul a b -> eval a * eval b\n\nlet sum = .Add (.Num 1) (.Num 2)        // two boxes, written once in the enum\n\nlet mut cursor = Point { x: 1.0, y: 2.0 }  // Point shows its fields\ncursor.x += 0.5\nlet order = Order::new 42                  // Order is abstract: a constructor\n\nlet shipped = { order with status: .Shipped (Time::now ()) }   // inside `order`
",
            "enum Expr\n  | Num i64\n  | Add Box<Expr> Box<Expr>\n\nlet x = Box::new (.Num 1)\nlet y = Box::new (.Num 1)\n", 
        ] {
            eprintln!("=== {source:?}");
            let parsed = parse(source);
            dump(&parsed.tree, parsed.tree.root, 0);
            assert!(parsed.errors.is_empty(), "errors in {source:?}: {:?}", parsed.errors);
            assert_eq!(parsed.tree.to_text(), source, "not lossless: {source:?}");
            dump(&parsed.tree, parsed.tree.root, 0);
            eprintln!("errors: {:?}", parsed.errors);
        }
    }

    fn check(source: &str) {
        let parsed = parse(source);
        assert!(parsed.errors.is_empty(), "errors in {source:?}: {:?}", parsed.errors);
        assert_eq!(parsed.tree.to_text(), source, "not lossless: {source:?}");
    }

    #[test]
    fn empty_input_keeps_every_byte() {
        check("");
        check("// nothing\n");
        check("\n\n");
    }

    #[test]
    fn juxtaposed_calls_and_suffixes() {
        check("let text = try fs::read (try args::get 1)\n");
        check("let page = try await http::get url\n");
        check("let port = try table.get \"port\" else .Missing \"port\"\n");
        check("let n = if a then try f x else 2\n");
        check("let Ok n = try f x else return\n");
        check("let n = if a then (try f x else .Bad) else 2\n");
        check("let Point { x, .. } = try f x else .Bad\n");
        check("let port = configured.unwrap_or(8080)\n");
        check("let first = xs[0]\n");
        check("let all = sum xs [0]\n");
    }

    #[test]
    fn definitions_and_bindings() {
        check("let main () =\n  Ok ()\n");
        check("let rec is_even n = if n == 0 then true else is_odd (n - 1)\n");
        check("let mut count: u32 = 0\ncount += 1\n");
        check("let .Shipped at = order.status else return None\n");
        check("let (user, orders) = try await try_join (load_user id) (load_orders id)\n");
    }

    #[test]
    fn items_and_interfaces() {
        check("struct Order\n  id: u64\n");
        check("enum Status\n  | Pending\n  | Shipped Time\n");
        check("impl Order\n  let new id = Self { id, items: [], status: .Pending }\n");
        check("val largest<T: Shape> : &[T] -> &T?\n");
        check("trait Shape\n  val area : &self -> f64\n");
    }

    #[test]
    fn types_with_generics() {
        check("let mut totals: Map<CustomerId, Money> = Map::new ()\n");
        check("let nested: Vector<Vector<u32>> = []\n");
        check("type OrderId = distinct u64\n");
        check("val connect : &str -> ~port:u16 = 5432 -> Db\n");
    }

    #[test]
    fn control_flow() {
        check("for order in orders\n  ship order\n");
        check("while queue.has_items()\n  process queue.pop()\n");
        check("if order.is_late() then\n  notify_customer order\n");
        check("let label = if count == 1 then \"item\" else \"items\"\n");
        check("match hitbox with\n  | .Circle r -> std::f32::PI * r * r\n");
        check("while true\n  select\n    | job <- jobs.recv() -> try run job\n");
    }

    #[test]
    fn operators_keep_the_precedence() {
        check("let doubled = area w h * 2\n");
        check("let mixed = hash *% 31\n");
        check("let packed = (mode << 4) || low\n");
        check("let report = path |> try fs::read |> parse_rows |> summarise\n");
        check("let total: u32 = prices.fold(0, (+))\n");
    }

    #[test]
    fn closures_and_blocks() {
        check("let subtotal items = items.map(fun item -> item.price).sum()\n");
        check("let used: usize = slots.map(function\n  | Some page -> page.len()\n  | None -> 0\n).sum()\n");
        check("try db.transaction(fun tx ->\n  try tx.insert(order)\n  Ok ()\n)\n");
        check("let mut guard = stats.lock() in\n  guard.hits += 1\n");
    }

    #[test]
    fn broken_input_is_kept_not_dropped() {
        // Nonsense still reconstructs byte for byte.
        let source = "= ) ] , ~ ~ =\n";
        let parsed = parse(source);
        assert_eq!(parsed.tree.to_text(), source);
        assert!(!parsed.errors.is_empty());
    }

    #[test]
    fn random_token_soup_never_panics() {
        // A built-in fuzz: every shuffle of a small token vocabulary must
        // parse, keep its bytes, and terminate.
        let words = [
            "let", "rec", "mut", "in", "and", "for", "while", "if", "then", "else", "match",
            "with", "when", "return", "next", "fun", "function", "struct", "enum", "impl", "val",
            "x", "y", "f", "g",
        ];
        let puncts = ["(", ")", "[", "]", "{", "}", ",", ".", "::", "->", "=", "+", "-", "*", "|",
            "|>", "&&", "||", "<", ">", ":", "~", "?", "#", "@", "try", "else"];
        let mut state: u64 = 0x2545_F491_4E6D_6944;
        let mut next = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize
        };
        for round in 0..400 {
            let mut source = String::new();
            let count = 1 + next() % 24;
            for _ in 0..count {
                if next() % 4 == 0 {
                    source.push('\n');
                } else if next() % 3 == 0 {
                    source.push_str(words[next() % words.len()]);
                    source.push(' ');
                } else {
                    source.push_str(puncts[next() % puncts.len()]);
                    source.push(' ');
                }
            }
            let parsed = parse(&source);
            assert_eq!(parsed.tree.to_text(), source, "round {round}: {source:?}");
        }
    }
}
