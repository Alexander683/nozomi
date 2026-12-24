Methods can be added to a type only in the file that declares it. That way you
know where to look for them.

```nozomi
impl String
  let shout &self = "#{self}!"

let main () = print "hey".shout
```

Write this instead:

```nozomi
let shout text = "#{text}!"

let main () = print ("hey" |> shout)
```
