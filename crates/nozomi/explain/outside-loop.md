`break` leaves a loop and `continue` goes to its next item. Outside a loop, or in a
function inside one, there is nothing to leave.

```nozomi
let main () =
  let name = "ann"
  break if name.is_empty
  print name
```

Write this instead:

```nozomi
let main () =
  let name = "ann"
  return if name.is_empty
  print name
```
