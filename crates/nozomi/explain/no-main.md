A program starts in `main`, or it is a script: statements in the file, from top
to bottom. This file has neither, so there is nothing to run.

`nozomi check` works without a `main`; `run` and `build` need one:

```nozomi
let main () = print "hello"
```
