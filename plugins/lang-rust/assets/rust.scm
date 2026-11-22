(use_declaration argument: (_) @raw_import)
(macro_invocation macro: (identifier) @stub_macro (#match? @stub_macro "^(todo|unimplemented)$"))
(unsafe_block) @banned_unsafe
