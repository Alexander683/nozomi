A `bool` is true or false already, so comparing it with `true` or `false` adds
nothing.

```nozomi
let main () =
  let names = ["ann"]
  if names.is_empty == false then print "someone"
```

Use the value, or `!` and the value. `nozomi fix` does that:

```nozomi
let main () =
  let names = ["ann"]
  if !names.is_empty then print "someone"
```
