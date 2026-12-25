This gives a value, and nothing uses it. It is an error because it is often a
mistake: `text.trim` doesn't change `text`, it gives a new one.

```nozomi
let main () =
  let mut names = ["ann", "bob"]
  names.pop
  print "#{names.len}"
```

Use the value, or say that you don't need it:

```nozomi
let main () =
  let mut names = ["ann", "bob"]
  _ = names.pop
  print "#{names.len}"
```
