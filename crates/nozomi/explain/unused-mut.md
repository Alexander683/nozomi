This name has a `mut`, but nothing ever changes it. A `mut` tells the reader to
watch out, so it should only be there for a reason.

```nozomi
let main () =
  let mut names = ["ann", "bob"]
  print "#{names.len}"
```

Leave out the `mut`, which `nozomi fix` does:

```nozomi
let main () =
  let names = ["ann", "bob"]
  print "#{names.len}"
```
