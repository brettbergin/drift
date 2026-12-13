; Written for drift.
(comment) @comment
["using" "namespace" "class" "struct" "interface" "if" "else" "while" "for" "foreach" "switch" "return" "new" "try" "catch" "throw" "this" "base" "async" "await" "public" "private" "protected" "static"] @keyword
(predefined_type) @type
(string_literal) @string
(integer_literal) @number
(identifier) @variable
(class_declaration name: (identifier) @type)
(method_declaration name: (identifier) @function)
(local_function_statement name: (identifier) @function)
(invocation_expression function: (identifier) @function)
[";" "," "(" ")" "[" "]" "{" "}"] @punctuation
