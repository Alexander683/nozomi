A `&dyn Shape` can be any type with the trait `Shape`, and a call finds the
method of the value while the program runs. That only works for methods that
look the same for every type: they take `&self` or `&mut self`, have no type
parameters, and don't use `Self` or a `type` of the trait anywhere else.

```nozomi
trait Shape
  val area : &self -> u32
  val is_larger : &self -> &Self -> bool

let show (shape: &dyn Shape) = print shape.area

let main () = print "done"
```

Write this instead:

```nozomi
trait Shape
  val area : &self -> u32
  val is_larger : &self -> u32 -> bool

struct Square
  side: u32

impl Shape for Square
  let area &self = self.side * self.side
  let is_larger &self area = self.area > area

let show (shape: &dyn Shape) = print shape.area

let main () = show (dyn &Square { side: 2 })
```

Or write a function for every type, `let show<T: Shape> (shape: &T) = …`.
