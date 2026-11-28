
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
; Binary arithmetic at every body position: top-level, let/return/statement,
; if/while/for/loop tails, match arms, else blocks, closures, nested blocks,
; compound assignments.
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math))
(function_item
  name: (identifier) @flow_fn
  body: (block (let_declaration value: (binary_expression) @flow_math)))
(function_item
  name: (identifier) @flow_fn
  body: (block (return_expression (binary_expression) @flow_math)))
(function_item
  name: (identifier) @flow_fn
  body: (block (expression_statement (binary_expression) @flow_math)))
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
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression left: (binary_expression) @flow_math)))
(function_item
  name: (identifier) @flow_fn
  body: (block (binary_expression right: (binary_expression) @flow_math)))
(match_arm
  value: (binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math)
(else_clause
  (block (binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math))
(closure_expression
  body: (binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math)
(block
  (block (binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math))
(function_item
  name: (identifier) @flow_fn
  body: (block (expression_statement (compound_assignment_expr operator: ["+=" "-=" "*=" "/=" "%="]) @flow_math)))

; @lasagna-query loop_io
; I/O calls inside loop bodies: `self.<field>` port receivers (direct or
; chained) and I/O-shaped callees (local-receiver methods, free functions,
; module paths), plus `.map`/`.for_each` closures performing calls. Pure
; collection calls (`push`, `insert`) never match the callee shapes.
(for_expression
  body: (block
  [   (expression_statement (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io)
   (let_declaration value: (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io)
   (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io
  ]
  )
  (#match? @loop_fn "^(self\\.[a-z_0-9.:]*|(?:[a-z_0-9:]*[.:])?(?:read|write|open|send|recv|fetch|flush|sync|commit|persist|save|load)[a-z_0-9]*)"))
(while_expression
  body: (block
  [   (expression_statement (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io)
   (let_declaration value: (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io)
   (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io
  ]
  )
  (#match? @loop_fn "^(self\\.[a-z_0-9.:]*|(?:[a-z_0-9:]*[.:])?(?:read|write|open|send|recv|fetch|flush|sync|commit|persist|save|load)[a-z_0-9]*)"))
(loop_expression
  body: (block
  [   (expression_statement (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io)
   (let_declaration value: (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io)
   (call_expression function: [(identifier) (scoped_identifier) (field_expression)] @loop_fn) @loop_io
  ]
  )
  (#match? @loop_fn "^(self\\.[a-z_0-9.:]*|(?:[a-z_0-9:]*[.:])?(?:read|write|open|send|recv|fetch|flush|sync|commit|persist|save|load)[a-z_0-9]*)"))
; iterator closures performing I/O-shaped or port-receiver calls
(call_expression
  function: (field_expression field: (field_identifier) @loop_iter (#any-of? @loop_iter "map" "for_each"))
  arguments: (arguments (closure_expression body: (call_expression function: (field_expression value: [(self) (identifier)] field: (field_identifier) @loop_fn))))
  (#match? @loop_fn "^(self\\.[a-z_0-9.:]*|(?:[a-z_0-9:]*[.:])?(?:read|write|open|send|recv|fetch|flush|sync|commit|persist|save|load)[a-z_0-9]*)")) @loop_io
(call_expression
  function: (field_expression field: (field_identifier) @loop_iter (#any-of? @loop_iter "map" "for_each"))
  arguments: (arguments (closure_expression body: (call_expression function: [(identifier) (scoped_identifier)] @loop_fn)))
  (#match? @loop_fn "^(self\\.[a-z_0-9.:]*|(?:[a-z_0-9:]*[.:])?(?:read|write|open|send|recv|fetch|flush|sync|commit|persist|save|load)[a-z_0-9]*)")) @loop_io

; @lasagna-query primitives
(field_declaration name: (field_identifier) @field type: (type_identifier) @type) @primitives
(field_declaration name: (field_identifier) @field type: (generic_type type: (type_identifier) @type)) @primitives
(function_item parameters: (parameters (parameter pattern: (identifier) @field type: (type_identifier) @type))) @primitives

; @lasagna-query slop
; Slop shapes: whole-body literals (implicit or explicit `return <lit>;`)
; and dummy carriers (`Ok(())`, `Ok(true)`, `Some(<lit>)`) as the whole body.
(function_item
  return_type: (_) @ret_ty
  body: (block
    [(boolean_literal) (integer_literal) (float_literal) (string_literal) (char_literal)] @tail_lit) @slop_body) @slop
(function_item
  return_type: (_) @ret_ty
  body: (block
    . (expression_statement (return_expression . [(boolean_literal) (integer_literal) (float_literal) (string_literal) (char_literal)] @tail_lit .)) .) @slop_body) @slop
(function_item
  return_type: (_) @ret_ty
  body: (block
    . (call_expression
        function: (identifier) @carrier (#any-of? @carrier "Ok" "Some")
        arguments: (arguments . [(boolean_literal) (integer_literal) (float_literal) (string_literal) (char_literal) (unit_expression)] .)) .) @slop_body) @slop
(function_item name: (identifier) @fn parameters: (parameters) @params body: (block (expression_statement (call_expression arguments: (arguments) @args) @call))) @slop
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
; enclosing let bindings of fallible-looking calls: `let _ = fs::read(..)`,
; `let _c = sink.write_all(..)` — the binding shape stays visible to the
; erasure detectors.
(let_declaration value: (call_expression) @erased_call) @erasure
(let_declaration value: (try_expression) @erased_call) @erasure
