This name was something else a moment ago. Using a name again is fine for the
next step of the same thing, but here its type changes too, which is easy to
miss.

```nozomi
let main () =
  let names = "ann bob"
  let names = names.words
  print "#{names.len}"
```

Give the new value a name of its own:

```nozomi
let main () =
  let line = "ann bob"
  let names = line.words
  print "#{names.len}"
```
