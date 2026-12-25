`await` lets other tasks go on while this one waits, so the function around it
has to be one that can stop halfway: a `let async`.

```nozomi
let load name =
  _ = await Time.sleep (millis 5)
  "page #{name}"

let async main () = print (load "home")
```

Write this instead:

```nozomi
let async load name =
  _ = await Time.sleep (millis 5)
  "page #{name}"

let async main () = print (await load "home")
```

A `fun` can't `await` either. Use a loop, or start the work without waiting and
give all of it to `join_all`:

```nozomi
let async load name =
  _ = await Time.sleep (millis 5)
  "page #{name}"

let async main () =
  let pages = ["home", "news"].map load
  print "#{await join_all pages:?}"
```
