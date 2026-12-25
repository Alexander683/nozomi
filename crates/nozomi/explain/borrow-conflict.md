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

A method borrows only the fields of `self` that it uses, so a loop over
`self.orders` can call one that changes `self.log`. One that a `.nzi` file lists
borrows all of them, unless its line names them:
`val note : &mut self { log } -> String -> ()`.
