A value has one type, and the place it goes to needs another. Nothing is
converted by itself.

```nozomi
let half (n: f64) = n / 2.0

let main () =
  let count: u32 = 3
  print "#{half count}"
```

Write this instead:

```nozomi
let half (n: f64) = n / 2.0

let main () =
  let count: u32 = 3
  print "#{half (f64.from count)}"
```

`T.from x` converts when that can't fail, `T.try_from x` gives a Result when it
can.
