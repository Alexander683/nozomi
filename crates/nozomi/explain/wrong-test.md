`nozomi test` runs each function with `#[test]` above it. It has nothing to give
the function, and doesn't look at what comes back, so a test like this one would
always pass:

```nozomi
let half (n: u32) = n / 2

#[test]
let halves () = half 7 == 3

let main () = print (half 7)
```

Say what has to be true with `assert`:

```nozomi
let half (n: u32) = n / 2

#[test]
let halves () = assert (half 7 == 3)

let main () = print (half 7)
```

A test takes no arguments, and stands on its own in the file: not in an `impl`,
in another function or in an `.nzi`. It may use `try`, and fails when that
finds an `Err`:

```nozomi
let read_age (text: &String) : Result<u8, String> = text.parse

#[test]
let reads_ages () = assert (try read_age "41" == 41)

let main () = print (try read_age "41")
```
