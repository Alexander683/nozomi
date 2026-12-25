//! Starts `nozomi lsp`. Zed itself asks before it runs a language server in a
//! folder that isn't trusted.

use zed_extension_api::{self as zed, settings::LspSettings, LanguageServerId, Result, Worktree};

struct Nozomi;

impl zed::Extension for Nozomi {
    fn new() -> Self {
        Nozomi
    }

    fn language_server_command(&mut self, id: &LanguageServerId, worktree: &Worktree) -> Result<zed::Command> {
        let binary = LspSettings::for_worktree(id.as_ref(), worktree)?.binary;
        let command = binary.and_then(|binary| binary.path).or_else(|| worktree.which("nozomi")).ok_or(
            "`nozomi` isn't on the PATH: install it, or write where it is under \
             `lsp.nozomi.binary.path` in the settings",
        )?;
        Ok(zed::Command { command, args: vec!["lsp".into()], env: worktree.shell_env() })
    }
}

zed::register_extension!(Nozomi);
