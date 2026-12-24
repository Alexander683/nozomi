The last expression of a function is its result. `return` is only for leaving
early.

```nozomi
let double (n: u32) =
  return n * 2

let main () = print "#{double 4}"
```

Write this instead:

```nozomi
let double (n: u32) = n * 2

let main () = print "#{double 4}"
```
