//! Pure shared workspace-index helpers for the `lang-*` plugins.
//!
//! The four language resolvers each carried a copy-pasted `WorkspaceIndex`
//! / `layer_for_file` / `semantic_diag` module; they now share this one.
//! Everything here is pure — no filesystem, no process, no environment:
//! the index is built by the caller (the pipeline, which already holds
//! the workspace snapshot) and handed to `LanguagePlugin::resolve_imports`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::LineColSpan;
use kernel_ir::idl::telemetry::{Diagnostic, PipelineLayer, Severity};
use kernel_ir::idl::workspace::{LayerKind, UnitState};

/// Pre-indexed workspace metadata: unit and contract dirs plus the
/// external (out-of-workspace) roots. Built once per check by the
/// pipeline from the workspace snapshot — never walked per language.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceIndex {
    pub unit_ids: BTreeMap<PathBuf, String>,
    pub contract_ids: BTreeMap<PathBuf, String>,
    pub external_roots: BTreeMap<String, PathBuf>,
}

impl WorkspaceIndex {
    pub fn is_external_dir(&self, dir: &Path) -> bool {
        self.external_roots
            .values()
            .any(|root| dir.strip_prefix(root).is_ok())
    }

    pub fn domain_of(&self, dir: &Path) -> Option<String> {
        if let Some(contract_id) = self.contract_ids.get(dir) {
            return Some(contract_id.clone());
        }
        self.unit_ids.get(dir).cloned()
    }
}

/// Layer of a path segment (`flow`, `core`, `ports`, …). The segment
/// names come from the snapshot's layer taxonomy, not from any one
/// language's directory layout.
pub fn layer_of_segment(segment: &str) -> Option<LayerKind> {
    let layer = match segment {
        "flow" => LayerKind::Flow,
        "core" => LayerKind::Core,
        "ports" => LayerKind::Ports,
        "adapters" => LayerKind::Adapters,
        "assets" => LayerKind::Assets,
        "tests" => LayerKind::Tests,
        "idl" => LayerKind::Idl,
        "gen" => LayerKind::Gen,
        "routes" => LayerKind::Routes,
        "workers" => LayerKind::Workers,
        "wiring" => LayerKind::Wiring,
        "components" => LayerKind::Components,
        "hooks" => LayerKind::Hooks,
        "manifests" => LayerKind::Manifests,
        "charts" => LayerKind::Charts,
        _ => return None,
    };
    Some(layer)
}

/// Layer of a file inside a unit dir: the first path segment wins, then
/// the dotted layer segment of the file name (`foo.core.rs` → `Core`).
pub fn layer_for_file(unit_dir: &Path, file: &Path) -> Option<LayerKind> {
    if let Ok(rel) = file.strip_prefix(unit_dir) {
        if let Some(first) = rel.components().next() {
            if let Some(seg) = first.as_os_str().to_str() {
                if let Some(layer) = layer_of_segment(seg) {
                    return Some(layer);
                }
            }
        }
    }
    let name = file.file_name().and_then(|n| n.to_str())?;
    let mut parts = name.split('.');
    let _unit = parts.next()?;
    let layer_seg = parts.next()?;
    layer_of_segment(layer_seg)
}

/// One semantic (L4) diagnostic for a language gate: the exit code is
/// the language's own (`EXIT_LANG`, 5 in every `lang-*` plugin), passed
/// in so this helper stays language-neutral.
#[allow(clippy::too_many_arguments)]
pub fn semantic_diag(
    rule_id: &str,
    severity: Severity,
    exit: u8,
    unit: &UnitState,
    phase: &PhaseId,
    file: &PathBuf,
    span: Option<LineColSpan>,
    message: String,
    hint: &str,
) -> Diagnostic {
    Diagnostic {
        rule_id: rule_id.to_string(),
        severity,
        domain: Some(unit.manifest.id.clone()),
        file: file.clone(),
        span,
        message,
        agent_fix_hint: hint.to_string(),
        exit_code: exit,
        pipeline_layer: PipelineLayer::L4,
        unit: Some(unit.manifest.id.0.clone()),
        phase: Some(phase.clone()),
        symbol: None,
        snippet: None,
        actions: Vec::new(),
    }
}
