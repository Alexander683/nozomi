`nozomi run --check-unsafe` stopped the program at a wrong use of memory in
`unsafe` code. Rust calls this undefined behaviour: the program may seem to
work, print nonsense, crash, or do something else after every change.

```nozomi
let main () =
  // SAFETY: it isn't: nothing was written to the second slot.
  unsafe
    let start: *mut u32 = Intrinsics.alloc 2
    start.write 5
    print "#{(start.add 1).read}"
    Intrinsics.free start 2
```

The line in the error is where it shows. The mistake can be earlier, where the
memory was freed, borrowed or left empty, so read every `// SAFETY:` comment on
the way there and check that it is still true.
