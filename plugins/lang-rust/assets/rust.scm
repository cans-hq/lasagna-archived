(function_item (visibility_modifier) name: (identifier) @export_sym)
(use_declaration argument: (_) @raw_import)
(macro_invocation macro: (identifier) @stub_macro (#match? @stub_macro "^(todo|unimplemented)$"))
(string_literal) @sql_table
(attribute_item (attribute (identifier) @test_attr (#match? @test_attr "^test$")))
(unsafe_block) @banned_unsafe
(binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
(for_expression body: (block) @loop_io)
(primitive_type) @lossy_primitive
(match_arm pattern: (match_pattern) value: (unit_expression)) @silent_slop
(identifier) @banned_stem
