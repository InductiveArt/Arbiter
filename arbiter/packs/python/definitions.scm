; A module's own top-level names: what the file offers to an importer.
(module (function_definition name: (identifier) @def))
(module (class_definition name: (identifier) @def))
(module (decorated_definition definition: (function_definition name: (identifier) @def)))
(module (decorated_definition definition: (class_definition name: (identifier) @def)))
(module (expression_statement (assignment left: (identifier) @def)))
(module (type_alias_statement left: (type (identifier) @def)))
(module (type_alias_statement left: (type (generic_type (identifier) @def))))
; Each decorator a definition carries, by the name it is written with, its
; arguments left out.
(module (decorated_definition
  (decorator [(identifier) @mark (attribute) @mark (call function: [(identifier) (attribute)] @mark)])
  definition: (_ name: (identifier) @marked)))
; A name its decorator hands to what an attribute reaches, as `@router.get("/")` does.
(module (decorated_definition
  (decorator [(attribute) @holder (call function: (attribute) @holder)])
  definition: (_ name: (identifier) @handed)))
