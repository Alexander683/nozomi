A borrow would live longer than the value it leads to. What a function makes is
gone when the function ends.

```nozomi
let shout (name: &String) : &String =
  let loud = "#{name}!"
  &loud

let main () = print (shout "hey")
```

Write this instead:

```nozomi
let shout (name: &String) = "#{name}!"

let main () = print (shout "hey")
```

Return the value itself: that moves it out and copies nothing.
