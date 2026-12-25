A trait can have a type that each `impl` chooses, and this `impl` doesn't say
which one.

```nozomi
trait Container
  type Item
  val first : &self -> Self.Item

struct Counter
  n: u32

impl Container for Counter
  let first &self = self.n

let main () = print (Counter { n: 3 }).first
```

Write this instead:

```nozomi
trait Container
  type Item
  val first : &self -> Self.Item

struct Counter
  n: u32

impl Container for Counter
  type Item = u32
  let first &self = self.n

let main () = print (Counter { n: 3 }).first
```
