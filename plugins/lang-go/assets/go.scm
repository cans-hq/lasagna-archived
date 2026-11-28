
; @lasagna-query exports
(function_declaration name: (identifier) @exports body: (block) @body) @decl
(method_declaration name: (field_identifier) @exports body: (block) @body) @decl
(type_declaration (type_spec name: (type_identifier) @exports)) @decl

; @lasagna-query imports
(import_declaration) @imports

; @lasagna-query stubs
(call_expression function: (identifier) @stub_id (#eq? @stub_id "panic")) @stubs

; @lasagna-query sql_tables
((interpreted_string_literal) @sql_tables (#match? @sql_tables "(?i)^[ \t]*(select|insert|update|delete|create|drop|alter)[ \t\n]")) @sql_stmt
((raw_string_literal) @sql_tables (#match? @sql_tables "(?i)^[ \t]*(select|insert|update|delete|create|drop|alter)[ \t\n]")) @sql_stmt

; @lasagna-query tests
(function_declaration name: (identifier) @tests_fn (#match? @tests_fn "^(Test|Benchmark)")) @tests
(call_expression function: (selector_expression field: (field_identifier) @tests_prop (#eq? @tests_prop "Skip"))) @tests

; @lasagna-query purity
((call_expression) @purity) @purity_call
((comment) @purity (#match? @purity "^//go:build\\b|^//\\s*\\+build\\b")) @purity_build

; @lasagna-query flow_math
(function_declaration
  name: (identifier) @flow_fn
  body: (block (expression_statement (binary_expression left: (_) "+" right: (_)) @flow_math)))
; arithmetic bound into assignments, returns and nested if/loop block tails
(function_declaration
  name: (identifier) @flow_fn
  body: (block (assignment_statement right: (expression_list (binary_expression) @flow_math))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (return_statement (expression_list (binary_expression) @flow_math))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (if_statement consequence: (block (expression_statement (binary_expression) @flow_math)))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (for_statement body: (block (expression_statement (binary_expression) @flow_math)))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (expression_statement (binary_expression left: (_) "-" right: (_)) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (expression_statement (binary_expression left: (_) "*" right: (_)) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (expression_statement (binary_expression left: (_) "/" right: (_)) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (expression_statement (binary_expression left: (_) "%" right: (_)) @flow_math)))

; arithmetic inside else blocks, else-if arms, switch/select cases
(function_declaration
  name: (identifier) @flow_fn
  body: (block (if_statement alternative: (block (expression_statement (binary_expression) @flow_math)))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (if_statement alternative: (if_statement consequence: (block (expression_statement (binary_expression) @flow_math))))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (expression_switch_statement (expression_case (return_statement (expression_list (binary_expression) @flow_math))))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (expression_switch_statement (expression_case (expression_statement (binary_expression) @flow_math)))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (select_statement (communication_case (expression_statement (binary_expression) @flow_math)))))
; compound assignments (+=, -=, *=, /=, %=) in declaration bodies and cases
(function_declaration
  name: (identifier) @flow_fn
  body: (block (assignment_statement operator: ["+=" "-=" "*=" "/=" "%="] @flow_math_op))) @flow_math
(function_declaration
  name: (identifier) @flow_fn
  body: (block (select_statement (communication_case (assignment_statement operator: ["+=" "-=" "*=" "/=" "%="] @flow_math_op))))) @flow_math

; @lasagna-query loop_io
; any method call (selector call on a chained receiver such as `s.ports.Submit`
; or `c.client.Do`) inside a loop body — not just the hardcoded `ports`.
(for_statement body: (block
  [(expression_statement (call_expression function: (selector_expression operand: (selector_expression) @loop_recv)) @loop_io)
   (expression_statement (call_expression function: (selector_expression operand: (identifier) @loop_recv (field_identifier)) @loop_io))
   (assignment_statement right: (expression_list (call_expression function: (selector_expression operand: (selector_expression) @loop_recv))) @loop_io)
   (return_statement (expression_list (call_expression function: (selector_expression operand: (selector_expression) @loop_recv))) @loop_io)]))


; @lasagna-query primitives
(field_declaration name: (field_identifier) @field type: (type_identifier) @type) @primitives
(field_declaration name: (field_identifier) @field type: (qualified_type) @type) @primitives
; untyped escape hatches: `any`, `interface{}` literals and `type X = any`.
((type_identifier) @type (#eq? @type "any")) @primitives
(interface_type) @primitives

; @lasagna-query slop
; Only a whole-body literal return is slop: `func f() bool { return false }`.
; An early `return nil;`, `return 0;` or `return "";` arm inside a larger
; body is ordinary control flow and stays legal (matches rust.scm). The
; anchors require the return to be the sole statement of the body, and
; the sole value of the return.
(function_declaration
  name: (identifier) @fn
  parameters: (parameter_list) @params
  body: (block
    . (return_statement (expression_list . [(interpreted_string_literal) (raw_string_literal) (int_literal) (float_literal) (rune_literal) (true) (false) (nil)] @tail_lit .) .) .)) @slop
(method_declaration
  name: (field_identifier) @fn
  parameters: (parameter_list) @params
  body: (block
    . (return_statement (expression_list . [(interpreted_string_literal) (raw_string_literal) (int_literal) (float_literal) (rune_literal) (true) (false) (nil)] @tail_lit .) .) .)) @slop
(function_declaration name: (identifier) @fn parameters: (parameter_list) @params body: (block (expression_statement (call_expression arguments: (argument_list) @args) @call))) @slop


; @lasagna-query stems
(function_declaration name: (identifier) @stems)
(method_declaration name: (field_identifier) @stems)
(type_declaration (type_spec name: (type_identifier) @stems))
(field_declaration name: (field_identifier) @stems)

; @lasagna-query erasure
; Discarded results and swallowed error branches: `_ = f()` and empty
; `if err != nil {}` bodies erase the error channel.
(assignment_statement
  left: (expression_list (identifier) @erased_name (#eq? @erased_name "_"))
  right: (expression_list (call_expression) @erased_call)) @erasure
(if_statement
  condition: (_) @erased_cond (#match? @erased_cond "err")
  consequence: (block) @erased_block (#match? @erased_block "^\\{\\s*(?:/\\*[\\s\\S]*\\*/|//[^\\n]*\\s*)*\\s*\\}$")) @erasure
