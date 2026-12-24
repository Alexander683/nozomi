The compiler can't work out a type. Most often it is a whole number: those have
no default type, because the size matters.

```nozomi
let main () =
  let n = 3
  print "#{n}"
```

Write this instead:

```nozomi
let main () =
  let n: u32 = 3
  print "#{n}"
```

One annotation is enough: a number gets its type from the parameter, the field or
the other number that it meets.
