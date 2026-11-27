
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
  body: (block (binary_expression operator: "+") @flow_math))
; arithmetic bound into assignments, returns and nested if/loop block tails
(function_declaration
  name: (identifier) @flow_fn
  body: (block (assignment_statement right: (binary_expression) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (return_statement (binary_expression) @flow_math)))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (if_statement body: (block (binary_expression) @flow_math))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (for_statement body: (block (binary_expression) @flow_math))))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "-") @flow_math))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "*") @flow_math))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "/") @flow_math))
(function_declaration
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "%") @flow_math))

; @lasagna-query loop_io
; any method call (selector call on a chained receiver such as `s.ports.Submit`
; or `c.client.Do`) inside a loop body — not just the hardcoded `ports`.
(for_statement body: (block
  [(expression_statement (call_expression function: (selector_expression operand: (selector_expression) @loop_recv)) @loop_io)
   (expression_statement (call_expression function: (selector_expression operand: (identifier) @loop_recv (field_identifier)) @loop_io))
   (assignment_statement right: (call_expression function: (selector_expression operand: (selector_expression) @loop_recv)) @loop_io)
   (return_statement (call_expression function: (selector_expression operand: (selector_expression) @loop_recv)) @loop_io)
   (call_expression function: (selector_expression operand: (selector_expression) @loop_recv)) @loop_io]))


; @lasagna-query primitives
(field_declaration name: (field_identifier) @field type: (type_identifier) @type) @primitives
(field_declaration name: (field_identifier) @field type: (qualified_type) @type) @primitives
; untyped escape hatches: `any`, `interface{}` literals and `type X = any`.
((type_identifier) @type (#eq? @type "any")) @primitives
(type_alias_declaration) @primitives
(interface_type) @primitives

; @lasagna-query slop
(return_statement (identifier) @slop_nil (#eq? @slop_nil "nil")) @slop
(return_statement (int_literal)) @slop
(function_declaration name: (identifier) @fn parameters: (parameter_list) @params body: (block (expression_statement (call_expression arguments: (argument_list) @args) @call))) @slop


; @lasagna-query stems
(function_declaration name: (identifier) @stems)
(method_declaration name: (field_identifier) @stems)
(type_declaration (type_spec name: (type_identifier) @stems))
(field_declaration name: (field_identifier) @stems)
