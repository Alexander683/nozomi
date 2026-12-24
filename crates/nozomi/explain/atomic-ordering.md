Each operation on an `Atomic` says how it is ordered with the other memory that
threads share. A load can't release, and a store can't acquire.

```nozomi
let main () =
  let count: Atomic<u32> = Atomic.new 1
  print "#{count.load .Release}"
```

Write this instead:

```nozomi
let main () =
  let count: Atomic<u32> = Atomic.new 1
  print "#{count.load .Acquire}"
```

For a counter or a sum, `.Relaxed` is enough.
