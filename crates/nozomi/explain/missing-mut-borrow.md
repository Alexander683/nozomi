This function changes the argument, so the call says it too. You can then see
in the calling code what may change.

```nozomi
let add_bob (names: &mut Vector<String>) = names.push "bob"

let main () =
  let mut names = ["ann"]
  add_bob names
  print "#{names.len}"
```

Write this instead:

```nozomi
let add_bob (names: &mut Vector<String>) = names.push "bob"

let main () =
  let mut names = ["ann"]
  add_bob &mut names
  print "#{names.len}"
```
