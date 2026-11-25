(function_definition name: (identifier) @export_sym)
(import_from_statement module_name: (dotted_name) @raw_import)
(raise_statement (call function: (identifier) @stub_macro (#eq? @stub_macro "NotImplementedError")))
(string) @sql_table
(function_definition name: (identifier) @test_fn (#match? @test_fn "^test_"))
(attribute) @purity_call
(binary_operator operator: ["+" "-" "*" "/" "%"]) @flow_math
(for_statement body: (block) @loop_io)
(type) @lossy_primitive
(except_clause (block (pass_statement))) @silent_slop
(identifier) @banned_stem
