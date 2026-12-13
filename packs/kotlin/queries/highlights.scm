; Written for drift.
(line_comment) @comment
(multiline_comment) @comment
["class" "interface" "fun" "val" "var" "if" "else" "for" "while" "return" "when" "try" "catch" "throw" "as" "is" "package" "import"] @keyword
(simple_identifier) @variable
(type_identifier) @type
(string_literal) @string
(integer_literal) @number
(function_declaration (simple_identifier) @function)
(call_expression (simple_identifier) @function)
["," "(" ")" "[" "]" "{" "}"] @punctuation
