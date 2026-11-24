#[path = "cli.wiring.rs"]
mod wiring;

#[test]
fn all_builtin_plugins_wire_cleanly() {
    let builtins = wiring::BuiltinPlugins::default();
    assert_eq!(builtins.language_count(), 4);
    assert!(builtins.other_hooks_registered());
}
