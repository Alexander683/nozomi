A `move fun` has its own copy of the numbers it uses. A change inside it wouldn't
be seen outside, which is hardly ever what you want.

```nozomi
let main () =
  let mut count: u32 = 0
  let add = move fun () ->
    count += 1
  add ()
  print "#{count}"
```

Write this instead:

```nozomi
let main () =
  let mut count: u32 = 0
  let add () =
    count += 1
  add
  print "#{count}"
```
