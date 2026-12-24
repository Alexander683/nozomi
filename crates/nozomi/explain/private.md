Another module keeps this for itself. If a module has an interface, a file such as
`vault.nzi`, everything that isn't listed there is private: a function, a method,
or the fields of a type.

Use what the interface lists, or add a `val` line to it to make this public.
