`nozomi build` can't compile this yet, although it is correct Nozomi. If the
message says so, `nozomi run` can still run the program.

The usual way around it is a small change, such as a `struct` instead of a
function stored in a list.

A few things can't be done at all, and the message says what to do instead:
`Copy`, `Debug` and `Hash` can't be written by hand, only derived.
