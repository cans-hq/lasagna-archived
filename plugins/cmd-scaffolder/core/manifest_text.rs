use kernel_ir::idl::workspace::{
    ContractMode, LayerKind, LayoutOverride, LayoutStyle, TopologyLayout, UnitState,
    WorkspaceSnapshot,
};
use plugin_abi::idl::hooks::PluginErr;

fn layout_yaml_text(layout: &LayoutOverride) -> String {
    match layout {
        LayoutOverride::Uniform(style) => style_str(style).to_string(),
        LayoutOverride::PerLayer(map) => {
            let inner = map
                .iter()
                .map(|(kind, style)| format!("{}: {}", layer_name(*kind), style_str(style)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{{ {inner} }}")
        }
    }
}

fn style_str(style: &LayoutStyle) -> &'static str {
    match style {
        LayoutStyle::Flat => "flat",
        LayoutStyle::Dir => "dir",
    }
}

fn layer_name(kind: LayerKind) -> String {
    format!("{kind:?}").to_lowercase()
}

pub fn topology_of(layout: &LayoutOverride) -> TopologyLayout {
    match layout {
        LayoutOverride::Uniform(LayoutStyle::Flat) => TopologyLayout::Flat,
        LayoutOverride::Uniform(LayoutStyle::Dir) => TopologyLayout::Dir,
        LayoutOverride::PerLayer(map) => TopologyLayout::Hybrid(map.clone()),
    }
}
/// Canonical manifest.yaml text for a planned unit (strict-parseable, no
/// anchors; the P0 skeleton carries metadata only per ARCH §9.1).
pub fn manifest_yaml_for(_snapshot: &WorkspaceSnapshot, unit: &UnitState) -> Result<String, PluginErr> {
    let manifest = &unit.manifest;
    let allowed = manifest
        .allowed_layers
        .as_ref()
        .map(|layers| layers.iter().map(|kind| layer_name(*kind)).collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    let layout = manifest.layout.as_ref().map(|l| layout_yaml_text(l)).unwrap_or_else(|| "dir".into());
    let mode = if manifest.contract_mode == ContractMode::Owned { "owned" } else { "consumer" };
    let mut out = String::new();
    out.push_str(&format!("id: {}\n", manifest.id.0));
    out.push_str(&format!("kind: {}\n", manifest.kind.map(super::scaffold_plan::kind_str).unwrap_or("domain")));
    out.push_str(&format!("language: {}\n", manifest.language));
    out.push_str(&format!("contract_mode: {mode}\n"));
    out.push_str("reachability:\n  discovery: static\n");
    out.push_str(&format!("allowed_layers: [{allowed}]\n"));
    out.push_str(&format!("layout: {layout}\n"));
    out.push_str(&format!("phase: {}\n", manifest.phase.0));
    out.push_str("owns: []\ndepends_on: []\nquarantined_fakes: {}\n");
    Ok(out)
}

