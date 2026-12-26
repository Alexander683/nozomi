//! Errors, warnings and places as JSON.

use crate::{fields, text, MAIN};
use nozomi_compiler::ast::Span;
use nozomi_compiler::check::CheckError;
use nozomi_compiler::fix::{Applies, Fix};
use nozomi_compiler::json::Json;
use nozomi_compiler::link::Sources;
use nozomi_compiler::report;

/// From bytes to UTF-16 units.
pub struct Units(Option<Vec<usize>>);

impl Units {
    pub fn of(source: &str) -> Units {
        if source.is_ascii() {
            return Units(None);
        }

        let mut before = 0;
        let mut units = Vec::with_capacity(source.len() + 1);

        for c in source.chars() {
            units.extend(std::iter::repeat_n(before, c.len_utf8()));
            before += c.len_utf16();
        }

        units.push(before);
        Units(Some(units))
    }

    pub fn at(&self, byte: usize) -> usize {
        match &self.0 {
            Some(units) => units[byte.min(units.len() - 1)],
            None => byte,
        }
    }
}

/// Places in the program of the page.
pub struct Places<'a> {
    sources: &'a Sources,
    units: Units,
}

impl<'a> Places<'a> {
    pub fn of(sources: &'a Sources) -> Places<'a> {
        let main = sources.files().find(|f| f.0 == MAIN).map_or("", |f| f.1);
        Places { sources, units: Units::of(main) }
    }

    /// `None` for a place in the library.
    pub fn at(&self, span: &Span) -> Option<(usize, usize)> {
        let (path, _, at) = self.sources.locate(span);
        (path == MAIN).then(|| (self.units.at(at.start), self.units.at(at.end)))
    }

    pub fn json(&self, span: &Span) -> Option<Json> {
        self.at(span).map(|(start, end)| range(start, end))
    }
}

fn range(start: usize, end: usize) -> Json {
    Json::Array(vec![Json::Int(start as i64), Json::Int(end as i64)])
}

pub fn diagnostic(sources: &Sources, places: &Places, e: &CheckError, level: &str) -> Json {
    let or_null = |words: &Option<String>| words.as_deref().map_or(Json::Null, text);
    let label = |(span, words): &(Span, String)| Some(fields([("at", places.json(span)?), ("text", text(words))]));
    fields([
        ("code", text(e.code)),
        ("level", text(level)),
        ("message", text(&e.message)),
        ("at", places.json(&e.span).unwrap_or(range(0, 0))),
        ("label", or_null(&e.label)),
        ("labels", Json::Array(e.notes.iter().filter_map(label).collect())),
        ("help", or_null(&e.help)),
        ("suggestions", Json::Array(e.fix.iter().filter_map(|fix| suggestion(places, fix)).collect())),
        ("text", text(&report::message(sources, e, level))),
    ])
}

/// `None` if it changes the library.
fn suggestion(places: &Places, fix: &Fix) -> Option<Json> {
    let edit = |e: &nozomi_compiler::fix::Edit| Some(fields([("at", places.json(&e.span)?), ("text", text(&e.new))]));
    let edits = fix.edits.iter().map(edit).collect::<Option<Vec<_>>>()?;
    Some(fields([("edits", Json::Array(edits)), ("is_safe", Json::Bool(fix.applies == Applies::Machine))]))
}
