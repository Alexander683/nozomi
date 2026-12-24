An `impl` of a trait must have every method the trait lists, except those with a
body in the trait.

```nozomi
trait Area
  val area : &self -> f64

struct Square
  side: f64

impl Area for Square

let main () = print "#{(Square { side: 2.0 }).side}"
```

Write this instead:

```nozomi
trait Area
  val area : &self -> f64

struct Square
  side: f64

impl Area for Square
  let area &self = self.side * self.side

let main () = print "#{(Square { side: 2.0 }).area}"
```
