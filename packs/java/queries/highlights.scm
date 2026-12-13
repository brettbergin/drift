; Written for drift.
(line_comment) @comment
(block_comment) @comment
["package" "import" "class" "public" "private" "protected" "interface" "static" "final" "new" "if" "else" "for" "while" "return" "throw" "try" "catch" "extends" "implements" "switch" "case"] @keyword
(string_literal) @string
(decimal_integer_literal) @number
(identifier) @variable
(type_identifier) @type
(integral_type) @type
(class_declaration name: (identifier) @type)
(method_declaration name: (identifier) @function)
(method_invocation name: (identifier) @function)
[";" "," "(" ")" "[" "]" "{" "}"] @punctuation
