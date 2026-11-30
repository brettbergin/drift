; From tree-sitter-swift, changed for drift's outline: upstream marks the
; whole type as the definition of each of its members, so a member could
; not be told to be inside it; here each member is its own definition.
; And a property is one only in a type or at the top of a file: upstream
; lists every `let` in every function body.

(class_declaration
  name: (type_identifier) @name) @definition.class

(protocol_declaration
  name: (type_identifier) @name) @definition.interface

(class_declaration
    (class_body
        [
            (function_declaration
                name: (simple_identifier) @name) @definition.method
            (subscript_declaration
                (parameter (simple_identifier) @name)) @definition.method
            (init_declaration "init" @name) @definition.method
            (deinit_declaration "deinit" @name) @definition.method
        ]
    )
)

(protocol_declaration
    (protocol_body
        [
            (protocol_function_declaration
                name: (simple_identifier) @name) @definition.method
            (subscript_declaration
                (parameter (simple_identifier) @name)) @definition.method
            (init_declaration "init" @name) @definition.method
        ]
    )
)

(class_declaration
    (class_body
        (property_declaration
            (pattern (simple_identifier) @name)) @definition.property
    )
)

(source_file
    (property_declaration
        (pattern (simple_identifier) @name)) @definition.property
)

(function_declaration
    name: (simple_identifier) @name) @definition.function
