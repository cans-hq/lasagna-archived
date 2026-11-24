use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::{Diagnostic, TelemetrySink};
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{LanguagePlugin, LifecyclePlugin, RulePlugin};

pub struct HookBundle<'a> {
    pub languages: &'a [&'a dyn LanguagePlugin],
    pub rules: &'a [&'a dyn RulePlugin],
    pub lifecycle: Option<&'a dyn LifecyclePlugin>,
    pub telemetry: Option<&'a dyn TelemetrySink>,
}

impl<'a> HookBundle<'a> {
    pub fn eval_rules_batch(&self, modules: &[ParsedModule], snap: &WorkspaceSnapshot) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let cfg = serde_json::to_value(&snap.config.plugin_configs).unwrap_or(serde_json::Value::Null);
        for rule in self.rules {
            out.extend(rule.evaluate(modules, &cfg));
        }
        out
    }
}
