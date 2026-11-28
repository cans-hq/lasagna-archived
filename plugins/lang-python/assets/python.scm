
; @lasagna-query exports
(function_definition name: (identifier) @exports body: (block) @body) @decl
(class_definition name: (identifier) @exports) @decl
(assignment left: (identifier) @exports) @decl

; @lasagna-query imports
(import_statement) @imports
(import_from_statement) @imports

; @lasagna-query stubs
(call function: (identifier) @stub_id (#any-of? @stub_id "NotImplementedError" "todo")) @stubs
(raise_statement (call function: (identifier) @stub_id (#eq? @stub_id "NotImplementedError"))) @stubs

; @lasagna-query sql_tables
((string) @sql_tables (#match? @sql_tables "(?i)^[ \t]*(select|insert|update|delete|create|drop|alter)[ \t\n]")) @sql_stmt

; @lasagna-query tests
(function_definition name: (identifier) @tests_fn (#match? @tests_fn "^(test_|Test)")) @tests
(decorated_definition (decorator (identifier) @tests_dec (#match? @tests_dec "^pytest"))) @tests
(decorated_definition (decorator (attribute) @tests_dec (#match? @tests_dec "(?i)skip"))) @tests
(decorated_definition (decorator (call function: (identifier) @tests_dec (#match? @tests_dec "^pytest")))) @tests

; @lasagna-query purity
((call) @purity) @purity_call
(call
  arguments: (argument_list
    (keyword_argument
      name: (identifier) @wire_kw (#eq? @wire_kw "alias")
      value: (_) @wire_alias))) @purity

; @lasagna-query flow_math
(function_definition
  name: (identifier) @flow_fn
  body: (block (binary_operator) @flow_math))
; arithmetic inside assignments, returns and nested block tails
(function_definition
  name: (identifier) @flow_fn
  body: (block (assignment right: (binary_operator) @flow_math)))
(function_definition
  name: (identifier) @flow_fn
  body: (block (return_statement (binary_operator) @flow_math)))
(function_definition
  name: (identifier) @flow_fn
  body: (block (if_statement consequence: (block (binary_operator) @flow_math))))
(function_definition
  name: (identifier) @flow_fn
  body: (block (for_statement body: (block (binary_operator) @flow_math))))
(function_definition
  name: (identifier) @flow_fn
  body: (block (while_statement body: (block (binary_operator) @flow_math))))

; arithmetic inside elif/else arms, match cases and comprehensions
(function_definition
  name: (identifier) @flow_fn
  body: (block (if_statement alternative: (elif_clause consequence: (block (return_statement (binary_operator) @flow_math))))))
(function_definition
  name: (identifier) @flow_fn
  body: (block (if_statement alternative: (elif_clause consequence: (block (expression_statement (assignment right: (binary_operator) @flow_math)))))))
(function_definition
  name: (identifier) @flow_fn
  body: (block (if_statement alternative: (else_clause body: (block (return_statement (binary_operator) @flow_math))))))
(function_definition
  name: (identifier) @flow_fn
  body: (block (if_statement alternative: (else_clause body: (block (expression_statement (assignment right: (binary_operator) @flow_math)))))))
(function_definition
  name: (identifier) @flow_fn
  body: (block (match_statement body: (block (case_clause consequence: (block (return_statement (binary_operator) @flow_math)))))))
(function_definition
  name: (identifier) @flow_fn
  body: (block (match_statement body: (block (case_clause consequence: (block (expression_statement (assignment right: (binary_operator) @flow_math))))))))
(list_comprehension body: (binary_operator) @flow_math)
(dictionary_comprehension body: (pair value: (binary_operator) @flow_math))
(set_comprehension body: (binary_operator) @flow_math)
; augmented assignments (+=, -=, *=, /=, //=, %=, **=) in function bodies
(function_definition
  name: (identifier) @flow_fn
  body: (block (expression_statement (augmented_assignment) @flow_math)))

; @lasagna-query loop_io
; any attribute/method call inside a loop body — not just the hardcoded `ports`
(for_statement body: (block (expression_statement (call function: (attribute) @loop_recv) @loop_io)))
(while_statement body: (block (expression_statement (call function: (attribute) @loop_recv) @loop_io)))
(for_statement body: (block (assignment right: (call function: (attribute) @loop_recv) @loop_io)))
(while_statement body: (block (assignment right: (call function: (attribute) @loop_recv) @loop_io)))
(for_statement body: (block (return_statement (call function: (attribute) @loop_recv) @loop_io)))
(while_statement body: (block (return_statement (call function: (attribute) @loop_recv) @loop_io)))


; @lasagna-query primitives
(typed_parameter (identifier) @field type: (type) @type) @primitives
(function_definition parameters: (parameters (typed_parameter (identifier) @field type: (type) @type))) @primitives
; untyped escape hatches: bare `Any` annotations and `X = Any` aliases.
(type (identifier) @type (#eq? @type "Any")) @primitives
(assignment left: (identifier) right: (identifier) @type (#eq? @type "Any")) @primitives

; @lasagna-query slop
; Only a whole-body literal return is slop: `def f(): return None`.
; An early `return None` / `return 0` / `return ""` arm is ordinary control
; flow, and a bare `pass` body is a legitimate empty Exception/Protocol
; class, so neither is slop (matches rust.scm). The anchors require the
; return to be the sole statement of the body, and the sole value returned.
(function_definition
  name: (identifier) @fn
  parameters: (parameters) @params
  body: (block
    . (return_statement . [(string) (none) (integer) (float) (true) (false)] @tail_lit .) .)) @slop
(function_definition name: (identifier) @fn parameters: (parameters) @params body: (block (expression_statement (call arguments: (argument_list) @args) @call))) @slop


; @lasagna-query stems
(function_definition name: (identifier) @stems)
(class_definition name: (identifier) @stems)
(assignment left: (identifier) @stems)

; @lasagna-query erasure
; Swallowed errors: `except ...: pass` discards the exception without
; handling it.
(except_clause (block . (pass_statement) @erased_pass .)) @erasure
(except_clause (block . (expression_statement (ellipsis) @erased_dots .))) @erasure
