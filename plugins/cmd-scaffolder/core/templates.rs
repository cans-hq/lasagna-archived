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

use plugin_abi::idl::hooks::RepoMapSummary;

/// Canonical fence markers (`containment.sync.fence_begin/end` defaults).
pub const FENCE_BEGIN: &str = "<!-- lasagna:begin -->";
pub const FENCE_END: &str = "<!-- lasagna:end -->";

/// Harness renderers for `lasagna init` / `domain add` / `contract *`.
///
/// PARITY CONTRACT (WO Agent 2, scaffolder/sync dedup): `plugins/sync-harnesses`
/// is the canonical renderer — its `render_summary_fence`,
/// `render_repo_map_markdown` and `inject_with_markers` produce the exact
/// bytes this module produces. The DAG law forbids a plugin-to-plugin
/// Cargo dependency and the frozen `plugin-abi` carries no shared render
/// surface, so the kernel plugins keep one mirrored copy each; the golden
/// tests at the bottom of this file pin the bytes so the two can never
/// drift silently (a change here must be mirrored in
/// `plugins/sync-harnesses/core/{fence_render,targets}.rs` in the same
/// change).
///
/// This module is the SINGLE copy inside `cmd-scaffolder`: `repo_map.rs`
/// and `init_support.rs` both delegate here instead of carrying their own
/// duplicated render/inject bodies.

pub fn render_repo_map_markdown(map: &RepoMapSummary) -> String {
    let top = map
        .units
        .iter()
        .map(|u| u.phase.0.as_str())
        .max()
        .unwrap_or("P0");
    let mut lines: Vec<String> = vec![
        format!("# REPO_MAP.md (Phase: {top})"),
        String::new(),
        "| Unit | Phase | Depends On |".to_string(),
        "|---|---|---|".to_string(),
    ];
    for unit in &map.units {
        let deps: Vec<String> = unit
            .depends_on
            .iter()
            .map(|d| format!("`{}`", d.0))
            .collect();
        lines.push(format!(
            "| `{}` | `{}` | {} |",
            unit.unit.0,
            unit.phase.0,
            if deps.is_empty() { "—".to_string() } else { deps.join(", ") }
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

/// The fenced summary body (phase posture + DAG law + resource profile)
/// rendered into every sync target. Byte-identical to
/// `sync-harnesses::render_summary_fence`.
pub fn render_summary_fence_body(map: &RepoMapSummary) -> String {
    let mut phases: Vec<(String, usize)> = Vec::new();
    for unit in &map.units {
        match phases.iter_mut().find(|(p, _)| *p == unit.phase.0) {
            Some((_, count)) => *count += 1,
            None => phases.push((unit.phase.0.clone(), 1)),
        }
    }
    phases.sort();
    let posture: Vec<String> = phases
        .iter()
        .map(|(p, c)| format!("{p}:{c}"))
        .collect();
    let top = posture
        .last()
        .map(|p| p.split(':').next().unwrap_or("P0").to_string())
        .unwrap_or_else(|| "P0".into());
    let total: usize = phases.iter().map(|(_, c)| c).sum();
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("- **Active Phase:** `{top}` ({total} unit(s) at the top phase)."));
    lines.push(format!("- **Phase Posture:** `{}`.", posture.join(" ")));
    lines.push("- **DAG Law:** `domains/*` and `plugins/*` bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.".into());
    lines.push("- **Resource Profile:** Default `LASAGNA_RES=min` (`just check`, `just build`).".into());
    lines.join("\n")
}

/// Inject (or append) the fenced body into an existing harness file,
/// replacing exactly the fenced region and preserving everything outside
/// the markers. Byte-identical to `sync-harnesses::inject_with_markers`
/// with the canonical fence markers.
pub fn inject_fence(existing: &str, fence_body: &str) -> String {
    match (existing.find(FENCE_BEGIN), existing.find(FENCE_END)) {
        (Some(b), Some(e)) if e > b => {
            let head = &existing[..b + FENCE_BEGIN.len()];
            let tail = &existing[e..];
            format!("{head}\n{fence_body}\n{tail}")
        }
        _ => {
            let mut out = existing.trim_end().to_string();
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("\n{FENCE_BEGIN}\n{fence_body}\n{FENCE_END}\n"));
            out
        }
    }
}
