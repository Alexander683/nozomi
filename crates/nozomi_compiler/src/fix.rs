//! Edits that solve an error.

use crate::ast::Span;

/// Who has to look at an edit before it is made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Applies {
    /// Nobody: `nozomi fix` makes it.
    Machine,
    /// Someone has to decide: it adds a copy, or guesses a name.
    Maybe,
}

#[derive(Debug, Clone)]
pub struct Edit {
    pub span: Span,
    pub new: String,
}

#[derive(Debug, Clone)]
pub struct Fix {
    pub applies: Applies,
    pub edits: Vec<Edit>,
}

impl Fix {
    pub fn replace(applies: Applies, span: Span, new: impl Into<String>) -> Option<Fix> {
        Some(Fix { applies, edits: vec![Edit { span, new: new.into() }] })
    }
    /// `(move f)` without its `move` keeps both parentheses.
    pub fn keep_parens(mut self, text: impl Fn(&Span) -> String) -> Fix {
        for edit in self.edits.iter_mut().filter(|e| e.new.is_empty()) {
            let old = text(&edit.span);
            if old.starts_with('(') && !old.contains(')') {
                edit.span.start += 1;
            }
        }
        self
    }

    /// Does a fix that adds `.clone` to a variable still have that variable's
    /// name before it?
    pub fn fits(&self, text: impl Fn(&Span) -> String) -> bool {
        self.edits.iter().all(|e| e.new.strip_suffix(".clone").is_none_or(|name| text(&e.span) == name))
    }
    pub fn insert(applies: Applies, at: usize, new: impl Into<String>) -> Option<Fix> {
        Fix::replace(applies, at..at, new)
    }
}

impl Applies {
    pub fn name(self) -> &'static str {
        match self {
            Applies::Machine => "machine",
            Applies::Maybe => "maybe",
        }
    }
}
