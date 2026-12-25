The code wants to own a value that it has only borrowed. Taking it would leave a
hole in the thing it is a part of.

```nozomi
let main () =
  let names = ["ann", "bob"]
  let mut kept: Vector<String> = []
  kept.push names[0]
  print "#{kept.len} #{names.len}"
```

Write this instead:

```nozomi
let main () =
  let names = ["ann", "bob"]
  let mut kept: Vector<String> = []
  kept.push names[0].clone
  print "#{kept.len} #{names.len}"
```

Where a borrow is enough, `&names[0]` copies nothing. To take the items instead of
copying them, loop with `for name in move names`.
