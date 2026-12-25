This makes a copy that isn't needed. Either nothing uses the first value after
this, so it can move, or the value is copied anyway, like a number.

```nozomi
let main () =
  let mut all = Vector.new
  let name = "ann, bob".replace "," " and"
  all.push name.clone
  print "#{all.len}"
```

Leave out the `.clone`, which `nozomi fix` does:

```nozomi
let main () =
  let mut all = Vector.new
  let name = "ann, bob".replace "," " and"
  all.push name
  print "#{all.len}"
```
