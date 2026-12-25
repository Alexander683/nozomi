Nothing in this file needs this `use`.

```text
use Nozomi.Json
use Nozomi.Block
```

Remove the line, which `nozomi fix` does. The `use` of something from a Rust
crate never gets this warning, because the methods of a Rust trait need it.
