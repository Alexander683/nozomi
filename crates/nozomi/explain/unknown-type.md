No type has this name. A type of your own is a `struct` or an `enum`, and a type
of another module is written with its path, as in `Order.Item`.

```nozomi
let area (r: float) = r * r

let main () = print "#{area 2.0}"
```

Write this instead:

```nozomi
let area (r: f64) = r * r

let main () = print "#{area 2.0}"
```

The number types are `u8` to `u128`, `i8` to `i128`, `usize`, `isize`, `f32` and
`f64`.
