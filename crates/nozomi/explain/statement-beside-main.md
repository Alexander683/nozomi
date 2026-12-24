A file is a script or it has a `main`. With a `main`, nothing outside the
functions runs, so a statement there would be forgotten.

```nozomi
print "starting"

let main () = print "hello"
```

Write this instead:

```nozomi
let main () =
  print "starting"
  print "hello"
```
