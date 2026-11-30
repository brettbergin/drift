; From tree-sitter-typescript (MIT), with one pattern removed: the one
; that took any name with a capital for a type. JavaScript's patterns,
; which come before these, already take a capital for a class, and say it
; before definitions, so a function named with a capital stays a function.
; These come after and would undo that.

; Types

(type_identifier) @type
(predefined_type) @type.builtin


(type_arguments
  "<" @punctuation.bracket
  ">" @punctuation.bracket)

; Variables

(required_parameter (identifier) @variable.parameter)
(optional_parameter (identifier) @variable.parameter)

; Keywords

[ "abstract"
  "declare"
  "enum"
  "export"
  "implements"
  "interface"
  "keyof"
  "namespace"
  "private"
  "protected"
  "public"
  "type"
  "readonly"
  "override"
  "satisfies"
] @keyword
