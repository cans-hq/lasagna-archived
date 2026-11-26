
; @lasagna-query exports
(function_item name: (identifier) @exports body: (block) @body) @decl
(struct_item name: (type_identifier) @exports) @decl
(enum_item name: (type_identifier) @exports) @decl
(trait_item name: (type_identifier) @exports) @decl
(const_item name: (identifier) @exports) @decl
(type_item name: (type_identifier) @exports) @decl
(macro_definition name: (identifier) @exports) @decl

; @lasagna-query imports
(use_declaration) @imports

; @lasagna-query stubs
(macro_invocation macro: (identifier) @stub_id (#eq? @stub_id "todo")) @stubs
(macro_invocation macro: (identifier) @stub_id (#eq? @stub_id "unimplemented")) @stubs
(call_expression
  function: (identifier) @stub_id (#eq? @stub_id "Err")
  arguments: (arguments (field_expression field: (field_identifier) @stub_field (#eq? @stub_field "NotImplemented")))) @stubs

; @lasagna-query sql_tables (full statement text rides in @sql_stmt metadata)
((string_content) @sql_tables (#match? @sql_tables "(?i)^[ \t]*(select|insert|update|delete|create|drop|alter)[ \t\n]")) @sql_stmt

; @lasagna-query tests
(attribute_item (attribute (identifier) @tests_attr (#eq? @tests_attr "test"))) @tests
(attribute_item
  (attribute
    (identifier) @tests_attr (#eq? @tests_attr "cfg")
    (token_tree) @tests_cfg (#match? @tests_cfg "test"))) @tests
(attribute_item (attribute (identifier) @tests_attr (#eq? @tests_attr "ignore"))) @tests
(mod_item name: (identifier) @tests_mod (#eq? @tests_mod "tests")) @tests

; @lasagna-query purity
((call_expression) @purity) @purity_call
(static_item (mutable_specifier)) @purity
(attribute_item (attribute (identifier) @purity_cfg_id (#eq? @purity_cfg_id "cfg") (token_tree) @purity_cfg)) @purity
(attribute_item
  (attribute
    (identifier) @wire_attr_id (#eq? @wire_attr_id "serde")
    (token_tree) @wire_alias (#match? @wire_alias "(?i)\\balias\\b"))) @purity
(macro_invocation macro: (identifier) @purity_macro (#match? @purity_macro "^debug_assert")) @purity

; @lasagna-query flow_math
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "+") @flow_math))
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "-") @flow_math))
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "*") @flow_math))
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "/") @flow_math))
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: "%") @flow_math))

; @lasagna-query loop_io
(for_expression body: (block (expression_statement (call_expression function: (field_expression value: (identifier) @loop_recv (#eq? @loop_recv "ports"))))))
(while_expression body: (block (expression_statement (call_expression function: (field_expression value: (identifier) @loop_recv (#eq? @loop_recv "ports"))))))
(for_expression body: (block (expression_statement (call_expression function: (field_expression value: (field_expression value: (identifier) @loop_recv (#eq? @loop_recv "ports")))))))
(while_expression body: (block (expression_statement (call_expression function: (field_expression value: (field_expression value: (identifier) @loop_recv (#eq? @loop_recv "ports")))))))
(loop_expression body: (block (expression_statement (call_expression function: (field_expression value: (identifier) @loop_recv (#eq? @loop_recv "ports"))))))
(for_expression body: (block (assignment_expression right: (call_expression function: (field_expression value: (identifier) @loop_recv (#eq? @loop_recv "ports"))))))
(while_expression body: (block (assignment_expression right: (call_expression function: (field_expression value: (identifier) @loop_recv (#eq? @loop_recv "ports"))))))

; @lasagna-query primitives
(field_declaration name: (field_identifier) @field type: (type_identifier) @type) @primitives
(field_declaration name: (field_identifier) @field type: (generic_type type: (type_identifier) @type)) @primitives
(function_item parameters: (parameters (parameter pattern: (identifier) @field type: (type_identifier) @type))) @primitives

; @lasagna-query slop
(return_expression [(boolean_literal) (integer_literal) (float_literal) (string_literal) (char_literal)]) @slop
; implicit tail-expression returns: `fn f() -> bool { true }`
(function_item
  return_type: (_) @ret_ty
  body: (block
    [(boolean_literal) (integer_literal) (float_literal) (string_literal) (char_literal)] @tail_lit)) @slop
(function_item name: (identifier) @fn parameters: (parameters) @params body: (block (expression_statement (call_expression arguments: (arguments) @args) @call))) @slop
; tail-expression call hops: `{ port.submit(id, qty) }` without a `;`
(function_item
  name: (identifier) @fn
  parameters: (parameters) @params
  body: (block (call_expression arguments: (arguments) @args) @call)) @slop


; @lasagna-query stems
(function_item name: (identifier) @stems)
(struct_item name: (type_identifier) @stems)
(enum_item name: (type_identifier) @stems)
(trait_item name: (type_identifier) @stems)
(impl_item trait: (type_identifier) @stems)
(const_item name: (identifier) @stems)
(field_declaration name: (field_identifier) @stems)
(mod_item name: (identifier) @stems)
