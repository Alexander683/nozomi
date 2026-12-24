An `Atomic` holds an integer or a `bool`: something the processor can change in
one step.

```nozomi
let main () =
  let name = Atomic.new "ann"
  print "#{name.load .Relaxed}"
```

Write this instead:

```nozomi
let main () =
  let count: Atomic<u32> = Atomic.new 1
  print "#{count.load .Relaxed}"
```
