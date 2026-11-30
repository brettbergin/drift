; From tree-sitter-json (MIT), reordered and with one capture renamed.
; Where two patterns take the same node the later one wins. A key is a string too, so its pattern is last, and it is
; a property.

(string) @string

(number) @number

[
  (null)
  (true)
  (false)
] @constant.builtin

(escape_sequence) @escape

(comment) @comment

(pair
  key: (string) @property)
