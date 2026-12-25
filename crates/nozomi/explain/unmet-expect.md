`#[expect(…)]` says that the next statement has a warning, but it has none. The
code has changed, or the name of the warning is wrong.

```nozomi
#[expect(unused-variable)]
let double (n: u32) = n * 2

let main () = print "#{double 4}"
```

Remove the line:

```nozomi
let double (n: u32) = n * 2

let main () = print "#{double 4}"
```
