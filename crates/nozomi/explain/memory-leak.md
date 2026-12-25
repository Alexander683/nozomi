`nozomi run --check-unsafe` found memory that the program never frees. That is
harmless in a short program, but a long one runs out of memory.

```nozomi
let main () =
  // SAFETY: the slot is inside the memory.
  unsafe
    let start: *mut u32 = Intrinsics.alloc 1
    start.write 5
```

Free it with `Intrinsics.free` when nothing uses it any more. A `Vector` or a
`Block` does that by itself.
