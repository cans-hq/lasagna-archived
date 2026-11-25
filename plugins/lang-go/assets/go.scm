(function_declaration name: (identifier) @export_sym)
(import_spec path: (interpreted_string_literal) @raw_import)
(call_expression function: (identifier) @stub_macro (#eq? @stub_macro "panic"))
(interpreted_string_literal) @sql_table
(function_declaration name: (identifier) @test_fn (#match? @test_fn "^Test"))
(selector_expression) @purity_call
(binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
(for_statement body: (block) @loop_io)
(type_identifier) @lossy_primitive
(block) @silent_slop
(identifier) @banned_stem
