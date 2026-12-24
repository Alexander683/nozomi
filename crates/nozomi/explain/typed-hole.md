`???` stands for code that isn't written yet. The error says which type belongs
there and which names in scope have it. The program can't be built until every
hole is filled.

```nozomi
let main () =
  let name: String = ???
  print name
```

Write this instead:

```nozomi
let main () =
  let name: String = "ann"
  print name
```
