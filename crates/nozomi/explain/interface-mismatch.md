The interface (`vault.nzi`) and the code (`vault.nz`) don't say the same thing:
a type is different, something is listed that doesn't exist, or a method uses
a field that its line leaves out: `&mut self { log }` borrows only `log`.

Change the one that is wrong. The interface is what other modules rely on, so
changing it can break them.
