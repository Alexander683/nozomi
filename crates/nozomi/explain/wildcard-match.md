The `_` in this `match` also takes every variant that the enum gets later. Then
nothing says that this `match` needs a look. `nozomi lint --pedantic` finds these.

```nozomi
enum Level
  | Low
  | Middle
  | High

let is_urgent level =
  match level with
    | .High -> true
    | _ -> false

let main () = print "#{is_urgent Level.Low} #{is_urgent Level.Middle}"
```

Name the other variants, so that a new one is an error here until you decide:

```nozomi
enum Level
  | Low
  | Middle
  | High

let is_urgent level =
  match level with
    | .High -> true
    | .Low | .Middle -> false

let main () = print "#{is_urgent Level.Low} #{is_urgent Level.Middle}"
```

Often `_` is just right: when only one case matters, and it always will.
