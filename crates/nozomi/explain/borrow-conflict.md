Something is changed or moved while a borrow of it is still used later. The
borrow could then lead to a value that is gone.

```nozomi
let main () =
  let mut names = ["ann", "bob"]
  let first = &names[0]
  names.push "cy"
  print first
```

Write this instead:

```nozomi
let main () =
  let mut names = ["ann", "bob"]
  let first = &names[0]
  print first
  names.push "cy"
```

Use the borrow for the last time before the change, or copy what you need with
`.clone`.
