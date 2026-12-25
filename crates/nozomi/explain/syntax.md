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
starts it, and so are the arms of a `match`.

A line with `if` needs `then`, and one with `match` needs `with`, also when their
block starts on the next line. Only `return`, `fail`, `break` and `continue` can have an
`if` behind them.

```nozomi
let show (numbers: &Vector<u32>) =
  for n in numbers
    continue if n == 0
    if n > 9 then
      print "many"
    else
      print n
```
