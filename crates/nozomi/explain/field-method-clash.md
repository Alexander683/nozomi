A type has a field and a method with the same name. A method without arguments
is called by its name alone, so `cat.name` could mean either.

```nozomi
struct Cat
  name: String

impl Cat
  let name &self = "the cat #{self.name}"

let main () = print (Cat { name: "Tom" } |> .name)
```

Write this instead:

```nozomi
struct Cat
  name: String

impl Cat
  let title &self = "the cat #{self.name}"

let main () = print (Cat { name: "Tom" } |> .title)
```
