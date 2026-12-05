; drift's own: tree-sitter-python has no locals query at the commit this
; pack pins. A parameter is declared in its function or lambda, and a
; name used there is that parameter.

; Scopes

[
  (function_definition)
  (lambda)
] @local.scope

; Definitions: parameters

(parameters (identifier) @local.definition)
(lambda_parameters (identifier) @local.definition)
(typed_parameter (identifier) @local.definition)
(default_parameter name: (identifier) @local.definition)
(typed_default_parameter name: (identifier) @local.definition)
(parameters (list_splat_pattern (identifier) @local.definition))
(parameters (dictionary_splat_pattern (identifier) @local.definition))
(lambda_parameters (list_splat_pattern (identifier) @local.definition))
(lambda_parameters (dictionary_splat_pattern (identifier) @local.definition))
(typed_parameter (list_splat_pattern (identifier) @local.definition))
(typed_parameter (dictionary_splat_pattern (identifier) @local.definition))

; References

(identifier) @local.reference
