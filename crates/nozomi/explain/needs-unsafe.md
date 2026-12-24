This can break the program if it is used wrongly, and the compiler can't check
it. `unsafe` marks the places where a person has to.

```nozomi
use Nozomi.Block

let main () =
  let mut numbers: Block<u32> = Block.new 1
  numbers.write 0 5
```

Write `unsafe` before it, with a comment that starts with `// SAFETY:` and says
why it is right. A Vector does nearly everything a pointer does, and is checked.
