
; @lasagna-query exports
(function_item name: (identifier) @exports body: (block) @body) @decl
(function_signature_item name: (identifier) @exports) @decl
(struct_item name: (type_identifier) @exports) @decl
(enum_item name: (type_identifier) @exports) @decl
(trait_item name: (type_identifier) @exports) @decl
(const_item name: (identifier) @exports) @decl
(type_item name: (type_identifier) @exports) @decl
(macro_definition name: (identifier) @exports) @decl

; @lasagna-query imports
(use_declaration) @imports

; @lasagna-query mods
; `mod foo;` declarations (plus the `#[path = "..."]` attribute items that
; directly precede them) so flat Rust units resolve module-tree edges in the
; DomainGraph and reachability BFS.
(mod_item name: (identifier) @mod_name) @mods
(attribute_item) @mod_path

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
; arithmetic bound into let declarations: `let x = a + b;`
(function_item
  name: (identifier) @flow_fn
  body: (block (let_declaration value: (binary_expression) @flow_math)))
; arithmetic in return statements
(function_item
  name: (identifier) @flow_fn
  body: (block (return_expression (binary_expression) @flow_math)))
; arithmetic as expression statements
(function_item
  name: (identifier) @flow_fn
  body: (block (expression_statement (binary_expression) @flow_math)))
; tail expressions of if/while/for/loop blocks
(function_item
  name: (identifier) @flow_fn
  body: (block (if_expression consequence: (block (binary_expression) @flow_math))))
(function_item
  name: (identifier) @flow_fn
  body: (block (while_expression body: (block (binary_expression) @flow_math))))
(function_item
  name: (identifier) @flow_fn
  body: (block (for_expression body: (block (binary_expression) @flow_math))))
(function_item
  name: (identifier) @flow_fn
  body: (block (loop_expression body: (block (binary_expression) @flow_math))))
; nested operands of a top-level binary expression: `a + b * c`
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression left: (binary_expression) @flow_math)))
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression right: (binary_expression) @flow_math)))

; @lasagna-query loop_io
; any port/adapter/client call (method call on a `self.<field>` receiver,
; direct or chained) inside a loop body, in statement, let, return or tail
; position — not just the hardcoded identifier `ports`.
(for_expression body: (block
  [(expression_statement (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (let_declaration value: (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (return_expression (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (assignment_expression right: (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io]))
(while_expression body: (block
  [(expression_statement (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (let_declaration value: (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (return_expression (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (assignment_expression right: (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io]))
(loop_expression body: (block
  [(expression_statement (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (let_declaration value: (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (return_expression (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (assignment_expression right: (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io)
   (call_expression function: [(field_expression value: (self)) (field_expression value: (field_expression value: (self)))] @loop_recv) @loop_io]))

; @lasagna-query primitives
(field_declaration name: (field_identifier) @field type: (type_identifier) @type) @primitives
(field_declaration name: (field_identifier) @field type: (generic_type type: (type_identifier) @type)) @primitives
(function_item parameters: (parameters (parameter pattern: (identifier) @field type: (type_identifier) @type))) @primitives

; @lasagna-query slop
; early `return <literal>;` arms are ordinary control flow and stay legal;
; the slop shape is a whole-body literal, captured below.
; implicit tail-expression returns: `fn f() -> bool { true }`
(function_item
  return_type: (_) @ret_ty
  body: (block
    [(boolean_literal) (integer_literal) (float_literal) (string_literal) (char_literal)] @tail_lit) @slop_body) @slop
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

; @lasagna-query erasure
; enclosing let bindings of fallible-looking calls: `let _ = fs::read(...)`,
; `let _count = sink.write_all(..)` — the whole statement is captured so the
; underscore-binding erasure detectors see the binding shape.
(let_declaration value: (call_expression) @erased_call) @erasure
(let_declaration value: (try_expression) @erased_call) @erasure
