; Written for drift.
(php_tag) @keyword
(comment) @comment
["function" "class" "namespace" "use" "const" "as" "if" "else" "foreach" "for" "while" "switch" "return" "public" "private" "static" "new" "throw" "try" "catch" "interface" "extends" "echo" "include" "require"] @keyword
(string) @string
(encapsed_string) @string
(integer) @number
(float) @number
(variable_name) @variable
(function_definition name: (name) @function)
(method_declaration name: (name) @function)
(function_call_expression function: (name) @function)
(class_declaration name: (name) @type)
[";" "," "(" ")" "[" "]" "{" "}"] @punctuation
