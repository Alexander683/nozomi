//! `nozomi explain <code>`: what an error means, and how to solve it.

use std::process::ExitCode;

/// The pages, by the code of the error.
const PAGES: &[(&str, &str)] = &[
    ("annotation-needed", include_str!("../explain/annotation-needed.md")),
    ("atomic-ordering", include_str!("../explain/atomic-ordering.md")),
    ("atomic-type", include_str!("../explain/atomic-type.md")),
    ("backend", include_str!("../explain/backend.md")),
    ("borrow-conflict", include_str!("../explain/borrow-conflict.md")),
    ("borrow-outlives-value", include_str!("../explain/borrow-outlives-value.md")),
    ("changed-copy", include_str!("../explain/changed-copy.md")),
    ("data-race", include_str!("../explain/data-race.md")),
    ("duplicate-name", include_str!("../explain/duplicate-name.md")),
    ("foreign-impl", include_str!("../explain/foreign-impl.md")),
    ("format-spec", include_str!("../explain/format-spec.md")),
    ("interface-mismatch", include_str!("../explain/interface-mismatch.md")),
    ("jump-in-par-for", include_str!("../explain/jump-in-par-for.md")),
    ("last-return", include_str!("../explain/last-return.md")),
    ("memory-leak", include_str!("../explain/memory-leak.md")),
    ("missing-impl", include_str!("../explain/missing-impl.md")),
    ("missing-method", include_str!("../explain/missing-method.md")),
    ("missing-type", include_str!("../explain/missing-type.md")),
    ("missing-module", include_str!("../explain/missing-module.md")),
    ("missing-mut-borrow", include_str!("../explain/missing-mut-borrow.md")),
    ("move-out-of-borrow", include_str!("../explain/move-out-of-borrow.md")),
    ("needs-unsafe", include_str!("../explain/needs-unsafe.md")),
    ("no-dyn", include_str!("../explain/no-dyn.md")),
    ("no-main", include_str!("../explain/no-main.md")),
    ("non-canonical", include_str!("../explain/non-canonical.md")),
    ("non-exhaustive", include_str!("../explain/non-exhaustive.md")),
    ("not-mutable", include_str!("../explain/not-mutable.md")),
    ("outside-loop", include_str!("../explain/outside-loop.md")),
    ("private", include_str!("../explain/private.md")),
    ("rust-crate", include_str!("../explain/rust-crate.md")),
    ("statement-beside-main", include_str!("../explain/statement-beside-main.md")),
    ("statement-in-module", include_str!("../explain/statement-in-module.md")),
    ("syntax", include_str!("../explain/syntax.md")),
    ("type-mismatch", include_str!("../explain/type-mismatch.md")),
    ("typed-hole", include_str!("../explain/typed-hole.md")),
    ("undefined-behaviour", include_str!("../explain/undefined-behaviour.md")),
    ("unknown-name", include_str!("../explain/unknown-name.md")),
    ("unknown-type", include_str!("../explain/unknown-type.md")),
    ("unsupported", include_str!("../explain/unsupported.md")),
    ("unused-result", include_str!("../explain/unused-result.md")),
    ("use-after-move", include_str!("../explain/use-after-move.md")),
];

pub fn command(args: &[String]) -> ExitCode {
    let [code] = args else {
        println!("usage: nozomi explain <code>, with one of:");
        PAGES.iter().for_each(|(code, _)| println!("  {code}"));
        return if args.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    };
    // `nozomi explain "error[use-after-move]"` is easy to copy.
    let code = code.trim_start_matches("error[").trim_end_matches(']');
    match PAGES.iter().find(|p| p.0 == code) {
        Some((code, text)) => {
            println!("# {code}\n\n{}", text.trim_end());
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("there is no error `{code}`: `nozomi explain` lists them");
            ExitCode::FAILURE
        }
    }
}
