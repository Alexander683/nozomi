A value has one owner. Giving it to a function that keeps it, or binding it to
another name, moves it, and the old name can't be used any more.

```nozomi
let main () =
  let names = ["ann", "bob"]
  let others = names
  print "#{names.len} #{others.len}"
```

Write this instead:

```nozomi
let main () =
  let names = ["ann", "bob"]
  let others = names.clone
  print "#{names.len} #{others.len}"
```

`.clone` makes a second value. Often you don't need one: a function that only
reads its parameter borrows it, and a borrow doesn't move anything.
