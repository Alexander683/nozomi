What follows the `:` in `#{x:…}` isn't a format. The parts are, in this order: a
fill character and `<`, `^` or `>`, a width, a `.` with the number of digits, and
`?` or `x`.

```nozomi
let main () =
  let price = 3.14159
  print "#{price:.}"
```

Write this instead:

```nozomi
let main () =
  let price = 3.14159
  print "#{price:.2}"
```

`#{n:0>5}` fills with zeros to five characters, and `#{x:?}` shows a value as it is
written in code.
