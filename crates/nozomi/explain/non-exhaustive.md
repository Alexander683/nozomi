A `match` must have an arm for every value that can come. The error names one
that is missing.

```nozomi
enum Light
  | Red
  | Green

let main () =
  let light: Light = .Red
  match light with
    | .Red -> print "stop"
```

Write this instead:

```nozomi
enum Light
  | Red
  | Green

let main () =
  let light: Light = .Red
  match light with
    | .Red -> print "stop"
    | .Green -> print "go"
```

`| _ -> …` covers the rest, but then the compiler can't tell you when a new
variant needs an arm.
