Comparing a variable or field with itself (`total == total`, `a.len < a.len`,
`x != x` on an integer) is almost always a typo for comparing two different
values.

```nozomi
struct Size
  width: i32
  height: i32

let same (a: &Size) (b: &Size) = a.width == b.width && a.height == a.height
```

Compare the two intended values instead:

```nozomi
struct Size
  width: i32
  height: i32

let same (a: &Size) (b: &Size) = a.width == b.width && a.height == b.height
```

Floating-point comparisons (`f32`, `f64`) are not flagged because `NaN` is not
ordered with itself.
