
; @lasagna-query exports
(function_declaration name: (identifier) @exports body: (statement_block) @body) @decl
(lexical_declaration (variable_declarator name: (identifier) @exports)) @decl
(class_declaration name: (type_identifier) @exports) @decl
(method_definition name: (property_identifier) @exports body: (statement_block) @body) @decl
(interface_declaration name: (type_identifier) @exports) @decl
(type_alias_declaration name: (type_identifier) @exports) @decl
(enum_declaration name: (identifier) @exports) @decl
(export_statement (lexical_declaration (variable_declarator name: (identifier) @exports))) @decl
(export_statement (export_clause) @exports) @decl
(method_signature name: (property_identifier) @exports) @decl
(function_signature name: (identifier) @exports) @decl
(export_statement value: (identifier) @exports) @decl
(export_statement declaration: (class_declaration name: (type_identifier) @exports)) @decl
(export_statement (export_clause (export_specifier name: (identifier) @exports))) @decl
(export_statement (export_clause (export_specifier alias: (identifier) @exports))) @decl

; @lasagna-query imports
(import_statement) @imports

; @lasagna-query stubs
(throw_statement (new_expression constructor: (identifier) @stub_id (#eq? @stub_id "NotImplementedError"))) @stubs

; @lasagna-query sql_tables
((string) @sql_tables (#match? @sql_tables "(?i)^[ \t]*(select|insert|update|delete|create|drop|alter)[ \t\n]")) @sql_stmt
((template_string) @sql_tables (#match? @sql_tables "(?i)^[ \t]*(select|insert|update|delete|create|drop|alter)[ \t\n]")) @sql_stmt

; @lasagna-query tests
(call_expression function: (identifier) @tests_fn (#match? @tests_fn "^(describe|it|test|xdescribe|xit)$")) @tests
(call_expression
  function: (member_expression
    object: (identifier) @tests_obj (#eq? @tests_obj "test")
    property: (property_identifier) @tests_prop (#eq? @tests_prop "skip"))) @tests
(call_expression function: (member_expression object: (identifier) @tests_obj (#eq? @tests_obj "describe") property: (property_identifier) @tests_prop (#eq? @tests_prop "only"))) @tests
(method_definition name: (property_identifier) @tests_fn (#eq? @tests_fn "test")) @tests

; @lasagna-query purity
((call_expression) @purity) @purity_call
(decorator
  (call_expression
    function: (identifier) @wire_attr_id (#eq? @wire_attr_id "JsonAlias")
    arguments: (arguments) @wire_alias)) @purity

; @lasagna-query flow_math
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (expression_statement (binary_expression left: (_) "+" right: (_)) @flow_math)))
; arithmetic inside lexical declarations, returns and nested block tails
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (lexical_declaration (variable_declarator value: (binary_expression) @flow_math))))
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (return_statement (binary_expression) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (if_statement consequence: (statement_block (expression_statement (binary_expression) @flow_math)))))
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (for_statement body: (statement_block (expression_statement (binary_expression) @flow_math)))))
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (expression_statement (binary_expression left: (_) "-" right: (_)) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (expression_statement (binary_expression left: (_) "*" right: (_)) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (expression_statement (binary_expression left: (_) "/" right: (_)) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (expression_statement (binary_expression left: (_) "%" right: (_)) @flow_math)))

; arithmetic inside else blocks, switch cases and arrow-function bodies
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (if_statement alternative: (else_clause (statement_block (expression_statement (binary_expression) @flow_math))))))
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (switch_statement body: (switch_body
    (switch_case body: (expression_statement (binary_expression) @flow_math))))))
(arrow_function
  body: (statement_block (expression_statement (binary_expression) @flow_math)))
(arrow_function
  body: (binary_expression) @flow_math)
; augmented assignments anywhere in a declaration body
(function_declaration
  name: (identifier) @flow_fn
  body: (statement_block (expression_statement (augmented_assignment_expression) @flow_math)))

; @lasagna-query loop_io
; any member call inside a loop body — not just the hardcoded `ports`
(for_statement body: (statement_block (expression_statement (call_expression function: (member_expression) @loop_recv) @loop_io)))
(while_statement body: (statement_block (expression_statement (call_expression function: (member_expression) @loop_recv) @loop_io)))
(for_statement body: (statement_block (lexical_declaration (variable_declarator value: (call_expression function: (member_expression) @loop_recv)) @loop_io)))
(while_statement body: (statement_block (lexical_declaration (variable_declarator value: (call_expression function: (member_expression) @loop_recv)) @loop_io)))
(for_statement body: (statement_block (return_statement (call_expression function: (member_expression) @loop_recv) @loop_io)))
(while_statement body: (statement_block (return_statement (call_expression function: (member_expression) @loop_recv) @loop_io)))
(call_expression
  function: (member_expression
    object: (call_expression
      function: (member_expression
        object: (identifier) @loop_obj (#eq? @loop_obj "Promise")
        property: (property_identifier) @loop_prop (#eq? @loop_prop "all")))
    property: (property_identifier) @loop_map (#eq? @loop_map "map"))) @loop_io


; @lasagna-query primitives
(property_signature name: (property_identifier) @field type: (type_annotation (predefined_type) @type)) @primitives
(public_field_definition name: (property_identifier) @field type: (type_annotation (predefined_type) @type)) @primitives
; untyped escape hatches: bare `any` annotations, `as any` casts, and
; transparent `type X = any` aliases.
(type_annotation (predefined_type) @type) @primitives
(as_expression (predefined_type) @type) @primitives
(type_alias_declaration value: (predefined_type) @type) @primitives

; @lasagna-query slop
; Only a whole-body literal return is slop: `function f() { return false; }`.
; An early `return <literal>;` arm inside a larger body is ordinary control
; flow and stays legal (matches rust.scm). The anchors require the return
; to be the sole statement of the body.
(function_declaration
  name: (identifier) @fn
  parameters: (formal_parameters) @params
  body: (statement_block
    . (return_statement . [(true) (false) (number) (string) (template_string) (null)] @tail_lit .) .)) @slop
(method_definition
  name: (property_identifier) @fn
  parameters: (formal_parameters) @params
  body: (statement_block
    . (return_statement . [(true) (false) (number) (string) (template_string) (null)] @tail_lit .) .)) @slop

(function_declaration name: (identifier) @fn parameters: (formal_parameters) @params body: (statement_block (expression_statement (call_expression arguments: (arguments) @args) @call))) @slop


; @lasagna-query stems
(function_declaration name: (identifier) @stems)
(class_declaration name: (type_identifier) @stems)
(interface_declaration name: (type_identifier) @stems)
(method_definition name: (property_identifier) @stems)
(lexical_declaration (variable_declarator name: (identifier) @stems))
(public_field_definition name: (property_identifier) @stems)
(type_alias_declaration name: (type_identifier) @stems)

; @lasagna-query erasure
; Swallowed errors: empty `catch {}` and `.catch(() => {})` handlers.
(catch_clause body: (statement_block) @erased_block (#match? @erased_block "^\\{\\s*(?:/\\*[\\s\\S]*\\*/|//[^\\n]*\\s*)*\\s*\\}$")) @erasure
(call_expression
  function: (member_expression property: (property_identifier) @erased_prop (#eq? @erased_prop "catch"))
  arguments: (arguments (arrow_function body: (statement_block) @erased_block (#match? @erased_block "^\\{\\s*(?:/\\*[\\s\\S]*\\*/|//[^\\n]*\\s*)*\\s*\\}$")))) @erasure
