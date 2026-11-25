(import_statement source: (string) @raw_import)
(export_statement (export_clause (export_specifier alias: (_) @export_alias)))
(export_statement) @export_sym
(throw_statement (new_expression constructor: (identifier) @stub_ctor (#eq? @stub_ctor "NotImplementedError")))
(string) @sql_table
(call_expression function: (identifier) @test_fn (#match? @test_fn "^(describe|it|test)$"))
(call_expression function: (member_expression) @purity_call)
(binary_expression operator: ["+" "-" "*" "/" "%"]) @flow_math
(for_statement body: (statement_block) @loop_io)
(predefined_type) @lossy_primitive
(catch_clause body: (statement_block) @silent_slop)
(identifier) @banned_stem
