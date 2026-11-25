//! Plugin wire protocol: JSON-RPC 2.0 payloads over stdio.
//!
//! **P1 stdio freeze:** the typed payload families in this module cover
//! exactly `RulePlugin` (`BatchRuleEvalRequest` / `BatchRuleEvalResponse`)
//! and `CommandPlugin` (`CommandExecRequest` / `CommandExecResponse`) — the
//! two hook families permitted to execute out-of-process under
//! `plugins.sandbox` (batch JSON-RPC stdio dispatch for `rule-*` and `cmd-*`).
//! The remaining five hook families (`LanguagePlugin`, `LifecyclePlugin`,
//! `ContextPlugin`, `SyncPlugin`, `CodegenPlugin`) are in-process hooks for
//! statically compiled built-ins; no stdio payload family is defined for them
//! at P1. Introducing one later is an additive ABI change that MUST extend
//! the `PluginManifest` handshake hooks first.

use std::collections::BTreeSet;
use std::path::PathBuf;

use kernel_ir::idl::lifecycle::{CapabilitySpec, PhaseId};
use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
use kernel_ir::idl::telemetry::{CodegenReport, ContextPackReport, Diagnostic};
use kernel_ir::idl::workspace::{ContractId, DomainId, PluginHookKind, UnitState};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::hooks::{CommandSpec, ContextSlice, RepoMapSummary};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    pub result: Option<Value>,
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitRequest {
    pub abi_version: String,
    pub repo_root: PathBuf,
    pub plugin_config: Value,
    pub active_domains: Vec<DomainId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub abi_version: String,
    pub hooks: Vec<PluginHookKind>,
    pub commands: Vec<CommandSpec>,
    pub requested_caps: CapabilitySpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRuleEvalRequest {
    pub modules: Vec<ParsedModule>,
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRuleEvalResponse {
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandExecRequest {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandExecResponse {
    pub exit_code: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticEvalRequest {
    pub unit: UnitState,
    pub modules: Vec<ParsedModule>,
    pub graph: DomainGraph,
    pub compiler_diagnostics: Vec<Diagnostic>,
    pub target_phase: PhaseId,
    pub published_contracts: BTreeSet<ContractId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticEvalResponse {
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleEvalRequest {
    pub unit: UnitState,
    pub modules: Vec<ParsedModule>,
    pub graph: DomainGraph,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleEvalResponse {
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextSerializeRequest {
    pub slice: ContextSlice,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextSerializeResponse {
    pub report: ContextPackReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncRenderRequest {
    pub map: RepoMapSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncRenderResponse {
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodegenCompileRequest {
    pub idl_path: PathBuf,
    pub out_dir: PathBuf,
    pub strict: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodegenCompileResponse {
    pub report: CodegenReport,
}
