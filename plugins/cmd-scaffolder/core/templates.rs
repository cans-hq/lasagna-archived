use minijinja::Environment;
use plugin_abi::idl::hooks::PluginErr;

pub const DOMAIN_AGENT_TEMPLATE: &str = include_str!("../assets/domain_agent.md.tmpl");

/// Render the per-domain `AGENT.md` harness (mandatory `## Negative
/// Invariants` anchor per ARCH §5.1) via the embedded minijinja blueprint.
pub fn render_domain_agent(domain_id: &str) -> Result<String, PluginErr> {
    let mut env = Environment::new();
    if let Err(err) = env.add_template("domain_agent", DOMAIN_AGENT_TEMPLATE) {
        return Err(PluginErr {
            code: "SCAFFOLD_TEMPLATE_FAULT".into(),
            message: format!("domain_agent.md.tmpl parse fault: {err}"),
        });
    }
    let ctx = minijinja::context! { id => domain_id };
    match env.render_str(DOMAIN_AGENT_TEMPLATE, ctx) {
        Ok(rendered) => Ok(rendered),
        Err(err) => Err(PluginErr {
            code: "SCAFFOLD_TEMPLATE_FAULT".into(),
            message: format!("domain_agent.md.tmpl render fault for `{domain_id}`: {err}"),
        }),
    }
}
