The items of a `par for` run at the same time, so there is no "rest of the loop"
to leave or to skip.

```nozomi
let main () =
  par for n in [1.0, 2.0]
    continue if n > 1.5
    print "#{n}"
```

Write this instead:

```nozomi
let main () =
  par for n in [1.0, 2.0]
    if n <= 1.5 then print "#{n}"
```
