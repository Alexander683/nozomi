This type doesn't have what the code asks of it: a text, an order, a `==`.

```nozomi
struct Money
  cents: u32

let main () = print "#{Money { cents: 5 }}"
```

Write this instead:

```nozomi
struct Money
  cents: u32

impl Display for Money
  let fmt &self = "$#{self.cents}"

let main () = print "#{Money { cents: 5 }}"
```

`==`, an order and a hash come from `#[derive(Eq, Ord, Hash)]` above the type.
`#{x:?}` shows any value without an `impl`.
