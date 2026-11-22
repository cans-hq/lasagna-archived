use std::path::Path;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::module_ir::{DomainGraph, ImportEdge, ParsedModule};
use kernel_ir::idl::telemetry::{Diagnostic, TelemetrySink};
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{
    ContractDiffHook, LanguageGrammar, LanguagePlugin, LifecyclePlugin, RulePlugin, SyncPlugin,
};

pub struct HookBundle<'a> {
    pub languages: &'a [&'a dyn LanguagePlugin],
    pub rules: &'a [&'a dyn RulePlugin],
    pub lifecycle: Option<&'a dyn LifecyclePlugin>,
    pub telemetry: Option<&'a dyn TelemetrySink>,
    pub sync: Option<&'a dyn SyncPlugin>,
    pub contract_diff: Option<&'a dyn ContractDiffHook>,
}

impl<'a> HookBundle<'a> {
    pub fn grammars(&self) -> Vec<LanguageGrammar> {
        todo!("collect grammars from language plugins")
    }

    pub fn resolve_all_imports(&self, _root: &Path, _modules: &[ParsedModule]) -> Vec<ImportEdge> {
        todo!("resolve ImportEdges across language plugins")
    }

    pub fn eval_rules_batch(
        &self,
        _modules: &[ParsedModule],
        _graph: &DomainGraph,
        _snap: &WorkspaceSnapshot,
        _phase: &PhaseId,
    ) -> Vec<Diagnostic> {
        todo!("evaluate rule plugins over module batch")
    }

    pub fn eval_lifecycle(
        &self,
        _modules: &[ParsedModule],
        _graph: &DomainGraph,
        _snap: &WorkspaceSnapshot,
    ) -> Vec<Diagnostic> {
        todo!("evaluate lifecycle plugin per unit")
    }

    pub fn eval_semantics_all(
        &self,
        _modules: &[ParsedModule],
        _graph: &DomainGraph,
        _compiler_diags: &[Diagnostic],
        _snap: &WorkspaceSnapshot,
    ) -> Vec<Diagnostic> {
        todo!("evaluate semantic analyzers across units")
    }
}
