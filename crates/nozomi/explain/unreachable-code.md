This can never run, because the code before it always leaves: with `return`,
`fail`, `break` or `continue`, or with a loop that never ends.

```nozomi
let price (count: u64) : u64 =
  if count > 10 then
    return count * 8
  else
    return count * 10
  count * 9

let main () = print "#{price 3}"
```

Remove it, or check the condition above it:

```nozomi
let price (count: u64) =
  if count > 10 then count * 8 else count * 10

let main () = print "#{price 3}"
```
