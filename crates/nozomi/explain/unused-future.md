Calling a `let async` function only makes a future. Its code runs when
something awaits it, so without that the call does nothing.

```nozomi
let async greet name = print "hello #{name}"

let async main () =
  greet "ann"
```

Write `await` to run it here:

```nozomi
let async greet name = print "hello #{name}"

let async main () =
  await greet "ann"
```

To run it next to other work, give it to a scope, which ends when all its tasks
have ended:

```nozomi
let async greet name = print "hello #{name}"

let async main () =
  await Task.scope fun tasks ->
    tasks.spawn (greet "ann")
    tasks.spawn (greet "bob")
```
