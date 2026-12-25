The items of a `par for` run on several threads at once. If they all changed the
same variable, some changes would be lost.

```nozomi
let main () =
  let mut sum: u64 = 0
  par for n in 0..100
    sum += n
  print "#{sum}"
```

Write this instead:

```nozomi
let main () =
  let sum: Atomic<u64> = Atomic.new 0
  par for n in 0..100
    _ = sum.fetch_add n .Relaxed
  print "#{sum.load .Relaxed}"
```

To change the items themselves, write `par for mut item in items`.
