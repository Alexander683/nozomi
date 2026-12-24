The compiler can't read this part of the file. The place it shows is where it
gave up; the mistake is there or just before.

```nozomi
let main () =
  let total = (1.0 + 2.0
  print "#{total}"
```

Write this instead:

```nozomi
let main () =
  let total = 1.0 + 2.0
  print "#{total}"
```

Often it is indentation: a block is two spaces further in than the line that
starts it, and the arms of a `match` are four.
