Only a `let mut` can be changed, and only through a `&mut` borrow.

```nozomi
let main () =
  let names = ["ann"]
  names.push "bob"
  print "#{names.len}"
```

Write this instead:

```nozomi
let main () =
  let mut names = ["ann"]
  names.push "bob"
  print "#{names.len}"
```

A loop that changes its items is `for mut item in items`.

The names in a pattern are copies, unless the pattern looks at a `&mut` value:
`match &mut shape with`, or `for mut (name, price) in items`.
