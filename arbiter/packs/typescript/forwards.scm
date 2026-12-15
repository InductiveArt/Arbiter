; A name a re-export takes from another module, and the name it offers it under.
(export_statement
  (export_clause (export_specifier name: _ @name alias: _? @offered))
  source: (string (string_fragment) @from))

; Every name a module offers, each under its own.
(export_statement
  "*"
  source: (string (string_fragment) @from))

; Every name a module offers, as the members of one name.
(export_statement
  (namespace_export (_) @offered)
  source: (string (string_fragment) @from))
