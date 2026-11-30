; Exported declarations: the file's public surface is what it exports.
(export_statement declaration: (lexical_declaration (variable_declarator name: (identifier) @def)))
(export_statement declaration: (function_declaration name: (identifier) @def))
(export_statement declaration: (class_declaration name: (type_identifier) @def))
(export_statement declaration: (abstract_class_declaration name: (type_identifier) @def))
; A type is a symbol as a value is: it lives by being named, and dies unnamed.
(export_statement declaration: (type_alias_declaration name: (type_identifier) @def))
(export_statement declaration: (interface_declaration name: (type_identifier) @def))
(export_statement declaration: (enum_declaration name: (identifier) @def))
