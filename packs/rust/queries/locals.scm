; drift's own: tree-sitter-rust has no locals query at the commit this
; pack pins. A parameter is declared in its function or closure, and a
; name used there is that parameter.

; Scopes

[
  (function_item)
  (closure_expression)
] @local.scope

; Definitions: parameters

(parameter pattern: (identifier) @local.definition)
(closure_parameters (identifier) @local.definition)

; References

(identifier) @local.reference
