//! `nozomi guide`: how to write Nozomi, for an AI that hasn't seen it before.
//! `nozomi guide Json` shows a library module.

use nozomi_compiler::link;
use std::process::ExitCode;

const GUIDE: &str = include_str!("../../../skills/nozomi/SKILL.md");

pub fn command(args: &[String]) -> ExitCode {
    match args {
        [] => {
            let (_, text) = GUIDE[4..].split_once("---\n").unwrap();
            println!("{}", text.trim());
            ExitCode::SUCCESS
        }
        [module] => match link::library_types(module) {
            Some(text) => {
                println!("{}", text.trim_end());
                ExitCode::SUCCESS
            }
            None => {
                let all: Vec<&str> = link::library_modules().collect();
                eprintln!("there is no library module `{module}`: there are {}", all.join(", "));
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: nozomi guide [module]");
            ExitCode::FAILURE
        }
    }
}
