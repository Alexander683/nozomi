; `sql"select …"` is SQL.
(tagged_string
  tag: (identifier) @injection.language
  (string
    (string_content) @injection.content)
  (#set! injection.combined))
