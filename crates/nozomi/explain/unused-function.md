Nothing calls this function or uses this constant, so the program is the same
without it.

```nozomi
let double (n: u32) = n * 2
let triple (n: u32) = n * 3

let main () = print "#{triple 4}"
```

Remove it. In a module, a function that other programs may need belongs in the
module's `.nzi` file, and then there is no warning. For one that you will need
soon, write that down:

```nozomi
#[expect(unused-function)]
let double (n: u32) = n * 2
let triple (n: u32) = n * 3

let main () = print "#{triple 4}"
```
